//! A read-only YAML outline grouped by settings provider.

use ardent_core::outline::{Outline, ScannedNode};

use crate::Document;

/// Virtual document for the settings provider list.
pub const SETTINGS: &str = "\0settings";

impl Document {
    /// Build the settings outline from the provider-grouped YAML and its scanned nodes.
    pub fn settings(bytes: Vec<u8>, providers: &[ScannedNode]) -> Self {
        let outline = Outline::build("yaml", SETTINGS, &bytes, providers);
        let mut document = Self::read_only(outline, bytes);
        for (index, node) in document.outline.nodes.iter().enumerate() {
            if node.kind == "item" && node.label == "item" {
                document.names.insert(index, "item.1".into());
            }
        }
        document
    }
}
