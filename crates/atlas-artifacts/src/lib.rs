//! **Atlas artifacts** — the read half of the Organisation's timeline.
//!
//! The desktop already pushes: `atlas_checkpoint::sync` drains the local
//! outbox to the ingest service, blob-first, with a bisect on rejection. That
//! path is blocking, well tested, and stays exactly where it is. This crate is
//! everything in the other direction — remote Sessions, comments, and the
//! realtime socket — which needs tokio and a WebSocket, and would have dragged
//! async into a crate that is deliberately synchronous.
//!
//! # The invariant that makes a merged board possible
//!
//! `rowId` on the wire is the **local** row id. The desktop mints it, pushes it
//! verbatim, and the server uses it as its primary key. So a Session, a
//! message, a tool call and a Checkpoint keep one identity on both sides, and
//! merging the remote board with the local one is a keyed union rather than a
//! reconciliation. It is also why a comment anchor resolves against a local row
//! with no mapping table in between.
//!
//! # Shape
//!
//! Tauri-free, like `atlas-comms`, with [`TokenSource`] as the only host seam.
//! The host supplies a closure that mints an access JWT and forwards the
//! manager's broadcast onto a window event; nothing here knows what a window
//! is.
//!
//! # Scope of a socket
//!
//! One per connected Project. The server has no org-wide socket — the web board
//! polls — but `session.summary` reaches every socket on a Project, so holding
//! one per bound Project gives the board realtime as a side effect.

mod board;
mod client;
mod error;
mod manager;
mod model;
mod socket;

pub use board::{CloudBoard, OrgBoard, ProjectKey, SessionKey};
pub use client::{
    ArtifactsClient, BoardQuery, CommentTarget, InboxRead, NewComment, TraceQuery, BOARD_PAGE_MAX,
    ENTRY_PAGE_MAX, SEARCH_MAX_CHARS,
};
pub use error::{Error, Result};
pub use manager::{ArtifactsEvent, ArtifactsManager, ManagerConfig};
pub use model::{
    AnchorKind, ArtifactShare, Comment, CommentVotes, EntryPayload, InboxEntry, InboxKind,
    InboxPage, RemoteEntry, RemoteEntryCounts, RemoteProject, RemoteSession, RemoteToolTally,
    SessionBoardPage, SessionDetailPage, TraceCheckpoint, TracePage, TraceSession, TraceWorkspace,
};
pub use socket::{ticket_request, ClientFrame, ExitReason, Keepalive, ServerFrame};

use std::future::Future;
use std::pin::Pin;

pub use atlas_endpoints::Access;

/// How the host mints an access JWT.
///
/// Minted with the addresses it may be sent to ([`atlas_endpoints::Access`]):
/// nothing here keeps a base of its own, because the account can move to
/// another server between two calls. The host's implementation resolves its
/// state per call, so it stays correct regardless of the order things are
/// registered in during setup.
pub trait TokenSource: Send + Sync + 'static {
    fn mint(&self) -> Pin<Box<dyn Future<Output = Result<Access>> + Send + '_>>;

    /// Which stored credential [`Self::mint`] would use now. A token cached
    /// under another value was minted from a session that is gone, and is
    /// never sent again.
    fn credential(&self) -> u64 {
        0
    }
}

/// The socket URL for one Project, under `ws_base`.
pub fn socket_url_at(ws_base: &str, org_id: &str, project_id: &str) -> String {
    format!(
        "{}/ws?org={org_id}&workspace={project_id}",
        ws_base.trim_end_matches('/')
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socket_url_names_both_the_org_and_the_project() {
        // Both are required at the door: a missing `org` is a 400 and so is a
        // missing `workspace`. There is no org-wide socket to fall back to.
        assert_eq!(
            socket_url_at("wss://ingest.example.invalid/", "org_1", "ws_2"),
            "wss://ingest.example.invalid/ws?org=org_1&workspace=ws_2"
        );
    }
}
