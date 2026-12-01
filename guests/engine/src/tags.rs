wit_bindgen::generate!({ path: "../../wit", world: "source-tags", pub_export_macro: true });
pub use exports::ardent::format::node_tags::{
    Declaration, Field, Group, Guest, Member, Value, ValueType,
};

pub fn declaration(name: &str, members: &[(&str, ValueType, bool)]) -> Declaration {
    Declaration {
        name: name.into(),
        bases: vec!["root".into()],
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
