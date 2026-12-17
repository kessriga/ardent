//! Recheck ownership and the anchor before initializing a stored-view property.
use std::io;

use ardent_core::properties::{EditKind, EditTarget, Property};
use ardent_core::view::{self, Anchor, AnchorIndex, FieldValue, Fields, ViewEntry};
use ardent_format::ViewPlugin;

use super::{Context, Contribution, Report, files, replace_field, resolve, stale, tags, view_path};
use crate::sync::views::plugin_name;
use ardent_core::tags::TAG_VIEW;

pub(super) fn assignment(
    report: &Report,
    context: &Context,
    files: &files::Files,
    target: &EditTarget,
    base: &str,
) -> io::Result<Vec<String>> {
    let definitions = &report.tag_definitions;
    let tag_path = view_path(&target.file, TAG_VIEW);
    let index = context.index();
    let mut assigned = None;
    for (stored_path, stored) in files.iter().filter(|(path, _)| tags::is_tag_file(path)) {
        for entry in &stored.view.entries {
            let mut link = entry.anchor.link.clone();
            if resolve::anchor(&index, &mut link, report.outlines_complete)
                != Some(target.file.as_str())
                || link.path != target.node
            {
                continue;
            }
            if stored_path != &tag_path || assigned.is_some() {
                return Err(io::Error::other(tags::duplicate(&target.node)));
            }
            let assignment =
                tags::assignment(definitions, Some(base), entry).map_err(io::Error::other)?;
            assigned = Some(
                assignment
                    .tags
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>(),
            );
        }
    }
    Ok(assigned.unwrap_or_default())
}

pub(super) fn candidate(
    report: &Report,
    context: &Context,
    files: &files::Files,
    plugin: &ViewPlugin,
    target: &EditTarget,
) -> io::Result<Option<ViewEntry>> {
    let EditKind::UnsetStored {
        declaration,
        fingerprint,
    } = target.kind.writer()
    else {
        return Err(stale());
    };
    let (_, row_name) = declaration.rsplit_once('.').ok_or_else(stale)?;
    let outline = context.outlines.get(&target.file).ok_or_else(stale)?;
    let node = outline
        .nodes
        .iter()
        .find(|node| node.path == target.node && node.fingerprint == *fingerprint)
        .ok_or_else(stale)?;
    let definitions = &report.tag_definitions;
    if !target.original.is_empty()
        || target.row_name != row_name
        || plugin.writable_property(declaration) != Some(&target.field)
    {
        return Err(stale());
    }

    let index = context.index();
    let assigned = assignment(report, context, files, target, &node.type_tag)?;
    let members = definitions
        .property_keys(&node.type_tag, &assigned)
        .map_err(io::Error::other)?;
    if !members.contains(declaration) {
        return Err(stale());
    }

    let path = view_path(&target.file, &target.plugin);
    let mut found = false;
    for (stored_path, stored) in files {
        if plugin_name(stored_path)? != target.plugin {
            continue;
        }
        for entry in &stored.view.entries {
            let mut link = entry.anchor.link.clone();
            let resolved = resolve::anchor(&index, &mut link, report.outlines_complete);
            let resolves_here = resolved == Some(target.file.as_str()) && link.path == target.node;
            let displays_here = stored_path == &path
                && index
                    .display_target(&target.file, &entry.anchor)
                    .is_some_and(|i| outline.nodes[i].path == target.node);
            if !resolves_here && !displays_here {
                continue;
            }
            if found
                || !resolves_here
                || !displays_here
                || target.entry.is_empty()
                || entry.id.as_deref() != Some(&target.entry)
                || entry.fields.contains_key(&target.field)
            {
                return Err(stale());
            }
            found = true;
        }
    }
    if found {
        return Ok(None);
    }
    if !target.entry.is_empty() {
        return Err(stale());
    }
    let mut used = files
        .values()
        .flat_map(|file| {
            file.view
                .entries
                .iter()
                .filter_map(|entry| entry.id.clone())
        })
        .collect();
    Ok(Some(ViewEntry {
        id: Some(view::fresh_id(&mut used)),
        created: Some(view::creation_time()),
        anchor: Anchor::for_node(node),
        fields: Fields::default(),
        properties: Default::default(),
        owned_empty: Default::default(),
        requires: Vec::new(),
        disabled_action_candidates: Default::default(),
        refs: Vec::new(),
    }))
}

pub(super) fn apply(
    plugin: &mut ViewPlugin,
    entry: &mut ViewEntry,
    target: &EditTarget,
    draft: &str,
    index: &AnchorIndex<'_>,
    namespace: &str,
    properties: &[Property],
) -> io::Result<()> {
    let first = matches!(target.kind.writer(), EditKind::UnsetStored { .. });
    let checked;
    let displayed = if first {
        if entry.fields.contains_key(&target.field) {
            return Err(stale());
        }
        if !target.entry.is_empty() {
            let current = plugin.check(&entry.fields).map_err(io::Error::other)?;
            let rows = plugin
                .properties(&current, namespace, properties)
                .map_err(io::Error::other)?;
            if rows.iter().any(|row| row.name == target.row_name) {
                return Err(stale());
            }
        }
        if let Some(key) = target.kind.unset_declaration() {
            if plugin.writable_property(key) != Some(&target.field) {
                return Err(stale());
            }
            return clear(plugin, entry, key, index);
        }
        entry
            .fields
            .insert(target.field.clone(), FieldValue::Text(String::new()));
        replace_field(plugin, entry, target, draft, index)?;
        if let EditKind::UnsetStored { declaration, .. } = target.kind.writer() {
            entry.owned_empty.remove(declaration);
        }
        &entry.fields
    } else {
        checked = plugin.check(&entry.fields).map_err(io::Error::other)?;
        &checked
    };
    let contribution =
        Contribution::load(plugin, displayed, namespace, properties).map_err(io::Error::other)?;
    if !contribution.bindings.iter().any(|(&row, field)| {
        field == &target.field && contribution.rows[row].name == target.row_name
    }) {
        return Err(stale());
    }
    if let Some(key) = target.kind.unset_declaration() {
        if entry.fields.get(&target.field) != Some(&FieldValue::Text(target.original.clone())) {
            return Err(stale());
        }
        entry.fields.shift_remove(&target.field);
        return clear(plugin, entry, key, index);
    } else if !first {
        replace_field(plugin, entry, target, draft, index)?;
    }
    Ok(())
}

fn clear(
    plugin: &mut ViewPlugin,
    entry: &mut ViewEntry,
    key: &str,
    index: &AnchorIndex<'_>,
) -> io::Result<()> {
    let checked = plugin.check(&entry.fields).map_err(io::Error::other)?;
    if !entry.fields.iter().eq(checked.iter()) {
        return Err(io::Error::other(
            "The view cannot clear this property without changing other fields.",
        ));
    }
    entry.owned_empty.insert(key.into());
    index.update_refs_after_edit(entry, None);
    Ok(())
}
