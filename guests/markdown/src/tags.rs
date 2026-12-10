use ardent_format_guest::tags::{self, Declaration, Group, Guest, Value, ValueType};

use super::{Component, ENGINE, node_functions, properties};

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        vec![
            tags::declaration("heading", &[("level", ValueType::Integer, false)]),
            tags::declaration("checkbox", &[("checked", ValueType::Boolean, true)]),
            tags::declaration("list", &[]),
            tags::declaration("paragraph", &[]),
            tags::declaration("item", &[]),
            tags::declaration("quote", &[]),
            tags::declaration("front_matter", &[]),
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
                    if let Some(level) = node_functions::heading_level(kind, level) {
                        fields.push(tags::field(tag, "level", Value::Integer(level)));
                    }
                    if let Some((key, text)) = properties::written(tag, syntax, &source) {
                        let owner = if key == "content" { "system.node" } else { tag };
                        fields.push(tags::field(owner, key, Value::Text(text)));
                    }
                    if fields.is_empty() {
                        return None;
                    }
                    if kind == "heading"
                        && let Some(range) = properties::heading_title(syntax, &source)
                    {
                        fields.push(tags::field(
                            "system.root",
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
            (
                "heading",
                Some("level"),
                "The depth set by the heading marker or underline, from 1 to 6.",
            ),
            ("checkbox", None, "A list item with a task marker."),
            (
                "checkbox",
                Some("checked"),
                "Whether the task marker is checked.",
            ),
            ("paragraph", None, "A paragraph of Markdown text."),
            ("code", Some("code"), "The contents of the code block."),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_markdown_declaration_is_a_structural_type() {
        let declarations = Component::declarations();
        assert!(declarations.iter().all(|d| d.tags == ["#system.node"]));
        assert!(declarations.iter().any(|d| d.name == "checkbox"));
    }
}
