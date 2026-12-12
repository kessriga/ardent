use ardent_core::actions::{ReplacementContent, ReviewedMove, ReviewedReplacement};

use crate::project_dialog::review_text;

#[derive(Clone, Copy)]
enum Kind {
    Move,
    File,
    Target { file: usize },
    Field { target: usize },
}

pub(super) struct Row {
    kind: Kind,
    pub(super) label: String,
}

impl Row {
    pub(super) fn parent(&self) -> Option<usize> {
        match self.kind {
            Kind::Target { file } => Some(file),
            Kind::Field { target } => Some(target),
            Kind::File | Kind::Move => None,
        }
    }

    pub(super) fn depth(&self) -> usize {
        match self.kind {
            Kind::File | Kind::Move => 0,
            Kind::Target { .. } => 1,
            Kind::Field { .. } => 2,
        }
    }

    pub(super) fn is_group(&self) -> bool {
        matches!(self.kind, Kind::File | Kind::Target { .. })
    }

    pub(super) fn plain_text(&self) -> String {
        format!("{}{}", "  ".repeat(self.depth()), self.label)
    }
}

pub(super) fn rows(replacements: &[ReviewedReplacement], moves: &[ReviewedMove]) -> Vec<Row> {
    let mut sorted: Vec<_> = replacements.iter().collect();
    sorted.sort_by_key(|r| (&r.file, &r.node, r.start));
    let mut rows: Vec<_> = moves
        .iter()
        .map(|m| Row {
            kind: Kind::Move,
            label: format!("Move {:?} → {:?}", m.from, m.to),
        })
        .collect();
    for file_edits in sorted.chunk_by(|a, b| a.file == b.file) {
        let file = rows.len();
        rows.push(Row {
            kind: Kind::File,
            label: format!("file: {}", review_text(&file_edits[0].file)),
        });
        for target_edits in file_edits.chunk_by(|a, b| a.node == b.node) {
            let target = rows.len();
            let name = target_edits[0]
                .node
                .as_deref()
                .unwrap_or("(no enclosing node)");
            rows.push(Row {
                kind: Kind::Target { file },
                label: format!("target: {}", review_text(name)),
            });
            for edit in target_edits {
                for label in [
                    format!("range: {}:{}", edit.line, edit.column),
                    format!("old: {}", content(&edit.old)),
                    format!("new: {}", content(&edit.new)),
                ] {
                    rows.push(Row {
                        kind: Kind::Field { target },
                        label,
                    });
                }
            }
        }
    }
    rows
}

pub(super) fn lines(replacements: &[ReviewedReplacement], moves: &[ReviewedMove]) -> Vec<String> {
    rows(replacements, moves)
        .iter()
        .map(Row::plain_text)
        .collect()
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
            &rows[3..],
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
        assert_eq!(rows.iter().filter(|row| *row == "file: calls").count(), 1);
        assert_eq!(
            &rows[..8],
            [
                "file: calls",
                "  target: (no enclosing node)",
                "    range: 1:1",
                "    old: \"a\"",
                "    new: \"b\"",
                "    range: 1:6",
                "    old: \"a\"",
                "    new: \"b\"",
            ]
        );
        assert_eq!(
            &rows[8..11],
            ["file: main.rs", "  target: main.rs#fn a", "    range: 1:4"]
        );
        Ok(())
    }
}
