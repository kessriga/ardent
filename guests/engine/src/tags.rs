wit_bindgen::generate!({ path: "../../wit", world: "source-tags", pub_export_macro: true });
pub use exports::ardent::format::node_tags::{
    Declaration, Field, Group, Guest, Member, Value, ValueType,
};

pub fn declaration(name: &str, members: &[(&str, ValueType, bool)]) -> Declaration {
    declare(name, "#system.node", members)
}

/// Declare a reusable tag that contributes members without representing a source node.
pub fn mixin(name: &str, members: &[(&str, ValueType, bool)]) -> Declaration {
    declare(name, "#system.tag", members)
}

fn declare(name: &str, prototype: &str, members: &[(&str, ValueType, bool)]) -> Declaration {
    Declaration {
        name: name.into(),
        tags: vec![prototype.into()],
        members: members
            .iter()
            .map(|(name, kind, inline)| Member {
                name: (*name).into(),
                kind: *kind,
                inline: *inline,
            })
            .collect(),
    }
}

pub fn field(owner: &str, name: &str, data: Value) -> Field {
    Field {
        owner: owner.into(),
        name: name.into(),
        data,
    }
}
