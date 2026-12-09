use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, parameters, properties};
use tree_sitter::Node;

pub(super) fn impl_type(node: Node<'_>) -> &'static str {
    if node.child_by_field_name("trait").is_some() {
        "trait-impl"
    } else {
        "inherent-impl"
    }
}

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        let visibility = ("visibility", ValueType::Text, true);
        let ty = ("declared-type", ValueType::Text, true);
        let bound = ("bound", ValueType::Text, true);
        let initializer = ("initializer", ValueType::Text, false);
        let mut declarations = vec![tags::mixin("vis-item", &[visibility])];
        for (kind, members) in [
            ("fn", &[("return-type", ValueType::Text, true)][..]),
            ("mod", &[]),
            ("struct", &[]),
            ("union", &[]),
            ("enum", &[]),
            ("trait", &[]),
            ("field", &[ty]),
            ("static", &[ty, initializer]),
            ("const", &[ty, initializer]),
            ("type", &[ty]),
        ] {
            let mut item = tags::declaration(kind, members);
            item.tags.push("vis-item".into());
            declarations.push(item);
        }
        for kind in [
            "impl",
            "macro",
            "extern",
            "variant",
            "generic-params",
            "params",
            "where",
            "where-predicate",
            "attribute",
            "doc-comment",
            "body",
        ] {
            let member = match kind {
                "impl" => Some("declared-type"),
                "extern" => Some("abi"),
                "where-predicate" => Some("declaration"),
                "attribute" => Some("meta"),
                _ => None,
            };
            let members = member.map(|name| (name, ValueType::Text, false));
            declarations.push(tags::declaration(kind, members.as_slice()));
        }
        for (name, members) in [
            ("inherent-impl", &[][..]),
            ("trait-impl", &[("trait", ValueType::Text, false)][..]),
        ] {
            let mut item = tags::declaration(name, members);
            item.tags.push("impl".into());
            declarations.push(item);
        }
        declarations.extend([
            tags::declaration(
                "parameter",
                &[ty, ("binding-mutable", ValueType::Boolean, true)],
            ),
            tags::declaration(
                "generic",
                &[ty, bound, ("declaration", ValueType::Text, false)],
            ),
        ]);
        let mut receiver =
            tags::declaration("receiver", &[("receiver-form", ValueType::Text, true)]);
        receiver.tags.push("parameter".into());
        declarations.push(receiver);
        declarations
    }

    fn values(source: Vec<u8>) -> Result<Vec<Group>, String> {
        ENGINE.with(|engine| {
            let engine = engine.as_ref().map_err(ToString::to_string)?;
            engine
                .collect(&source, |index, kind, syntax, _| {
                    let values = properties::read(kind, syntax, &source);
                    let name = properties::name(kind, syntax)
                        .and_then(|node| node.utf8_text(&source).ok());
                    let written = properties::initialization_fields(kind, syntax, &source);
                    if values.is_empty() && written.is_empty() && name.is_none() && kind != "impl" {
                        return None;
                    }
                    let fields = values
                        .into_iter()
                        .map(|p| {
                            let declaring_tag = match p.name.as_str() {
                                "visibility" => "vis-item",
                                "receiver-form" => "receiver",
                                _ => kind,
                            };
                            let value = if p.name == "binding-mutable" {
                                Value::Boolean(p.value == "true")
                            } else {
                                Value::Text(p.value)
                            };
                            tags::field(declaring_tag, &p.name, value)
                        })
                        .chain(written)
                        .chain(name.map(|name| {
                            tags::field("system.root", "name", Value::Text(name.into()))
                        }))
                        .collect();
                    Some(Group {
                        node: index,
                        tag: if kind == "impl" {
                            impl_type(syntax)
                        } else if kind == "parameter" && parameters::is_receiver(syntax) {
                            "receiver"
                        } else {
                            kind
                        }
                        .into(),
                        fields,
                    })
                })
                .map_err(|error| error.to_string())
        })
    }
}

impl ardent_format_guest::tag_descriptions::Guest for Component {
    fn descriptions() -> Vec<ardent_format_guest::tag_descriptions::Description> {
        use ardent_format_guest::tag_descriptions::description;
        let mut descriptions: Vec<_> = [
            ("file", "A Rust source file."),
            (
                "vis-item",
                "A declaration that can carry a visibility modifier.",
            ),
            ("fn", "A function definition or signature."),
            ("mod", "A module declaration."),
            ("struct", "A structure declaration."),
            ("union", "A union declaration."),
            ("enum", "An enumeration declaration."),
            ("trait", "A trait declaration."),
            ("field", "A named or tuple field."),
            ("static", "A static item."),
            ("const", "A constant declaration."),
            ("type", "A type alias or associated type declaration."),
            ("impl", "An implementation for a type."),
            ("inherent-impl", "An inherent implementation for a type."),
            ("trait-impl", "An implementation of a trait for a type."),
            ("macro", "A macro definition."),
            ("extern", "An external block."),
            ("variant", "An enumeration variant."),
            ("parameter", "An input to a function."),
            ("receiver", "The self parameter of a method."),
            (
                "generic-params",
                "The generic parameter list of a function.",
            ),
            ("params", "The input parameter list of a function."),
            ("where", "The where clause of a function."),
            (
                "where-predicate",
                "A predicate in the where clause of a function.",
            ),
            (
                "attribute",
                "A Rust attribute on this declaration or scope.",
            ),
            (
                "doc-comment",
                "A Rust documentation comment on this declaration or scope.",
            ),
            ("body", "The body of a function."),
            ("generic", "A generic parameter of a function."),
        ]
        .into_iter()
        .map(|(tag, text)| description(tag, None, text))
        .collect();
        for tag in Self::declarations() {
            for member in tag.members {
                let text = match member.name.as_str() {
                    "visibility" => "The visibility modifier written on the declaration.",
                    "return-type" => "The return type written on the function.",
                    "declared-type" => "The type written in the source.",
                    "binding-mutable" => "Whether the parameter binding is declared mutable.",
                    "receiver-form" => "The receiver as written in the method signature.",
                    "initializer" => "The expression that supplies the initial value.",
                    "trait" => "The trait being implemented.",
                    "abi" => "The calling convention of the extern block.",
                    "declaration" => "The written declaration, including its bounds.",
                    "meta" => "The contents of the attribute brackets.",
                    "bound" => "The bounds written on the generic parameter.",
                    _ => continue,
                };
                descriptions.push(description(&tag.name, Some(&member.name), text));
            }
        }
        descriptions
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::scanner::Guest as Scanner;

    #[test]
    fn written_bodies_supply_the_code_between_their_braces() -> Result<(), String> {
        let source = b"trait T { fn absent(); fn empty() {} fn one() { 42 } fn two() { \r\n    first();\r\n\r\n    second();\r\n} }";
        let groups = Component::values(source.to_vec())?;
        let mut bodies = Vec::new();
        for group in &groups {
            for field in &group.fields {
                if field.owner == "system.node" && field.name == "content" {
                    assert_eq!(group.tag, "body");
                    let Value::Text(text) = &field.data else {
                        return Err("expected body text".into());
                    };
                    bodies.push(text.as_str());
                }
            }
        }
        assert_eq!(bodies, ["", "42", "    first();\r\n\r\n    second();"]);
        Ok(())
    }

    #[test]
    fn prototypes_cover_implicit_parts_and_preserve_local_contributors() -> Result<(), String> {
        let declarations = Component::declarations();
        let scanned = <Component as Scanner>::scan(b"impl S { fn run(&self) {} }".to_vec())
            .map_err(|error| format!("{error:?}"))?;
        for node in scanned {
            assert!(
                declarations
                    .iter()
                    .any(|d| d.name == node.kind && d.tags.iter().any(|t| t == "#system.node")),
                "{}",
                node.kind
            );
        }
        for d in &declarations {
            let prototype = if d.name == "vis-item" {
                "#system.tag"
            } else {
                "#system.node"
            };
            assert_eq!(
                d.tags
                    .iter()
                    .filter(|t| t.starts_with('#'))
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
                [prototype]
            );
        }
        for (name, contributor) in [
            ("fn", "vis-item"),
            ("receiver", "parameter"),
            ("inherent-impl", "impl"),
            ("trait-impl", "impl"),
        ] {
            assert!(
                declarations
                    .iter()
                    .any(|d| d.name == name && d.tags.iter().any(|t| t == contributor))
            );
        }
        Ok(())
    }
}
