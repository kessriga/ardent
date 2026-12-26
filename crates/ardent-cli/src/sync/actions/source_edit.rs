//! Prepare a format-owned edit from the source snapshot the reader inspected.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::actions::AvailableActions;
use ardent_core::outline::Outline;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::ViewFile;
use ardent_format::FormatPlugin;

use super::{Discovery, PreparedEdit, ReferenceSources, Selection, StagedSource};
use crate::sync::{tag_definitions, views};

pub(super) struct EditSource<'a> {
    pub(super) heading_metadata: Option<&'a views::EntryMetadata>,
    pub(super) file: &'a str,
    pub(super) bytes: &'a [u8],
    pub(super) outline: &'a Outline,
    pub(super) index: Option<usize>,
    pub(super) plugin: &'a mut FormatPlugin,
    pub(super) definitions: &'a TagDefinitions,
    pub(super) rewritten: &'a views::transfer::Rewritten,
    pub(super) staged_sources: Option<&'a BTreeMap<String, StagedSource>>,
    pub(super) references: Option<&'a ReferenceSources>,
    pub(super) staged_views: &'a BTreeMap<String, ViewFile>,
    pub(super) project_tags: Option<(&'a Path, &'a views::ActionTags, &'a Outline)>,
    pub(super) disabled_actions: &'a BTreeMap<String, BTreeSet<String>>,
}

impl Selection {
    pub(super) fn edit_source(&mut self) -> EditSource<'_> {
        EditSource {
            heading_metadata: self.heading_metadata.as_ref(),
            file: &self.file,
            bytes: &self.bytes,
            outline: &self.outline,
            index: self.index,
            plugin: &mut self.plugin,
            definitions: &self.definitions,
            staged_views: &self.staged_views,
            rewritten: &self.rewritten,
            staged_sources: self.staged_sources.as_deref(),
            references: Some(&self.reference_sources),
            project_tags: Some((
                &self.root,
                &self.tags,
                self.tag_outline.as_ref().unwrap_or(&self.outline),
            )),
            disabled_actions: &self.disabled_actions,
        }
    }
}

pub(crate) fn inspect_single(
    plugin: FormatPlugin,
    definitions: &TagDefinitions,
    file: &str,
    bytes: &[u8],
    node: &str,
    revision: &str,
) -> io::Result<AvailableActions> {
    with_single_source(plugin, definitions, file, bytes, node, |source| {
        let mut properties = source.available_properties()?;
        properties.retain(|property| property.node_path == node);
        let mut offers = AvailableActions {
            node_path: node.to_owned(),
            revision: revision.to_owned(),
            set_property: properties,
            ..Default::default()
        };
        source.explain(Discovery::Actions, &mut offers, &|| true)?;
        Ok(offers)
    })
}

fn with_single_source<T>(
    mut plugin: FormatPlugin,
    definitions: &TagDefinitions,
    file: &str,
    bytes: &[u8],
    node: &str,
    inspect: impl FnOnce(&mut EditSource<'_>) -> io::Result<T>,
) -> io::Result<T> {
    let outline = plugin.outline(file, bytes).map_err(io::Error::other)?;
    let index = outline
        .nodes
        .iter()
        .position(|item| item.path == node)
        .ok_or_else(|| io::Error::other("The edited node no longer exists."))?;
    let mut local;
    let definitions = if outline
        .nodes
        .iter()
        .any(|n| !definitions.contains_tag(&n.type_tag))
    {
        local = definitions.clone();
        tag_definitions::extend_document(&mut local, &plugin.name, BTreeMap::new(), &outline)
            .map_err(io::Error::other)?;
        &local
    } else {
        definitions
    };
    inspect(&mut EditSource {
        heading_metadata: None,
        file,
        bytes,
        outline: &outline,
        index: Some(index),
        plugin: &mut plugin,
        definitions,
        staged_views: &BTreeMap::new(),
        rewritten: &Default::default(),
        staged_sources: None,
        references: None,
        project_tags: None,
        disabled_actions: &BTreeMap::new(),
    })
}

pub(crate) fn prepare_single_edit(
    plugin: FormatPlugin,
    definitions: &TagDefinitions,
    file: &str,
    bytes: &[u8],
    target: &EditTarget,
    value: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<PreparedEdit> {
    if target.file != file || target.plugin != plugin.name {
        return Err(io::Error::other(
            "The source file or format changed. Reopen the edit.",
        ));
    }
    with_single_source(
        plugin,
        definitions,
        file,
        bytes,
        &target.node,
        |source| match target.kind.writer() {
            EditKind::Source { .. } if target.kind.unset_declaration().is_some() => {
                if !value.is_empty() {
                    return Err(io::Error::other(
                        "Clearing a source property cannot supply a value.",
                    ));
                }
                source.prepare_unset(target, active)
            }
            EditKind::Source { .. } => source.prepare_property(
                &target.node,
                &target.field,
                value,
                Some((&target.row_name, active)),
            ),
            _ => Err(io::Error::other("This edit requires a project.")),
        },
    )
}
