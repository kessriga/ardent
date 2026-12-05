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
