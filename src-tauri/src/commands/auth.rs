//! Tauri adapters over [`crate::auth::AuthCore`].
//!
//! Thin by design: translate arguments, spawn the poll task, emit events. Every
//! decision worth testing lives in `crate::auth`, which is why there are no
//! tests here — this layer holds no logic of its own.
//!
//! Events emitted to the frontend:
//!   `atlas:auth-changed`    — the full [`AuthSnapshot`], on every transition
//!   `atlas:auth-error`      — `{ message }` when a grant ends without a token
//!   `atlas:auth-signed-out` — `{ message }` when the server ended the session
//!
//! All go out via `app.emit`, which broadcasts to **every** window, so a
//! multi-window install always agrees about who is signed in.
//!
//! `auth-error` and `auth-signed-out` are separate because they are read in
//! different places: a grant failure belongs inside the connect dialog the user
//! is already looking at, while a revoked session arrives with nothing on
//! screen and has to reach them as a toast.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, Runtime, State};
use tauri_plugin_opener::OpenerExt;

use atlas_endpoints::{feature, Endpoints, Server};

use crate::auth::{
    AccountEntry, AuthCore, AuthSnapshot, CreatedOrg, GrantError, OrgInvitation, OrgMember, Probe,
    Role, ServerKind, ServerView, Validation,
};
use crate::telemetry::TelemetryClient;

/// Shown when the server rejects the stored credential. Deliberately says what
/// happened and what to do about it: a title bar that silently reverts to a
/// signed-out icon reads as a bug.
const SESSION_ENDED: &str = "Your Atlas session ended. Sign in again to reconnect.";

/// Managed handle to the auth core.
pub struct AuthState {
    core: Arc<AuthCore>,
    cache_scope: std::sync::Mutex<Option<u64>>,
}

impl AuthState {
    pub fn new(config_dir: std::path::PathBuf) -> Self {
        Self {
            cache_scope: std::sync::Mutex::new(None),
            core: Arc::new(AuthCore::new(
                Endpoints::cloud().auth,
                config_dir,
                reqwest::Client::new(),
            )),
        }
    }

    pub fn core(&self) -> Arc<AuthCore> {
        Arc::clone(&self.core)
    }
}

/// Refuse an action the signed-in server has no part for, before anything is
/// asked of it. The window does not draw the way in; this holds whatever else
/// may call. Signed out passes: the call itself says so in its own words.
pub(crate) fn require_feature(app: &AppHandle, name: &str) -> Result<(), String> {
    let missing = app
        .try_state::<AuthState>()
        .and_then(|state| state.core.stored())
        .is_some_and(|session| !session.credential.server.has(name));
    if !missing {
        return Ok(());
    }
    let what = match name {
        feature::CHAT => "team chat",
        feature::CALLS => "calls",
        feature::SPACES => "Spaces",
        feature::REMOTE_CONTROL => "remote control",
        feature::SHARED_THREADS => "shared threads",
        other => other,
    };
    Err(format!("This Atlas server has no {what}."))
}

/// Hide the menu items for what the signed-in server does not have.
fn sync_menu(app: &AppHandle, snapshot: &AuthSnapshot) {
    let shown = match snapshot {
        AuthSnapshot::SignedIn { server, .. } => server.has(feature::CHAT),
        AuthSnapshot::SignedOut => true,
        // Mid sign-in the account in use has not changed, so nor has the menu.
        AuthSnapshot::Connecting { .. } => return,
    };
    if let Err(e) = crate::menu::set_shown(app, "panels.teamChat", shown) {
        tracing::warn!(target: "atlas::auth", "could not update the menu: {e}");
    }
}

/// The one funnel every auth transition passes through — including
/// `restore_on_launch`'s initial emit and each revalidation callback. Telemetry
/// identity is synced here rather than at the individual call sites precisely
/// because of that: a signed-in relaunch is covered for free, and no future
/// transition can forget to update who events are attributed to.
fn broadcast(app: &AppHandle, snapshot: AuthSnapshot) {
    sync_menu(app, &snapshot);
    if let Some(state) = app.try_state::<AuthState>() {
        use std::hash::{Hash, Hasher};
        // Compare a fingerprint, never log or retain another plaintext token.
        let stored = state.core.stored();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        state.core.credential_key().hash(&mut hash);
        let identity_scope = stored
            .as_ref()
            .and_then(|s| s.identity.as_ref())
            .map(|i| (&i.id, &i.orgs, &i.active_org_id));
        serde_json::to_string(&identity_scope)
            .unwrap_or_default()
            .hash(&mut hash);
        serde_json::to_string(&stored.as_ref().and_then(|s| s.pinned_org.as_ref()))
            .unwrap_or_default()
            .hash(&mut hash);
        let fingerprint = hash.finish();
        let mut scope = state
            .cache_scope
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *scope != Some(fingerprint) {
            *scope = Some(fingerprint);
            if let Some(comms) = app.try_state::<super::comms::CommsState>() {
                comms.0.rest().invalidate_token();
            }
            if let Some(artifacts) = app.try_state::<super::artifacts_cloud::ArtifactsCloudState>()
            {
                artifacts.client.invalidate_token();
            }
        }
    }
    sync_identity(
        app,
        &snapshot,
        crate::state::atlas_config::read(app).link_telemetry_to_account,
    );
    // Team chat's socket follows the active Organisation, and every transition
    // that can change it — launch restore, sign-in, sign-out, `set_active_org`
    // — passes through here. Hooking the funnel rather than each call site is
    // what makes "connect" have no separate path that could be forgotten.
    crate::commands::comms::retarget(app, &snapshot);
    let _ = app.emit("atlas:auth-changed", snapshot);
}

/// Map an auth snapshot onto the telemetry identity.
///
/// Idempotent by construction — [`TelemetryClient::identify_account`] refreshes
/// person properties without re-merging when the account is unchanged, which it
/// has to be, since this runs on every revalidation.
///
/// `Connecting`, and `SignedIn` with no profile yet, deliberately leave identity
/// alone: the next successful validation broadcasts a snapshot that has `user`,
/// and resetting in the gap would bounce attribution back to the device for no
/// reason.
/// Re-apply the current auth snapshot to the telemetry identity after
/// `linkTelemetryToAccount` changed.
///
/// [`sync_identity`] only ever runs on an auth transition, but that setting
/// gates it from the settings side and can flip with no transition at all —
/// so `settings_effects::apply` calls this on every
/// committed settings change. The flag is passed in rather than read here
/// because that caller already holds the freshly committed snapshot, and
/// reaching back into the config mutex from a path that may be running under
/// it is how a deadlock gets written.
pub fn resync_telemetry_identity<R: Runtime>(app: &AppHandle<R>, link_to_account: bool) {
    if let Some(state) = app.try_state::<AuthState>() {
        let snapshot = state.core().snapshot();
        sync_identity(app, &snapshot, link_to_account);
    }
}

fn sync_identity<R: Runtime>(app: &AppHandle<R>, snapshot: &AuthSnapshot, link_to_account: bool) {
    let tel = telemetry(app);
    match snapshot {
        // An account on somebody's own server is that server's business. Nothing
        // about it is sent to Atlas, so analytics stay with the device.
        AuthSnapshot::SignedIn { server, .. } if server.kind == ServerKind::SelfHosted => {
            tel.reset_identity()
        }
        AuthSnapshot::SignedIn {
            user: Some(user),
            orgs,
            active_org_id,
            ..
        } => {
            // Honour the user's choice to keep analytics off their account.
            if !link_to_account {
                tel.reset_identity();
                return;
            }
            let active = active_org_id.as_ref().and_then(|id| {
                orgs.as_ref()
                    .and_then(|list| list.iter().find(|o| &o.id == id))
            });
            tel.identify_account(&crate::telemetry::AccountIdentity {
                user_id: user.id.clone(),
                email: user.email.clone(),
                name: user.name.clone(),
                org_id: active_org_id.clone(),
                org_name: active.map(|o| o.name.clone()),
                org_role: active
                    .and_then(|o| o.role)
                    .map(|r| format!("{r:?}").to_lowercase()),
                org_count: orgs.as_ref().map(std::vec::Vec::len).unwrap_or(0),
            });
        }
        AuthSnapshot::SignedOut => tel.reset_identity(),
        _ => {}
    }
}

/// The managed telemetry client. Every capture through it is a no-op unless the
/// user has opted in, so nothing here needs its own consent check.
fn telemetry<R: Runtime>(app: &AppHandle<R>) -> Arc<TelemetryClient> {
    Arc::clone(&app.state::<Arc<TelemetryClient>>())
}

/// The same, for what happens to an account: `None` on somebody's own server,
/// whose accounts are not Atlas's to count.
fn account_telemetry<R: Runtime>(
    app: &AppHandle<R>,
    server: &Server,
) -> Option<Arc<TelemetryClient>> {
    (!server.is_self_hosted()).then(|| telemetry(app))
}

/// Current account state. Carries no credential — see [`AuthSnapshot`].
#[tauri::command]
pub fn auth_snapshot(state: State<'_, AuthState>) -> AuthSnapshot {
    state.core().snapshot()
}

/// Which server a person chose to sign in to.
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SignInTarget {
    Cloud,
    SelfHosted { url: String },
}

/// Is there an Atlas server at this address, and can a person sign in there?
///
/// Sends no credential and stores nothing: this is what runs between typing an
/// address and being asked to approve anything on it.
#[tauri::command]
pub async fn auth_probe_server(address: String) -> Probe {
    crate::auth::probe(&address).await
}

/// Begin (or resume) sign-in.
///
/// Opens the approval page in the system browser and polls in the background.
/// Returns immediately with the `connecting` snapshot so the dialog can render
/// while the human is still in the browser.
///
/// A self-hosted address is checked again here, whatever the window has already
/// asked: this is the last point before a code is requested from it.
#[tauri::command]
pub async fn auth_sign_in(
    target: SignInTarget,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<AuthSnapshot, String> {
    let core = state.core();
    let server = match target {
        SignInTarget::Cloud => Server::Cloud,
        SignInTarget::SelfHosted { url } => match crate::auth::probe(&url).await {
            // The window shows the warning before it asks for this: an `http`
            // address here is one the person went on with.
            Probe::Ready { url, features } | Probe::Unencrypted { url, features, .. } => {
                Server::SelfHosted { url, features }
            }
            Probe::NeedsSetup { message, .. }
            | Probe::Elsewhere { message, .. }
            | Probe::Refused { message } => return Err(message),
        },
    };
    let tel = account_telemetry(&app, &server);
    // Who was signed in before, if anyone: a grant that lands as another
    // account closes the rooms the previous one hosted (CC-1, below).
    let previous_user = core
        .stored()
        .and_then(|s| s.identity)
        .map(|identity| identity.id);

    let grant = match core.start_grant(server).await {
        Ok(grant) => grant,
        Err(e) => {
            if let Some(tel) = &tel {
                tel.capture_sign_in_failed(&e);
            }
            return Err(e.user_message());
        }
    };

    // Never a URL built here — it comes off the wire, so the desktop stays
    // ignorant of the web app's routing. *Which* of the two the server sent is
    // a security decision, so it is `approval_url`'s to make and not this
    // layer's: see the note there before changing it.
    let _ = app
        .opener()
        .open_url(grant.approval_url().to_string(), None::<&str>);

    let snapshot = core.snapshot();
    broadcast(&app, snapshot.clone());

    // Poll off the command so the frontend is not blocked for up to 10 minutes.
    let task_app = app.clone();
    tauri::async_runtime::spawn(async move {
        match core.run_grant(&grant).await {
            Ok(()) => {
                // A remote-control room belongs to the account that was
                // signed in when it started. Signed in as someone else now,
                // every room this desktop hosts closes; the sessions run on.
                let now_user = core
                    .stored()
                    .and_then(|s| s.identity)
                    .map(|identity| identity.id);
                if previous_user.is_some() && previous_user != now_user {
                    super::rc::close_all_rooms(&task_app).await;
                }
                if let Some(url) = grant.server.url() {
                    core.remember_server(url);
                }
                let snap = core.snapshot();
                // Broadcast first: it identifies, so `auth_signed_in` lands on
                // the account person rather than the device one.
                broadcast(&task_app, snap.clone());
                raise(&task_app);
                if let Some(tel) = &tel {
                    let (org_count, has_active) = match &snap {
                        AuthSnapshot::SignedIn {
                            orgs,
                            active_org_id,
                            ..
                        } => (
                            orgs.as_ref().map(std::vec::Vec::len).unwrap_or(0),
                            active_org_id.is_some(),
                        ),
                        _ => (0, false),
                    };
                    tel.capture_signed_in(org_count, has_active);
                }
                // The session this one replaced on the same server is over:
                // tell the server, now that the new one is safely stored.
                if let Some(ticket) = core.take_superseded() {
                    core.revoke(ticket).await;
                }
            }
            // Cancellation is a deliberate user action; it needs no error toast.
            Err(GrantError::Cancelled) => {
                if let Some(tel) = &tel {
                    tel.capture_sign_in_failed(&GrantError::Cancelled);
                }
                broadcast(&task_app, core.snapshot());
            }
            Err(GrantError::AlreadyPolling) => {}
            Err(err) => {
                if let Some(tel) = &tel {
                    tel.capture_sign_in_failed(&err);
                }
                // The error first: the snapshot after it may well be signed in,
                // as the account that was in use all along, and must not read
                // as this sign-in having worked.
                let _ = task_app.emit(
                    "atlas:auth-error",
                    serde_json::json!({ "message": err.user_message() }),
                );
                broadcast(&task_app, core.snapshot());
            }
        }
    });

    Ok(snapshot)
}

/// What the account switcher lists, and what the sign-in screen fills in.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accounts {
    pub accounts: Vec<AccountEntry>,
    /// The self-hosted addresses signed in at, newest first.
    pub recent_servers: Vec<String>,
}

/// Every account this device is signed in to. Carries no credential.
#[tauri::command]
pub async fn auth_accounts(state: State<'_, AuthState>) -> Result<Accounts, String> {
    let core = state.core();
    let known = tokio::task::spawn_blocking(move || core.known_accounts())
        .await
        .map_err(|e| e.to_string())?;
    Ok(Accounts {
        accounts: known
            .sessions
            .into_iter()
            .enumerate()
            .map(|(at, session)| AccountEntry {
                active: known.active && at == 0,
                server: ServerView::of(&session.credential.server),
                active_org_id: session.acting_for(),
                user: session.identity.map(crate::auth::AccountUser::from),
            })
            .collect(),
        recent_servers: known.recent_servers,
    })
}

/// Use another account this device is signed in to. `server` is its address,
/// or `None` for Atlas Cloud.
///
/// The leaving account stays signed in, on this device and at its server.
#[tauri::command]
pub async fn auth_switch_account(
    server: Option<String>,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<AuthSnapshot, String> {
    let core = state.core();
    core.switch_account(server.as_deref()).await?;
    let snapshot = core.snapshot();
    broadcast(&app, snapshot.clone());
    // What is shown is what the account knew when it was last used.
    revalidate(app);
    Ok(snapshot)
}

/// Abandon an in-flight grant. Idempotent.
#[tauri::command]
pub fn auth_cancel_sign_in(app: AppHandle, state: State<'_, AuthState>) -> AuthSnapshot {
    let core = state.core();
    core.cancel_grant();
    let snapshot = core.snapshot();
    broadcast(&app, snapshot.clone());
    snapshot
}

/// Which organisation the desktop acts for — billing included (#73).
///
/// The org switcher used to be frontend-only: it re-pointed projects and
/// telemetry and told the Rust side nothing, while every gateway request
/// reads the active org from the auth snapshot. So the switch changed what
/// the user SAW and not who they BILLED — an unentitled org appeared to work
/// because its turns were charged to the entitled one. The switcher calls
/// this now; broadcast after writing so every window's auth state agrees.
///
/// `org_id` is the SERVER org id (`remoteId`), or `None` for a local-only
/// org, which clears the desktop's choice and falls back the way the store
/// documents.
#[tauri::command]
pub async fn auth_set_active_org(
    app: AppHandle,
    state: State<'_, AuthState>,
    org_id: Option<String>,
) -> Result<(), String> {
    let core = state.core();
    core.set_active_org(org_id)?;
    broadcast(&app, core.snapshot());
    Ok(())
}

/// Sign out (ATL-50).
///
/// Local state is gone and the signed-out snapshot has been broadcast to every
/// window **before** the server is contacted at all, so the UI flips with no
/// spinner and no wait — and sign-out works with the network off, which is when
/// it matters most.
///
/// Resolves to `true` when the server confirmed the session is revoked. The
/// caller is already signed out either way; the value only decides whether they
/// are told the server session may outlive the local one. It is returned rather
/// than emitted because, unlike everything else here, it answers *this* window's
/// click — broadcasting it would put the same caveat in front of two other
/// windows that did nothing.
#[tauri::command]
pub async fn auth_sign_out(app: AppHandle, state: State<'_, AuthState>) -> Result<bool, String> {
    let core = state.core();
    // Every remote-control room this desktop hosts belongs to the account
    // leaving: close them while the bearer still mints (the close door needs
    // it), and leave the sessions themselves running (CC-1).
    super::rc::close_all_rooms(&app).await;
    let tel = core
        .stored()
        .and_then(|s| account_telemetry(&app, &s.credential.server));
    let ticket = core.sign_out();
    // Capture BEFORE broadcasting. `broadcast` resets the telemetry identity to
    // the device, so the order matters: reversed, the event that describes the
    // account leaving would be filed against the anonymous device person.
    if let (Some(tel), true) = (tel, ticket.is_some()) {
        // Recorded on the local sign-out, not the revocation: the user has
        // signed out either way, and whether the server could be reached is
        // not what this event counts.
        tel.capture_signed_out();
    }
    broadcast(&app, core.snapshot());

    Ok(match ticket {
        Some(ticket) => core.revoke(ticket).await,
        // Nothing was stored, so there is nothing the server could still be
        // holding — no caveat is owed, and nothing happened worth recording.
        None => true,
    })
}

/// Create an organisation server-side and hand back its id (ATL-36).
///
/// The "Turn on sync" action: the frontend keeps the org local and calls this to
/// link it, writing the returned `id` onto the local org as its `remoteId`. On
/// success the refreshed snapshot (now listing the new org) is broadcast to every
/// window; the returned id is what *this* window links against without waiting
/// for that event.
///
/// Carries no token out — only the server id and name (see [`CreatedOrg`]).
/// A failure is surfaced as a user-facing string; only a real 401 inside
/// `create_org` clears the credential, and it does so through the same single
/// path everything else does — never here.
#[tauri::command]
pub async fn auth_create_org(
    name: String,
    slug: String,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<CreatedOrg, String> {
    let core = state.core();
    let created = core
        .create_org(&name, &slug)
        .await
        .map_err(|e| e.user_message())?;
    broadcast(&app, core.snapshot());
    Ok(created)
}

/// Is an organisation handle free? — the create-form typeahead probe (§6.2).
///
/// Advisory only: a `true` here can still lose a race against another create,
/// so the caller must still handle [`auth_create_org`] failing. A taken slug is
/// a plain `false`, not an error — only a real failure (no session, rate limit,
/// unreachable) rejects, carrying the same user-facing string as everything
/// else. Broadcasts nothing: this reads, it does not change state.
#[tauri::command]
pub async fn auth_check_org_slug(
    slug: String,
    state: State<'_, AuthState>,
) -> Result<bool, String> {
    state
        .core()
        .check_slug(&slug)
        .await
        .map_err(|e| e.user_message())
}

/// Force a server re-pull of the account's organisations and broadcast the
/// refreshed snapshot — the manual "refresh" affordance behind the org list.
///
/// Silent about failure like the launch-path refresh it reuses: a flaky pull
/// leaves the last-known list in place rather than emptying the menu, and never
/// touches the credential.
#[tauri::command]
pub async fn auth_refresh(
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<AuthSnapshot, String> {
    let core = state.core();
    core.refresh().await;
    let snapshot = core.snapshot();
    broadcast(&app, snapshot.clone());
    Ok(snapshot)
}

/// Delete a synced organisation server-side (ATL-36).
///
/// Best-effort from the frontend's side: the local purge happens whether this
/// resolves or rejects (deleting is admin-only, so a member gets a 403 here yet
/// still wants the org gone locally). On success the refreshed snapshot — now
/// without the org — is broadcast so no window re-merges it.
#[tauri::command]
pub async fn auth_delete_org(
    remote_id: String,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<(), String> {
    let core = state.core();
    core.delete_org(&remote_id)
        .await
        .map_err(|e| e.user_message())?;
    broadcast(&app, core.snapshot());
    Ok(())
}

// ── Organisation members (ATL-36) ───────────────────────────────────────────
//
// `Denied` collapses 403 and 400, and its default message names the org-CREATE
// case ("that name or handle may already be taken"), which would be nonsense
// here — so every member command supplies its own wording via
// `user_message_denied`. As everywhere in this module, only a real 401 inside
// `AuthCore` clears the credential; nothing below ever touches it.

/// The org's members. Read-only: no `AppHandle`, and it broadcasts nothing.
#[tauri::command]
pub async fn auth_list_members(
    org_id: String,
    state: State<'_, AuthState>,
) -> Result<Vec<OrgMember>, String> {
    state
        .core()
        .list_members(&org_id)
        .await
        .map_err(|e| e.user_message_denied("You don't have access to this organization's members."))
}

/// Pending + past invitations. Admin-scoped server-side, so a non-admin's call
/// comes back `Denied` and the caller shows an empty tab. Read-only.
#[tauri::command]
pub async fn auth_list_invitations(
    org_id: String,
    state: State<'_, AuthState>,
) -> Result<Vec<OrgInvitation>, String> {
    state
        .core()
        .list_invitations(&org_id)
        .await
        .map_err(|e| e.user_message_denied("Only an admin can see this organization's invites."))
}

/// Invite someone by email. The server emails the invitee; the returned
/// `acceptUrl` is the same link, for the inviter to copy too. Changes server
/// state only; the snapshot holds no members, so
/// there is nothing to broadcast.
#[tauri::command]
pub async fn auth_invite_member(
    org_id: String,
    email: String,
    role: Role,
    state: State<'_, AuthState>,
) -> Result<OrgInvitation, String> {
    state
        .core()
        .invite_member(&org_id, &email, role)
        .await
        .map_err(|e| {
            e.user_message_denied(
                "Couldn't invite them — you may not be an admin, or they're already in.",
            )
        })
}

/// Revoke a pending invitation. Broadcasts nothing (see above).
#[tauri::command]
pub async fn auth_cancel_invitation(
    invitation_id: String,
    state: State<'_, AuthState>,
) -> Result<(), String> {
    state
        .core()
        .cancel_invitation(&invitation_id)
        .await
        .map_err(|e| e.user_message_denied("Only an admin can cancel an invite."))
}

/// Change a member's role. Takes effect in their NEXT minted token — tokens
/// already issued stay valid until they expire. Broadcasts nothing.
#[tauri::command]
pub async fn auth_update_member_role(
    org_id: String,
    member_id: String,
    role: Role,
    state: State<'_, AuthState>,
) -> Result<(), String> {
    state
        .core()
        .update_member_role(&org_id, &member_id, role)
        .await
        .map_err(|e| e.user_message_denied("Only an admin can change a member's role."))
}

/// Remove a member. **This one does broadcast**: it is the only member op that
/// can change the caller's own org set (you may be removing yourself), and
/// `remove_member` re-pulls the identity, so the account menu would otherwise
/// keep listing an org the user just left.
#[tauri::command]
pub async fn auth_remove_member(
    org_id: String,
    member_id_or_email: String,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<(), String> {
    let core = state.core();
    core.remove_member(&org_id, &member_id_or_email)
        .await
        .map_err(|e| e.user_message_denied("Only an admin can remove a member."))?;
    broadcast(&app, core.snapshot());
    Ok(())
}

/// Leave an organisation (`org_id` is the SERVER id). Open to every member but
/// the Owner; the last admin is refused too. Re-broadcasts the snapshot so the
/// account menu drops the org at once.
#[tauri::command]
pub async fn auth_leave_org(
    org_id: String,
    app: AppHandle,
    state: State<'_, AuthState>,
) -> Result<(), String> {
    let core = state.core();
    core.leave_org(&org_id).await.map_err(|e| {
        e.user_message_denied(
            "Couldn't leave. The owner can't leave their organization, and an organization's \
             last admin has to make someone else an admin first.",
        )
    })?;
    broadcast(&app, core.snapshot());
    Ok(())
}

/// Bring Atlas forward once approval lands, so the human does not have to hunt
/// for the window they left behind in the browser.
fn raise(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Render the stored credential immediately, then validate it in the
/// background for as long as it takes (ATL-48).
///
/// The first broadcast is the whole offline story: a launch with no network
/// shows a complete signed-in title bar — name and photo — from the stored
/// snapshot, rather than waiting on a call that is going to time out.
///
/// The validation behind it runs unbounded, so a machine that boots offline
/// reconnects on its own. Only a 401 ends it in a sign-out, and only then does
/// the user hear about it.
pub fn restore_on_launch(app: &AppHandle) {
    let core = app.state::<AuthState>().core();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        broadcast(&app, core.snapshot());
        revalidate(app);
    });
}

/// Check the stored credential against its server for as long as that takes,
/// and say so if it is refused.
fn revalidate(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let core = app.state::<AuthState>().core();
        let settled = {
            let app = app.clone();
            core.revalidate(move |snapshot| broadcast(&app, snapshot))
                .await
        };

        if settled == Validation::Rejected {
            let _ = app.emit(
                "atlas:auth-signed-out",
                serde_json::json!({ "message": SESSION_ENDED }),
            );
        }
    });
}
