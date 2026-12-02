use std::ops::Range;

use ardent_format_guest::property_actions::{Grant, Guest, PropertyEdit, Replacement};
use syn::{Type, Visibility};
use tree_sitter::Node;

use super::{Component, ENGINE, properties};

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        [("fn", "visibility"), ("return", "declared-type")]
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
        let text = match property.as_str() {
            "visibility"
                if syn::parse_str::<Visibility>(&value).is_ok_and(|v| {
                    matches!(v, Visibility::Public(_) | Visibility::Restricted(_))
                }) =>
            {
                if insert {
                    format!("{value} ")
                } else {
                    value
                }
            }
            "declared-type" if syn::parse_str::<Type>(&value).is_ok() => {
                if insert {
                    if source[edit.end as usize..].starts_with(b"where") {
                        format!(" -> {value} ")
                    } else {
                        format!(" -> {value}")
                    }
                } else {
                    value
                }
            }
            _ => return Err(edit.constraint),
        };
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
                (owner == index && kind == "fn").then(|| function_edits(syntax))
            })
            .map_err(|error| error.to_string())?;
        found.pop().unwrap_or_else(|| Ok(Vec::new()))
    })
}

fn function_edits(function: Node<'_>) -> Result<Vec<PropertyEdit>, String> {
    let mut edits = Vec::new();
    if properties::function_allows_visibility(function) {
        let start = function.start_byte();
        let range = function
            .named_children(&mut function.walk())
            .find(|node| node.kind() == "visibility_modifier")
            .map_or(start..start, |modifier| modifier.byte_range());
        edits.push(property_edit(
            "rust.fn",
            "visibility",
            range,
            "One written Rust visibility modifier, such as pub or pub(crate)",
        )?);
    }
    if let Some(parameters) = function.child_by_field_name("parameters") {
        let end = parameters.end_byte();
        let range = function
            .child_by_field_name("return_type")
            .map_or(end..end, |ty| ty.byte_range());
        edits.push(property_edit(
            "rust.return",
            "declared-type",
            range,
            "One Rust type, such as u32 or Result<u32, E>",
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
    fn writes_only_the_requested_signature_part() -> Result<(), String> {
        let source = "#[inline]\nasync fn reset<T>() /* keep */ where T: Copy {}";
        let visible = set(source, "visibility", "pub")?;
        let visible = set(&visible, "visibility", "pub(crate)")?;
        let typed = set(&visible, "declared-type", "u32")?;
        assert_eq!(
            set("fn f<T>()where T: Copy {}", "declared-type", "u32")?,
            "fn f<T>() -> u32 where T: Copy {}"
        );
        assert_eq!(
            set(&typed, "declared-type", "Result<T, E>")?,
            "#[inline]\npub(crate) async fn reset<T>() -> Result<T, E> /* keep */ where T: Copy {}"
        );
        assert!(set(source, "declared-type", "u32 {} fn other() -> u32").is_err());
        assert!(set(source, "visibility", "pub unsafe").is_err());
        Ok(())
    }
}
