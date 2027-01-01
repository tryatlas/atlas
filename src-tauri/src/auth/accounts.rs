//! The accounts this device is signed in to but not using.
//!
//! `atlas-session.json` holds the one active session and nothing else: the CLI
//! reads and writes that file too, and knows only one account. The others wait
//! here, in a file of the app's own, each with its token and its server
//! together, exactly as the session file would hold it. At most one per server.
//!
//! The same file remembers the self-hosted addresses signed in at, the last
//! one first. They only ever fill a field in: a person still presses Continue
//! on it, so nothing that can write this file can move where the next sign-in
//! goes.

use std::fs;
use std::path::{Path, PathBuf};

use atlas_endpoints::Server;
use serde::{Deserialize, Serialize};

use super::store::StoredSession;

const ACCOUNTS_FILE: &str = "atlas-accounts.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccountsFile {
    #[serde(default)]
    last_server: Option<String>,
    /// The addresses signed in at, newest first, `last_server` among them.
    #[serde(default)]
    recent_servers: Vec<String>,
    /// Left as JSON so that one account this build cannot read costs neither
    /// the others nor itself.
    #[serde(default)]
    accounts: Vec<serde_json::Value>,
}

fn path(dir: &Path) -> PathBuf {
    dir.join(ACCOUNTS_FILE)
}

fn load(dir: &Path) -> AccountsFile {
    fs::read_to_string(path(dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn save(dir: &Path, file: &AccountsFile) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("create config dir: {e}"))?;
    let json = serde_json::to_string_pretty(file).map_err(|e| e.to_string())?;
    atlas_fs::replace_file_with_mode(path(dir), json, 0o600)
        .map_err(|e| format!("write accounts: {e}"))
}

fn read(value: &serde_json::Value) -> Option<StoredSession> {
    serde_json::from_value(value.clone()).ok()
}

/// Drop every readable account on one of `servers`.
fn drop_on(file: &mut AccountsFile, servers: &[&Server]) {
    file.accounts.retain(|value| {
        !read(value).is_some_and(|s| servers.iter().any(|on| on.is_same(&s.credential.server)))
    });
}

/// Keep `session` aside, replacing one already kept on its server. The account
/// on `next` stays until it has taken over ([`unpark`]), so a crash in between
/// loses neither.
pub(crate) fn park(dir: &Path, session: &StoredSession, next: &Server) -> Result<(), String> {
    debug_assert!(!session.credential.server.is_same(next));
    let mut file = load(dir);
    drop_on(&mut file, &[&session.credential.server]);
    file.accounts
        .push(serde_json::to_value(session).map_err(|e| e.to_string())?);
    save(dir, &file)
}

/// The account on `server` is the active one now.
pub(crate) fn unpark(dir: &Path, server: &Server) -> Result<(), String> {
    let mut file = load(dir);
    let before = file.accounts.len();
    drop_on(&mut file, &[server]);
    if file.accounts.len() == before {
        return Ok(());
    }
    save(dir, &file)
}

/// How many addresses are offered again.
const RECENT_SERVERS: usize = 3;

/// What this file holds, read once.
pub(crate) struct Kept {
    pub parked: Vec<StoredSession>,
    /// The addresses signed in at, newest first.
    pub recent_servers: Vec<String>,
}

pub(crate) fn kept(dir: &Path) -> Kept {
    let file = load(dir);
    Kept {
        parked: file.accounts.iter().filter_map(read).collect(),
        recent_servers: recent(&file),
    }
}

/// The addresses to offer again. A file written before there was a list has
/// only its last one.
fn recent(file: &AccountsFile) -> Vec<String> {
    newest(file.last_server.iter().chain(&file.recent_servers))
}

/// The first few usable addresses, each once.
fn newest<'a>(urls: impl Iterator<Item = &'a String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for url in urls {
        if kept.len() == RECENT_SERVERS {
            break;
        }
        if !kept.contains(url) && atlas_endpoints::is_usable_origin(url) {
            kept.push(url.clone());
        }
    }
    kept
}

pub(crate) fn set_last_server(dir: &Path, url: &str) -> Result<(), String> {
    let mut file = load(dir);
    let url = url.to_string();
    let recent = newest(std::iter::once(&url).chain(&recent(&file)));
    if file.last_server.as_ref() == Some(&url) && file.recent_servers == recent {
        return Ok(());
    }
    file.last_server = Some(url);
    file.recent_servers = recent;
    save(dir, &file)
}
