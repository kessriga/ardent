use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, properties};

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        let text = ("text", ValueType::Text, false);
        vec![
            tags::declaration("heading", &[("level", ValueType::Integer, false)]),
            tags::declaration("checkbox", &[("checked", ValueType::Boolean, true), text]),
            tags::declaration("list", &[]),
            tags::declaration("paragraph", &[text]),
            tags::declaration("item", &[text]),
            tags::declaration("quote", &[text]),
            tags::declaration("front_matter", &[text]),
            tags::declaration("table", &[("header", ValueType::Text, false)]),
            tags::declaration("code", &[("code", ValueType::Text, false)]),
        ]
    }

    fn values(source: Vec<u8>) -> Result<Vec<Group>, String> {
        ENGINE.with(|engine| {
            let engine = engine.as_ref().map_err(ToString::to_string)?;
            engine
                .collect(&source, |index, kind, syntax, level| {
                    let checked = properties::checked(kind, syntax, &source);
                    let tag = if checked.is_some() { "checkbox" } else { kind };
                    let mut fields = Vec::new();
                    if let Some(checked) = checked {
                        fields.push(tags::field(tag, "checked", Value::Boolean(checked)));
                    }
                    if let Some(level) = level {
                        fields.push(tags::field(tag, "level", Value::Integer(level.into())));
                    }
                    if let Some((key, text)) = properties::written(tag, syntax, &source) {
                        fields.push(tags::field(tag, key, Value::Text(text)));
                    }
                    if fields.is_empty() {
                        return None;
                    }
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
            ("paragraph", Some("text"), "The paragraph text."),
            ("item", Some("text"), "The text of the list item."),
            ("checkbox", Some("text"), "The text after the task marker."),
            ("quote", Some("text"), "The text of the quotation."),
            ("code", Some("code"), "The contents of the code block."),
            (
                "front_matter",
                Some("text"),
                "The contents of the front matter.",
            ),
            ("table", Some("header"), "The header of the first column."),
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
