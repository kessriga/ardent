//! Echo the slots that reached the component so the host can check omission and empty values.
use super::{Scanner, guest};
use guest::creation_drafts::{self, Binding, Node, Structure};
use guest::tags::{self, ValueType};
use guest::{actions, creation_slots};

#[cfg(target_arch = "wasm32")]
actions::export!(Scanner with_types_in actions);
#[cfg(target_arch = "wasm32")]
creation_slots::export!(Scanner with_types_in creation_slots);
#[cfg(target_arch = "wasm32")]
creation_drafts::export!(Scanner with_types_in creation_drafts);
#[cfg(target_arch = "wasm32")]
tags::export!(Scanner with_types_in tags);

impl tags::Guest for Scanner {
    fn declarations() -> Vec<tags::Declaration> {
        vec![tags::declaration(
            "text",
            &[
                ("active", ValueType::Boolean, false),
                ("note", ValueType::Text, false),
                ("rank", ValueType::Integer, false),
            ],
        )]
    }

    fn values(_: Vec<u8>) -> Result<Vec<tags::Group>, String> {
        Ok(vec![])
    }
}

impl actions::Guest for Scanner {
    fn grants() -> Vec<actions::Grant> {
        vec![]
    }

    fn signatures(_: Vec<u8>, _: Option<u32>) -> Result<Vec<actions::Signature>, String> {
        Ok(vec![actions::Signature {
            child_type: "probe.text".into(),
            arguments: ["name", "active", "note", "rank"]
                .map(|name| actions::Argument {
                    name: name.into(),
                    required: name == "name",
                })
                .into(),
        }])
    }

    fn prepare(
        _: Vec<u8>,
        _: Option<u32>,
        _: String,
        _: Vec<String>,
    ) -> Result<actions::Insertion, String> {
        Err("expected the slot interface".into())
    }
}

impl creation_drafts::Guest for Scanner {
    fn describe(
        _: Vec<u8>,
        _: Option<u32>,
        child: String,
        _: Vec<String>,
    ) -> Result<Structure, String> {
        Ok(Structure {
            nodes: vec![Node::new(".", &child, &[])],
            properties: vec![
                Binding::new("name", ".", "system.root.name"),
                Binding::new("active", ".", "probe.text.active"),
                Binding::new("note", ".", "probe.text.note"),
                Binding::new("rank", ".", "probe.text.rank"),
            ],
        })
    }

    fn required_properties() -> Vec<String> {
        vec![]
    }
}

impl creation_slots::Guest for Scanner {
    fn prepare(
        _: Vec<u8>,
        _: Option<u32>,
        _: String,
        values: Vec<Option<String>>,
    ) -> Result<actions::Insertion, String> {
        Ok(actions::Insertion {
            offset: 0,
            bytes: format!("{values:?}").into_bytes(),
        })
    }
}
