use std::ops::Range;

use tree_sitter::Node;

pub(super) fn is_receiver(node: Node<'_>) -> bool {
    node.kind() == "self_parameter"
        || (node.kind() == "parameter"
            && node
                .child_by_field_name("pattern")
                .is_some_and(|pattern| pattern.kind() == "self"))
}

pub(super) fn binding_mutability(node: Node<'_>, source: &[u8]) -> Option<(bool, Range<usize>)> {
    if !matches!(node.kind(), "parameter" | "variadic_parameter") {
        return None;
    }
    let pattern = node.child_by_field_name("pattern")?;
    if pattern.kind() != "identifier" {
        return None;
    }
    let modifier = node
        .named_children(&mut node.walk())
        .find(|child| child.kind() == "mutable_specifier");
    if let Some(modifier) = modifier {
        let end = modifier.end_byte();
        let trailing_space = usize::from(source.get(end) == Some(&b' '));
        Some((true, modifier.start_byte()..end + trailing_space))
    } else {
        Some((false, pattern.start_byte()..pattern.start_byte()))
    }
}
