use std::ops::Range;

use ardent_format_guest::properties::{self, Property};
use tree_sitter::Node;

use super::parameters;

pub(super) fn read(kind: &str, node: Node<'_>, source: &[u8]) -> Vec<Property> {
    let mut result = Vec::new();
    if let Some(range) = visibility_range(kind, node)
        && !range.is_empty()
        && let Some(value) = source
            .get(range)
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
    {
        result.push(properties::inline("visibility", value));
    }

    if kind == "fn"
        && let Some(ty) = node.child_by_field_name("return_type")
        && let Ok(value) = ty.utf8_text(source)
    {
        result.push(properties::inline("return-type", value));
    }

    if let Some(value) = declared_type(kind, node).and_then(|ty| ty.utf8_text(source).ok()) {
        result.push(properties::inline("declared-type", value));
    }
    if kind == "parameter" {
        if parameters::is_receiver(node) {
            if let Ok(value) = node.utf8_text(source) {
                result.push(properties::inline("receiver-form", value));
            }
        } else if let Some((mutable, _)) = parameters::binding_mutability(node, source) {
            result.push(properties::inline(
                "binding-mutable",
                if mutable { "true" } else { "false" },
            ));
        }
    }
    if kind == "generic"
        && let Some(range) = bound_range(node)
        && !range.is_empty()
        && let Ok(value) = std::str::from_utf8(&source[range])
    {
        result.push(properties::inline("bound", value));
    }
    result
}

pub(super) fn bound_range(node: Node<'_>) -> Option<Range<usize>> {
    if !matches!(node.kind(), "type_parameter" | "lifetime_parameter") {
        return None;
    }
    if let Some(bounds) = node.child_by_field_name("bounds") {
        let mut cursor = bounds.walk();
        let mut terms = bounds.named_children(&mut cursor).filter(|n| !n.is_extra());
        let first = terms.next()?;
        let last = terms.last().unwrap_or(first);
        Some(first.start_byte()..last.end_byte())
    } else {
        let end = node.child_by_field_name("name")?.end_byte();
        Some(end..end)
    }
}

pub(super) fn name<'tree>(kind: &str, node: Node<'tree>) -> Option<Node<'tree>> {
    match kind {
        "parameter" if node.kind() == "self_parameter" => node
            .named_children(&mut node.walk())
            .find(|child| child.kind() == "self"),
        "parameter" => node.child_by_field_name("pattern"),
        "field" if node.kind() != "field_declaration" => None,
        "fn" | "mod" | "struct" | "union" | "enum" | "trait" | "field" | "static" | "const"
        | "type" | "variant" | "generic" | "macro" => node.child_by_field_name("name"),
        _ => None,
    }
}

pub(super) fn declared_type<'tree>(kind: &str, node: Node<'tree>) -> Option<Node<'tree>> {
    match kind {
        "generic" if node.kind() == "type_parameter" => node.child_by_field_name("default_type"),
        "field" if node.kind() != "field_declaration" => Some(node),
        "parameter"
            if !matches!(
                node.kind(),
                "parameter" | "self_parameter" | "variadic_parameter"
            ) =>
        {
            Some(node)
        }
        "static" | "const" | "field" | "type" | "parameter" | "generic" => {
            node.child_by_field_name("type")
        }
        _ => None,
    }
}

fn allows_associated_visibility(node: Node<'_>) -> bool {
    !node
        .parent()
        .and_then(|parent| parent.parent())
        .is_some_and(|owner| {
            owner.kind() == "trait_item"
                || (owner.kind() == "impl_item" && owner.child_by_field_name("trait").is_some())
        })
}

pub(super) fn visibility_range(kind: &str, node: Node<'_>) -> Option<Range<usize>> {
    let insertion = node.start_byte()..node.start_byte();
    let owner = node.parent().and_then(|parent| parent.parent());
    match kind {
        "field" => {
            if owner.is_some_and(|owner| owner.kind() == "enum_variant") {
                return None;
            }
            if node.kind() != "field_declaration" {
                return Some(
                    tuple_field_modifier(node).map_or(insertion, |modifier| modifier.byte_range()),
                );
            }
        }
        "fn" | "type" | "const" => {
            if !allows_associated_visibility(node) {
                return None;
            }
        }
        "mod" | "struct" | "union" | "enum" | "trait" | "static" => {}
        _ => return None,
    }
    Some(
        node.named_children(&mut node.walk())
            .find(|child| child.kind() == "visibility_modifier")
            .map_or(insertion, |modifier| modifier.byte_range()),
    )
}

pub(super) fn tuple_field_modifier(node: Node<'_>) -> Option<Node<'_>> {
    let mut previous = node.prev_sibling();
    while previous.is_some_and(|sibling| sibling.is_extra()) {
        previous = previous.and_then(|sibling| sibling.prev_sibling());
    }
    previous.filter(|sibling| sibling.kind() == "visibility_modifier")
}

pub(super) fn initialization_fields(
    kind: &str,
    node: Node<'_>,
    source: &[u8],
) -> Vec<ardent_format_guest::tags::Field> {
    use ardent_format_guest::tags::{self, Value};
    let mut fields = Vec::new();
    let mut add = |tag, name, value: Option<&str>| {
        if let Some(text) = value {
            fields.push(tags::field(tag, name, Value::Text(text.to_owned())));
        }
    };
    let field = |key| {
        node.child_by_field_name(key)
            .and_then(|n| n.utf8_text(source).ok())
    };
    match kind {
        "static" | "const" => add(kind, "initializer", field("value")),
        "impl" => {
            add("impl", "declared-type", field("type"));
            add("trait-impl", "trait", field("trait"));
        }
        "generic" | "where-predicate" => {
            let start = super::annotations::leading(kind, node).start;
            add(
                kind,
                "declaration",
                std::str::from_utf8(&source[start..node.end_byte()]).ok(),
            );
        }
        "extern" => {
            let abi = node
                .named_children(&mut node.walk())
                .find(|n| n.kind() == "extern_modifier")
                .and_then(|n| n.named_child(0))
                .and_then(|n| n.utf8_text(source).ok())
                .map(|s| s.trim_matches('"'))
                .unwrap_or("C");
            add(kind, "abi", Some(abi));
        }
        "attribute" => add(
            kind,
            "meta",
            node.named_children(&mut node.walk())
                .find(|n| n.kind() == "attribute")
                .and_then(|n| n.utf8_text(source).ok()),
        ),
        "body" => {
            let text = super::content_edits::body_interior(node)
                .and_then(|range| std::str::from_utf8(source.get(range)?).ok())
                .map(|body| {
                    let code = body.trim();
                    if code.contains('\n') {
                        let layout = &body[..body.len() - body.trim_start().len()];
                        let start = layout.rfind('\n').map_or(layout.len(), |i| i + 1);
                        &body[start..body.trim_end().len()]
                    } else {
                        code
                    }
                });
            add("system.node", "content", text);
        }
        "doc-comment" => add(
            "system.node",
            "content",
            Some(field("doc").unwrap_or_default().trim()),
        ),
        _ => {}
    }
    fields
}
