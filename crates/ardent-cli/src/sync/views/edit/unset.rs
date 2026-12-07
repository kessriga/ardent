//! Fill a declared instance field after rechecking the assignment and inherited value under the project lock.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::outline;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{self, Anchor, Fields, ViewEntry};

use super::{Context, Report, files, resolve, stale, tags, view_path};
use crate::sync::views::Defaults;

pub(super) fn save(
    root: &Path,
    report: &Report,
    files: &mut files::Files,
    context: &Context,
    target: &EditTarget,
    draft: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let EditKind::UnsetTag { declaration, .. } = &target.kind else {
        return Err(stale());
    };
    if draft == target.original {
        return Ok(());
    }
    let value = declaration
        .parse(draft)
        .ok_or_else(|| io::Error::other(format!("{}: expected {declaration:?}", target.field)))?;
    let outline = context.outlines.get(&target.file).ok_or_else(stale)?;
    let item = outline
        .nodes
        .iter()
        .find(|n| n.path == target.node)
        .ok_or_else(stale)?;
    let path = view_path(&target.file, TAG_VIEW);
    let id = if target.entry.is_empty() {
        let mut used = files
            .values()
            .flat_map(|f| f.view.entries.iter().filter_map(|e| e.id.clone()))
            .collect();
        view::fresh_id(&mut used)
    } else {
        if files
            .values()
            .flat_map(|f| &f.view.entries)
            .filter(|e| e.id.as_deref() == Some(&target.entry))
            .count()
            != 1
        {
            return Err(stale());
        }
        target.entry.clone()
    };
    let stored = files.entry(path.clone()).or_default();
    let mut view = std::mem::take(&mut stored.view);
    if target.entry.is_empty() {
        view.insert_by_id(ViewEntry {
            id: Some(id.clone()),
            created: Some(view::creation_time()),
            anchor: Anchor::for_node(item),
            fields: Fields::default(),
            disabled_action_candidates: Default::default(),
            refs: Vec::new(),
        });
    }
    let entry = view
        .entries
        .iter_mut()
        .find(|e| e.id.as_deref() == Some(&id))
        .ok_or_else(stale)?;
    entry.fields.insert(target.field.clone(), value);
    tags::assignment(&report.tag_definitions, Some(&item.type_tag), &entry.fields)
        .map_err(io::Error::other)?;
    if draft.contains("@[") {
        context.index().update_refs_after_edit(entry);
    }
    if !active() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "The edit closed.",
        ));
    }
    stored.save(root, &path, view)
}

pub(super) fn validate(
    report: &Report,
    context: &Context,
    files: &files::Files,
    target: &EditTarget,
) -> io::Result<()> {
    let EditKind::UnsetTag {
        declaration,
        type_tag,
        fingerprint,
    } = &target.kind
    else {
        return Err(stale());
    };
    if target.plugin != TAG_VIEW || target.row_name != target.field {
        return Err(stale());
    }
    let outline = context.outlines.get(&target.file).ok_or_else(stale)?;
    let node = outline
        .nodes
        .iter()
        .position(|n| {
            n.path == target.node && n.fingerprint == *fingerprint && n.type_tag == *type_tag
        })
        .ok_or_else(stale)?;
    let schema = &report.tag_definitions;
    let parent = outline::parent_path(&target.node)
        .filter(|_| schema.has_child_defaults())
        .and_then(|path| outline.nodes.iter().position(|n| n.path == path));
    let path = view_path(&target.file, TAG_VIEW);
    let index = context.index();
    let mut labels = BTreeMap::new();
    for (stored_path, stored) in files.iter().filter(|(p, _)| tags::is_tag_file(p)) {
        for entry in &stored.view.entries {
            let mut link = entry.anchor.link.clone();
            if resolve::anchor(&index, &mut link, report.outlines_complete).is_none() {
                continue;
            }
            let owner = if link.path == target.node {
                if entry.id.as_deref() != Some(&target.entry)
                    || entry.fields.contains_key(&target.field)
                {
                    return Err(stale());
                }
                node
            } else if let Some(parent) = parent.filter(|&p| outline.nodes[p].path == link.path) {
                parent
            } else {
                continue;
            };
            if stored_path != &path {
                return Err(stale());
            }
            let assigned =
                tags::assignment(schema, Some(&outline.nodes[owner].type_tag), &entry.fields)
                    .map_err(io::Error::other)?;
            let ids = assigned
                .tags
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            if labels.insert(owner, ids).is_some() {
                return Err(io::Error::other(tags::duplicate(&link.path)));
            }
        }
    }
    if labels.contains_key(&node) == target.entry.is_empty() {
        return Err(stale());
    }
    let assigned = labels.get(&node).map(Vec::as_slice).unwrap_or_default();
    let members = schema
        .writable_instance_members(type_tag, assigned)
        .map_err(io::Error::other)?;
    if members.get(&target.field) != Some(declaration) {
        return Err(stale());
    }
    let defaults = Defaults::resolve(schema, outline, &labels);
    let current = if target.field == "root.show-when-empty" {
        defaults.show_when_empty(node, type_tag).to_string()
    } else {
        defaults
            .value(node, &target.field)
            .unwrap_or_default()
            .into()
    };
    if target.original != current {
        return Err(stale());
    }
    Ok(())
}
