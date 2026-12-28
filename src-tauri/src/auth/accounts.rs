//! The accounts this device is signed in to but not using.
//!
//! `atlas-session.json` holds the one active session and nothing else: the CLI
//! reads and writes that file too, and knows only one account. The others wait
//! here, in a file of the app's own, each with its token and its server
//! together, exactly as the session file would hold it. At most one per server.
//!
//! The same file remembers the self-hosted address last signed in at. It only
//! ever fills a field in: a person still presses Continue on it, so nothing
//! that can write this file can move where the next sign-in goes.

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

pub(crate) fn parked(dir: &Path) -> Vec<StoredSession> {
    load(dir).accounts.iter().filter_map(read).collect()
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

pub(crate) fn last_server(dir: &Path) -> Option<String> {
    load(dir)
        .last_server
        .filter(|url| atlas_endpoints::parse_address(url).as_deref() == Ok(url))
}

pub(crate) fn set_last_server(dir: &Path, url: &str) -> Result<(), String> {
    let mut file = load(dir);
    if file.last_server.as_deref() == Some(url) {
        return Ok(());
    }
    file.last_server = Some(url.to_string());
    save(dir, &file)
}
