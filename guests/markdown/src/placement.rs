use ardent_format_guest::{
    WrittenSibling,
    placement::{self, Extent, Guest, Placement},
};

use std::ops::Range;

use super::{Component, ENGINE};

impl Guest for Component {
    fn payloads(
        source: Vec<u8>,
        siblings: Vec<u32>,
        from: u32,
        to: u32,
    ) -> Result<Option<Placement>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .with_siblings(&source, &siblings, |nodes| {
                    payloads(&source, nodes, from as usize, to as usize)
                })
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(target_arch = "wasm32")]
ardent_format_guest::placement::export!(Component with_types_in ardent_format_guest::placement);

fn payloads(
    source: &[u8],
    nodes: Vec<WrittenSibling<'_>>,
    from: usize,
    to: usize,
) -> Option<Placement> {
    nodes.get(from)?;
    nodes.get(to)?;
    if from != to
        && nodes[from.min(to)..=from.max(to)]
            .iter()
            .any(|node| node.kind == "front_matter")
    {
        return None;
    }
    let depth = std::iter::successors(nodes[from].syntax.parent(), |n| n.parent())
        .filter(|n| n.kind() == "block_quote")
        .count();
    let ranges = nodes
        .into_iter()
        .map(|node| payload(source, node))
        .collect::<Option<_>>()?;
    placement::with_boundaries(ranges, from, to, |gap| {
        gap_separator(source, gap, depth, from < to)
    })
}

fn gap_separator(
    source: &[u8],
    gap: Range<usize>,
    depth: usize,
    later: bool,
) -> Option<Vec<Extent>> {
    let mut first = None;
    let mut last = gap.start;
    let mut offset = gap.start;
    for line in source[gap.clone()].split_inclusive(|&byte| byte == b'\n') {
        let mut quotes = 0;
        let mut prefix = true;
        for (i, &byte) in line.iter().enumerate() {
            if byte.is_ascii_whitespace() {
                continue;
            }
            if prefix && byte == b'>' && quotes < depth {
                quotes += 1;
                continue;
            }
            prefix = false;
            first.get_or_insert(offset + i);
            last = offset + i + 1;
        }
        offset += line.len();
    }
    let first = first?;
    let padding = if later {
        gap.start..first
    } else {
        last..gap.end
    };
    Some(
        (!padding.is_empty())
            .then(|| placement::extent(padding))
            .into_iter()
            .collect(),
    )
}

fn payload(source: &[u8], node: WrittenSibling<'_>) -> Option<Extent> {
    let span = node.span;
    let quote_depth = std::iter::successors(node.syntax.parent(), |n| n.parent())
        .filter(|n| n.kind() == "block_quote")
        .count();
    let mut end = span.end;
    // A block scan can end inside the next line, after its enclosing quote or list prefix.
    for line in source[span.clone()]
        .split_inclusive(|&byte| byte == b'\n')
        .rev()
    {
        let content = line
            .strip_suffix(b"\r\n")
            .or_else(|| line.strip_suffix(b"\n"))
            .unwrap_or(line);
        let blank_prefix = content.iter().all(|b| matches!(b, b' ' | b'\t' | b'>'))
            && content.iter().filter(|&&b| b == b'>').count() <= quote_depth;
        if !blank_prefix {
            end -= line.len() - content.len();
            break;
        }
        end -= line.len();
    }
    // A preceding item can claim the indentation before the next marker. Preserve the
    // enclosing list's physical prefix and carry only the item's additional indentation.
    let mut start = span.start;
    if node.kind == "item"
        && let Some(list) = node.syntax.parent()
    {
        let line_start = |at| {
            source[..at]
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |lf| lf + 1)
        };
        let prefix = &source[line_start(list.start_byte())..list.start_byte()];
        let line = line_start(start);
        if source[line..start]
            .strip_prefix(prefix)
            .is_some_and(|indent| indent.iter().all(|b| matches!(b, b' ' | b'\t')))
        {
            start = line + prefix.len();
        }
    }
    (start < end).then_some(Extent {
        start: start as u32,
        end: end as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::scanner::Guest as Scanner;

    fn check(text: &str, indices: &[u32], expected: &[&str]) -> Result<(), String> {
        let nodes = Component::scan(text.as_bytes().into()).map_err(|e| format!("{e:?}"))?;
        let ranges = Component::payloads(
            text.as_bytes().into(),
            indices.to_vec(),
            0,
            indices.len() as u32 - 1,
        )?
        .ok_or_else(|| format!("no placement in {nodes:?}"))?;
        let payloads: Vec<_> = ranges
            .ranges
            .into_iter()
            .map(|r| &text[r.start as usize..r.end as usize])
            .collect();
        assert_eq!(payloads, expected, "{nodes:?}");
        Ok(())
    }

    #[test]
    fn carries_nested_sections_but_leaves_line_endings_at_the_boundary() -> Result<(), String> {
        check(
            "# A\r\n\r\none\r\n\r\n---\r\n\r\n## Nested\r\n\r\ntwo\r\n\r\nB\r\n=\r\n",
            &[0, 4],
            &[
                "# A\r\n\r\none\r\n\r\n---\r\n\r\n## Nested\r\n\r\ntwo",
                "B\r\n=",
            ],
        )?;
        check(">## A\r\n> ## B\r\n", &[1, 2], &["## A", "## B"])
    }

    #[test]
    fn carries_list_markers_and_nested_children() -> Result<(), String> {
        check(
            "> - [x] first\n>   - nested\n> - second\n>\n> End\n",
            &[2, 5],
            &["- [x] first\n>   - nested", "- second"],
        )?;
        check("1. first\n2. second", &[1, 2], &["1. first", "2. second"])
    }

    #[test]
    fn supplies_payloads_for_mixed_blocks_and_nested_containers() -> Result<(), String> {
        check(
            "Text\n\n> quoted\n\n    code\n\n| A |\n|---|\n| x |\n",
            &[0, 1, 2, 3],
            &["Text", "> quoted", "    code", "| A |\n|---|\n| x |"],
        )?;
        check(
            "> ```\n> code\n> ```\n>\n> - list\n",
            &[1, 2],
            &["```\n> code\n> ```", "- list"],
        )?;
        check(
            "- item\n\n      code\n\n  > quote\n",
            &[2, 3],
            &["    code", "> quote"],
        )?;
        Ok(())
    }

    #[test]
    fn refuses_to_shift_front_matter() -> Result<(), String> {
        assert!(
            Component::payloads(b"---\na: 1\n---\n\ntext".to_vec(), vec![0, 1], 0, 1)?.is_none()
        );
        Ok(())
    }
}
