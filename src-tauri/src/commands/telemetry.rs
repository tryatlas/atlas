//! Tauri command surface for telemetry. The heavy lifting lives in
//! `crate::telemetry`; these just expose the managed `TelemetryClient` to the
//! renderer so it can (a) bootstrap `posthog-js` with the same anonymous id and
//! resolved key/host, (b) flip the live opt-in gate when the user toggles the
//! setting, and (c) send the interface's own usage events (`telemetry_track`),
//! which Rust checks against the registry before anything leaves.

use std::sync::Arc;

use tauri::{AppHandle, Manager, State};

use crate::telemetry::{registry, OrgIdentity, TelemetryClient, TelemetryConfig};

/// Non-secret config for the frontend's `posthog-js` bootstrap (enabled flag,
/// host, anonymous distinct id, and the write-only project key).
#[tauri::command]
pub fn telemetry_config(client: State<'_, Arc<TelemetryClient>>) -> TelemetryConfig {
    client.config()
}

/// Attribute subsequent events to an Organisation.
///
/// Takes **only an id**: everything else telemetry is allowed to know — whether
/// the org is synced, its server-side name, the signed-in user's role in it — is
/// resolved here from app state and the auth snapshot. That keeps the rule about
/// *which* facts may leave the machine in Rust, where it can be read in one
/// place, instead of spread across the callers that happen to switch orgs.
///
/// `None` means no Organisation is active (a fresh profile, mid-teardown during
/// a switch), and un-groups subsequent events rather than leaving them filed
/// under the org that just closed.
#[tauri::command]
pub fn telemetry_set_org(app: AppHandle, org_id: Option<String>) {
    let client = app.state::<Arc<TelemetryClient>>();
    client.set_active_org(resolve_org(&app, org_id.as_deref()));
}

/// `local_org_created` / `org_sync_enabled`, announced by the org store once
/// the change has happened. Only what the server cannot see: it sends its own
/// `org_created` for every cloud org, including the one "Turn on sync" makes,
/// so a desktop event for those would count each one twice. Only fixed values
/// travel: anything else is dropped, never forwarded.
#[tauri::command]
pub fn telemetry_org_lifecycle(app: AppHandle, action: String) {
    let Some(event) = org_lifecycle_event(&action) else {
        return;
    };
    app.state::<Arc<TelemetryClient>>()
        .capture(event, serde_json::json!({}));
}

/// The interface's usage events: a tab opened, a menu item chosen. The UI sends
/// them here rather than through `posthog-js` so they share one consent gate,
/// one set of common properties, and one check against
/// `telemetry-events.toml`. Only an event the registry marks `sender = "ui"`
/// is accepted, and only when every property is declared and well-formed: a
/// payload that disagrees is dropped whole, never sent with the bad part cut
/// out, since a half-event counts as a whole one in every chart.
#[tauri::command]
pub fn telemetry_track(app: AppHandle, event: String, properties: serde_json::Value) {
    match ui_event(&event, properties) {
        Ok((name, props)) => app.state::<Arc<TelemetryClient>>().capture(name, props),
        Err(why) => tracing::warn!(target: "atlas::telemetry", "dropped UI event: {why}"),
    }
}

fn ui_event(
    event: &str,
    mut properties: serde_json::Value,
) -> Result<(&'static str, serde_json::Value), String> {
    let def = registry::find(event)
        .filter(|def| def.sender == registry::Sender::Ui)
        .ok_or_else(|| format!("`{event}` is not a registered UI event"))?;
    let problems = registry::conform(def, &mut properties);
    if problems.is_empty() {
        Ok((def.name, properties))
    } else {
        Err(problems.join("; "))
    }
}

fn org_lifecycle_event(action: &str) -> Option<&'static str> {
    match action {
        "created_local" => Some("local_org_created"),
        "sync_enabled" => Some("org_sync_enabled"),
        _ => None,
    }
}

/// Build the org identity telemetry may see, from the local org row plus the
/// auth snapshot. Shared with the startup seed in `lib.rs` — the app has an
/// active Organisation from the first frame, and waiting for the renderer to
/// announce it would leave every launch-time event ungrouped.
pub fn resolve_org(app: &AppHandle, org_id: Option<&str>) -> Option<OrgIdentity> {
    let id = org_id?;
    let state = app.state::<crate::state::AppStateHandle>();
    let org = state
        .lock()
        .organisations
        .iter()
        .find(|o| o.id == id)
        .cloned()?;
    // An organisation on somebody's own server is not Atlas's to know about.
    if org.server.is_some() {
        return None;
    }

    // Synced means there is a server row this name is already shared through.
    // Local-only orgs travel as a bare id — see `OrgIdentity`.
    let synced = org.sync_enabled && org.remote_id.is_some();

    // The role is the signed-in user's membership in the *remote* org, so it is
    // keyed by `remote_id` rather than by the local id.
    let role = synced
        .then(|| {
            let snapshot = app.state::<super::auth::AuthState>().core().snapshot();
            let crate::auth::AuthSnapshot::SignedIn {
                orgs: Some(orgs), ..
            } = snapshot
            else {
                return None;
            };
            let remote = org.remote_id.as_deref()?;
            orgs.iter()
                .find(|o| o.id == remote)
                .and_then(|o| o.role)
                .map(|r| format!("{r:?}").to_lowercase())
        })
        .flatten();

    Some(OrgIdentity {
        id: org.id,
        kind: if synced { "cloud" } else { "local" },
        name: synced.then_some(org.name),
        role,
    })
}

#[cfg(test)]
mod tests {
    use super::{org_lifecycle_event, ui_event};
    use serde_json::json;

    #[test]
    fn a_registered_ui_event_is_accepted() {
        let (name, props) = ui_event("surface_opened", json!({ "surface": "terminal" })).unwrap();
        assert_eq!(name, "surface_opened");
        assert_eq!(props, json!({ "surface": "terminal" }));
        assert!(ui_event("hint_nav_activated", json!({})).is_ok());
    }

    #[test]
    fn anything_else_is_dropped_whole() {
        // Not registered, or registered but sent by Rust.
        assert!(ui_event("made_up", json!({})).is_err());
        assert!(ui_event("auth_signed_in", json!({ "org_count": 1 })).is_err());
        // Registered, but a value outside its list, or an undeclared property.
        assert!(ui_event("surface_opened", json!({ "surface": "/Users/x/a.rs" })).is_err());
        assert!(ui_event(
            "surface_opened",
            json!({ "surface": "chat", "title": "Q3 plan" })
        )
        .is_err());
    }

    #[test]
    fn only_fixed_values_become_events() {
        assert_eq!(
            org_lifecycle_event("created_local"),
            Some("local_org_created")
        );
        assert_eq!(
            org_lifecycle_event("sync_enabled"),
            Some("org_sync_enabled")
        );
        assert_eq!(org_lifecycle_event("Acme Corp"), None);
        assert_eq!(org_lifecycle_event("created"), None);
    }
}
