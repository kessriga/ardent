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
                    let mut fields = vec![field];
                    if kind == "heading"
                        && let Some(range) = properties::heading_title(syntax, &source)
                    {
                        fields.push(tags::field(
                            "root",
                            "name",
                            Value::Text(std::str::from_utf8(&source[range]).ok()?.into()),
                        ));
                    }
                    Some(Group {
                        node: index,
                        tag: tag.into(),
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
        [
            ("file", None, "A Markdown source file."),
            ("heading", None, "A heading and the section below it."),
            ("heading", Some("level"), "The heading depth, from 1 to 6."),
            ("checkbox", None, "A list item with a task marker."),
            (
                "checkbox",
                Some("checked"),
                "Whether the task marker is checked.",
            ),
            ("paragraph", None, "A paragraph of Markdown text."),
            ("list", None, "An ordered or unordered list."),
            ("item", None, "An item in a Markdown list."),
            ("code", None, "A fenced or indented code block."),
            ("quote", None, "A block quotation."),
            ("table", None, "A Markdown table."),
            (
                "front_matter",
                None,
                "Metadata at the start of the document.",
            ),
        ]
        .into_iter()
        .map(|(tag, member, text)| description(tag, member, text))
        .collect()
    }
}
