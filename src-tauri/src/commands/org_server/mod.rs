//! The **organisation tool server**: an agent's way to read the
//! organisation a session's Project belongs to, and to act in it as the
//! signed-in user (ADR-0014). One of the tenants of the tool server host
//! ([`tool_servers`](crate::commands::tool_servers)), which owns the
//! listener, the session's token and how the server reaches the agent.
//!
//! - **Offered only to a connection that carries organisation access**
//!   ([`tenant`]). None does today: an ACP connection never carries it, and
//!   there is no other kind (ADR-0032). Also only while the user lets the
//!   agent act in the organisation, is signed in, and the session's Project is
//!   bound to a Workspace.
//! - **Acts in the organisation the Project is bound to** ([`OrgScope`]),
//!   resolved from the Project's binding when the offer is decided and carried
//!   on the session's grant. The app's active and chat organisations are not
//!   consulted, so a switch in the window cannot redirect a call mid-turn.
//! - **Every remote operation goes through one seam** ([`OrganisationCloud`]):
//!   the production adapter ([`AppOrganisationCloud`]) over the artifacts
//!   client, the chat client and the auth core, which already hold the bearer
//!   in Rust; an in-memory organisation in the tests. The tool handlers
//!   ([`tools`]) never touch a client.
//! - **Gated by the user's organisation-access setting**
//!   ([`OrgAccessGate`]), at offer time and on every call, so switching it off
//!   stops a running session at its next call — and likewise by the account
//!   and the Project's binding ([`SessionOrgs`]): signing out, or the Project
//!   leaving the grant's organisation or Workspace, refuses the next call.
//!
//! - **Names become ids in one place** ([`resolve`]): a member or a
//!   conversation the model names is resolved against the roster or the
//!   conversation list, and more than one match comes back as candidates for
//!   the model to ask about, never a guess. A composer mention arrives as an
//!   organisation link ([`OrgLink`]) carrying the id, which every tool that
//!   takes a member, a conversation or a recorded session reads first.
//!
//! - **Every call is audited** ([`audit`]): one [`OrgActionRecord`] per call,
//!   made in the tool dispatch and emitted to the window as
//!   [`ORG_ACTION_EVENT`] for its Logs panel — refusals and failures too.
//!
//! - **No tool reaches another person.** Replying and messaging asked the user
//!   before each call, which no ACP connection can do; they were removed with
//!   the native agent (ADR-0032).
//!
//! - **Some tools cross to the window** ([`WINDOW_TOOLS`]): drawing on a
//!   Space page is done by the frontend, where the page's codec lives, through
//!   the UI tool server's bridge (ADR-0012) — emitted as
//!   [`ORG_WINDOW_ACTION_EVENT`], answered through `ui_action_respond`. The
//!   arguments are checked here first, so the window is only asked to draw a
//!   document that can be drawn; a window that does not answer in time is a
//!   tool error, never a hung turn.
//!
//! `org_whoami`, `org_members`, `org_conversations`, `org_inbox`, `org_comments`,
//! `org_comment_resolve`, `org_sessions`, `org_session`, `org_page_create`,
//! `org_page_write` and (admins only, [`ADMIN_TOOLS`]) `org_member_activity`.

mod adapter;
mod audit;
mod cloud;
mod offers;
mod resolve;
// Its fakes also stand in for the organisation in the tool server host's tests.
#[cfg(test)]
pub(crate) mod tests;
mod tools;

use std::sync::Arc;

#[allow(unused_imports)]
pub use adapter::{AppOrganisationCloud, AppSessionOrgs};
#[allow(unused_imports)]
pub use audit::{OrgActionRecord, OrgAudit, ORG_ACTION_EVENT};
#[allow(unused_imports)]
pub use cloud::{
    BoardQuery, Caller, CloudError, CloudFuture, CommentRef, CurrentSessionQuery, InboxQuery,
    Member, NewPage, OrgConversation, OrganisationCloud, PayloadRef, RecordedSession,
    TimelineQuery,
};
#[allow(unused_imports)]
pub use offers::SessionOrgs;
pub use resolve::OrgLink;
/// The shape every organisation id is checked for before it is used — also
/// by the UI tool server, for the ids that open a Space page.
pub(crate) use tools::is_id as is_org_id;
#[allow(unused_imports)]
pub use tools::{tenant, OrgTools, ADMIN_TOOLS, INSTRUCTIONS, WINDOW_TOOLS};

/// The name the server goes by in the agent's MCP configuration; its tools
/// reach the model as `mcp__atlas_org__<tool>`.
pub const ORG_SERVER_NAME: &str = "atlas_org";

/// Where the service is mounted on the tool-server listener.
pub const ORG_PATH: &str = "/org";

/// Rust → window: one organisation call for the frontend to perform
/// ([`WINDOW_TOOLS`]). The UI action's wire, under its own name so the UI
/// action dispatcher never sees it; answered by `ui_action_respond`.
pub const ORG_WINDOW_ACTION_EVENT: &str = "atlas:org-window-action";

/// Whether the user lets an agent act in the organisation
/// (`agentOrgAccess`). Checked when a
/// session is offered the server and on every call, so switching it off stops
/// the agent at once.
/// Given the session's launch directory: the setting can be overridden per
/// project.
pub type OrgAccessGate = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// Where a session's organisation tools act: the organisation its Project is
/// bound to, and the Workspace the binding registered. Resolved once, from the
/// Project's binding, when the session is offered the server, and carried on
/// its grant; the tools read it from there and from nowhere else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgScope {
    /// The organisation's server id.
    pub org_id: String,
    /// The server's Workspace id for the Project — `None` for a binding made
    /// before the server id was recorded, which still names its organisation
    /// but has no Workspace to read.
    pub workspace_id: Option<String>,
}
