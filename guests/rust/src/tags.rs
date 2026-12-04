use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, properties};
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
        let mut declarations = vec![tags::declaration("vis-item", &[visibility])];
        for (kind, members) in [
            ("fn", &[("return-type", ValueType::Text, true)][..]),
            ("mod", &[]),
            ("struct", &[]),
            ("union", &[]),
            ("enum", &[]),
            ("trait", &[]),
            ("field", &[ty]),
            ("static", &[ty]),
            ("const", &[ty]),
            ("type", &[ty]),
        ] {
            let mut item = tags::declaration(kind, members);
            item.tags = vec!["vis-item".into()];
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
            "body",
        ] {
            declarations.push(tags::declaration(kind, &[]));
        }
        for name in ["inherent-impl", "trait-impl"] {
            declarations.push(Declaration {
                name: name.into(),
                tags: vec!["impl".into()],
                members: Vec::new(),
            });
        }
        declarations.extend([
            tags::declaration("parameter", &[ty]),
            tags::declaration("generic", &[ty, bound]),
        ]);
        declarations
    }

    fn values(source: Vec<u8>) -> Result<Vec<Group>, String> {
        ENGINE.with(|engine| {
            let engine = engine.as_ref().map_err(ToString::to_string)?;
            engine
                .collect(&source, |index, kind, syntax, _| {
                    let values = properties::read(kind, syntax, &source);
                    let name = match kind {
                        "parameter" => syntax.child_by_field_name("pattern"),
                        "fn" | "mod" | "struct" | "union" | "enum" | "trait" | "field"
                        | "static" | "const" | "type" | "variant" | "generic" | "macro" => {
                            syntax.child_by_field_name("name")
                        }
                        _ => None,
                    }
                    .and_then(|node| node.utf8_text(&source).ok());
                    if values.is_empty() && name.is_none() && kind != "impl" {
                        return None;
                    }
                    let fields = values
                        .into_iter()
                        .map(|p| {
                            let declaring_tag = if p.name == "visibility" {
                                "vis-item"
                            } else {
                                kind
                            };
                            tags::field(declaring_tag, &p.name, Value::Text(p.value))
                        })
                        .chain(
                            name.map(|name| tags::field("root", "name", Value::Text(name.into()))),
                        )
                        .collect();
                    Some(Group {
                        node: index,
                        tag: if kind == "impl" {
                            impl_type(syntax)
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
                    "bound" => "The bounds written on the generic parameter.",
                    _ => continue,
                };
                descriptions.push(description(&tag.name, Some(&member.name), text));
            }
        }
        descriptions
    }
}
