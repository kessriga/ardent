//! Metadata that binds ordered component inputs to declared properties on prospective nodes.
wit_bindgen::generate!({ path: "../../wit", world: "source-creation-drafts", pub_export_macro: true });
pub use exports::ardent::format::creation_drafts::{Binding, Guest, Node, Structure};

impl Node {
    pub fn new(owner: &str, node_type: &str, supplied: &[&str]) -> Self {
        Self {
            owner: owner.into(),
            node_type: node_type.into(),
            supplied: supplied.iter().map(|s| (*s).into()).collect(),
        }
    }
}

impl Binding {
    pub fn new(input: &str, owner: &str, declaration: &str) -> Self {
        Self {
            input: input.into(),
            owner: owner.into(),
            declaration: declaration.into(),
        }
    }
}
