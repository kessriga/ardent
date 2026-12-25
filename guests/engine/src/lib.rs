//! Guest-side bindings for a format component backed by a tree-sitter query.

use std::ops::Range;

use ardent_core::outline::ScannedNode;

mod engine;
pub use engine::{
    LeadingSyntax, PluginError, QueryEngine, ScanError as QueryScanError, WrittenSibling,
    parse_tree,
};

wit_bindgen::generate!({ path: "../../wit", world: "format-plugin", pub_export_macro: true });

pub mod highlighting {
    use tree_sitter::{Node, Tree};

    /// Visit nodes in document order. The callback returns whether to descend into the node.
    pub fn visit(tree: &Tree, mut descend: impl FnMut(Node<'_>) -> bool) {
        let mut cursor = tree.walk();
        loop {
            if descend(cursor.node()) && cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return;
                }
            }
        }
    }

    wit_bindgen::generate!({ path: "../../wit", world: "syntax-highlighting", pub_export_macro: true });
    pub use exports::ardent::format::highlighter::{Category, Guest, Span};
}

pub mod tag_child_types {
    wit_bindgen::generate!({ path: "../../wit", world: "source-tag-child-types", pub_export_macro: true });
    pub use exports::ardent::format::tag_child_types::{ChildType, Guest};
}

pub mod creation_drafts;
pub mod placement_discovery;
pub mod relocation;
pub mod semantic_move;
pub mod related_moves {
    wit_bindgen::generate!({
        path: "../../wit", world: "source-related-moves", pub_export_macro: true,
        with: {"ardent:format/semantic-move@0.1.0": crate::semantic_move},
    });
    pub use exports::ardent::format::related_moves::{
        CallerRequest, Extent, Guest, Kind, Pair, QueryGroup, Repair, RepairRequest, Transfer,
    };
}

pub mod move_parameters {
    wit_bindgen::generate!({ path: "../../wit", world: "source-move-parameters", pub_export_macro: true });
    pub use exports::ardent::format::move_parameters::{Extent, Guest, Parameter, Substitution};
}
pub mod tag_descriptions;
pub mod tag_layouts;
pub mod tags;

pub mod actions {
    wit_bindgen::generate!({ path: "../../wit", world: "source-actions", pub_export_macro: true });
    pub use exports::ardent::format::source_creation::{
        Argument, Grant, Guest, Insertion, Signature,
    };
}

pub mod creation_slots {
    wit_bindgen::generate!({
        path: "../../wit", world: "source-creation-slots", pub_export_macro: true,
        with: {"ardent:format/source-creation@0.1.0": crate::actions},
    });
    pub use exports::ardent::format::creation_slots::Guest;
}

pub mod rename_bindings {
    wit_bindgen::generate!({ path: "../../wit", world: "source-rename-bindings", pub_export_macro: true });
    pub use exports::ardent::format::rename_bindings::Guest;
}

pub mod rename_shorthands {
    wit_bindgen::generate!({ path: "../../wit", world: "source-rename-shorthands", pub_export_macro: true });
    pub use exports::ardent::format::rename_shorthands::{
        Adjustment, Contraction, Guest, Reference, Span,
    };
}

pub mod content_edits {
    wit_bindgen::generate!({ path: "../../wit", world: "content-property-edits", pub_export_macro: true });
    pub use exports::ardent::format::source_content_edits::{ContentEdit, Guest};
}

pub mod placement;

pub mod deletion {
    wit_bindgen::generate!({ path: "../../wit", world: "source-deletion", pub_export_macro: true });
    pub use exports::ardent::format::subtree_deletion::{Extent, Guest};
}

pub mod boolean_markers {
    wit_bindgen::generate!({ path: "../../wit", world: "boolean-markers", pub_export_macro: true });
    pub use exports::ardent::format::boolean_property_markers::{Guest, Marker};
}

pub mod node_functions {
    wit_bindgen::generate!({ path: "../../wit", world: "source-node-functions", pub_export_macro: true });
    pub use exports::ardent::format::node_functions::{
        Declaration, Entry, Guest, Scalar, ScalarType,
    };
}

pub mod property_unsets {
    wit_bindgen::generate!({ path: "../../wit", world: "source-property-unsets", pub_export_macro: true });
    pub use exports::ardent::format::property_unsets::{Delimiters, Guest, Removal};
}

pub mod editable_properties {
    wit_bindgen::generate!({ path: "../../wit", world: "editable-properties", pub_export_macro: true });
    pub use exports::ardent::format::editable_source_properties::{Group, Guest};
}

pub mod primary_property_edits {
    wit_bindgen::generate!({ path: "../../wit", world: "source-primary-property-edits", pub_export_macro: true });
    pub use exports::ardent::format::primary_property_edits::{Declaration, Guest};
}

pub mod property_actions {
    wit_bindgen::generate!({ path: "../../wit", world: "property-actions", pub_export_macro: true });
    pub use exports::ardent::format::source_property_edits::{
        Grant, Guest, PropertyEdit, Replacement,
    };
}

pub mod properties {
    wit_bindgen::generate!({ path: "../../wit", world: "source-properties", pub_export_macro: true });
    pub use exports::ardent::format::node_properties::{Group, Guest, Property};

    pub fn inline(name: &str, value: &str) -> Property {
        Property {
            name: name.to_owned(),
            value: value.to_owned(),
            inline: true,
        }
    }
}

pub mod query {
    wit_bindgen::generate!({ path: "../../wit", world: "query-setup", pub_export_macro: true });
    pub use exports::ardent::format::query_preparation::Guest;
}
pub use exports::ardent::format::scanner;
use scanner::{ByteRange, Metadata, Node, Position, ScanError};

pub fn metadata(name: &str, version: &str, files: &[&str]) -> Metadata {
    Metadata {
        name: name.to_owned(),
        version: version.to_owned(),
        files: files.iter().map(|pattern| (*pattern).to_owned()).collect(),
        prefixes: Vec::new(),
    }
}

pub fn scan(
    engine: Result<&QueryEngine, &PluginError>,
    source: &[u8],
) -> Result<Vec<Node>, ScanError> {
    let engine = engine.map_err(|error| ScanError::Failure(error.to_string()))?;
    let roots = engine.scan(source).map_err(ScanError::from)?;
    let mut nodes = Vec::new();
    flatten(roots, None, &mut nodes);
    Ok(nodes)
}

impl From<QueryScanError> for ScanError {
    fn from(error: QueryScanError) -> Self {
        match error {
            QueryScanError::Syntax { line, column } => Self::Syntax(Position {
                line: line as u32,
                column: column as u32,
            }),
            other => Self::Failure(other.to_string()),
        }
    }
}

fn byte_range(range: Range<usize>) -> ByteRange {
    ByteRange {
        start: range.start as u32,
        end: range.end as u32,
    }
}

fn flatten(children: Vec<ScannedNode>, parent: Option<u32>, nodes: &mut Vec<Node>) {
    for child in children {
        let index = nodes.len() as u32;
        nodes.push(Node {
            parent,
            kind: child.kind,
            label: child.label,
            span: byte_range(child.range),
            label_ranges: child.label_ranges.into_iter().map(byte_range).collect(),
        });
        flatten(child.children, Some(index), nodes);
    }
}

pub mod creation_arguments {
    wit_bindgen::generate!({ path: "../../wit", world: "source-creation-arguments", pub_export_macro: true });
    pub use exports::ardent::format::creation_arguments::{Guest, Metadata, ValueType};
}
