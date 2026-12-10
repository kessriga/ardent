//! Prepare a format-owned edit from the source snapshot the reader inspected.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::AvailableActions;
use ardent_core::outline::Outline;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::TagDefinitions;
use ardent_format::FormatPlugin;

use super::{PreparedEdit, Selection};
use crate::sync::{tag_definitions, views};

pub(super) struct EditSource<'a> {
    pub(super) file: &'a str,
    pub(super) bytes: &'a [u8],
    pub(super) outline: &'a Outline,
    pub(super) index: Option<usize>,
    pub(super) plugin: &'a mut FormatPlugin,
    pub(super) definitions: &'a TagDefinitions,
    pub(super) project_tags: Option<(&'a views::ActionTags, &'a Outline)>,
    pub(super) disabled_actions: &'a BTreeMap<String, BTreeSet<String>>,
}

impl Selection {
    pub(super) fn edit_source(&mut self) -> EditSource<'_> {
        EditSource {
            file: &self.file,
            bytes: &self.bytes,
            outline: &self.outline,
            index: self.index,
            plugin: &mut self.plugin,
            definitions: &self.definitions,
            project_tags: Some((
                &self.tags,
                self.tag_outline.as_ref().unwrap_or(&self.outline),
            )),
            disabled_actions: &self.disabled_actions,
        }
    }
}

pub(crate) fn inspect_single(
    plugin: FormatPlugin,
    file: &str,
    bytes: &[u8],
    node: &str,
    revision: &str,
) -> io::Result<AvailableActions> {
    with_single_source(plugin, file, bytes, node, |source| {
        let mut properties = source.available_properties()?;
        properties.retain(|property| property.node_path == node);
        Ok(AvailableActions {
            revision: revision.to_owned(),
            set_property: properties,
            node_edits: source.node_action_offers()?,
            ..Default::default()
        })
    })
}

fn with_single_source<T>(
    mut plugin: FormatPlugin,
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
    let mut definitions = TagDefinitions::default();
    let formats = plugin.tag_definitions().map_err(io::Error::other)?;
    tag_definitions::extend_document(&mut definitions, &plugin.name, formats, &outline);
    inspect(&mut EditSource {
        file,
        bytes,
        outline: &outline,
        index: Some(index),
        plugin: &mut plugin,
        definitions: &definitions,
        project_tags: None,
        disabled_actions: &BTreeMap::new(),
    })
}

pub(crate) fn prepare_single_edit(
    plugin: FormatPlugin,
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
    with_single_source(plugin, file, bytes, &target.node, |source| {
        match target.kind.writer() {
            EditKind::Source { .. } if target.kind.unset_declaration().is_some() => {
                source.prepare_unset(target, active)
            }
            EditKind::Source { .. } => {
                target
                    .kind
                    .validate_reset(
                        &target.row_name,
                        source
                            .definitions
                            .property_definition(&target.row_name)
                            .as_ref(),
                        value,
                    )
                    .map_err(io::Error::other)?;
                source.prepare_property(
                    &target.node,
                    &target.field,
                    value,
                    Some((&target.row_name, active)),
                )
            }
            EditKind::NodeSource { action, .. } => {
                source.prepare_contents(*action, value, Some((target, active)))
            }
            _ => Err(io::Error::other("This edit requires a project.")),
        }
    })
}
