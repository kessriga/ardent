use ardent_format_guest::properties::{self, Property};
use std::ops::Range;
use tree_sitter::Node;

pub(super) fn read(kind: &str, node: Node<'_>, source: &[u8]) -> Vec<Property> {
    checked(kind, node, source)
        .into_iter()
        .map(|value| properties::inline("checked", if value { "true" } else { "false" }))
        .collect()
}

pub(super) fn checked(kind: &str, node: Node<'_>, source: &[u8]) -> Option<bool> {
    marker(kind, node, source).map(|(checked, _)| checked)
}

pub(super) fn marker(kind: &str, node: Node<'_>, source: &[u8]) -> Option<(bool, Range<usize>)> {
    if kind != "item" {
        return None;
    }
    let mut cursor = node.walk();
    let first_block = node
        .named_children(&mut cursor)
        .skip(1) // The list marker precedes the item's blocks.
        .find(|child| child.kind() != "block_continuation");
    let block = first_block?;
    let token = match block.kind() {
        "task_list_marker_checked" | "task_list_marker_unchecked" => block,
        // A task marker followed immediately by a newline stays in the paragraph's inline text.
        "paragraph" => block.named_child(0)?,
        _ => return None,
    };
    let text = token.utf8_text(source).ok()?;
    let trimmed = text.trim_start_matches(' ');
    let mut chars = trimmed.strip_prefix('[')?.chars();
    let state = chars.next()?;
    let checked = match state {
        'x' | 'X' => true,
        space if space.is_whitespace() => false,
        _ => return None,
    };
    if chars.next()? != ']' || block.kind() == "paragraph" && !chars.next()?.is_whitespace() {
        return None;
    }
    let start = token.start_byte() + text.len() - trimmed.len() + 1;
    Some((checked, start..start + state.len_utf8()))
}

pub(super) fn heading_title(node: Node<'_>, source: &[u8]) -> Option<Range<usize>> {
    let content = node.child_by_field_name("heading_content")?;
    let inline = if content.kind() == "paragraph" {
        content.named_child(0)?
    } else {
        content
    };
    let written = inline.utf8_text(source).ok()?;
    if written.contains(['\n', '\r']) {
        return None;
    }
    let mut title = written.trim_matches([' ', '\t']);
    if node.kind() == "atx_heading" {
        let before_hashes = title.trim_end_matches('#');
        if before_hashes.is_empty() || before_hashes.ends_with([' ', '\t']) {
            title = before_hashes.trim_end_matches([' ', '\t']);
        }
    }
    if title.is_empty() {
        return None;
    }
    let start = inline.start_byte() + written.len() - written.trim_start_matches([' ', '\t']).len();
    Some(start..start + title.len())
}

fn named<'t>(node: Node<'t>, kind: &str) -> Option<Node<'t>> {
    node.named_children(&mut node.walk())
        .find(|child| child.kind() == kind)
}

// The block parser includes continuation prefixes from enclosing lists and quotes inside multiline spans.
fn content(node: Node<'_>, range: Range<usize>, source: &[u8]) -> Option<String> {
    let mut bytes = Vec::new();
    let mut position = range.start;
    let mut cursor = node.walk();
    loop {
        let current = cursor.node();
        if current.kind() == "block_continuation"
            && current.start_byte() >= position
            && current.end_byte() <= range.end
        {
            bytes.extend_from_slice(source.get(position..current.start_byte())?);
            position = current.end_byte();
        } else if current.end_byte() > range.start
            && current.start_byte() < range.end
            && cursor.goto_first_child()
        {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                bytes.extend_from_slice(source.get(position..range.end)?);
                return String::from_utf8(bytes)
                    .ok()
                    .map(|s| s.replace("\r\n", "\n"));
            }
        }
    }
}

fn code(node: Node<'_>, source: &[u8]) -> Option<String> {
    if node.kind() == "indented_code_block" {
        return Some(
            content(node, node.byte_range(), source)?
                .lines()
                .map(|line| {
                    line.strip_prefix("    ")
                        .or_else(|| line.strip_prefix('\t'))
                        .unwrap_or(line)
                })
                .collect::<Vec<_>>()
                .join("\n"),
        );
    }
    let Some(block) = named(node, "code_fence_content") else {
        return Some(String::new());
    };
    let mut value = content(node, block.byte_range(), source)?;
    if value.ends_with('\n') {
        value.pop();
    }
    Some(value)
}

fn paragraph_text(
    paragraph: Node<'_>,
    source: &[u8],
    marker: Option<&Range<usize>>,
) -> Option<String> {
    let inline = named(paragraph, "inline")?;
    let mut span = inline.byte_range();
    if let Some(marker) = marker
        && span.contains(&marker.start)
    {
        span.start = marker.end + 1;
    }
    Some(content(inline, span, source)?.trim().to_owned())
}

pub(super) fn written(tag: &str, node: Node<'_>, source: &[u8]) -> Option<(&'static str, String)> {
    match tag {
        "paragraph" => Some(("content", paragraph_text(node, source, None)?)),
        "item" | "checkbox" | "quote" => {
            let marker = if tag == "checkbox" {
                marker("item", node, source).map(|(_, range)| range)
            } else {
                None
            };
            let paragraphs: Vec<_> = node
                .named_children(&mut node.walk())
                .filter(|n| n.kind() == "paragraph")
                .filter_map(|n| paragraph_text(n, source, marker.as_ref()))
                .collect();
            if paragraphs.is_empty() {
                return None;
            }
            Some(("content", paragraphs.join("\n\n")))
        }
        "table" => {
            let header = named(node, "pipe_table_header")?;
            Some((
                "header",
                named(header, "pipe_table_cell")?
                    .utf8_text(source)
                    .ok()?
                    .trim()
                    .to_owned(),
            ))
        }
        "front_matter" => {
            let raw = node.utf8_text(source).ok()?;
            let (_, body) = raw.split_once('\n')?;
            let (text, _) = body
                .trim_end_matches(['\r', '\n'])
                .rsplit_once('\n')
                .unwrap_or(("", ""));
            Some(("content", text.trim_end_matches('\r').replace("\r\n", "\n")))
        }
        "code" => Some(("code", code(node, source)?)),
        _ => None,
    }
}

#[cfg(test)]
mod written_tests {
    use tree_sitter::Parser;
    #[test]
    fn content_is_projected_on_its_outline_owner() -> Result<(), Box<dyn std::error::Error>> {
        use crate::Component;
        use ardent_format_guest::tags::Guest;
        for (source, tag, name, expected) in [
            ("- [ ] Hello\n", "checkbox", "content", "Hello"),
            ("- Hello\n", "item", "content", "Hello"),
            ("> Line\n> second\n", "quote", "content", "Line\nsecond"),
            ("> One\n>\n> Two\n", "quote", "content", "One\n\nTwo"),
            ("- [x]\n  later\n", "checkbox", "content", "later"),
            ("> Hello\n", "quote", "content", "Hello"),
            ("Hello\n", "paragraph", "content", "Hello"),
            ("| Hello |\n| --- |\n", "table", "header", "Hello"),
            (
                "> ```\r\n> if ok {\r\n>     return;\r\n> }\r\n> ```\r\n",
                "code",
                "code",
                "if ok {\n    return;\n}",
            ),
            (
                "---\nx: y\nz: v\n---\n",
                "front_matter",
                "content",
                "x: y\nz: v",
            ),
        ] {
            let mut parser = Parser::new();
            parser.set_language(&tree_sitter_md::LANGUAGE.into())?;
            let tree = parser.parse(source, None).ok_or("no tree")?;
            let groups = Component::values(source.as_bytes().to_owned())?;
            let owner = if name == "content" {
                "system.node"
            } else {
                tag
            };
            assert!(
                groups.iter().filter(|g| g.tag == tag).flat_map(|g| &g.fields).any(|f| {
                    f.owner == owner && f.name == name
                        && matches!(&f.data, ardent_format_guest::tags::Value::Text(text) if text == expected)
                }),
                "{source:?} {groups:?} {}", tree.root_node().to_sexp()
            );
        }
        Ok(())
    }
}
