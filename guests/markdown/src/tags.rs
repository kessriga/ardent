use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, properties};

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        let mut declarations = vec![
            tags::declaration("heading", &[("level", ValueType::Integer, false)]),
            tags::declaration("checkbox", &[("checked", ValueType::Boolean, true)]),
        ];
        for kind in [
            "paragraph",
            "list",
            "item",
            "code",
            "quote",
            "table",
            "front_matter",
        ] {
            declarations.push(tags::declaration(kind, &[]));
        }
        declarations
    }

    fn values(source: Vec<u8>) -> Result<Vec<Group>, String> {
        ENGINE.with(|engine| {
            let engine = engine.as_ref().map_err(ToString::to_string)?;
            engine
                .collect(&source, |index, kind, syntax, level| {
                    let (tag, field) = if kind == "heading" {
                        (
                            "heading",
                            tags::field("heading", "level", Value::Integer(level?.into())),
                        )
                    } else {
                        let checked = properties::checked(kind, syntax, &source)?;
                        (
                            "checkbox",
                            tags::field("checkbox", "checked", Value::Boolean(checked)),
                        )
                    };
                    Some(Group {
                        node: index,
                        tag: tag.into(),
                        fields: vec![field],
                    })
                })
                .map_err(|error| error.to_string())
        })
    }
}
