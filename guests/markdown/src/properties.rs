use ardent_format_guest::properties::{self, Property};
use tree_sitter::Node;

pub(super) fn read(kind: &str, node: Node<'_>, source: &[u8]) -> Vec<Property> {
    checked(kind, node, source)
        .into_iter()
        .map(|value| properties::inline("checked", if value { "true" } else { "false" }))
        .collect()
}

pub(super) fn checked(kind: &str, node: Node<'_>, source: &[u8]) -> Option<bool> {
    if kind != "item" {
        return None;
    }
    let mut cursor = node.walk();
    let first_block = node
        .named_children(&mut cursor)
        .skip(1) // The list marker precedes the item's blocks.
        .find(|child| child.kind() != "block_continuation");
    first_block.and_then(|child| match child.kind() {
        "task_list_marker_checked" => Some(true),
        "task_list_marker_unchecked" => Some(false),
        "paragraph" => paragraph_checkbox(child, source),
        _ => None,
    })
}

// The block grammar leaves a task marker in the paragraph when its text starts on the next line.
fn paragraph_checkbox(paragraph: Node<'_>, source: &[u8]) -> Option<bool> {
    let text = paragraph.named_child(0)?.utf8_text(source).ok()?;
    let mut marker = text.trim_start_matches(' ').strip_prefix('[')?.chars();
    let checked = match marker.next()? {
        'x' | 'X' => true,
        space if space.is_whitespace() => false,
        _ => return None,
    };
    (marker.next()? == ']' && marker.next()?.is_whitespace()).then_some(checked)
}
