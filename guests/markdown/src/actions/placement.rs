use super::level;
use ardent_format_guest::{actions::Insertion, scanner};
use std::ops::Range;
use tree_sitter::Node;

pub(super) fn insert(
    source: &[u8],
    owner: &str,
    syntax: Node<'_>,
    offset: usize,
    siblings: &[&scanner::Node],
    child: &str,
    text: &str,
) -> Result<Insertion, String> {
    let prefix = continuation_prefix(source, owner, syntax)?;
    let lines = block_lines(source, owner, syntax, siblings, offset, child, text)?;
    render(source, offset, owner, &prefix, lines)
}

pub(super) fn preferred(span: &Range<usize>, siblings: &[&scanner::Node], child: &str) -> usize {
    if child == "front_matter" {
        0
    } else if child != "heading" {
        siblings
            .iter()
            .find(|n| n.kind == "heading")
            .map_or(span.end, |n| n.span.start as usize)
    } else {
        span.end
    }
}

// Unclosed fences and some HTML blocks can absorb everything inserted at the section's end.
pub(super) fn terminal_block(syntax: Node<'_>, span: &Range<usize>) -> Option<usize> {
    let end = span.end;
    let root = std::iter::successors(Some(syntax), |node| node.parent()).last()?;
    let leaf = root.descendant_for_byte_range(end.checked_sub(1)?, end)?;
    std::iter::successors(Some(leaf), |node| node.parent())
        .find(|node| {
            node.start_byte() >= span.start
                && match node.kind() {
                    "html_block" => true,
                    "fenced_code_block" => {
                        let mut cursor = node.walk();
                        node.named_children(&mut cursor)
                            .filter(|n| n.kind() == "fenced_code_block_delimiter")
                            .count()
                            == 1
                    }
                    _ => false,
                }
        })
        .map(|block| block.start_byte())
}

fn continuation_prefix(source: &[u8], owner: &str, syntax: Node<'_>) -> Result<String, String> {
    let mut prefix = String::new();
    if owner != "file" {
        prefix.extend(
            line_prefix(source, syntax.start_byte())
                .iter()
                .map(|b| match b {
                    b'>' => '>',
                    b'\t' => '\t',
                    _ => ' ',
                }),
        );
        if owner == "quote" {
            prefix.push_str("> ");
        } else if matches!(owner, "item" | "checkbox") {
            let marker = list_marker(source, syntax)?;
            prefix.extend(marker.chars().map(|c| if c == '\t' { '\t' } else { ' ' }));
        }
    }
    Ok(prefix)
}

fn block_lines(
    source: &[u8],
    owner: &str,
    syntax: Node<'_>,
    siblings: &[&scanner::Node],
    offset: usize,
    child: &str,
    text: &str,
) -> Result<Vec<String>, String> {
    Ok(match child {
        "heading" => {
            let depth = if owner == "heading" {
                level(syntax) + 1
            } else {
                1
            };
            vec![format!("{} {text}", "#".repeat(depth))]
        }
        "paragraph" => vec![text.into()],
        "list" => {
            let last = siblings
                .iter()
                .rev()
                .find(|n| (n.span.start as usize) < offset);
            let marker = if last.is_some_and(|n| {
                n.kind == "list" && source.get(n.span.start as usize) == Some(&b'-')
            }) {
                "*"
            } else {
                "-"
            };
            vec![format!("{marker} {text}")]
        }
        "item" | "checkbox" => {
            let mut cursor = syntax.walk();
            let last = syntax
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "list_item")
                .last()
                .ok_or("empty list")?;
            let marker = next_marker(list_marker(source, last)?);
            let checkbox = if child == "checkbox" { "[ ] " } else { "" };
            let space = if marker.ends_with([' ', '\t']) {
                ""
            } else {
                " "
            };
            vec![format!("{marker}{space}{checkbox}{text}")]
        }
        "code" => {
            let fence =
                "`".repeat(3.max(text.split(|c| c != '`').map(str::len).max().unwrap_or(0) + 1));
            delimited(&fence, text)
        }
        "quote" => vec![format!("> {text}")],
        "table" => vec![format!("| {text} |"), "| --- |".into()],
        "front_matter" => delimited("---", text),
        _ => return Err("unknown Markdown child".into()),
    })
}

fn delimited(delimiter: &str, text: &str) -> Vec<String> {
    std::iter::once(delimiter)
        .chain(
            text.split('\n')
                .map(|line| line.strip_suffix('\r').unwrap_or(line)),
        )
        .chain(std::iter::once(delimiter))
        .map(String::from)
        .collect()
}

fn render(
    source: &[u8],
    offset: usize,
    owner: &str,
    prefix: &str,
    lines: Vec<String>,
) -> Result<Insertion, String> {
    let before_line = line_prefix(source, offset);
    let newline = if source[..offset]
        .iter()
        .rposition(|b| *b == b'\n')
        .or_else(|| source.iter().position(|b| *b == b'\n'))
        .is_some_and(|i| i > 0 && source[i - 1] == b'\r')
    {
        "\r\n"
    } else {
        "\n"
    };
    let mut bytes = String::new();
    // A section can end after the quote or list prefix of the next block.
    let shares_line = offset < source.len() && !before_line.is_empty();
    if !shares_line && offset > 0 && source[offset - 1] != b'\n' {
        bytes.push_str(newline);
    }
    if !shares_line && offset > 0 && owner != "list" {
        bytes.push_str(prefix.trim_end());
        bytes.push_str(newline);
    }
    if shares_line && let Some(needed) = prefix.as_bytes().strip_prefix(before_line) {
        bytes.push_str(std::str::from_utf8(needed).map_err(|e| e.to_string())?);
    }
    for (i, line) in lines.into_iter().enumerate() {
        if i > 0 || !shares_line {
            bytes.push_str(prefix);
        }
        bytes.push_str(&line);
        bytes.push_str(newline);
    }
    if offset < source.len() {
        bytes.push_str(prefix.trim_end());
        bytes.push_str(newline);
        if shares_line {
            let continued = before_line
                .iter()
                .all(|b| matches!(*b, b' ' | b'\t' | b'>'));
            if continued {
                bytes.push_str(std::str::from_utf8(before_line).map_err(|e| e.to_string())?);
            } else {
                bytes.push_str(prefix);
            }
        }
    }
    Ok(Insertion {
        offset: u32::try_from(offset).map_err(|_| "offset too large")?,
        bytes: bytes.into_bytes(),
    })
}

fn line_prefix(source: &[u8], offset: usize) -> &[u8] {
    source[..offset]
        .rsplit(|b| *b == b'\n')
        .next()
        .unwrap_or_default()
}

fn next_marker(marker: &str) -> String {
    let digits = marker.trim_end_matches([' ', '\t', '.', ')']);
    let Some(next) = digits
        .parse::<u32>()
        .ok()
        .and_then(|n| n.checked_add(1))
        .filter(|n| *n <= 999_999_999)
    else {
        return marker.into();
    };
    format!(
        "{next:0width$}{}",
        &marker[digits.len()..],
        width = digits.len()
    )
}

fn list_marker<'a>(source: &'a [u8], item: Node<'_>) -> Result<&'a str, String> {
    let marker = item.named_child(0).ok_or("missing list marker")?;
    let start = marker.start_byte();
    let end = source[start..]
        .iter()
        .position(|b| !matches!(b, b'0'..=b'9' | b'-' | b'*' | b'+' | b'.' | b')'))
        .map_or(source.len(), |i| start + i);
    let spaces = source[end..]
        .iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count();
    std::str::from_utf8(&source[start..end + if spaces > 4 { 1 } else { spaces }])
        .map_err(|e| e.to_string())
}
