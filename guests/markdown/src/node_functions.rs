use ardent_format_guest::node_functions::{Declaration, Entry, Guest, Scalar, ScalarType};

use super::{Component, ENGINE};

pub(super) fn heading_level(kind: &str, query_level: Option<u32>) -> Option<i64> {
    (kind == "heading").then_some(i64::from(query_level?))
}

impl Guest for Component {
    fn describe() -> Vec<Declaration> {
        vec![Declaration {
            name: "headingLevel".into(),
            returns: ScalarType::Integer,
            description: "The heading depth from its Markdown marker or underline.".into(),
        }]
    }

    fn evaluate(name: String, source: Vec<u8>) -> Result<Vec<Entry>, String> {
        if name != "headingLevel" {
            return Err(format!("unknown Markdown function {name}"));
        }
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .collect(&source, |node, kind, _, level| {
                    Some(Entry {
                        node,
                        value: Scalar::Integer(heading_level(kind, level)?),
                    })
                })
                .map_err(|error| error.to_string())
        })
    }
}
