use ardent_format_guest::{
    self as guest,
    rename_shorthands::{Adjustment, Contraction, Guest, Reference, Span},
};
use tree_sitter::Node;

use super::Component;

#[derive(Clone, Copy)]
enum RenameTarget {
    Field,
    Value,
}

impl Guest for Component {
    fn discover(source: Vec<u8>, declaration_type: String, new_name: String) -> Vec<Reference> {
        let target = match declaration_type.as_str() {
            "field" => RenameTarget::Field,
            "parameter" | "const" | "static" | "fn" | "generic" | "struct" | "variant" => {
                RenameTarget::Value
            }
            _ => return Vec::new(),
        };
        let Ok(tree) = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), &source) else {
            return Vec::new();
        };
        let mut references = Vec::new();
        guest::highlighting::visit(&tree, |node| {
            let item = match node.kind() {
                "shorthand_field_initializer" => node
                    .named_children(&mut node.walk())
                    .find(|child| child.kind() == "identifier")
                    .map(|name| (name, expand(target, name, name))),
                "field_pattern" if node.child_by_field_name("pattern").is_none() => node
                    .child_by_field_name("name")
                    .filter(|_| matches!(target, RenameTarget::Field))
                    .map(|name| (name, expand(target, node, name))),
                "field_pattern" | "field_initializer" => {
                    contract(node, target, &source, new_name.as_bytes())
                }
                _ => None,
            };
            if let Some((name, edit)) = item {
                references.push(Reference {
                    name: span(name),
                    edit,
                });
            }
            true
        });
        references
    }
}

fn span(node: Node<'_>) -> Span {
    Span {
        start: node.start_byte() as u32,
        end: node.end_byte() as u32,
    }
}

fn expand(target: RenameTarget, pattern: Node<'_>, name: Node<'_>) -> Adjustment {
    match target {
        RenameTarget::Field => Adjustment::InsertField(pattern.start_byte() as u32),
        RenameTarget::Value => Adjustment::InsertValue(name.end_byte() as u32),
    }
}

fn contract<'a>(
    node: Node<'a>,
    target: RenameTarget,
    source: &[u8],
    new_name: &[u8],
) -> Option<(Node<'a>, Adjustment)> {
    let (field, value) = match node.kind() {
        "field_pattern" if matches!(target, RenameTarget::Field) => (
            node.child_by_field_name("name")?,
            node.child_by_field_name("pattern")?,
        ),
        "field_initializer" => (
            node.child_by_field_name("field")?,
            node.child_by_field_name("value")?,
        ),
        _ => return None,
    };
    let mut binding = value;
    while matches!(binding.kind(), "ref_pattern" | "mut_pattern") {
        binding = binding
            .named_children(&mut binding.walk())
            .find(|n| !n.is_extra() && n.kind() != "mutable_specifier")?;
    }
    if binding.kind() != "identifier" {
        return None;
    }
    let (name, retained, start, end) = match target {
        RenameTarget::Field => (field, binding, field.start_byte(), value.start_byte()),
        RenameTarget::Value => (binding, field, field.end_byte(), value.end_byte()),
    };
    if source.get(retained.byte_range())? != new_name {
        return None;
    }
    Some((
        name,
        Adjustment::Remove(Contraction {
            erase: Span {
                start: start as u32,
                end: end as u32,
            },
            retained_name: span(retained),
        }),
    ))
}
