use std::ops::Range;

use ardent_format_guest::property_actions::{Grant, Guest, PropertyEdit, Replacement};
use syn::{Lifetime, Type, Visibility};
use tree_sitter::Node;

use super::{Component, ENGINE, actions, properties};

impl ardent_format_guest::editable_properties::Guest for Component {
    fn discover(
        source: Vec<u8>,
    ) -> Result<Vec<ardent_format_guest::editable_properties::Group>, String> {
        use ardent_format_guest::editable_properties::Group;
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .collect(&source, |node, kind, syntax, _| {
                    edits_for_node(kind, syntax, &source).map(|result| {
                        let edits = result?;
                        let properties = edits
                            .into_iter()
                            .map(|edit| {
                                if edit.property == "root.name" {
                                    edit.property
                                } else {
                                    format!("{}.{}", edit.target_type, edit.property)
                                }
                            })
                            .collect();
                        Ok(Group { node, properties })
                    })
                })
                .map_err(|error| error.to_string())?
                .into_iter()
                .collect()
        })
    }
}

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        [
            ("vis-item", "visibility"),
            ("fn", "return-type"),
            ("parameter", "declared-type"),
        ]
        .into_iter()
        .map(|(owner, property)| Grant {
            owner: owner.into(),
            property: property.into(),
        })
        .collect()
    }

    fn creation_constraint(child_type: String, argument: String) -> Option<String> {
        (child_type == "rust.fn" && argument == "name")
            .then(|| "One Rust identifier whose value name is available in this block".to_owned())
    }

    fn edits(source: Vec<u8>, owner: u32) -> Result<Vec<PropertyEdit>, String> {
        edits(&source, owner)
    }

    fn prepare(
        source: Vec<u8>,
        owner: u32,
        property: String,
        value: String,
    ) -> Result<Replacement, String> {
        let edit = edits(&source, owner)?
            .into_iter()
            .find(|edit| edit.property == property)
            .ok_or("property is not editable on this declaration")?;
        if value.is_empty() || value.trim() != value {
            return Err(edit.constraint);
        }
        let insert = edit.start == edit.end;
        let mut text = match property.as_str() {
            "visibility"
                if syn::parse_str::<Visibility>(&value).is_ok_and(|v| {
                    matches!(v, Visibility::Public(_) | Visibility::Restricted(_))
                }) =>
            {
                value
            }
            "return-type" if syn::parse_str::<Type>(&value).is_ok() => {
                if insert {
                    format!(" -> {value}")
                } else {
                    value
                }
            }
            "root.name" => {
                let valid = if source.get(edit.start as usize) == Some(&b'\'') {
                    value.strip_prefix('\'').is_some_and(|spelling| {
                        actions::valid_identifier(spelling)
                            && syn::parse_str::<Lifetime>(&value).is_ok()
                    })
                } else {
                    actions::valid_identifier(&value)
                };
                if !valid {
                    return Err(edit.constraint);
                }
                value
            }
            "declared-type" if syn::parse_str::<Type>(&value).is_ok() => value,
            _ => return Err(edit.constraint),
        };
        // Keep compact signatures when the replacement still separates itself from the next keyword.
        let ends_in_word = text.ends_with(|ch: char| ch == '_' || !ch.is_ascii_punctuation());
        let next = source.get(edit.end as usize);
        if (property == "visibility" && insert)
            || (insert || ends_in_word)
                && next.is_some_and(|byte| {
                    byte.is_ascii_alphanumeric() || *byte == b'_' || !byte.is_ascii()
                })
        {
            text.push(' ');
        }
        Ok(Replacement {
            start: edit.start,
            end: edit.end,
            bytes: text.into_bytes(),
        })
    }
}

fn edits(source: &[u8], owner: u32) -> Result<Vec<PropertyEdit>, String> {
    ENGINE.with(|engine| {
        let mut found = engine
            .as_ref()
            .map_err(ToString::to_string)?
            .collect(source, |index, kind, syntax, _| {
                (owner == index)
                    .then(|| edits_for_node(kind, syntax, source))
                    .flatten()
            })
            .map_err(|error| error.to_string())?;
        found.pop().unwrap_or_else(|| Ok(Vec::new()))
    })
}

fn edits_for_node(
    kind: &str,
    node: Node<'_>,
    source: &[u8],
) -> Option<Result<Vec<PropertyEdit>, String>> {
    let visibility = properties::visibility_range(kind, node);
    let name = properties::name(kind, node).filter(|name| {
        source.get(name.byte_range()) != Some(b"_")
            && matches!(
                name.kind(),
                "identifier" | "type_identifier" | "field_identifier" | "lifetime"
            )
    });
    if !matches!(kind, "fn" | "parameter") && visibility.is_none() && name.is_none() {
        return None;
    }
    Some(item_edits(kind, node, visibility, name))
}

fn item_edits(
    kind: &str,
    node: Node<'_>,
    visibility: Option<Range<usize>>,
    name: Option<Node<'_>>,
) -> Result<Vec<PropertyEdit>, String> {
    let mut edits = Vec::new();
    if let Some(range) = visibility {
        edits.push(property_edit(
            "rust.vis-item",
            "visibility",
            range,
            "One written Rust visibility modifier, such as pub or pub(crate)",
        )?);
    }
    if kind == "fn"
        && let Some(parameters) = node.child_by_field_name("parameters")
    {
        let end = parameters.end_byte();
        let range = node
            .child_by_field_name("return_type")
            .map_or(end..end, |ty| ty.byte_range());
        edits.push(property_edit(
            "rust.fn",
            "return-type",
            range,
            "One Rust type, such as u32 or Result<u32, E>",
        )?);
    }
    if kind == "parameter"
        && let Some(ty) = properties::declared_type(kind, node)
    {
        edits.push(property_edit(
            "rust.parameter",
            "declared-type",
            ty.byte_range(),
            "One Rust type, such as u32 or Result<u32, E>",
        )?);
    }
    if let Some(name) = name {
        let constraint = match (kind, name.kind()) {
            (_, "lifetime") => "One Rust lifetime parameter, such as 'a",
            ("parameter", _) => "One Rust parameter identifier",
            _ => "One Rust identifier",
        };
        edits.push(property_edit(
            &format!("rust.{kind}"),
            "root.name",
            name.byte_range(),
            constraint,
        )?);
    }
    Ok(edits)
}

fn property_edit(
    target_type: &str,
    property: &str,
    range: Range<usize>,
    constraint: &str,
) -> Result<PropertyEdit, String> {
    Ok(PropertyEdit {
        target_type: target_type.into(),
        property: property.into(),
        start: u32::try_from(range.start).map_err(|_| "source exceeds offset limit")?,
        end: u32::try_from(range.end).map_err(|_| "source exceeds offset limit")?,
        constraint: constraint.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(source: &str, property: &str, value: &str) -> Result<String, String> {
        let mut bytes = source.as_bytes().to_vec();
        let edit = Component::prepare(bytes.clone(), 0, property.into(), value.into())?;
        bytes.splice(edit.start as usize..edit.end as usize, edit.bytes);
        String::from_utf8(bytes).map_err(|error| error.to_string())
    }

    #[test]
    fn preserves_compact_signatures_when_the_value_ends_in_a_delimiter() -> Result<(), String> {
        let source = "pub(crate)fn f<T>()->(u8)where T: Copy {0}";
        assert_eq!(set(source, "visibility", "pub(crate)")?, source);
        assert_eq!(set(source, "return-type", "(u8)")?, source);
        assert_eq!(
            set(source, "visibility", "pub(super)")?,
            "pub(super)fn f<T>()->(u8)where T: Copy {0}"
        );
        assert_eq!(
            set(source, "return-type", "Vec<T>")?,
            "pub(crate)fn f<T>()->Vec<T>where T: Copy {0}"
        );
        Ok(())
    }

    #[test]
    fn writes_only_the_requested_signature_part() -> Result<(), String> {
        let source = "#[inline]\nasync fn reset<T>() /* keep */ where T: Copy {}";
        let visible = set(source, "visibility", "pub")?;
        let visible = set(&visible, "visibility", "pub(crate)")?;
        let typed = set(&visible, "return-type", "u32")?;
        assert_eq!(
            set("fn f<T>()where T: Copy {}", "return-type", "u32")?,
            "fn f<T>() -> u32 where T: Copy {}"
        );
        assert_eq!(
            set(&typed, "return-type", "Result<T, E>")?,
            "#[inline]\npub(crate) async fn reset<T>() -> Result<T, E> /* keep */ where T: Copy {}"
        );
        assert!(set(source, "return-type", "u32 {} fn other() -> u32").is_err());
        assert!(set(source, "visibility", "pub unsafe").is_err());
        Ok(())
    }
}
