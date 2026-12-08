use super::Component;
use ardent_format_guest::creation_drafts::{Binding, Guest, Node, Structure};

impl Guest for Component {
    fn required_properties() -> Vec<String> {
        [
            "rust.field.declared-type",
            "rust.const.declared-type",
            "rust.static.declared-type",
            "rust.impl.declared-type",
            "rust.trait-impl.trait",
            "rust.receiver.receiver-form",
            "rust.generic.declaration",
            "rust.where-predicate.declaration",
            "rust.attribute.meta",
            "rust.extern.abi",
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
        let child = child_type
            .strip_prefix("rust.")
            .ok_or("expected Rust child type")?;
        let mut root = Node::new(".", &child_type, &[]);
        if !inputs.iter().any(|arg| arg == "name") {
            root.supplied.push("system.root.name".into());
        }
        let mut nodes = vec![root];
        if child == "fn" {
            for part in ["generic-params", "params", "where", "body"] {
                nodes.push(Node::new(
                    part,
                    &format!("rust.{part}"),
                    &["system.root.name"],
                ));
            }
        }
        if child == "union" {
            nodes.push(Node::new("first-field", "rust.field", &[]));
        }
        let mut properties = Vec::new();
        for input in inputs {
            let (owner, declaration) = match (child, input.as_str()) {
                ("doc-comment", "content") => (".", "system.node.content".into()),
                (_, "name") => (".", "system.root.name".into()),
                ("union", "field-name") => ("first-field", "system.root.name".into()),
                ("union", "declared-type") => ("first-field", "rust.field.declared-type".into()),
                ("inherent-impl" | "trait-impl", "declared-type") => {
                    (".", "rust.impl.declared-type".into())
                }
                _ => (".", format!("{child_type}.{input}")),
            };
            properties.push(Binding::new(&input, owner, &declaration));
        }
        Ok(Structure { nodes, properties })
    }
}
