use tree_sitter::{InputEdit, Parser, Point, Tree};
use tree_sitter_md::{MarkdownParser, MarkdownTree};

pub(super) fn blocks(parser: &mut Parser, source: &[u8]) -> Option<Tree> {
    terminated(
        source,
        |mut read| parser.parse_with_options(&mut read, None, None),
        Tree::edit,
    )
}

pub(super) fn inlines(source: &[u8]) -> Option<MarkdownTree> {
    terminated(
        source,
        |mut read| {
            MarkdownParser::default().parse_with_options(&mut read, None, Default::default())
        },
        MarkdownTree::edit,
    )
}

/// The block grammar requires a newline after heading markers and setext underlines.
/// Feed an implicit LF at EOF, then trim it from every tree range before exposing the tree.
fn terminated<'a, T>(
    source: &'a [u8],
    parse: impl FnOnce(&mut dyn FnMut(usize, Point) -> &'a [u8]) -> Option<T>,
    edit: fn(&mut T, &InputEdit),
) -> Option<T> {
    let unterminated = !source.is_empty() && !source.ends_with(b"\n");
    let mut eof = None;
    let mut tree = parse(&mut |offset, point| {
        if unterminated && offset == source.len() {
            eof = Some(point);
            b"\n"
        } else {
            source.get(offset..).unwrap_or_default()
        }
    })?;
    if let Some(point) = eof {
        edit(
            &mut tree,
            &InputEdit {
                start_byte: source.len(),
                old_end_byte: source.len() + 1,
                new_end_byte: source.len(),
                start_position: point,
                old_end_position: Point::new(point.row + 1, 0),
                new_end_position: point,
            },
        );
    }
    Some(tree)
}

#[cfg(test)]
mod tests {
    use crate::{Component, highlight};
    use ardent_format_guest::{highlighting::Category, placement::Guest as _, scanner::Guest as _};

    #[test]
    fn headings_at_eof_have_real_source_coordinates() -> Result<(), String> {
        for (text, labels) in [
            ("# A\r\n\r\n## B", ["A", "B"]),
            ("# A\n\nBé\n===", ["A", "Bé"]),
        ] {
            let source = text.as_bytes();
            let nodes = Component::scan(source.into()).map_err(|e| format!("{e:?}"))?;
            assert_eq!(
                nodes.iter().map(|n| n.label.as_str()).collect::<Vec<_>>(),
                labels
            );
            let final_heading = &nodes[1];
            assert_eq!(final_heading.span.end as usize, source.len());
            assert_eq!(
                source.get(
                    final_heading.label_ranges[0].start as usize
                        ..final_heading.label_ranges[0].end as usize
                ),
                Some(labels[1].as_bytes())
            );
            let spans = highlight::spans(source);
            assert!(
                spans
                    .iter()
                    .any(|s| s.category == Category::Heading && s.end as usize == source.len())
            );
        }
        let text =
            b"# Guide\r\n\r\n## A\r\n\r\nprose\r\n\r\n---\r\n\r\n### Child\r\n\r\ntext\r\n\r\n## B";
        let ranges = Component::payloads(text.to_vec(), vec![1, 5], 1, 0)?.ok_or("missing move")?;
        assert_eq!(
            &text[ranges.ranges[0].start as usize..ranges.ranges[0].end as usize],
            b"## A\r\n\r\nprose\r\n\r\n---\r\n\r\n### Child\r\n\r\ntext"
        );
        assert_eq!(
            &text[ranges.ranges[1].start as usize..ranges.ranges[1].end as usize],
            b"## B"
        );
        Ok(())
    }
}
