use ardent_format_guest::deletion::{Extent, Guest};
use std::ops::Range;
use tree_sitter::Node;

use super::{Component, ENGINE};

impl Guest for Component {
    fn removal(source: Vec<u8>, node: u32) -> Result<Option<Extent>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .removal(&source, node, |syntax, span| {
                    if syntax.kind() == "list_item"
                        && syntax
                            .parent()
                            .is_some_and(|list| list.named_child_count() == 1)
                    {
                        return None;
                    }
                    Some(removal(&source, syntax, span))
                })
                .map_err(|error| error.to_string())
        })
    }
}

fn removal(source: &[u8], syntax: Node<'_>, span: Range<usize>) -> Range<usize> {
    if syntax.kind() == "list_item"
        && syntax.next_named_sibling().is_none()
        && span.end < source.len()
        && let Some(extent) = before_list_separator(source, syntax, &span)
    {
        return extent;
    }
    if !std::iter::successors(syntax.parent(), |n| n.parent())
        .any(|n| matches!(n.kind(), "list_item" | "block_quote"))
    {
        return span;
    };
    let line = source[..span.start]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let prefix = &source[line..span.start];
    let Some(lf) = source[span.clone()]
        .iter()
        .rposition(|b| *b == b'\n')
        .map(|offset| span.start + offset)
    else {
        return span;
    };
    let continuation = &source[lf + 1..span.end];
    if !continuation.is_empty()
        && (source
            .get(span.end)
            .is_none_or(|b| matches!(b, b'\r' | b'\n'))
            || !continuation
                .iter()
                .all(|b| matches!(b, b' ' | b'\t' | b'>')))
    {
        return span;
    }
    if prefix == continuation {
        return span;
    }
    if continuation.is_empty() && prefix.iter().all(|b| matches!(b, b' ' | b'\t')) {
        return line..span.end;
    }
    // Keep the existing container marker on its own line and the following block's physical prefix.
    let crlf = lf > span.start && source[lf - 1] == b'\r';
    span.start..lf - usize::from(crlf)
}

fn before_list_separator(
    source: &[u8],
    item: Node<'_>,
    span: &Range<usize>,
) -> Option<Range<usize>> {
    let quote_depth = std::iter::successors(item.parent(), |n| n.parent())
        .filter(|n| n.kind() == "block_quote")
        .count();
    let mut separator = span.end;
    let mut has_blank = false;
    // A list item may span the blank lines and the next block's container prefix.
    for line in source[span.clone()].split_inclusive(|b| *b == b'\n').rev() {
        let content = line
            .strip_suffix(b"\r\n")
            .or_else(|| line.strip_suffix(b"\n"));
        let prefix = content.unwrap_or(line);
        if !prefix.iter().all(|b| matches!(b, b' ' | b'\t' | b'>'))
            || prefix.iter().filter(|b| **b == b'>').count() > quote_depth
        {
            break;
        }
        has_blank |= content.is_some();
        separator -= line.len();
    }
    if !has_blank {
        return None;
    }
    let line = source[..span.start]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let prefix = &source[line..span.start];
    let shared = prefix
        .iter()
        .zip(&source[separator..])
        .take_while(|(a, b)| a == b)
        .count();
    if prefix[shared..].iter().all(|b| matches!(b, b' ' | b'\t')) {
        return Some(line + shared..separator + shared);
    }
    // An enclosing marker outside the selected item keeps its own line.
    let last_line = source[span.start..separator].strip_suffix(b"\n")?;
    Some(span.start..span.start + last_line.strip_suffix(b"\r").unwrap_or(last_line).len())
}

#[cfg(target_arch = "wasm32")]
ardent_format_guest::deletion::export!(Component with_types_in ardent_format_guest::deletion);

#[cfg(test)]
mod tests {
    use super::*;

    fn remove(text: &str, index: u32) -> Result<String, String> {
        let extent = Component::removal(text.as_bytes().into(), index)?
            .ok_or("expected a deletion extent")?;
        Ok(format!(
            "{}{}",
            &text[..extent.start as usize],
            &text[extent.end as usize..]
        ))
    }

    #[test]
    fn sections_include_unoutlined_text_and_stop_at_peer_or_end() -> Result<(), String> {
        let text = "# A\n\none\n\n---\n\n## Nested\n\ntwo\n\nB\n=\n\nthree\n";
        assert_eq!(remove(text, 0)?, "B\n=\n\nthree\n");
        assert_eq!(
            remove(text, 4)?,
            "# A\n\none\n\n---\n\n## Nested\n\ntwo\n\n"
        );
        Ok(())
    }

    #[test]
    fn deleting_an_item_preserves_its_list() -> Result<(), String> {
        assert_eq!(remove("- one\n- two\n- three\n", 2)?, "- one\n- three\n");
        assert!(Component::removal(b"- only\n".into(), 1)?.is_none());
        Ok(())
    }

    #[test]
    fn deleting_the_last_item_preserves_the_blank_lines_before_the_next_block() -> Result<(), String>
    {
        for nl in ["\n", "\r\n"] {
            for blank in [nl.to_owned(), format!(" \t{nl}{nl}")] {
                assert_eq!(
                    remove(&format!("- one{nl}- two{nl}{blank}end{nl}"), 2)?,
                    format!("- one{nl}{blank}end{nl}")
                );
            }
        }
        Ok(())
    }

    #[test]
    fn trailing_item_prefixes_preserve_nested_and_quoted_list_separators() -> Result<(), String> {
        for nl in ["\n", "\r\n"] {
            for (text, index, expected) in [
                ("> - one\n> - two\n>\n> end\n", 3, "> - one\n>\n> end\n"),
                (
                    "- outer\n  - one\n  - two\n\n  end\n",
                    4,
                    "- outer\n  - one\n\n  end\n",
                ),
                ("  - one\n  - two\n\nend\n", 2, "  - one\n\nend\n"),
                ("- one\n- two\n  >\n\nend\n", 2, "- one\n\nend\n"),
                (
                    "> - one\n > - two\n>\n> end\n",
                    3,
                    "> - one\n > \n>\n> end\n",
                ),
            ] {
                assert_eq!(
                    remove(&text.replace('\n', nl), index)?,
                    expected.replace('\n', nl)
                );
            }
        }
        Ok(())
    }

    #[test]
    fn enclosing_markers_keep_their_own_line_when_a_section_is_deleted() -> Result<(), String> {
        for nl in ["\n", "\r\n"] {
            assert_eq!(
                remove(&format!("- ## First{nl}- second{nl}"), 2)?,
                format!("- {nl}- second{nl}")
            );
            assert_eq!(
                remove(&format!("> ## First{nl}# Outside{nl}"), 1)?,
                format!("> {nl}# Outside{nl}")
            );
            assert_eq!(
                remove(&format!("> ## A{nl}> ## B{nl}"), 1)?,
                format!("> ## B{nl}")
            );
            assert_eq!(remove(&format!("# Last{nl}"), 0)?, "");
            assert_eq!(
                remove(&format!(">## A{nl}> ## B{nl}"), 1)?,
                format!(">{nl}> ## B{nl}")
            );
            assert_eq!(
                remove(&format!("- ## A{nl}  ## B{nl}- two{nl}"), 2)?,
                format!("- {nl}  ## B{nl}- two{nl}")
            );
        }
        Ok(())
    }
}
