//! Fill a declared instance field after rechecking the assignment and inherited value under the project lock.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::properties::{EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::{TAG_VIEW, ValueType};
use ardent_core::view::{self, Anchor, FieldValue, Fields, Status, ViewEntry};
use ardent_core::{outline, structure};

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
    // A blank display can also mean no stored String. Saving an empty String takes ownership.
    if matches!(target.kind, EditKind::UnsetTag { .. })
        && !draft.is_empty()
        && draft == target.original
        && report
            .tag_definitions
            .property_definition(&target.field)
            .is_some_and(|definition| {
                matches!(
                    report.tag_definitions.formula(&definition),
                    None | Some("replace(this)")
                )
            })
    {
        return Ok(());
    }
    let view = candidate(root, report, files, context, target, draft)?;
    let path = view_path(&target.file, TAG_VIEW);
    if !active() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "The edit closed.",
        ));
    }
    let project = root.parent().ok_or_else(stale)?;
    let source = super::read_regular(project, Path::new(&target.file))?;
    if context.source_hashes.get(&target.file) != Some(&structure::content_hash(&source)) {
        return Err(stale());
    }
    files
        .get_mut(&path)
        .ok_or_else(stale)?
        .save(root, &path, view)
}

pub(in crate::sync::views) fn candidate(
    root: &Path,
    report: &Report,
    files: &mut files::Files,
    context: &Context,
    target: &EditTarget,
    draft: &str,
) -> io::Result<view::ViewFile> {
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
            properties: Default::default(),
            owned_empty: Default::default(),
            requires: Vec::new(),
            disabled_action_candidates: Default::default(),
            refs: Vec::new(),
        });
    }
    let entry = view
        .entries
        .iter_mut()
        .find(|e| e.id.as_deref() == Some(&id))
        .ok_or_else(stale)?;
    apply_to_entry(root, report, context, target, draft, entry)?;
    if matches!(target.kind.writer(), EditKind::AssignedTags { .. }) {
        let candidate =
            super::super::requirements::assign(root, report, context, files, target, view)?;
        let updated = candidate
            .entries
            .iter()
            .find(|e| e.id.as_deref() == Some(&id))
            .ok_or_else(stale)?;
        tags::assignment(&report.tag_definitions, Some(&item.type_tag), updated)
            .map_err(io::Error::other)?;
        let tags = serde_json::to_string(&updated.assigned_tags())?;
        crate::browse::check_view_rules(
            root,
            report,
            target,
            &candidate,
            "system.root.tags",
            &tags,
        )?;
        return Ok(candidate);
    }
    tags::assignment(&report.tag_definitions, Some(&item.type_tag), entry)
        .map_err(io::Error::other)?;
    if matches!(target.kind.writer(), EditKind::UnsetTag { .. }) {
        super::check_formula_input(root, report, target, &view, Some(&item.type_tag))?;
    }
    crate::browse::check_view_rules(root, report, target, &view, &target.field, draft)?;
    Ok(view)
}

fn apply_to_entry(
    root: &Path,
    report: &Report,
    context: &Context,
    target: &EditTarget,
    draft: &str,
    entry: &mut ViewEntry,
) -> io::Result<()> {
    let definitions = &report.tag_definitions;
    match target.kind.writer() {
        EditKind::AssignedTags { tags, .. } => {
            if tags.is_empty() || target.kind.unset_declaration().is_some() {
                entry.fields.shift_remove("tags");
                entry.owned_empty.insert("system.root.tags".into());
            } else {
                entry.owned_empty.remove("system.root.tags");
                entry
                    .fields
                    .insert("tags".into(), FieldValue::Texts(tags.clone()));
            }
        }
        EditKind::AddProperty { member, .. } => {
            definitions
                .validate_new_member(&target.field, member)
                .map_err(io::Error::other)?;
            let definition = member.property_definition();
            super::super::reference_choices::validate_fixed_choices(
                root,
                report,
                &target.field,
                &definition,
            )?;
            entry
                .properties
                .insert(target.field.clone(), member.clone());
            if let Some(value) = member.initial_list_value() {
                entry
                    .fields
                    .insert(format!("@self.{}", target.field), value);
            }
            if definition.kind().map(ValueType::choice_kind) == Some(ValueType::Reference)
                && (definition.default.is_some() || definition.choices.allowed().is_some())
            {
                context
                    .index()
                    .update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
            }
        }
        EditKind::UnsetTag { .. } => {
            let mut definition = definitions
                .entry_property_definition(entry, &target.field)
                .ok_or_else(stale)?;
            definition.required |= definitions.required_on_entry(
                context.index().node_type(&target.node),
                entry,
                &target.field,
            );
            if let EditKind::RestoreValue { formula, .. } = &target.kind {
                if definitions.formula(&definition) != formula.as_deref() {
                    return Err(stale());
                }
                if !entry.owned_empty.remove(&target.field) {
                    return Err(stale());
                }
                return Ok(());
            }
            if let Some(key) = target.kind.unset_declaration() {
                if key != target.field || definition.required {
                    return Err(stale());
                }
                entry.owned_empty.insert(key.into());
                return Ok(());
            }
            definition.required &= definitions.custom_formula(&definition).is_none();
            let value = definition.parse(draft).ok_or_else(|| {
                io::Error::other(format!(
                    "{}: expected a permitted {} value",
                    target.field, definition.value_type
                ))
            })?;
            super::super::reference_choices::validate(root, report, &definition, draft)?;
            entry.owned_empty.remove(&target.field);
            entry.fields.insert(target.field.clone(), value);
            if draft.contains("@[") {
                context
                    .index()
                    .update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
            }
        }
        _ => return Err(stale()),
    }
    Ok(())
}

pub(super) fn validate(
    report: &Report,
    context: &Context,
    files: &files::Files,
    target: &EditTarget,
) -> io::Result<()> {
    let (type_tag, fingerprint) = match target.kind.writer() {
        EditKind::UnsetTag {
            type_tag,
            fingerprint,
            ..
        }
        | EditKind::AssignedTags {
            type_tag,
            fingerprint,
            ..
        }
        | EditKind::AddProperty {
            owner:
                PropertyOwner::Node {
                    type_tag,
                    fingerprint,
                },
            ..
        } => (type_tag, fingerprint),
        _ => return Err(stale()),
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
    let OwnerAssignments {
        local,
        tags: labels,
    } = owner_assignments(report, context, outline, node, files, target)?;
    if !target.entry.is_empty()
        && local.and_then(|entry| entry.id.as_deref()) != Some(target.entry.as_str())
    {
        return Err(stale());
    }
    let defaults = Defaults::resolve(schema, outline, &labels);
    if matches!(target.kind, EditKind::AddProperty { .. }) {
        validate_declaration_owner(target, local, &defaults, node, type_tag)?;
    }
    if target.entry.is_empty() && local.is_some() {
        return Err(stale());
    }
    if let EditKind::AssignedTags { original, tags, .. } = target.kind.writer() {
        let saved = match local.and_then(|entry| entry.fields.get("tags")) {
            Some(FieldValue::Texts(tags)) => tags.as_slice(),
            None => &[],
            _ => return Err(stale()),
        };
        if target
            .kind
            .unset_declaration()
            .is_some_and(|key| key != target.field)
            || target.field != "system.root.tags"
            || saved != original
            || tags.iter().collect::<std::collections::BTreeSet<_>>().len() != tags.len()
        {
            return Err(stale());
        }
        return Ok(());
    }
    let EditKind::UnsetTag {
        declaration,
        label_formula,
        ..
    } = target.kind.writer()
    else {
        return Ok(());
    };
    if local.is_some_and(|entry| entry.fields.contains_key(&target.field)) {
        return Err(stale());
    }
    let assigned = labels.get(&node).map(Vec::as_slice).unwrap_or_default();
    let kind = if target.field.starts_with("@self.") {
        local
            .and_then(|entry| schema.entry_property_definition(entry, &target.field))
            .and_then(|def| def.kind())
    } else {
        schema
            .writable_instance_members(type_tag, assigned)
            .map_err(io::Error::other)?
            .get(&target.field)
            .copied()
    };
    if kind != Some(*declaration) {
        return Err(stale());
    }
    let current = if local.is_some_and(|entry| entry.owned_empty.contains(&target.field)) {
        Some(String::new())
    } else if target.field == "system.root.show-when-empty" {
        Some(defaults.show_when_empty(node, type_tag).to_string())
    } else {
        defaults
            .value(node, &target.field)
            .map(str::to_owned)
            .or_else(|| schema.prototype_value(type_tag, assigned, &target.field))
    };
    let (original, formula) = match current {
        None if target.field == "system.node.label" => {
            schema.computed_label_for_edit(type_tag, assigned)
        }
        _ => (current.unwrap_or_default(), None),
    };
    if target.original != original || *label_formula != formula {
        return Err(stale());
    }
    Ok(())
}

#[derive(Default)]
struct OwnerAssignments<'a> {
    local: Option<&'a ViewEntry>,
    tags: BTreeMap<usize, Vec<String>>,
}

fn owner_assignments<'a>(
    report: &Report,
    context: &Context,
    outline: &outline::Outline,
    node: usize,
    files: &'a files::Files,
    target: &EditTarget,
) -> io::Result<OwnerAssignments<'a>> {
    let schema = &report.tag_definitions;
    let parent = outline::parent_path(&target.node)
        .filter(|_| schema.has_child_defaults())
        .and_then(|path| outline.nodes.iter().position(|n| n.path == path));
    let path = view_path(&target.file, TAG_VIEW);
    let index = context.index();
    let mut assignments = OwnerAssignments::default();
    for (stored_path, stored) in files.iter().filter(|(p, _)| tags::is_tag_file(p)) {
        for entry in &stored.view.entries {
            let mut link = entry.anchor.link.clone();
            if resolve::anchor(&index, &mut link, report.outlines_complete).is_none() {
                continue;
            }
            let owner = if link.path == target.node {
                if matches!(
                    target.kind.writer(),
                    EditKind::AddProperty { .. } | EditKind::AssignedTags { .. }
                ) && (link.status != Status::Confirmed
                    || entry.anchor.link.status != Status::Confirmed
                    || entry.anchor.link.path != target.node)
                {
                    return Err(io::Error::other(
                        "The property owner moved or has an unconfirmed anchor.",
                    ));
                }
                assignments.local = Some(entry);
                node
            } else if let Some(parent) = parent.filter(|&p| outline.nodes[p].path == link.path) {
                parent
            } else {
                continue;
            };
            if stored_path != &path {
                return Err(stale());
            }
            let assigned = tags::assignment(schema, Some(&outline.nodes[owner].type_tag), entry)
                .map_err(io::Error::other)?;
            let ids = assigned
                .tags
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>();
            if assignments.tags.insert(owner, ids).is_some() {
                return Err(io::Error::other(tags::duplicate(&link.path)));
            }
        }
    }
    Ok(assignments)
}

fn validate_declaration_owner(
    target: &EditTarget,
    local: Option<&ViewEntry>,
    defaults: &Defaults<'_>,
    node: usize,
    type_tag: &str,
) -> io::Result<()> {
    if local.is_some_and(|entry| entry.properties.contains_key(&target.field)) {
        return Err(io::Error::other(format!(
            "{}: property {:?} is already declared",
            target.node, target.field
        )));
    }
    let local_final = local.and_then(|entry| entry.fields.get("system.tag.final"));
    let is_final = match local_final {
        Some(FieldValue::Flag(flag)) => *flag,
        Some(_) => return Err(stale()),
        None => {
            defaults
                .value(node, "system.tag.final")
                .map(str::to_owned)
                .or_else(|| {
                    defaults
                        .schema
                        .prototype_value(type_tag, &[], "system.tag.final")
                })
                .as_deref()
                == Some("true")
        }
    };
    if is_final {
        return Err(io::Error::other(format!(
            "{} is final and cannot declare another property",
            target.node
        )));
    }
    Ok(())
}
