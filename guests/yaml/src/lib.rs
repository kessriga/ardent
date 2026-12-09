//! YAML source outlines and their scalar content.

#![cfg(any(test, target_arch = "wasm32"))]

use ardent_format_guest::{self as guest, scanner, tags};
use scanner::{Metadata, Node, ScanError};

mod content_edits;
mod scan;

struct Component;

impl scanner::Guest for Component {
    fn describe() -> Metadata {
        guest::metadata("yaml", env!("CARGO_PKG_VERSION"), &["*.yaml", "*.yml"])
    }

    fn scan(source: Vec<u8>) -> Result<Vec<Node>, ScanError> {
        Ok(scan::rows(&source)?
            .into_iter()
            .map(|row| row.node)
            .collect())
    }
}

impl tags::Guest for Component {
    fn declarations() -> Vec<tags::Declaration> {
        ["entry", "item", "document"]
            .into_iter()
            .map(|kind| tags::declaration(kind, &[]))
            .collect()
    }

    fn values(source: Vec<u8>) -> Result<Vec<tags::Group>, String> {
        Ok(scan::rows(&source)
            .map_err(|error| error.to_string())?
            .into_iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let mut fields = Vec::new();
                if let Some(name) = row.name {
                    fields.push(tags::field("system.root", "name", tags::Value::Text(name)));
                }
                if let Some(content) = row.content {
                    fields.push(tags::field(
                        "system.node",
                        "content",
                        tags::Value::Text(content),
                    ));
                }
                (!fields.is_empty()).then_some(tags::Group {
                    node: index as u32,
                    tag: row.node.kind,
                    fields,
                })
            })
            .collect())
    }
}

#[cfg(target_arch = "wasm32")]
guest::export!(Component with_types_in guest);
#[cfg(target_arch = "wasm32")]
tags::export!(Component with_types_in tags);

#[cfg(target_arch = "wasm32")]
guest::content_edits::export!(Component with_types_in guest::content_edits);
#[cfg(target_arch = "wasm32")]
guest::primary_property_edits::export!(Component with_types_in guest::primary_property_edits);
#[cfg(target_arch = "wasm32")]
guest::property_actions::export!(Component with_types_in guest::property_actions);
#[cfg(target_arch = "wasm32")]
guest::editable_properties::export!(Component with_types_in guest::editable_properties);

#[cfg(test)]
mod tests;
