//! Reuse the open document's plugin results across syncs that supply fresh plugin handles.
use std::sync::Arc;

use ardent_core::highlight::Highlight;
use ardent_core::properties::NodeProperties;
use ardent_core::structure::Stamp;
use ardent_format::{FormatPlugin, ViewPlugin};

#[derive(Default)]
pub(super) struct DocumentPlugins {
    pub(super) formats: Vec<FormatPlugin>,
    pub(super) views: Vec<ViewPlugin>,
    cached: Option<Cached>,
}

struct Cached {
    source_hash: String,
    format_hash: String,
    outline_len: usize,
    highlights: Option<Arc<[Highlight]>>,
    properties: Option<Arc<NodeProperties>>,
}

#[derive(Default)]
pub(super) struct Details {
    pub(super) highlights: Arc<[Highlight]>,
    pub(super) properties: Arc<NodeProperties>,
}

impl DocumentPlugins {
    pub(super) fn new(formats: Vec<FormatPlugin>) -> Self {
        Self {
            formats,
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.cached = None;
    }

    pub(super) fn details(&mut self, stamp: &Stamp, bytes: &[u8], outline_len: usize) -> Details {
        let Some(plugin) = self
            .formats
            .iter_mut()
            .find(|plugin| plugin.name == stamp.format && plugin.format_hash == stamp.format_hash)
        else {
            return Details::default();
        };
        self.cached.take_if(|cached| {
            cached.source_hash != stamp.hash || cached.format_hash != stamp.format_hash
        });
        let cached = self.cached.get_or_insert_with(|| Cached {
            source_hash: stamp.hash.clone(),
            format_hash: stamp.format_hash.clone(),
            outline_len,
            highlights: None,
            properties: None,
        });
        if cached.outline_len != outline_len {
            cached.properties = None;
            cached.outline_len = outline_len;
        }
        if cached.highlights.is_none() {
            cached.highlights = plugin.highlight(bytes).ok().map(Arc::from);
        }
        if cached.properties.is_none() {
            cached.properties = plugin.properties(bytes, outline_len).ok().map(Arc::new);
        }
        Details {
            highlights: cached.highlights.clone().unwrap_or_default(),
            properties: cached.properties.clone().unwrap_or_default(),
        }
    }
}
