use super::{Component, actions};
use ardent_format_guest::creation_drafts::{Binding, Guest, Node, Structure};

impl Guest for Component {
    fn required_properties() -> Vec<String> {
        [
            "markdown.heading.level",
            "markdown.checkbox.checked",
            "markdown.paragraph.text",
            "markdown.code.code",
            "markdown.front_matter.text",
        ]
        .into_iter()
        .map(String::from)
        .collect()
    }

    fn describe(
        _source: Vec<u8>,
        _parent: Option<u32>,
        child_type: String,
        inputs: Vec<String>,
    ) -> Result<Structure, String> {
        let (input, _) = actions::argument(&child_type).ok_or("unknown Markdown child")?;
        if inputs != [input] {
            return Err("unexpected Markdown creation inputs".into());
        }
        let supplied: &[&str] = match child_type.as_str() {
            "markdown.heading" => &["markdown.heading.level"],
            "markdown.checkbox" => &["root.name", "markdown.checkbox.checked"],
            _ => &["root.name"],
        };
        let mut nodes = vec![Node::new(".", &child_type, supplied)];
        let (owner, declaration) = match child_type.as_str() {
            "markdown.list" => {
                nodes.push(Node::new("first-item", "markdown.item", &["root.name"]));
                ("first-item", "markdown.item.text".into())
            }
            "markdown.heading" => (".", "root.name".into()),
            _ => (".", format!("{child_type}.{input}")),
        };
        Ok(Structure {
            nodes,
            properties: vec![Binding::new(input, owner, &declaration)],
        })
    }
}
