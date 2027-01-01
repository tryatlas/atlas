//! An indexed document's display fields, and the split that recovers them.
//!
//! The indexer folds a document as `"{title}\n\n{body}"` for embedding signal
//! (`memory_indexer::embed_text`). A title is one line, so the first blank line
//! splits it back without loss.

/// Display fields for one indexed document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocText {
    pub title: String,
    pub source: String,
    pub text: String,
}

/// Recover `(title, body)` from an embedded text blob. The indexer folds a doc as
/// `"{title}\n\n{body}"` (or just `"{title}"` when the body is empty); split on the
/// first blank line. Titles are single-line, so this is lossless.
pub fn split_embedded(text: &str) -> (String, String) {
    match text.split_once("\n\n") {
        Some((title, body)) => (title.trim().to_string(), body.trim().to_string()),
        None => (text.trim().to_string(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_embedded_recovers_title_and_body() {
        let (t, b) = split_embedded("Auth design\n\nUses Better Auth with DB sessions");
        assert_eq!(t, "Auth design");
        assert_eq!(b, "Uses Better Auth with DB sessions");

        // Title-only doc (empty body folded to just the title).
        let (t2, b2) = split_embedded("Just a title");
        assert_eq!(t2, "Just a title");
        assert_eq!(b2, "");
    }
}
