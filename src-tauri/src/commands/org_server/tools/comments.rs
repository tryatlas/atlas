//! The comment threads on a recorded session: `org_comments` and
//! `org_comment_resolve`.

use atlas_artifacts::Comment;
use rmcp::model::CallToolResult;
use serde_json::{json, Value};

use super::super::cloud::{CommentRef, Member};
use super::super::OrgScope;
use super::mentions::named_mentions;
use super::{author_json, roster_name, tool_error, tool_json, NamedSession, OrgTools};
use crate::commands::tool_servers::Grant;

/// One comment as the model reads it: who wrote it (a guest by the name on
/// the comment, never as a member; a member by the roster), where it is
/// anchored, its body with mentions named, and when. A deleted comment keeps
/// its place in the thread and says so, without a body.
fn comment_json(comment: &Comment, roster: Option<&[Member]>) -> Value {
    let mut out = json!({
        "id": comment.id,
        "author": author_json(&comment.author_id, comment.guest_name.as_deref(), roster),
        "anchor": {
            "kind": comment.anchor_kind.as_str(),
            // The session anchor addresses the session itself and has no row.
            "id": Some(&comment.anchor_id).filter(|id| !id.is_empty()),
        },
        "body": comment.body.as_deref().filter(|_| !comment.is_deleted()).map(|b| named_mentions(b, roster)),
        "created_at": comment.created_at,
        "edited_at": comment.edited_at,
    });
    if comment.is_deleted() {
        out["deleted"] = json!(true);
    }
    if comment.is_root() {
        out["resolved"] = match &comment.resolved_at {
            None => Value::Null,
            Some(at) => {
                let by = comment.resolved_by.as_deref();
                json!({
                    "at": at,
                    "by": { "user_id": by, "name": by.and_then(|id| roster_name(roster, id)) },
                })
            }
        };
    }
    out
}

/// A recorded session's comments as threads: each root, oldest first, with
/// its replies in the order they were written. A reply whose root is not in
/// the list stands as a thread of its own rather than vanishing.
fn threads(comments: &[Comment]) -> Vec<(&Comment, Vec<&Comment>)> {
    let is_root = |c: &Comment| match &c.parent_id {
        None => true,
        Some(parent) => !comments.iter().any(|p| &p.id == parent),
    };
    comments
        .iter()
        .filter(|c| is_root(c))
        .map(|root| {
            let replies = comments
                .iter()
                .filter(|c| c.parent_id.as_deref() == Some(root.id.as_str()))
                .collect();
            (root, replies)
        })
        .collect()
}

/// Whether a thread is still open: its first comment neither resolved nor
/// deleted — the same rule `org_whoami`'s unresolved count uses.
fn open_thread(root: &Comment) -> bool {
    root.resolved_at.is_none() && !root.is_deleted()
}

impl OrgTools {
    /// `org_comments`: the threads on a recorded session, oldest first, each
    /// root with its replies, authors named from the roster and mentions
    /// written as names. The roster is read only to name people; when it
    /// cannot be, they keep their ids and the threads still answer.
    pub(super) async fn comments(
        &self,
        grant: &Grant,
        scope: &OrgScope,
        session: NamedSession<'_>,
        unresolved_only: bool,
    ) -> CallToolResult {
        let target = match self.session_target(grant, scope, session).await {
            Ok(target) => target,
            Err(answer) => return answer,
        };
        let comments = match self
            .cloud
            .comments(&scope.org_id, &target.workspace_id, &target.id)
            .await
        {
            Ok(comments) => comments,
            Err(e) => return tool_error(e.to_string()),
        };
        let chosen: Vec<_> = threads(&comments)
            .into_iter()
            .filter(|(root, _)| !unresolved_only || open_thread(root))
            .collect();
        // Only guests, with no mentions and nothing resolved, name no member.
        let names_a_member = |c: &Comment| {
            c.guest_name.is_none()
                || c.resolved_by.is_some()
                || c.body.as_deref().is_some_and(|b| b.contains("<@"))
        };
        let needs_roster = chosen.iter().any(|(root, replies)| {
            names_a_member(root) || replies.iter().any(|r| names_a_member(r))
        });
        let roster = if needs_roster {
            self.cloud.members(&scope.org_id).await.ok()
        } else {
            None
        };
        let roster = roster.as_deref();
        let listed: Vec<Value> = chosen
            .iter()
            .map(|(root, replies)| {
                let mut thread = comment_json(root, roster);
                thread["replies"] = replies.iter().map(|r| comment_json(r, roster)).collect();
                thread
            })
            .collect();
        let open = threads(&comments)
            .iter()
            .filter(|(root, _)| open_thread(root))
            .count();
        tool_json(json!({
            "session": { "id": target.id, "title": target.title, "current": target.current },
            "unresolved": open,
            "threads": listed,
        }))
    }

    /// `org_comment_resolve`: resolves or unresolves a thread by its root.
    /// Auto-approved (ADR-0014): it reaches no one, is visible on the
    /// Timeline, reversible by the same call, and audited like every call.
    /// A reply is refused here, naming its root, rather than left to the
    /// server's refusal, because the model can act on the root's id at once.
    pub(super) async fn resolve_comment(
        &self,
        grant: &Grant,
        scope: &OrgScope,
        session: NamedSession<'_>,
        comment_id: &str,
        resolved: bool,
    ) -> CallToolResult {
        let target = match self.session_target(grant, scope, session).await {
            Ok(target) => target,
            Err(answer) => return answer,
        };
        let comments = match self
            .cloud
            .comments(&scope.org_id, &target.workspace_id, &target.id)
            .await
        {
            Ok(comments) => comments,
            Err(e) => return tool_error(e.to_string()),
        };
        let Some(found) = comments.iter().find(|c| c.id == comment_id) else {
            return tool_error(format!(
                "no comment {comment_id} on recorded session {}; call org_comments for its threads",
                target.id
            ));
        };
        if let Some(root) = &found.parent_id {
            return tool_error(format!(
                "only a thread's first comment can be resolved; its root is {root}"
            ));
        }
        let at = CommentRef {
            org_id: &scope.org_id,
            workspace_id: &target.workspace_id,
            session_id: &target.id,
            comment_id,
        };
        let updated = match self.cloud.set_resolved(at, resolved).await {
            Ok(updated) => updated,
            Err(e) => return tool_error(e.to_string()),
        };
        let roster = self.cloud.members(&scope.org_id).await.ok();
        tool_json(json!({
            "session": { "id": target.id, "title": target.title, "current": target.current },
            "comment": comment_json(&updated, roster.as_deref()),
        }))
    }
}
