//! Select a settings provider and preview its project configuration.

use ardent_core::outline::{Outline, ScannedNode};

use crate::Document;

/// Virtual document for the settings provider list.
pub const SETTINGS: &str = "\0settings";

impl Document {
    /// Build a read-only provider list from labeled configuration excerpts.
    pub fn settings(providers: Vec<(String, String)>) -> Self {
        let mut bytes = Vec::new();
        let mut nodes = Vec::with_capacity(providers.len());
        for (label, text) in providers {
            let start = bytes.len();
            bytes.extend_from_slice(text.as_bytes());
            let range = start..bytes.len();
            bytes.push(b'\n');
            nodes.push(ScannedNode {
                kind: "provider".into(),
                label,
                declared_name: true,
                range,
                label_ranges: Vec::new(),
                children: Vec::new(),
            });
        }
        Self::read_only(Outline::build("ardent", "Settings", &bytes, &nodes), bytes)
    }
}
