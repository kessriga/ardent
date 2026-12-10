use std::ops::Range;

use ardent_format_guest::property_actions::{Grant, Guest, PropertyEdit, Replacement};
use syn::parse::Parser;
use syn::punctuated::Punctuated;
use syn::{Lifetime, Receiver, Token, Type, TypeParamBound, Visibility};
use tree_sitter::Node;

use super::{Component, ENGINE, actions, parameters, properties};

impl ardent_format_guest::boolean_markers::Guest for Component {
    fn markers() -> Vec<ardent_format_guest::boolean_markers::Marker> {
        use ardent_format_guest::boolean_markers::Marker;
        vec![Marker {
            owner: "parameter".into(),
            property: "binding-mutable".into(),
            token: "mut".into(),
        }]
    }
}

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
                                if edit.property.starts_with("system.") {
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
            ("body", "system.node.content"),
            ("fn", "return-type"),
            ("parameter", "declared-type"),
            ("field", "declared-type"),
            ("static", "declared-type"),
            ("const", "declared-type"),
            ("type", "declared-type"),
            ("generic", "declared-type"),
            ("generic", "bound"),
            ("parameter", "binding-mutable"),
            ("receiver", "receiver-form"),
        ]
        .into_iter()
        .map(|(owner, property)| Grant {
            owner: owner.into(),
            property: property.into(),
        })
        .collect()
    }

    fn creation_constraint(child_type: String, argument: String) -> Option<String> {
        actions::constraint(&child_type, &argument).map(String::from)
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
        if property == "system.node.content" {
            return Ok(Replacement {
                start: edit.start,
                end: edit.end,
                bytes: value.into_bytes(),
            });
        }
        if value.is_empty() || value.trim() != value {
            return Err(edit.constraint);
        }
        let insert = edit.start == edit.end;
        if property == "binding-mutable" {
            let bytes = match value.as_str() {
                "true" if insert => b"mut ".to_vec(),
                "true" => source[edit.start as usize..edit.end as usize].to_vec(),
                "false" => Vec::new(),
                _ => return Err(edit.constraint),
            };
            return Ok(Replacement {
                start: edit.start,
                end: edit.end,
                bytes,
            });
        }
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
            "system.root.name" => {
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
            "bound" => {
                let lifetime = edit.constraint == LIFETIME_BOUNDS;
                let valid = if lifetime {
                    Punctuated::<Lifetime, Token![+]>::parse_separated_nonempty
                        .parse_str(&value)
                        .is_ok()
                } else {
                    Punctuated::<TypeParamBound, Token![+]>::parse_separated_nonempty
                        .parse_str(&value)
                        .is_ok()
                };
                if !valid {
                    return Err(edit.constraint);
                }
                if insert { format!(": {value}") } else { value }
            }
            "receiver-form" if syn::parse_str::<Receiver>(&value).is_ok() => value,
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
    if kind == "body" {
        let range = super::content_edits::body_interior(node)?;
        return Some(
            property_edit(
                "rust.body",
                "system.node.content",
                range,
                "Rust block contents",
            )
            .map(|edit| vec![edit]),
        );
    }
    let visibility = properties::visibility_range(kind, node);
    let name = properties::name(kind, node).filter(|name| {
        source.get(name.byte_range()) != Some(b"_")
            && matches!(
                name.kind(),
                "identifier" | "type_identifier" | "field_identifier" | "lifetime"
            )
    });
    if !matches!(kind, "fn" | "parameter" | "field" | "generic")
        && visibility.is_none()
        && name.is_none()
    {
        return None;
    }
    Some(item_edits(kind, node, visibility, name, source))
}

fn item_edits(
    kind: &str,
    node: Node<'_>,
    visibility: Option<Range<usize>>,
    name: Option<Node<'_>>,
    source: &[u8],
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
    if let Some(ty) = properties::declared_type(kind, node) {
        edits.push(property_edit(
            &format!("rust.{kind}"),
            "declared-type",
            ty.byte_range(),
            "One Rust type, such as u32 or Result<u32, E>",
        )?);
    }
    if kind == "generic"
        && let Some(range) = properties::bound_range(node)
    {
        let constraint = if node.kind() == "lifetime_parameter" {
            LIFETIME_BOUNDS
        } else {
            "One or more Rust type bounds separated by +"
        };
        edits.push(property_edit("rust.generic", "bound", range, constraint)?);
    }
    if kind == "parameter" {
        if parameters::is_receiver(node) {
            edits.push(property_edit(
                "rust.receiver",
                "receiver-form",
                node.byte_range(),
                "One Rust receiver, such as self, &mut self or self: Box<Self>",
            )?);
        } else if let Some((_, range)) = parameters::binding_mutability(node, source) {
            edits.push(property_edit(
                "rust.parameter",
                "binding-mutable",
                range,
                "true or false",
            )?);
        }
    }
    if let Some(name) = name {
        let constraint = match (kind, name.kind()) {
            (_, "lifetime") => "One Rust lifetime parameter, such as 'a",
            ("parameter", _) => "One Rust parameter identifier",
            _ => "One Rust identifier",
        };
        edits.push(property_edit(
            &format!("rust.{kind}"),
            "system.root.name",
            name.byte_range(),
            constraint,
        )?);
    }
    Ok(edits)
}

const LIFETIME_BOUNDS: &str = "One or more Rust lifetimes separated by +";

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

    fn set_parameter(source: &str, key: &str, value: &str) -> Result<String, String> {
        use ardent_format_guest::editable_properties::Guest as _;
        let mut bytes = source.as_bytes().to_vec();
        let groups = Component::discover(bytes.clone())?;
        let mut matches = groups
            .iter()
            .filter(|group| group.properties.iter().any(|property| property == key));
        let owner = matches.next().ok_or("missing property")?.node;
        assert!(matches.next().is_none());
        let property = key.rsplit('.').next().ok_or("missing property name")?;
        let replacement = Component::prepare(bytes.clone(), owner, property.into(), value.into())?;
        bytes.splice(
            replacement.start as usize..replacement.end as usize,
            replacement.bytes,
        );
        String::from_utf8(bytes).map_err(|error| error.to_string())
    }

    #[test]
    fn declared_types_use_only_the_written_type_in_each_container() -> Result<(), String> {
        for (source, key) in [
            ("struct S { /* keep */ n: u32 }", "rust.field.declared-type"),
            ("enum E { V(#[keep] u32) }", "rust.field.declared-type"),
            ("static S: u32 = 1;", "rust.static.declared-type"),
            ("const C: u32 = 1;", "rust.const.declared-type"),
            ("type Alias = u32;", "rust.type.declared-type"),
            ("impl T for S { type A = u32; }", "rust.type.declared-type"),
            ("fn f<const N: u32>() {}", "rust.generic.declared-type"),
        ] {
            assert_eq!(
                set_parameter(source, key, "Option<u64>")?,
                source.replace("u32", "Option<u64>")
            );
            assert!(set_parameter(source, key, "u8, extra: i32").is_err());
        }
        Ok(())
    }

    #[test]
    fn generic_bound_edits_preserve_colons_spacing_and_defaults() -> Result<(), String> {
        let key = "rust.generic.bound";
        for (source, before, after, value) in [
            ("fn f<T:  Send + Sync>() {}", "Send + Sync", "Copy", "Copy"),
            ("fn f<T: /* keep */ Send>() {}", "Send", "Copy", "Copy"),
            ("fn f<T = usize>() {}", "T =", "T: Copy =", "Copy"),
            ("fn f<'a>() {}", "'a", "'a: 'static", "'static"),
            ("fn f<'b: 'static>() {}", "'static", "'a + 'c", "'a + 'c"),
        ] {
            assert_eq!(
                set_parameter(source, key, value)?,
                source.replacen(before, after, 1)
            );
        }
        assert!(set_parameter("fn f<'a>() {}", key, "Send").is_err());
        assert!(set_parameter("fn f<T>() {}", key, "Send, U: Clone").is_err());
        assert!(set_parameter("fn f<const N: usize>() {}", key, "Send").is_err());
        Ok(())
    }

    #[test]
    fn receiver_form_edits_only_the_written_receiver() -> Result<(), String> {
        let key = "rust.receiver.receiver-form";
        for (old, value) in [
            ("self", "mut self"),
            ("&self", "&'a mut self"),
            ("&'a /* read */ mut self", "self: Box<Self>"),
            ("mut self: Box<Self>", "&self"),
            ("self: Box<Self>", "self /* keep */ : Pin<&mut Self>"),
        ] {
            let source =
                format!("impl A {{ fn f<'a>(#[attr] {old} /* trailing */, extra: usize) {{}} }}");
            assert_eq!(
                set_parameter(&source, key, value)?,
                source.replacen(old, value, 1)
            );
        }
        let source = "trait A { fn f(self); }";
        for invalid in [
            "x: Box<Self>",
            "self, extra: usize",
            "self) {} fn injected(self",
            "&mut",
        ] {
            assert!(set_parameter(source, key, invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn toggling_binding_mutability_preserves_comments_and_patterns() -> Result<(), String> {
        let key = "rust.parameter.binding-mutable";
        for (original, value, expected) in [
            ("x: u8", "true", "mut x: u8"),
            ("mut x: u8", "false", "x: u8"),
            ("mut /* keep */ x: u8", "false", "/* keep */ x: u8"),
            ("mut/* keep */x: u8", "true", "mut/* keep */x: u8"),
            ("mut	 x: u8", "false", "	 x: u8"),
            ("#[keep] x: u8", "false", "#[keep] x: u8"),
        ] {
            let source = format!("fn f({original}) {{}}");
            assert_eq!(
                set_parameter(&source, key, value)?,
                format!("fn f({expected}) {{}}")
            );
        }
        let patterns = "fn f(&mut self, self_: u8, (a, b): (u8, u8), ref mut c: u8, _: u8) {}";
        assert_eq!(
            set_parameter(patterns, key, "true")?,
            patterns.replace("self_:", "mut self_:")
        );
        assert!(set_parameter(patterns, key, "yes").is_err());
        Ok(())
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
