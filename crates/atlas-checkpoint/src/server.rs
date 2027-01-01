//! Which server a Project syncs to, and whether it may be sent to now.
//!
//! Organisation ids are random on every server, so they do not collide by
//! accident — but a server can claim any id it likes, so membership alone does
//! not prove where a Project belongs. Each Project records its server beside
//! `sessions.db`, in `.atlas/server.json`. A file rather than a column because
//! the CLI reads the same database and refuses a schema it does not know
//! (`docs/client-contract.md` in `tryatlas/community`, A6).
//!
//! **[`may_send`] is asked before anything goes out for a Project.** A row that
//! is sent first and refused after has already been read by the wrong server.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::model::{Binding, ProjectMode};

const FILE: &str = "server.json";

/// The recorded destination of a Project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectServer {
    /// `null` for Atlas Cloud.
    pub url: Option<String>,
    pub workspace_id: String,
}

fn path(atlas_dir: &Path) -> PathBuf {
    atlas_dir.join(FILE)
}

/// What `.atlas/server.json` says. `Ok(None)` is no file, which means Atlas
/// Cloud: every Project bound before self-hosting existed.
///
/// A file that cannot be read is an error and not a `None`: taking it for
/// Atlas Cloud would send a self-hosted Project there.
pub fn recorded(atlas_dir: &Path) -> Result<Option<ProjectServer>> {
    let raw = match std::fs::read_to_string(path(atlas_dir)) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::Storage(format!("read {FILE}: {e}"))),
    };
    serde_json::from_str(&raw)
        .map(Some)
        .map_err(|e| Error::Storage(format!("read {FILE}: {e}")))
}

pub(crate) fn record(atlas_dir: &Path, server: &ProjectServer) -> Result<()> {
    let json =
        serde_json::to_string_pretty(server).map_err(|e| Error::Storage(format!("{FILE}: {e}")))?;
    atlas_fs::replace_file(path(atlas_dir), json)
        .map_err(|e| Error::Storage(format!("write {FILE}: {e}")))
}

/// The signed-in account, as far as sending is concerned.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    /// The server the session is on. `None` for Atlas Cloud.
    pub server: Option<&'a str>,
    /// The organisations the account is in, by the stored identity. `None` when
    /// that is not known yet, which means wait rather than yes.
    pub organisations: Option<&'a [String]>,
}

/// Why a Project is **parked**: nothing is sent, nothing is written and no row
/// changes state, until the right account is signed in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parked {
    /// It syncs to another server than the one signed in to. `None` is Atlas
    /// Cloud.
    OtherServer { home: Option<String> },
    /// The right server, but not an organisation this account is in.
    NotAMember,
    /// The account's organisations are not known yet.
    Waiting,
    /// The record is unreadable, or disagrees with the binding: a crash while
    /// binding, or a hand edit. Binding the Project again settles it.
    Unclear,
}

/// May this Project's work be sent by this account, right now?
///
/// Only meaningful for a Cloud-mode binding; a Local one is never sent at all.
pub fn may_send(
    atlas_dir: &Path,
    binding: &Binding,
    sender: &Sender<'_>,
) -> std::result::Result<(), Parked> {
    let recorded = recorded(atlas_dir).map_err(|_| Parked::Unclear)?;
    let home = recorded.as_ref().and_then(|r| r.url.as_deref());
    if home != sender.server {
        return Err(Parked::OtherServer {
            home: home.map(str::to_string),
        });
    }
    if let (Some(_), Some(recorded)) = (home, &recorded) {
        if binding.remote_workspace_id.as_deref() != Some(recorded.workspace_id.as_str()) {
            return Err(Parked::Unclear);
        }
    }
    let Some(organisations) = sender.organisations else {
        return Err(Parked::Waiting);
    };
    match &binding.org_id {
        Some(org) if organisations.contains(org) => Ok(()),
        _ => Err(Parked::NotAMember),
    }
}

/// Where a Project's rows were last headed, if anywhere: its record, or for a
/// Project bound before there were records, Atlas Cloud.
pub(crate) fn previous(atlas_dir: &Path, binding: Option<&Binding>) -> Option<ProjectServer> {
    match recorded(atlas_dir) {
        Ok(Some(recorded)) => Some(recorded),
        Ok(None) => binding
            .and_then(|b| b.remote_workspace_id.clone())
            .map(|workspace_id| ProjectServer {
                url: None,
                workspace_id,
            }),
        // Unreadable is not "nowhere": treat it as somewhere else, so the new
        // destination is sent everything rather than missing something.
        Err(_) => Some(ProjectServer {
            url: None,
            workspace_id: String::new(),
        }),
    }
}

/// Is this Project shared, as opposed to kept on this machine?
pub(crate) fn is_shared(binding: Option<&Binding>) -> bool {
    binding.is_some_and(|b| b.mode == ProjectMode::Cloud)
}
