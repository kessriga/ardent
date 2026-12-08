use super::{Component, actions};
use ardent_format_guest::creation_drafts::{Binding, Guest, Node, Structure};

impl Guest for Component {
    fn required_properties() -> Vec<String> {
        [
            "markdown.heading.level",
            "markdown.checkbox.checked",
            "markdown.code.code",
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
            "markdown.checkbox" => &["system.root.name", "markdown.checkbox.checked"],
            _ => &["system.root.name"],
        };
        let mut nodes = vec![Node::new(".", &child_type, supplied)];
        let (owner, declaration) = match child_type.as_str() {
            "markdown.list" => {
                nodes.push(Node::new(
                    "first-item",
                    "markdown.item",
                    &["system.root.name"],
                ));
                ("first-item", "system.node.content".into())
            }
            "markdown.heading" => (".", "system.root.name".into()),
            _ if input == "content" => (".", "system.node.content".into()),
            _ => (".", format!("{child_type}.{input}")),
        };
        Ok(Structure {
            nodes,
            properties: vec![Binding::new(input, owner, &declaration)],
        })
    }
}
