//! BYOK (bring-your-own-key) — a view onto the user's shell environment.
//!
//! **Atlas stores no provider keys.** It used to keep them in a private JSON
//! file; that store is gone. A key lives exactly where the rest of the user's
//! tooling already looks for it — an `export` in their shell profile — and
//! Settings ▸ Agents ▸ Provider keys is an editor for those lines, not a vault.
//! (A variable the user sets for one agent and marks sensitive is another
//! matter: it goes to the OS keychain, ADR-0023, `agent_secrets`.)
//!
//! This is the right shape for three reasons:
//!
//! - **One source of truth.** The user's CLIs, the ACP agents Atlas spawns
//!   through a login shell, and Atlas itself all read the same variable. No
//!   copy to drift, and no "works in my terminal but not in Atlas".
//! - **Nothing to leak.** Atlas holds keys in memory for the session only.
//!   Deleting Atlas takes nothing with it and leaves nothing behind.
//! - **No lock-in.** The user can edit the same lines by hand, and does not
//!   need Atlas running to keep their environment working.
//!
//! ## Reading
//!
//! Two phases, neither of which ever blocks a caller (see [`ensure_shell_probe`]):
//! the process env answers instantly, and a background `$SHELL -lic` probe fills
//! in profile-exported keys a moment later. On top of that, the profile files
//! themselves are parsed ([`super::shell_profile`]) so the UI can say *which
//! file and line* a key comes from, and offer to edit it.
//!
//! A key found only in the live environment (launchd, `/etc/profile`, a wrapper
//! script) is shown but not editable — Atlas will not guess at a file it did not
//! find the value in.
//!
//! ## Writing
//!
//! [`byok_env_set`] rewrites the assignment where it already lives, or appends
//! to the shell's primary rc file. Every write is backed up once and applied
//! atomically. The in-memory snapshot and the agent spawn env are updated
//! immediately, so a key works in the running app without a restart — while a
//! *terminal* needs a new shell, as it would for any profile edit.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use super::shell_profile::{self, ShellKind};

/// Environment-sourced API keys — the user may already export provider keys in
/// their shell profile. A Finder-launched GUI app never inherits those, so we
/// probe the login shell ONCE (same `-lic` discipline as PATH enrichment: the
/// exports usually live in `~/.zshrc`) and merge with the process env (which
/// wins — it covers `tauri dev` from a terminal). Values stay in memory only;
/// nothing is written to disk, and the UI gets provider + var name + last4.
///
/// Per provider the FIRST var in its list wins. Every provider lists its
/// canonical var first, then the alias spellings its own SDKs / common tooling
/// actually read (e.g. Cohere's SDK reads `CO_API_KEY`, DeepInfra's docs use
/// `DEEPINFRA_API_TOKEN`, ElevenLabs historically `XI_API_KEY`) — a user who
/// exported ANY recognised spelling gets their key imported.
const ENV_KEY_VARS: &[(&str, &[&str])] = &[
    ("bedrock", &["AWS_BEARER_TOKEN_BEDROCK"]),
    ("minimax", &["MINIMAX_API_KEY"]),
    ("minimax-cn", &["MINIMAX_CN_API_KEY"]),
    ("anthropic", &["ANTHROPIC_API_KEY", "CLAUDE_API_KEY"]),
    ("openai", &["OPENAI_API_KEY", "OPENAI_KEY"]),
    (
        "google",
        &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "GOOGLE_GENERATIVE_AI_API_KEY",
        ],
    ),
    ("openrouter", &["OPENROUTER_API_KEY", "OPEN_ROUTER_API_KEY"]),
    ("mistral", &["MISTRAL_API_KEY"]),
    ("cohere", &["COHERE_API_KEY", "CO_API_KEY"]),
    ("xai", &["XAI_API_KEY", "GROK_API_KEY"]),
    ("deepseek", &["DEEPSEEK_API_KEY"]),
    ("ai21", &["AI21_API_KEY"]),
    ("groq", &["GROQ_API_KEY"]),
    (
        "together",
        &[
            "TOGETHER_API_KEY",
            "TOGETHER_AI_API_KEY",
            "TOGETHERAI_API_KEY",
        ],
    ),
    ("fireworks", &["FIREWORKS_API_KEY", "FIREWORKS_AI_API_KEY"]),
    ("deepinfra", &["DEEPINFRA_API_KEY", "DEEPINFRA_API_TOKEN"]),
    ("cerebras", &["CEREBRAS_API_KEY"]),
    ("replicate", &["REPLICATE_API_TOKEN", "REPLICATE_API_KEY"]),
    ("perplexity", &["PERPLEXITY_API_KEY", "PPLX_API_KEY"]),
    ("litellm", &["LITELLM_API_KEY", "LITELLM_MASTER_KEY"]),
    ("azure", &["AZURE_API_KEY", "AZURE_OPENAI_API_KEY"]),
    ("voyage", &["VOYAGE_API_KEY", "VOYAGEAI_API_KEY"]),
    (
        "huggingface",
        &["HF_TOKEN", "HUGGING_FACE_HUB_TOKEN", "HUGGINGFACE_API_KEY"],
    ),
    ("jina", &["JINA_API_KEY"]),
    (
        "elevenlabs",
        &["ELEVENLABS_API_KEY", "ELEVEN_API_KEY", "XI_API_KEY"],
    ),
    ("empero", &["EMPERO_API_KEY"]),
    (
        "orcarouter",
        &["ORCAROUTER_API_KEY", "ORCA_ROUTER_API_KEY", "ORCA_API_KEY"],
    ),
    (
        "cheaperinference",
        &["CHEAPER_INFERENCE_API_KEY", "CHEAPERINFERENCE_API_KEY"],
    ),
    ("runcrate", &["RUNCRATE_API_KEY"]),
    ("opper", &["OPPER_API_KEY"]),
    ("standardcompute", &["STANDARDCOMPUTE_API_KEY"]),
    ("uberllm", &["UBERLLM_API_KEY"]),
    ("trustedrouter", &["TRUSTEDROUTER_API_KEY"]),
];

/// One env-imported key: which provider it maps to, the variable it came from,
/// and its value. Held in memory only.
#[derive(Debug, Clone)]
pub struct EnvKey {
    pub provider: String,
    pub env_var: String,
    pub key: String,
}

/// Two-phase, NEVER-blocking env-key state. The old `OnceLock::get_or_init`
/// design made whichever reader arrived first (often the settings screen's
/// `byok_env_list`, since Settings → Agents → Provider keys is a common first stop after
/// launch) wait up to 5s on the login-shell probe. Now:
///
/// - Phase 1 (instant, at first read): the process env is scanned — free, and
///   already correct for terminal-launched sessions.
/// - Phase 2 (background, kicked once by [`ensure_shell_probe`] at boot):
///   `$SHELL -lic` fills in profile-exported keys, merges (process env wins),
///   re-syncs the built-in agents' spawn env, and emits
///   `atlas:byok-env-updated` so the settings UI refreshes its pills.
///
/// Every reader gets the CURRENT snapshot immediately; nothing ever waits.
struct EnvKeyState {
    /// Raw env var → value, merged across both phases.
    by_var: BTreeMap<String, String>,
    /// True once the login-shell pass finished (or failed) — the snapshot is
    /// as complete as it will get this run.
    shell_done: bool,
    /// Edits win over an older process environment or an in-flight probe.
    edited: BTreeSet<String>,
    /// Vars a login-shell probe looked for and did not find, and when. A miss
    /// is remembered for [`MISS_TTL`] so the sign-in modal, which re-checks on
    /// every open and every `atlas:byok-env-updated`, does not pay a
    /// `$SHELL -lic` spawn (up to 5 s) for a var that is simply not set. An
    /// edit through Atlas clears the var's miss; a hand edit to the profile is
    /// seen once the miss expires.
    missed: BTreeMap<String, std::time::Instant>,
}

/// How long a probed-and-absent var stays known-absent.
const MISS_TTL: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Record which of `probed` the probe did not find.
fn record_misses<'a>(
    state: &mut EnvKeyState,
    probed: impl IntoIterator<Item = &'a str>,
    found: &BTreeMap<String, String>,
    now: std::time::Instant,
) {
    for var in probed {
        if !found.contains_key(var) {
            state.missed.insert(var.to_string(), now);
        }
    }
}

/// The names a probe would still have to look for: valid, not edited here, not
/// already found, not set in the process env, and not a recent miss.
fn vars_needing_probe<'a>(
    state: &EnvKeyState,
    names: &'a [String],
    now: std::time::Instant,
) -> Vec<&'a str> {
    names
        .iter()
        .filter(|n| {
            shell_profile::is_var_name(n)
                && !state.edited.contains(n.as_str())
                && !state.by_var.contains_key(n.as_str())
                && !state
                    .missed
                    .get(n.as_str())
                    .is_some_and(|at| now.saturating_duration_since(*at) < MISS_TTL)
        })
        .filter(|n| std::env::var(n.as_str()).is_err())
        .map(String::as_str)
        .collect()
}

fn env_state() -> &'static parking_lot::RwLock<EnvKeyState> {
    static STATE: std::sync::OnceLock<parking_lot::RwLock<EnvKeyState>> =
        std::sync::OnceLock::new();
    STATE.get_or_init(|| {
        // Phase 1: process env only — microseconds, never blocks.
        let mut by_var = BTreeMap::new();
        for (_, vars) in ENV_KEY_VARS {
            for var in *vars {
                if let Ok(v) = std::env::var(var) {
                    if !v.trim().is_empty() {
                        by_var.insert((*var).to_string(), v.trim().to_string());
                    }
                }
            }
        }
        parking_lot::RwLock::new(EnvKeyState {
            by_var,
            shell_done: false,
            edited: BTreeSet::new(),
            missed: BTreeMap::new(),
        })
    })
}

/// provider id → env-sourced key, derived from the current (possibly still
/// phase-1-only) snapshot. Cheap: ~22 table rows against a small map.
fn env_keys() -> BTreeMap<String, EnvKey> {
    let state = env_state().read();
    let mut out = BTreeMap::new();
    for (provider, vars) in ENV_KEY_VARS {
        for var in *vars {
            if let Some(v) = state.by_var.get(*var) {
                out.insert(
                    (*provider).to_string(),
                    EnvKey {
                        provider: (*provider).to_string(),
                        env_var: (*var).to_string(),
                        key: v.clone(),
                    },
                );
                break; // first var in the list wins for this provider
            }
        }
    }
    out
}

/// Kick the phase-2 login-shell probe exactly once per app run, on its own
/// thread. Completion merges the results (process env wins on collision),
/// re-syncs the built-in agents' spawn env, and notifies the frontend.
/// Safe to call from anywhere, any number of times.
pub fn ensure_shell_probe(app: &AppHandle) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let shell = shell_env_values();
        {
            let mut state = env_state().write();
            record_misses(
                &mut state,
                ENV_KEY_VARS.iter().flat_map(|(_, vs)| vs.iter().copied()),
                &shell,
                std::time::Instant::now(),
            );
            for (var, value) in shell {
                // Process env wins: a var exported in the launching terminal
                // is more current than the shell profile's.
                if !state.edited.contains(&var) {
                    state.by_var.entry(var).or_insert(value);
                }
            }
            state.shell_done = true;
        }
        sync_agent_key_env(&app);
        use tauri::Emitter;
        let _ = app.emit("atlas:byok-env-updated", ());
    });
}

/// `$SHELL -lic` probe for every known key var, sentinel-framed so rc noise
/// ahead of the printf can't contaminate the first value. Values may not
/// contain `` (unit separator) — a safe assumption for API keys.
fn shell_env_values() -> BTreeMap<String, String> {
    let vars: Vec<&str> = ENV_KEY_VARS
        .iter()
        .flat_map(|(_, vs)| vs.iter().copied())
        .chain([
            "AWS_REGION",
            "AWS_DEFAULT_REGION",
            "AWS_PROFILE",
            "ATLAS_BEDROCK_USE_AWS_CREDENTIALS",
            "ATLAS_BEDROCK_STREAM",
        ])
        .collect();
    probe_shell_vars(&vars)
}

/// Non-secret Bedrock options share the existing shell probe. They are not
/// provider keys and must never appear in the key editor or agent key map.
pub(super) fn bedrock_option(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| env_state().read().by_var.get(name).cloned())
}

pub(super) fn bedrock_iam_enabled() -> bool {
    matches!(
        bedrock_option("ATLAS_BEDROCK_USE_AWS_CREDENTIALS").as_deref(),
        Some("1" | "true")
    )
}

/// Non-secret view of an env-imported key for the settings UI.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvKeyMeta {
    pub provider: String,
    pub env_var: String,
    pub last4: String,
}

/// Env-imported keys (provider + var + last4). Instant: reads the current
/// snapshot (process env at minimum) and never waits on the shell probe —
/// when the probe lands, `atlas:byok-env-updated` fires and the UI refetches.
#[tauri::command]
pub fn byok_env_list(app: AppHandle) -> Vec<EnvKeyMeta> {
    ensure_shell_probe(&app);
    let mut providers: Vec<_> = env_keys()
        .values()
        .map(|k| EnvKeyMeta {
            provider: k.provider.clone(),
            env_var: k.env_var.clone(),
            last4: k
                .key
                .chars()
                .rev()
                .take(4)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect(),
        })
        .collect();
    if bedrock_iam_enabled() && !providers.iter().any(|p| p.provider == "bedrock") {
        providers.push(EnvKeyMeta {
            provider: "bedrock".into(),
            env_var: "ATLAS_BEDROCK_USE_AWS_CREDENTIALS".into(),
            last4: String::new(),
        });
    }
    providers
}

/// Map the env-sourced keys onto the variable spellings the installed agent
/// CLIs actually read.
///
/// [`ENV_KEY_VARS`] is the single source of truth for BOTH directions —
/// recognising a key the user exported, and handing it to an agent. Keeping two
/// lists is what broke this: injection covered only six providers while the
/// settings page happily stored twenty-two, so a user who saved a Mistral, xAI
/// or DeepSeek key had it accepted and then silently never delivered, and the
/// agent kept insisting it had no credentials.
///
/// Injecting under EVERY recognised spelling (not just a canonical one) is
/// deliberate: agents disagree about names — the Vercel AI SDK stack inside
/// opencode reads `GOOGLE_GENERATIVE_AI_API_KEY`, the Gemini CLI reads
/// `GEMINI_API_KEY`. An extra var an agent doesn't know is inert.
fn agent_key_env() -> std::collections::HashMap<String, String> {
    let inject_vars = |provider: &str| -> &'static [&'static str] {
        ENV_KEY_VARS
            .iter()
            .find(|(p, _)| *p == provider)
            .map(|(_, vars)| *vars)
            .unwrap_or(&[])
    };
    let mut env = std::collections::HashMap::new();
    // An empty explicit value masks an inherited key in newly spawned agents.
    // A remaining alias for the same provider replaces it below.
    {
        let state = env_state().read();
        for var in &state.edited {
            if !state.by_var.contains_key(var) {
                env.insert(var.clone(), String::new());
            }
        }
    }
    for (provider, ek) in env_keys() {
        for var in inject_vars(provider.as_str()) {
            env.insert((*var).to_string(), ek.key.clone());
        }
    }
    env
}

/// Push the current BYOK keys into the registry store's spawn env, so any
/// installed agent that reads a standard provider key works out of the box —
/// the clean alternative to an interactive `auth login` TUI, which Atlas
/// cannot drive (it spawns login subprocesses with stdin closed).
///
/// Applied to EVERY installed agent, not a list of blessed ids: a key is a
/// host capability, and whether an agent uses it is the agent's business. The
/// agent's own registry env is the base and the user's per-install overrides
/// still win. Called at boot and after every key add/remove; live agents keep
/// their env until respawned.
pub fn sync_agent_key_env(app: &AppHandle) {
    if let Some(host) = app.try_state::<std::sync::Arc<super::agent_host::AgentHost>>() {
        host.store().set_byok_env(agent_key_env());
    }
}

// ── Shell-profile view + editor ───────────────────────────────────────────────

static PROFILE_WRITE: parking_lot::Mutex<()> = parking_lot::const_mutex(());

fn home_dir() -> Option<PathBuf> {
    dirs::home_dir()
}

fn user_shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| {
        if cfg!(windows) {
            "powershell.exe".into()
        } else {
            "/bin/sh".into()
        }
    })
}

/// Every var Atlas recognises, flattened, with the provider it belongs to.
fn known_vars() -> Vec<(&'static str, &'static str)> {
    ENV_KEY_VARS
        .iter()
        .flat_map(|(p, vars)| vars.iter().map(move |v| (*p, *v)))
        .collect()
}

/// Where a key's value came from — and therefore whether Atlas can edit it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvEntry {
    pub provider: String,
    pub env_var: String,
    pub last4: String,
    /// Absolute path of the profile file holding it, when we found one.
    pub file: Option<String>,
    /// 1-based line in `file`.
    pub line: Option<usize>,
    /// False when the value only exists in the live environment (launchd,
    /// `/etc/profile`, a wrapper) — Atlas will not invent a file to edit.
    pub editable: bool,
}

/// Which profile files Atlas reads, and which one a new key would go into.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileInfo {
    pub shell: String,
    /// File new variables are appended to.
    pub target: String,
    /// Every candidate, in scan order, with whether it exists today.
    pub scanned: Vec<ScannedFile>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    pub path: String,
    pub exists: bool,
}

#[tauri::command(async)]
pub fn byok_profile_info() -> ProfileInfo {
    let shell = user_shell();
    let home = home_dir().unwrap_or_default();
    ProfileInfo {
        target: shell_profile::primary_target(&home, &shell)
            .to_string_lossy()
            .into_owned(),
        scanned: shell_profile::scan_candidates(&home, &shell)
            .into_iter()
            .map(|p| ScannedFile {
                exists: p.exists(),
                path: p.to_string_lossy().into_owned(),
            })
            .collect(),
        shell,
    }
}

/// The first profile file that assigns `var`, with the parsed assignment.
fn scanned_assignments() -> BTreeMap<String, (PathBuf, shell_profile::Assignment)> {
    let Some(home) = home_dir() else {
        return BTreeMap::new();
    };
    let mut found = BTreeMap::new();
    for path in shell_profile::scan_candidates(&home, &user_shell()) {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let mut local = BTreeMap::new();
        for assignment in shell_profile::parse_assignments(&content) {
            local.insert(assignment.var.clone(), (path.clone(), assignment));
        }
        for (var, assignment) in local {
            found.entry(var).or_insert(assignment);
        }
    }
    found
}

fn locate_in_profiles(var: &str) -> Option<(PathBuf, shell_profile::Assignment)> {
    scanned_assignments().remove(var)
}

fn last4(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    chars[chars.len().saturating_sub(4)..].iter().collect()
}

/// Every recognised key Atlas can see, whether it came from a profile file or
/// the ambient environment. Secrets stay in Rust — only `last4` is returned.
#[tauri::command(async)]
pub fn byok_env_entries(app: AppHandle) -> Vec<EnvEntry> {
    ensure_shell_probe(&app);
    let live = env_state().read().by_var.clone();
    let mut out = Vec::new();
    let profiles = scanned_assignments();

    for (provider, var) in known_vars() {
        let located = profiles.get(var);
        // A value can be in a profile, in the live env, or both. Prefer the
        // profile's own text when present: it is what an edit would change.
        let value = match (&located, live.get(var)) {
            (Some((_, a)), _) => a.value.clone(),
            (None, Some(v)) => v.clone(),
            (None, None) => continue,
        };
        if value.trim().is_empty() {
            continue;
        }
        out.push(EnvEntry {
            provider: provider.to_string(),
            env_var: var.to_string(),
            last4: last4(&value),
            file: located
                .as_ref()
                .map(|(p, _)| p.to_string_lossy().into_owned()),
            line: located.as_ref().map(|(_, a)| a.line),
            editable: located.is_some(),
        });
    }
    out
}

/// Reveal one key's full value, for the editor's show/copy affordance. Kept off
/// [`byok_env_entries`] so a list render never ships every secret to the webview.
#[tauri::command(async)]
pub fn byok_env_reveal(app: AppHandle, env_var: String) -> Option<String> {
    ensure_shell_probe(&app);
    if let Some((_, a)) = locate_in_profiles(&env_var) {
        return Some(a.value);
    }
    env_state().read().by_var.get(&env_var).cloned()
}

/// Back up a profile once per run before Atlas first modifies it, so a bad edit
/// is always recoverable from a file sitting next to the original.
fn backup_once(path: &Path) {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    static DONE: Mutex<Option<std::collections::BTreeSet<PathBuf>>> = Mutex::new(None);
    static POISONED: AtomicBool = AtomicBool::new(false);
    if POISONED.load(Ordering::Relaxed) {
        return;
    }
    let Ok(mut guard) = DONE.lock() else {
        POISONED.store(true, Ordering::Relaxed);
        return;
    };
    let set = guard.get_or_insert_with(Default::default);
    if !set.insert(path.to_path_buf()) {
        return;
    }
    if path.exists() {
        let backup = path.with_extension("atlas-backup");
        let _ = fs::copy(path, &backup);
        // The backup is a second plaintext copy of every exported key —
        // fs::copy inherits the profile's mode, which shells commonly leave
        // at 0644. Owner-only, same as the session file.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&backup, fs::Permissions::from_mode(0o600));
        }
    }
}

/// Replace the profile at `path` with `content` through
/// [`atlas_fs::replace_file_follow_symlink_with_mode`], so a crash mid-write can never leave a
/// truncated profile — the difference between a working shell and a broken
/// login.
fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    // Match the file we are replacing; a file we create ourselves holds
    // secrets and starts owner-only.
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .ok()
            .map_or(0o600, |m| m.permissions().mode() & 0o777)
    };
    #[cfg(not(unix))]
    let mode = 0o600;
    atlas_fs::replace_file_follow_symlink_with_mode(path, content, mode)
        .map_err(|e| format!("replace {}: {e}", path.display()))
}

/// Reflect a change into the live snapshot + agent env so the running app picks
/// it up without a restart. A new *terminal* still needs a fresh shell, exactly
/// as it would after editing the file by hand.
fn apply_live(app: &AppHandle, var: &str, value: Option<&str>) {
    {
        let mut state = env_state().write();
        state.edited.insert(var.to_string());
        state.missed.remove(var);
        match value {
            Some(v) => state.by_var.insert(var.to_string(), v.to_string()),
            None => state.by_var.remove(var),
        };
    }
    sync_agent_key_env(app);
    // Agents already running were handed the old keys when they started;
    // Settings → Agents offers each a restart to pick this up (audit #65).
    if let Some(host) = app.try_state::<std::sync::Arc<super::agent_host::AgentHost>>() {
        super::agent_config::mark_all_stale(&host);
        super::catalog::emit_catalog_changed(app, "provider-key");
    }
    let _ = app.emit("atlas:byok-env-updated", ());
}

/// Set (or replace) a key in the user's shell profile.
///
/// Rewrites the assignment where it already lives; otherwise appends it to the
/// shell's primary rc file under a marked block.
#[tauri::command(async)]
pub fn byok_env_set(app: AppHandle, env_var: String, value: String) -> Result<String, String> {
    let _write = PROFILE_WRITE.lock();
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err("Value is empty.".into());
    }
    if !known_vars().iter().any(|(_, v)| *v == env_var) {
        return Err(format!(
            "'{env_var}' is not a recognized provider key variable."
        ));
    }
    let home = home_dir().ok_or("No home directory.")?;
    let shell = user_shell();

    let path = locate_in_profiles(&env_var)
        .map(|(p, _)| p)
        .unwrap_or_else(|| shell_profile::primary_target(&home, &shell));

    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound && fs::symlink_metadata(&path).is_err() =>
        {
            String::new()
        }
        Err(e) => return Err(format!("read {}: {e}", path.display())),
    };
    let updated = shell_profile::upsert(
        &content,
        &env_var,
        &value,
        ShellKind::from_shell_path(&shell),
    );

    backup_once(&path);
    write_atomic(&path, &updated)?;
    apply_live(&app, &env_var, Some(&value));
    Ok(path.to_string_lossy().into_owned())
}

/// Remove a key's assignment from the profile that defines it.
#[tauri::command(async)]
pub fn byok_env_unset(app: AppHandle, env_var: String) -> Result<(), String> {
    let _write = PROFILE_WRITE.lock();
    let Some((path, _)) = locate_in_profiles(&env_var) else {
        // Live-env-only: nothing of ours to delete, and we will not guess.
        return Err("This key is set outside your shell profile, so Atlas can't remove it.".into());
    };
    let content = fs::read_to_string(&path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let updated = shell_profile::remove(&content, &env_var);

    backup_once(&path);
    write_atomic(&path, &updated)?;
    apply_live(&app, &env_var, None);
    Ok(())
}

/// A provider's key, for the in-process BYOK consumers (Rig model calls, memory
/// summarisation, the code-index Tier-2 pass). `None` if unset.
// NOT a command any more: internal callers only (modelchat.rs). It returns
// a plaintext provider key and nothing in the renderer ever invoked it — an
// unused IPC door to secrets is pure attack surface.
pub fn byok_get(_app: AppHandle, provider: String) -> Result<Option<String>, String> {
    Ok(env_keys().get(&provider).map(|k| k.key.clone()))
}

// ── Auth-checklist env probes (agents_auth_env_status) ──────────────────────

/// The env vars that satisfy a provider, in preference order. Empty for a
/// provider the BYOK table has never heard of.
#[must_use]
pub fn env_vars_for_provider(provider: &str) -> &'static [&'static str] {
    ENV_KEY_VARS
        .iter()
        .find(|(p, _)| *p == provider)
        .map(|(_, vars)| *vars)
        .unwrap_or(&[])
}

/// Where a variable's value was found. Never carries the value itself — the
/// auth UI only ever needs to say "this is set", and routing secrets through an
/// extra surface is how they end up in a log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum EnvVarSource {
    /// Exported in the environment Atlas itself was launched with.
    ProcessEnv,
    /// Found by the login-shell probe, i.e. it lives in `~/.zshrc` & friends.
    ShellEnv,
    /// Set for this one agent in Settings → Agents (or saved from its sign-in
    /// dialog), and handed to it when it starts.
    AgentSettings,
}

/// Whether `name` reaches an agent's process, and from where — the question
/// an `env_var` sign-in checklist is really asking (audit #61).
///
/// [`env_var_source`] says where Atlas can *see* a variable, which is not the
/// same thing. An agent inherits Atlas's own environment and the provider
/// keys Atlas injects ([`ENV_KEY_VARS`]), and gets the variables set for it;
/// a variable found only by the login-shell probe and outside that table is
/// visible here and never passed on. The checklist used to tick it anyway,
/// and "Continue" signed in an agent that still lacked it.
///
/// `set_for_agent`: the agent's own settings name it.
pub fn delivered_source(name: &str, set_for_agent: bool) -> Option<EnvVarSource> {
    if set_for_agent {
        return Some(EnvVarSource::AgentSettings);
    }
    match env_var_source(name)? {
        EnvVarSource::ShellEnv if !is_provider_var(name) => None,
        source => Some(source),
    }
}

/// A variable Atlas injects into every agent's environment when it has a
/// value for it ([`agent_key_env`]).
fn is_provider_var(name: &str) -> bool {
    known_vars().iter().any(|(_, var)| *var == name)
}

/// Whether `name` is set, and where it came from (R5).
///
/// Process env is checked first and wins: a var exported in the terminal that
/// launched Atlas is more current than whatever the shell profile says. Falls
/// back to the cached login-shell probe, which is what makes a key the user put
/// in `~/.zshrc` visible to an app launched from Finder — the case the whole
/// env-BYOK model depends on.
pub fn env_var_source(name: &str) -> Option<EnvVarSource> {
    {
        let state = env_state().read();
        if state.edited.contains(name) {
            return state
                .by_var
                .get(name)
                .filter(|v| !v.trim().is_empty())
                .map(|_| EnvVarSource::ShellEnv);
        }
    }
    if std::env::var(name).is_ok_and(|v| !v.trim().is_empty()) {
        return Some(EnvVarSource::ProcessEnv);
    }
    env_state()
        .read()
        .by_var
        .get(name)
        .filter(|v| !v.trim().is_empty())
        .map(|_| EnvVarSource::ShellEnv)
}

/// Probe the login shell for variables the standard [`ENV_KEY_VARS`] sweep does
/// not cover — an agent's `env_var` auth method may name anything.
///
/// Results are merged into the shared cache so a second lookup for the same var
/// is free. Deliberately does nothing when every name is already known: each
/// call costs a `$SHELL -lic` spawn, and the auth modal re-checks on every
/// `atlas:byok-env-updated`.
///
/// BLOCKING (spawns the login shell): call from `spawn_blocking`. Misses are
/// cached too (see [`EnvKeyState::missed`]), and concurrent callers are
/// serialised so a second modal open waits for the first probe instead of
/// spawning its own.
pub fn ensure_vars_probed(names: &[String]) {
    static PROBING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let needed = |state: &EnvKeyState| -> Vec<String> {
        vars_needing_probe(state, names, std::time::Instant::now())
            .into_iter()
            .map(str::to_string)
            .collect()
    };
    if needed(&env_state().read()).is_empty() {
        return;
    }
    let _probing = PROBING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Re-read: whoever held the lock may have just answered these.
    let unknown = needed(&env_state().read());
    if unknown.is_empty() {
        return;
    }
    let unknown: Vec<&str> = unknown.iter().map(String::as_str).collect();
    let found = probe_shell_vars(&unknown);
    let mut state = env_state().write();
    record_misses(
        &mut state,
        unknown.iter().copied(),
        &found,
        std::time::Instant::now(),
    );
    for (var, value) in found {
        if !state.edited.contains(&var) {
            state.by_var.entry(var).or_insert(value);
        }
    }
}

/// Only identifiers validated by `is_var_name` may reach this renderer.
fn probe_script(vars: &[&str], kind: ShellKind) -> String {
    let mut script = if kind == ShellKind::PowerShell {
        "[Console]::Write('ATLAS_ENV_PROBE' + [char]31); ".to_string()
    } else {
        "printf 'ATLAS_ENV_PROBE\x1f'; ".to_string()
    };
    for var in vars.iter().filter(|v| shell_profile::is_var_name(v)) {
        match kind {
            ShellKind::Posix => script.push_str(&format!("printf '%s\x1f' \"${{{var}}}\"; ")),
            // One printf per variable also emits a field for an unset fish variable.
            ShellKind::Fish => script.push_str(&format!("printf '%s\x1f' \"${var}\"; ")),
            ShellKind::PowerShell => script.push_str(&format!(
                "[Console]::Write([string]$env:{var} + [char]31); "
            )),
        }
    }
    script
}

fn probe_shell_vars(vars: &[&str]) -> BTreeMap<String, String> {
    let vars: Vec<&str> = vars
        .iter()
        .copied()
        .filter(|v| shell_profile::is_var_name(v))
        .collect();
    if vars.is_empty() {
        return BTreeMap::new();
    }
    let shell = user_shell();
    let kind = ShellKind::from_shell_path(&shell);
    let script = probe_script(&vars, kind);
    let result = tauri::async_runtime::block_on(async {
        let mut command = atlas_process::async_command(&shell);
        if kind == ShellKind::PowerShell {
            command.args(["-NoLogo", "-NonInteractive", "-Command", &script]);
        } else {
            command.args(["-lic", &script]);
        }
        command
            .kill_on_drop(true)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null());
        tokio::time::timeout(std::time::Duration::from_secs(5), command.output()).await
    });
    let out = match result {
        Ok(Ok(out)) if out.status.success() => out,
        _ => return BTreeMap::new(),
    };
    let raw = String::from_utf8_lossy(&out.stdout);
    let Some((_, after)) = raw.rsplit_once("ATLAS_ENV_PROBE") else {
        return BTreeMap::new();
    };
    let values: Vec<&str> = after.split('').collect();
    vars.iter()
        .zip(values)
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(var, v)| ((*var).to_string(), v.trim().to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit #61: a variable only the login-shell probe found, and outside
    /// the provider table, never reaches an agent — so it must not tick the
    /// sign-in checklist. One set for the agent does.
    #[test]
    fn a_shell_only_variable_is_not_delivered_but_an_agent_setting_is() {
        let name = "ATLAS_TEST_SHELL_ONLY_TOKEN_61";
        env_state()
            .write()
            .by_var
            .insert(name.to_string(), "secret".to_string());

        assert_eq!(env_var_source(name), Some(EnvVarSource::ShellEnv));
        assert_eq!(delivered_source(name, false), None);
        assert_eq!(
            delivered_source(name, true),
            Some(EnvVarSource::AgentSettings)
        );

        env_state().write().by_var.remove(name);
    }

    fn empty_state() -> EnvKeyState {
        EnvKeyState {
            by_var: BTreeMap::new(),
            shell_done: true,
            edited: BTreeSet::new(),
            missed: BTreeMap::new(),
        }
    }

    /// R2: a var the probe did not find must not be probed again on the next
    /// modal open; every probe is a `$SHELL -lic` spawn of up to 5 s.
    #[test]
    fn a_probe_miss_is_cached_until_it_expires() {
        let name = "ATLAS_TEST_SURELY_UNSET_VAR_R2".to_string();
        let names = vec![name.clone()];
        let mut state = empty_state();
        let t0 = std::time::Instant::now();
        assert_eq!(vars_needing_probe(&state, &names, t0), vec![name.as_str()]);

        record_misses(&mut state, [name.as_str()], &BTreeMap::new(), t0);
        assert!(vars_needing_probe(&state, &names, t0).is_empty());
        assert!(vars_needing_probe(&state, &names, t0 + MISS_TTL / 2).is_empty());
        assert_eq!(
            vars_needing_probe(&state, &names, t0 + MISS_TTL),
            vec![name.as_str()],
            "a miss expires, so a hand edit to the profile is seen eventually"
        );
    }

    #[test]
    fn a_found_var_is_not_recorded_as_a_miss() {
        let mut state = empty_state();
        let found = BTreeMap::from([("A_VAR".to_string(), "v".to_string())]);
        record_misses(
            &mut state,
            ["A_VAR", "B_VAR"],
            &found,
            std::time::Instant::now(),
        );
        assert!(!state.missed.contains_key("A_VAR"));
        assert!(state.missed.contains_key("B_VAR"));
    }

    #[test]
    fn bedrock_only_imports_the_service_bearer_key() {
        assert_eq!(
            env_vars_for_provider("bedrock"),
            &["AWS_BEARER_TOKEN_BEDROCK"]
        );
        assert!(!is_provider_var("AWS_SECRET_ACCESS_KEY"));
        assert!(!is_provider_var("AWS_REGION"));
    }

    #[test]
    fn test_minimax_region_keys_are_separate() {
        for (provider, env) in [
            ("minimax", "MINIMAX_API_KEY"),
            ("minimax-cn", "MINIMAX_CN_API_KEY"),
        ] {
            let (_, vars) = ENV_KEY_VARS
                .iter()
                .find(|(id, _)| *id == provider)
                .expect("MiniMax region must have a key mapping");
            assert_eq!(*vars, &[env]);
        }
    }

    #[test]
    fn test_orcarouter_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "orcarouter");
        assert!(entry.is_some(), "orcarouter must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(
            vars,
            &["ORCAROUTER_API_KEY", "ORCA_ROUTER_API_KEY", "ORCA_API_KEY"]
        );
    }

    #[test]
    fn test_cheaperinference_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "cheaperinference");
        assert!(entry.is_some(), "cheaperinference must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(
            vars,
            &["CHEAPER_INFERENCE_API_KEY", "CHEAPERINFERENCE_API_KEY"]
        );
    }

    #[test]
    fn test_runcrate_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "runcrate");
        assert!(entry.is_some(), "runcrate must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(vars, &["RUNCRATE_API_KEY"]);
    }

    #[test]
    fn test_opper_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "opper");
        assert!(entry.is_some(), "opper must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(vars, &["OPPER_API_KEY"]);
    }

    #[test]
    fn test_standardcompute_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "standardcompute");
        assert!(entry.is_some(), "standardcompute must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(vars, &["STANDARDCOMPUTE_API_KEY"]);
    }

    #[test]
    fn test_uberllm_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "uberllm");
        assert!(entry.is_some(), "uberllm must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(vars, &["UBERLLM_API_KEY"]);
    }

    #[test]
    fn test_trustedrouter_env_vars() {
        let entry = ENV_KEY_VARS
            .iter()
            .find(|(provider, _)| *provider == "trustedrouter");
        assert!(entry.is_some(), "trustedrouter must be in ENV_KEY_VARS");
        let (_, vars) = entry.unwrap();
        assert_eq!(vars, &["TRUSTEDROUTER_API_KEY"]);
    }
}
