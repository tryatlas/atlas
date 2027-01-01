//! Mentions in what the tools read: the server's `<@user-id>` read back as
//! `@Name` ([`named_mentions`]).

use super::super::cloud::Member;
use super::roster_name;

/// A comment body as a person reads it: every `<@user-id>` mention the
/// server parses written as `@Name` from the roster. A mention the roster
/// cannot name — it failed, or they have left — keeps its `<@id>`, so the
/// model still holds the id.
pub(in crate::commands::org_server) fn named_mentions(
    body: &str,
    roster: Option<&[Member]>,
) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(start) = rest.find("<@") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let named = after.find('>').and_then(|end| {
            let id = &after[..end];
            if id.is_empty() || id.contains(char::is_whitespace) || id.contains('<') {
                return None;
            }
            roster_name(roster, id).map(|name| (name, end))
        });
        match named {
            Some((name, end)) => {
                out.push('@');
                out.push_str(&name);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str("<@");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
