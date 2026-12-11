use ardent_core::actions::{ReplacementContent, ReviewedMove, ReviewedReplacement};

use crate::project_dialog::review_text;

pub(super) fn lines(replacements: &[ReviewedReplacement], moves: &[ReviewedMove]) -> Vec<String> {
    let mut sorted: Vec<_> = replacements.iter().collect();
    sorted.sort_by_key(|r| (&r.file, &r.node, r.start));
    let mut lines: Vec<_> = moves
        .iter()
        .map(|m| format!("Move {:?} → {:?}", m.from, m.to))
        .collect();
    let mut previous_file = None;
    let mut previous_node = None;
    for edit in sorted {
        if previous_file != Some(&edit.file) {
            lines.push(review_text(&edit.file));
            previous_file = Some(&edit.file);
            previous_node = None;
        }
        if previous_node != edit.node.as_ref() {
            if let Some(node) = &edit.node {
                lines.push(format!("  {}", review_text(node)));
            }
            previous_node = edit.node.as_ref();
        }
        lines.push(format!("  {}:{}", edit.line, edit.column));
        lines.push(format!("    old: {}", content(&edit.old)));
        lines.push(format!("    new: {}", content(&edit.new)));
    }
    lines
}

fn content(value: &ReplacementContent) -> String {
    match value {
        ReplacementContent::Text(text) => review_text(&format!("{text:?}")),
        ReplacementContent::Bytes(bytes) => format!("bytes {bytes:02x?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_bytes_are_distinct_from_literal_text_in_the_review() -> std::io::Result<()> {
        let edit = ReviewedReplacement::between("f", None, b"\xff\x80", b"bytes [ff, 80]")?
            .expect("changed bytes");
        let rows = lines(&[edit], &[]);
        assert_eq!(
            &rows[2..],
            ["    old: bytes [ff, 80]", r#"    new: "bytes [ff, 80]""#]
        );
        Ok(())
    }

    #[test]
    fn groups_replacements_and_distinguishes_two_calls_on_one_line() -> std::io::Result<()> {
        let edits = [
            ReviewedReplacement::from_range("calls", None, b"a(); a();", 5..6, "b")?,
            ReviewedReplacement::from_range(
                "main.rs",
                Some("main.rs#fn a"),
                b"fn a() {}",
                3..4,
                "b",
            )?,
            ReviewedReplacement::from_range("calls", None, b"a(); a();", 0..1, "b")?,
        ];
        let rows = lines(&edits, &[]);
        assert_eq!(rows.iter().filter(|row| *row == "calls").count(), 1);
        assert_eq!(
            &rows[..7],
            [
                "calls",
                "  1:1",
                "    old: \"a\"",
                "    new: \"b\"",
                "  1:6",
                "    old: \"a\"",
                "    new: \"b\""
            ]
        );
        assert_eq!(&rows[7..10], ["main.rs", "  main.rs#fn a", "  1:4"]);
        Ok(())
    }
}
