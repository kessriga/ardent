use ardent_format_guest::{
    editable_properties,
    property_actions::{Grant, Guest, PropertyEdit, Replacement},
};
use tree_sitter::Node;

use super::{Component, ENGINE, actions, properties};

impl editable_properties::Guest for Component {
    fn discover(source: Vec<u8>) -> Result<Vec<editable_properties::Group>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .collect(&source, |node, kind, syntax, _| {
                    let edit = edit(kind, syntax, &source)?;
                    let key = if edit.property == "system.root.name" {
                        edit.property
                    } else {
                        format!("{}.{}", edit.target_type, edit.property)
                    };
                    Some(editable_properties::Group {
                        node,
                        properties: vec![key],
                    })
                })
                .map_err(|error| error.to_string())
        })
    }
}

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        vec![Grant {
            owner: "checkbox".into(),
            property: "checked".into(),
        }]
    }

    fn creation_constraint(child_type: String, argument: String) -> Option<String> {
        actions::argument(&child_type)
            .filter(|(name, _)| *name == argument)
            .map(|_| actions::constraint(&child_type).into())
    }

    fn edits(source: Vec<u8>, owner: u32) -> Result<Vec<PropertyEdit>, String> {
        Ok(find(&source, owner)?.into_iter().collect())
    }

    fn prepare(
        source: Vec<u8>,
        owner: u32,
        property: String,
        value: String,
    ) -> Result<Replacement, String> {
        let edit = find(&source, owner)?
            .filter(|edit| edit.property == property)
            .ok_or("property is not editable on this Markdown node")?;
        let old = &source[edit.start as usize..edit.end as usize];
        let bytes = match property.as_str() {
            "checked" => {
                let checked = matches!(old, b"x" | b"X");
                let requested = value.parse::<bool>().map_err(|_| edit.constraint.clone())?;
                if checked == requested {
                    old.to_vec()
                } else {
                    vec![if requested { b'x' } else { b' ' }]
                }
            }
            "system.root.name" if actions::single_line(&value) => {
                let mut candidate = source;
                let start = edit.start as usize;
                let end = start + value.len();
                candidate.splice(start..edit.end as usize, value.bytes());
                if !find(&candidate, owner)?.is_some_and(|next| {
                    next.property == "system.root.name"
                        && next.start == edit.start
                        && next.end as usize == end
                }) {
                    return Err("text does not preserve the heading title".into());
                }
                value.into_bytes()
            }
            _ => return Err(edit.constraint),
        };
        Ok(Replacement {
            start: edit.start,
            end: edit.end,
            bytes,
        })
    }
}

fn find(source: &[u8], owner: u32) -> Result<Option<PropertyEdit>, String> {
    ENGINE.with(|engine| {
        engine
            .as_ref()
            .map_err(ToString::to_string)?
            .with_target(source, Some(owner), |kind, syntax, _| {
                edit(kind, syntax?, source)
            })
            .map(Option::flatten)
            .map_err(|error| error.to_string())
    })
}

fn edit(kind: &str, node: Node<'_>, source: &[u8]) -> Option<PropertyEdit> {
    let (target_type, property, range, constraint) = match kind {
        "heading" => (
            "markdown.heading",
            "system.root.name",
            properties::heading_title(node, source)?,
            "A nonempty title on one line",
        ),
        "item" => {
            let (_, range) = properties::marker(kind, node, source)?;
            ("markdown.checkbox", "checked", range, "true or false")
        }
        _ => return None,
    };
    Some(PropertyEdit {
        target_type: target_type.into(),
        property: property.into(),
        start: range.start.try_into().ok()?,
        end: range.end.try_into().ok()?,
        constraint: constraint.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(source: &str, owner: u32, property: &str, value: &str) -> Result<String, String> {
        let mut bytes = source.as_bytes().to_vec();
        let edit = Component::prepare(bytes.clone(), owner, property.into(), value.into())?;
        bytes.splice(edit.start as usize..edit.end as usize, edit.bytes);
        String::from_utf8(bytes).map_err(|e| e.to_string())
    }

    #[test]
    fn changes_only_this_items_marker() -> Result<(), String> {
        let source = "> - plain\r\n>   - [X] nested\r\n";
        assert!(set(source, 2, "checked", "false").is_err());
        assert_eq!(set(source, 4, "checked", "true")?, source);
        assert_eq!(
            set(source, 4, "checked", "false")?,
            source.replace("[X]", "[ ]")
        );
        let multiline = "- [ ]\r\n  details\r\n";
        assert_eq!(
            set(multiline, 1, "checked", "true")?,
            multiline.replace("[ ]", "[x]")
        );
        assert!(set(multiline, 1, "checked", "x").is_err());
        Ok(())
    }

    #[test]
    fn edits_single_line_heading_titles_and_preserves_depth_and_content() -> Result<(), String> {
        for source in [
            "> ## Old\r\n> Body\r\n",
            "Old\r\n===\r\n\r\nBody\r\n",
            "## Old ##\n\nBody\n",
        ] {
            let owner = if source.starts_with('>') { 1 } else { 0 };
            assert_eq!(
                set(source, owner, "system.root.name", "New")?,
                source.replace("Old", "New")
            );
            assert!(set(source, owner, "level", "1").is_err());
            assert!(set(source, owner, "system.root.name", "Name\n# Extra").is_err());
        }
        assert!(set("Old\n---\n", 0, "system.root.name", "# New").is_err());
        Ok(())
    }
}
