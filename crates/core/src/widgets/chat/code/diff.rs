//! The changes between two texts: the lines that are new, the lines that are gone, and the lines that say where.

use super::highlight::{CodeTag as Kind, Out};

/// The lines before the changes of a file, which name it or say how it changed.
const HEADS: [&str; 10] = [
    "diff ",
    "index ",
    "old mode ",
    "new mode ",
    "new file mode ",
    "deleted file mode ",
    "similarity index ",
    "rename from ",
    "rename to ",
    "Binary files ",
];

pub(super) fn diff(text: &str, out: &mut Out) {
    let mut from = 0;
    let mut named = false;
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(whole) = lines.next() {
        let line = whole.trim_end_matches(['\n', '\r']);
        // `--- ` can also be a line that is gone and starts with `-- `: a name has the new name under it
        let old = line.starts_with("--- ") && lines.peek().is_some_and(|next| next.starts_with("+++ "));
        let new = named && line.starts_with("+++ ");
        named = old;
        let (end, kind) = if old || new || HEADS.iter().any(|head| line.starts_with(head)) {
            (line.len(), Kind::Type)
        } else if let Some(rest) = line.strip_prefix("@@") {
            // after the second pair is the text of a line near the change
            (rest.find("@@").map_or(line.len(), |at| at + 4), Kind::Type)
        } else if line.starts_with('+') {
            (line.len(), Kind::Inserted)
        } else if line.starts_with('-') {
            (line.len(), Kind::Deleted)
        } else {
            (0, Kind::Literal)
        };
        out.push(from, from + end, kind);
        from += whole.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::chat::code::{CodeLanguage, highlight};

    #[test]
    fn each_line_of_a_change_has_its_color() {
        let text = "diff --git a/jobs b/jobs\n--- a/jobs\n+++ b/jobs\n@@ -1,3 +1,3 @@ jobs:\n name: export\n\
                    --- the old rule\r\n+hour: 2\n";
        let found = highlight::tokens(CodeLanguage::Diff, text);
        let read: Vec<_> = found.iter().map(|one| (one.kind, &text[one.from..one.to])).collect();
        assert_eq!(
            read,
            [
                (Kind::Type, "diff --git a/jobs b/jobs"),
                (Kind::Type, "--- a/jobs"),
                (Kind::Type, "+++ b/jobs"),
                (Kind::Type, "@@ -1,3 +1,3 @@"),
                (Kind::Deleted, "--- the old rule"),
                (Kind::Inserted, "+hour: 2"),
            ]
        );
    }
}
