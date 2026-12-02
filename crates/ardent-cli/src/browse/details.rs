//! Reuse the open document's plugin results across syncs that supply fresh plugin handles.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::path::PathBuf;
use std::sync::Arc;

use ardent_core::highlight::Highlight;
use ardent_core::outline::Outline;
use ardent_core::properties::NodeProperties;
use ardent_core::structure::Stamp;
use ardent_core::tags::{FormatTag, PropertyDefinition, TagDefinitions};
use ardent_format::{FormatPlugin, RuntimeError, ViewPlugin};

#[derive(Default)]
pub(super) struct DocumentPlugins {
    pub(super) formats: Vec<FormatPlugin>,
    pub(super) views: Vec<ViewPlugin>,
    pub(super) compilation_dir: Option<PathBuf>,
    pub(super) computed: super::computed::Rules,
    pub(super) tag_definitions: TagDefinitions,
    pub(super) authored_view_nodes: BTreeSet<String>,
    pub(super) conflicting_tag_nodes: BTreeSet<String>,
    format_metadata: BTreeMap<(String, String), BTreeMap<String, FormatTag>>,
    cached: Option<Cached>,
}

struct Cached {
    source_hash: String,
    format_hash: String,
    outline_len: usize,
    highlights: Option<Arc<[Highlight]>>,
    properties: Option<Arc<NodeProperties>>,
    declarations: Arc<BTreeMap<(usize, usize), String>>,
    members: Arc<BTreeMap<usize, Vec<String>>>,
    definitions: Arc<BTreeMap<String, PropertyDefinition>>,
}

#[derive(Default)]
pub(super) struct Details {
    pub(super) highlights: Arc<[Highlight]>,
    pub(super) properties: Arc<NodeProperties>,
    pub(super) declarations: Arc<BTreeMap<(usize, usize), String>>,
    pub(super) members: Arc<BTreeMap<usize, Vec<String>>>,
    pub(super) definitions: Arc<BTreeMap<String, PropertyDefinition>>,
    pub(super) property_error: Option<String>,
}

impl Details {
    pub(super) fn remap(&mut self, outline: &Outline) {
        let indices: Vec<_> = outline
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| node.source_range().map(|_| i))
            .collect();
        self.properties = Arc::new(
            self.properties
                .iter()
                .map(|(i, rows)| (indices[*i], rows.clone()))
                .collect(),
        );
        self.members = Arc::new(
            self.members
                .iter()
                .map(|(i, rows)| (indices[*i], rows.clone()))
                .collect(),
        );
        self.declarations = Arc::new(
            self.declarations
                .iter()
                .map(|((i, j), key)| ((indices[*i], *j), key.clone()))
                .collect(),
        );
    }
}

impl DocumentPlugins {
    pub(super) fn document_tags(
        &mut self,
        stamp: &Stamp,
        outline: &Outline,
    ) -> Result<TagDefinitions, RuntimeError> {
        let mut definitions = self.tag_definitions.clone();
        let Some(plugin) = self
            .formats
            .iter_mut()
            .find(|p| p.name == stamp.format && p.format_hash == stamp.format_hash)
        else {
            return Ok(definitions);
        };
        let formats = match self
            .format_metadata
            .entry((stamp.format.clone(), stamp.format_hash.clone()))
        {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(plugin.tag_definitions()?),
        };
        let mut formats = formats.clone();
        for node in &outline.nodes {
            formats
                .entry(node.type_tag.clone())
                .or_insert_with(|| FormatTag {
                    base: vec!["root".into()],
                    ..FormatTag::default()
                });
        }
        definitions.extend_format_metadata(formats);
        Ok(definitions)
    }

    #[cfg(test)]
    pub(super) fn new(formats: Vec<FormatPlugin>) -> Self {
        Self {
            formats,
            ..Self::default()
        }
    }

    pub(super) fn clear(&mut self) {
        self.cached = None;
    }

    pub(super) fn details(&mut self, stamp: &Stamp, bytes: &[u8], outline: &Outline) -> Details {
        let outline_len = outline.nodes.len();
        let Some(plugin) = self
            .formats
            .iter_mut()
            .find(|plugin| plugin.name == stamp.format && plugin.format_hash == stamp.format_hash)
        else {
            return Details {
                property_error: Some("format properties unavailable".into()),
                ..Details::default()
            };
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
            declarations: Arc::default(),
            members: Arc::default(),
            definitions: Arc::default(),
        });
        if cached.outline_len != outline_len {
            cached.properties = None;
            cached.declarations = Arc::default();
            cached.members = Arc::default();
            cached.definitions = Arc::default();
            cached.outline_len = outline_len;
        }
        if cached.highlights.is_none() {
            cached.highlights = plugin.highlight(bytes).ok().map(Arc::from);
        }
        let mut property_error = None;
        if cached.properties.is_none() {
            match plugin.source_properties(bytes, outline) {
                Ok(source) => {
                    cached.properties = Some(Arc::new(source.properties));
                    cached.declarations = Arc::new(source.declarations);
                    cached.members = Arc::new(source.members);
                    cached.definitions = Arc::new(source.definitions);
                }
                Err(error) => property_error = Some(error.to_string()),
            }
        }
        Details {
            highlights: cached.highlights.clone().unwrap_or_default(),
            properties: cached.properties.clone().unwrap_or_default(),
            declarations: cached.declarations.clone(),
            members: cached.members.clone(),
            definitions: cached.definitions.clone(),
            property_error,
        }
    }
}
