//! Reuse the open document's plugin results across syncs that supply fresh plugin handles.
use std::collections::{BTreeMap, BTreeSet, btree_map::Entry};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};

use ardent_core::actions::PropertyEdit;
use ardent_core::highlight::Highlight;
use ardent_core::outline::Outline;
use ardent_core::properties::NodeProperties;
use ardent_core::structure::Stamp;
use ardent_core::tags::{FormatTag, PropertyDefinition, TagDefinitions};
use ardent_core::view::ViewFile;
use ardent_eval::{Rules, predicates::ReceiverInputs};
use ardent_format::{ContentEdit, FormatPlugin, ViewPlugin};
use ardent_tui::Document;

use super::refresh::Update;
use crate::sync::{Report, tag_definitions::ViewDeclarations};

#[derive(Default)]
pub(super) struct DocumentPlugins {
    pub(super) receiver: ReceiverInputs,
    pub(super) stored_candidate: BTreeMap<String, ViewFile>,
    pub(super) sources: Arc<[(String, Option<String>)]>,
    pub(super) formats: Vec<FormatPlugin>,
    pub(super) views: Vec<ViewPlugin>,
    pub(super) compilation_dir: Option<PathBuf>,
    pub(super) computed: Rules,
    pub(super) tag_definitions: TagDefinitions,
    pub(super) positions: crate::sync::views::identity::Snapshot,
    pub(super) authored_view_nodes: BTreeSet<String>,
    pub(super) orphaned_references: Arc<BTreeSet<String>>,
    pub(super) conflicting_tag_nodes: BTreeSet<String>,
    format_metadata: BTreeMap<(String, String), BTreeMap<String, FormatTag>>,
    cached: Option<Cached>,
}

pub(super) struct Documents {
    current: Mutex<OpenState>,
    pending: Mutex<Option<Box<Update>>>,
}

struct OpenState {
    generation: u64,
    plugins: DocumentPlugins,
    saved: mpsc::Receiver<TagDefinitions>,
}

impl Documents {
    pub fn new(plugins: DocumentPlugins, saved: mpsc::Receiver<TagDefinitions>) -> Self {
        Self {
            current: Mutex::new(OpenState {
                generation: 0,
                plugins,
                saved,
            }),
            pending: Mutex::default(),
        }
    }

    pub fn update(&self, update: Box<Update>) {
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some(update);
    }

    pub fn clear(&self) {
        if let Ok(mut current) = self.current.try_lock() {
            current.plugins.clear();
        }
    }

    pub fn open<T>(
        &self,
        load: impl FnOnce(&mut DocumentPlugins) -> io::Result<T>,
    ) -> io::Result<T> {
        let (generation, mut local) = {
            let mut current = ardent_execution::acquire(&self.current)?;
            let update = self
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            if let Some(update) = update {
                current.plugins.apply(*update);
            }
            if let Some(definitions) = current.saved.try_iter().last() {
                current.plugins.tag_definitions = definitions;
            }
            current.generation += 1;
            (current.generation, current.plugins.take_for_open())
        };
        let result = load(&mut local);
        let mut current = ardent_execution::acquire(&self.current)?;
        if current.generation == generation {
            current.plugins = local;
        }
        result
    }
}

pub(super) enum EditableProperties {
    Batch(BTreeMap<usize, Vec<String>>),
    PerOwner(BTreeMap<usize, Vec<PropertyEdit>>),
}

struct Cached {
    unsets: Option<BTreeSet<(usize, String)>>,
    content_edits: Option<BTreeMap<usize, ContentEdit>>,
    editable: Option<EditableProperties>,
    source_hash: String,
    format_revision: String,
    outline_len: usize,
    highlights: Option<Arc<[Highlight]>>,
    properties: Option<Arc<NodeProperties>>,
    declarations: Arc<BTreeMap<(usize, usize), String>>,
    members: Arc<BTreeMap<usize, Vec<String>>>,
    definitions: Arc<BTreeMap<String, PropertyDefinition>>,
}

#[derive(Default)]
pub(super) struct Details {
    pub(super) unsets: BTreeSet<(usize, String)>,
    pub(super) highlights: Arc<[Highlight]>,
    pub(super) properties: Arc<NodeProperties>,
    pub(super) declarations: Arc<BTreeMap<(usize, usize), String>>,
    pub(super) members: Arc<BTreeMap<usize, Vec<String>>>,
    pub(super) definitions: Arc<BTreeMap<String, PropertyDefinition>>,
    pub(super) property_error: Option<String>,
    pub(super) edit_error: Option<String>,
}

impl Details {
    pub(super) fn remap(&mut self, outline: &Outline) {
        let indices: Vec<_> = outline
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| node.source_range().map(|_| i))
            .collect();
        self.unsets = std::mem::take(&mut self.unsets)
            .into_iter()
            .filter_map(|(i, key)| Some((*indices.get(i)?, key)))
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
    fn apply(&mut self, update: Update) {
        self.sources = update.files.files.into();
        self.formats = update.formats;
        self.views = update.views;
        self.computed.set_values(update.values);
        self.computed.reference_targets = update.reference_targets;
        self.conflicting_tag_nodes = update.conflicting_tag_nodes;
        self.authored_view_nodes = update.authored_view_nodes;
        self.orphaned_references = update.orphaned_references.into();
        self.tag_definitions = update.tag_definitions;
        self.compilation_dir = update.compilation_dir;
    }

    // Lend the warm caches to this open. A concurrent open can start with the same verified inputs.
    fn take_for_open(&mut self) -> Self {
        let mut next = Self {
            sources: self.sources.clone(),
            formats: self.formats.clone(),
            views: self.views.clone(),
            compilation_dir: self.compilation_dir.clone(),
            tag_definitions: self.tag_definitions.clone(),
            positions: self.positions.clone(),
            authored_view_nodes: self.authored_view_nodes.clone(),
            orphaned_references: self.orphaned_references.clone(),
            conflicting_tag_nodes: self.conflicting_tag_nodes.clone(),
            ..Self::default()
        };
        next.computed.set_values(self.computed.values.clone());
        next.computed.reference_targets = self.computed.reference_targets.clone();
        std::mem::replace(self, next)
    }

    pub(super) fn with_positions(positions: crate::sync::views::identity::Snapshot) -> Self {
        Self {
            positions,
            ..Self::default()
        }
    }

    pub(super) fn for_candidates(report: &Report, definitions: &TagDefinitions) -> Self {
        #[cfg(test)]
        super::CANDIDATE_SESSIONS.set(super::CANDIDATE_SESSIONS.get() + 1);
        Self {
            formats: report.browse_formats.clone(),
            views: report.views.clone(),
            compilation_dir: report.compilation_dir.clone(),
            computed: Rules::from_environment(report),
            tag_definitions: definitions.clone(),
            conflicting_tag_nodes: report.conflicting_tag_nodes.clone(),
            ..Self::default()
        }
    }

    pub(super) fn document_tags(
        &mut self,
        stamp: &Stamp,
        outline: &Outline,
    ) -> io::Result<TagDefinitions> {
        let mut definitions = self.tag_definitions.clone();
        let views = ViewDeclarations::from_plugins(&self.views, &self.computed.values)
            .map_err(io::Error::other)?;
        let mut formats = BTreeMap::new();
        if let Some(plugin) = self.formats.iter_mut().find(|p| {
            p.name == stamp.format
                && p.format_hash == stamp.format_hash
                && outline.format_namespace() == Some(p.namespace.as_str())
        }) {
            let metadata = match self
                .format_metadata
                .entry((stamp.format.clone(), plugin.revision_hash.clone()))
            {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    entry.insert(plugin.tag_definitions().map_err(io::Error::other)?)
                }
            };
            formats.clone_from(metadata);
            for node in &outline.nodes {
                formats.entry(node.type_tag.clone()).or_default();
            }
        }
        views
            .include_in_document(&stamp.format, &mut formats)
            .map_err(io::Error::other)?;
        definitions.extend_format_metadata(formats);
        Ok(definitions)
    }

    pub(super) fn new(formats: Vec<FormatPlugin>) -> Self {
        Self {
            formats,
            ..Self::default()
        }
    }

    pub(super) fn source_edit_targets(
        &mut self,
        document: &mut Document,
        stamp: &Stamp,
        disabled: &BTreeMap<String, BTreeSet<String>>,
        fallback_content: &BTreeSet<usize>,
    ) -> io::Result<()> {
        let Some(plugin) = self
            .formats
            .iter_mut()
            .find(|p| p.name == stamp.format && p.format_hash == stamp.format_hash)
        else {
            return Ok(());
        };
        let Some(cached) = self.cached.as_mut().filter(|cached| {
            cached.source_hash == stamp.hash && cached.format_revision == plugin.revision_hash
        }) else {
            return Ok(());
        };
        let Some(editable) = cached.editable.as_mut() else {
            return Ok(());
        };
        let content = match &mut cached.content_edits {
            Some(edits) => edits,
            slot => slot.insert(
                plugin
                    .content_edits(&document.bytes)
                    .map_err(io::Error::other)?,
            ),
        };
        super::source_edits::attach(
            document,
            plugin,
            editable,
            content,
            disabled,
            fallback_content,
        )
    }

    fn clear(&mut self) {
        self.cached = None;
    }

    pub(super) fn details(&mut self, stamp: &Stamp, bytes: &[u8], outline: &Outline) -> Details {
        let outline_len = outline.nodes.len();
        let Some(plugin) = self.formats.iter_mut().find(|plugin| {
            plugin.name == stamp.format
                && plugin.format_hash == stamp.format_hash
                && outline.format_namespace() == Some(plugin.namespace.as_str())
        }) else {
            return Details {
                property_error: Some("format properties unavailable".into()),
                ..Details::default()
            };
        };
        self.cached.take_if(|cached| {
            cached.source_hash != stamp.hash || cached.format_revision != plugin.revision_hash
        });
        let cached = self.cached.get_or_insert_with(|| Cached {
            unsets: None,
            editable: None,
            content_edits: None,
            source_hash: stamp.hash.clone(),
            format_revision: plugin.revision_hash.clone(),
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
            cached.editable = None;
            cached.unsets = None;
            cached.content_edits = None;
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
        let mut edit_error = None;
        if cached.editable.is_none() && cached.properties.is_some() {
            match plugin.editable_properties(bytes, outline) {
                Ok(Some(index)) => cached.editable = Some(EditableProperties::Batch(index)),
                Ok(None) => cached.editable = Some(EditableProperties::PerOwner(BTreeMap::new())),
                Err(error) => {
                    edit_error = Some(format!("Source property edits unavailable: {error}"))
                }
            }
        }
        if cached.unsets.is_none() && cached.editable.is_some() {
            match plugin.property_unsets(bytes, outline) {
                Ok(removals) => cached.unsets = Some(removals.into_keys().collect()),
                Err(error) => edit_error = Some(format!("Source unset unavailable: {error}")),
            }
        }
        Details {
            unsets: cached.unsets.clone().unwrap_or_default(),
            highlights: cached.highlights.clone().unwrap_or_default(),
            properties: cached.properties.clone().unwrap_or_default(),
            declarations: cached.declarations.clone(),
            members: cached.members.clone(),
            definitions: cached.definitions.clone(),
            property_error,
            edit_error,
        }
    }
}
