//! Save one existing field using the same source and plugin context as the browser.

use std::io;
use std::path::Path;

use ardent_core::actions::SourceActions;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, SaveError, SaveResult};
use ardent_core::structure;
use ardent_core::tags::{TAG_VIEW, TagDefinitions, ValueType};
use ardent_core::view::{AnchorIndex, FieldValue, ViewEntry};
use ardent_format::{FormatPlugin, MAX_SOURCE_BYTES, ViewPlugin};

use super::{
    Context, Contribution, SourceInputs, context, files, identity, read_regular, resolve, tags,
    view_path,
};
use crate::sync::{self, CacheNames, Report, Run, actions};

#[cfg(test)]
pub(crate) fn save_edit(
    project: &sync::Project,
    target: &EditTarget,
    value: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    save_edit_with_result(project, target, value, active, |_| {})
        .map(|_| ())
        .map_err(io::Error::other)
}

pub(crate) fn save_edit_with_result(
    project: &sync::Project,
    target: &EditTarget,
    value: &str,
    active: &dyn Fn() -> bool,
    saved_definitions: impl FnOnce(TagDefinitions),
) -> SaveResult {
    if matches!(target.kind, EditKind::Command { .. })
        && !matches!(
            target.kind.writer(),
            EditKind::Tag { .. } | EditKind::UnsetTag { .. } | EditKind::Stored
        )
    {
        return Err(stale().into());
    }
    if target.kind.restoring()
        && (!value.is_empty()
            || !matches!(
                target.kind.writer(),
                EditKind::Tag { .. }
                    | EditKind::UnsetTag { .. }
                    | EditKind::TagField { .. }
                    | EditKind::Declaration {
                        field: DeclarationField::PropertyFormula,
                        ..
                    }
                    | EditKind::LocalDeclaration {
                        field: DeclarationField::PropertyFormula,
                        ..
                    }
            ))
    {
        return Err(stale().into());
    }
    if target.kind.unset_declaration().is_some()
        && (!value.is_empty()
            || !matches!(
                target.kind.writer(),
                EditKind::Source { .. }
                    | EditKind::Tag { .. }
                    | EditKind::UnsetTag { .. }
                    | EditKind::TagField { .. }
                    | EditKind::Stored
                    | EditKind::UnsetStored { .. }
                    | EditKind::AssignedTags { .. }
                    | EditKind::Declaration { .. }
                    | EditKind::LocalDeclaration { .. }
                    | EditKind::ChildDefault { .. }
            ))
    {
        return Err(stale().into());
    }
    match target.kind.writer() {
        EditKind::ActionEnabled { revision } => {
            project.set_action_enabled(target, revision, value, active)?;
            return Ok(None);
        }
        EditKind::Source { revision, .. } | EditKind::ReviewedSource { revision, .. } => {
            let changed = if target.kind.unset_declaration().is_some() {
                project.unset_source_field(target, revision, active)?
            } else if let EditKind::ReviewedSource { digest, .. } = &target.kind {
                project.set_reviewed_source_field(target, revision, value, digest, active)?
            } else {
                project.set_source_field(target, revision, value, active)?
            };
            return match changed.refresh_error {
                Some(error) => Err(SaveError::Sync {
                    node_path: changed.node_path,
                    error,
                }),
                None => Ok((changed.node_path != target.node).then_some(changed.node_path)),
            };
        }
        EditKind::SyncDirectory(directory) => {
            sync::source::retry_directory(&project.root, directory, None)?;
            return Ok(None);
        }
        EditKind::RefreshSource => {
            return project
                .clone()
                .refresh(&target.node)
                .map(|()| Some(target.node.clone()))
                .map_err(|error| SaveError::Sync {
                    node_path: target.node.clone(),
                    error: error.to_string(),
                });
        }
        _ => {}
    }
    let report = sync::run_at(
        project,
        Run::Edit(sync::Edit {
            target,
            value,
            active,
        }),
    )
    .map_err(save_error)?;
    saved_definitions(report.tag_definitions);
    Ok(None)
}

fn save_error(error: sync::SyncError) -> SaveError {
    match error {
        sync::SyncError::Edit(outcome) => outcome,
        other => SaveError::Rejected(other.into()),
    }
}

mod local_declaration;
mod stored;
pub(super) mod unset;

fn stale() -> io::Error {
    io::Error::other(
        "This property changed or is no longer editable. Reopen it to edit the current value.",
    )
}

fn check_command(
    report: &Report,
    plugins: &[ViewPlugin],
    target: &EditTarget,
    draft: &str,
) -> io::Result<()> {
    let EditKind::Command {
        id,
        provider,
        declaration,
        kind,
        writer,
        ..
    } = &target.kind
    else {
        return Err(stale());
    };
    let ValueType::Plugin(name) = kind else {
        return Err(stale());
    };
    let definitions = &report.tag_definitions;
    let same_property = match writer.as_ref() {
        EditKind::Tag {
            declaration: ty, ..
        }
        | EditKind::UnsetTag {
            declaration: ty, ..
        } if target.plugin == TAG_VIEW && ty == kind => {
            let key = target
                .field
                .strip_prefix("@self.")
                .map(|field| format!("@self:{}.{field}", target.entry));
            key.as_deref().unwrap_or(&target.field) == declaration
        }
        EditKind::Stored => {
            plugins
                .iter()
                .find(|p| p.name == target.plugin)
                .and_then(|p| p.property_declaration(&target.row_name))
                == Some(declaration.as_str())
                && definitions
                    .property_definition(declaration)
                    .and_then(|d| d.kind())
                    == Some(*kind)
        }
        _ => false,
    };
    if !same_property
        || target.original.is_empty()
        || !definitions
            .commands(definitions.property_base(Some(*kind)), &[])
            .contains_key(id)
        || report.values.command_revision(name.as_str(), id.as_str()) != Some(provider.as_str())
    {
        return Err(stale());
    }
    for value in [target.original.as_str(), draft] {
        report
            .values
            .parse(name.as_str(), value)
            .map_err(io::Error::other)?;
    }
    Ok(())
}

pub(in crate::sync) fn commit(
    root: &Path,
    report: &Report,
    format: Option<&mut FormatPlugin>,
    plugins: &mut [ViewPlugin],
    target: &EditTarget,
    draft: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let format = format.ok_or_else(stale)?;
    let (context, mut files) = snapshot(root, report, plugins, target)?;
    let outline = context.outlines.get(&target.file).ok_or_else(stale)?;
    let index = context.index();
    let path = view_path(&target.file, &target.plugin);
    let project = root.parent().ok_or_else(stale)?;
    let bytes = read_regular(project, Path::new(&target.file))?;
    let hash = structure::content_hash(&bytes);
    if context.source_hashes.get(&target.file) != Some(&hash) {
        return Err(stale());
    }
    if let EditKind::Command { revision, .. } = &target.kind {
        let positions =
            identity::positions(root, &files, &report.tag_definitions)?.remove(&target.file);
        if identity::with_suffix(actions::action_revision(format, &hash), positions) != *revision {
            return Err(stale());
        }
        check_command(report, plugins, target, draft)?;
    }
    if target.entry.is_empty() && matches!(target.kind, EditKind::AddProperty { .. }) {
        let revision = actions::action_revision(format, &hash);
        let positions =
            identity::positions(root, &files, &report.tag_definitions)?.remove(&target.file);
        if identity::with_suffix(revision, positions) != target.original {
            return Err(stale());
        }
    }
    if target.kind.restoring()
        && matches!(
            target.kind.writer(),
            EditKind::Tag { .. } | EditKind::UnsetTag { .. }
        )
    {
        let mut candidate = files.get(&path).ok_or_else(stale)?.view.clone();
        let entry = candidate
            .entries
            .iter_mut()
            .find(|e| e.id.as_deref() == Some(&target.entry))
            .ok_or_else(stale)?;
        let definition = report
            .tag_definitions
            .entry_property_definition(entry, &target.field)
            .ok_or_else(stale)?;
        if definition.required
            || report.tag_definitions.custom_formula(&definition).is_some()
            || report.tag_definitions.required_on_entry(
                index.node_type(&target.node),
                entry,
                &target.field,
            )
        {
            entry.fields.shift_remove(&target.field);
            entry.owned_empty.remove(&target.field);
            crate::browse::validate_restore(root, report, format, plugins, target, candidate)?;
        }
    }
    if matches!(
        target.kind.writer(),
        EditKind::UnsetTag { .. } | EditKind::AssignedTags { .. } | EditKind::AddProperty { .. }
    ) {
        return unset::save(root, report, &mut files, &context, target, draft, active);
    }
    let mut plugin = plugins
        .iter_mut()
        .find(|plugin| plugin.name == target.plugin);
    let first_save = matches!(target.kind.writer(), EditKind::UnsetStored { .. });
    let new_entry = if first_save {
        stored::candidate(
            report,
            &context,
            &files,
            plugin.as_deref().ok_or_else(stale)?,
            target,
        )?
    } else {
        None
    };
    if new_entry.is_none() {
        let mut owners = files
            .values()
            .flat_map(|file| &file.view.entries)
            .filter(|entry| entry.id.as_deref() == Some(&target.entry));
        if owners.next().is_none() || owners.next().is_some() {
            return Err(stale());
        }
    }
    let stored_definition = if let Some(key) = plugin
        .as_ref()
        .and_then(|p| p.property_declaration(&target.row_name))
    {
        let base = index.node_type(&target.node).ok_or_else(stale)?;
        let assigned = if report.tag_definitions.has_requirement(key) {
            stored::assignment(report, &context, &files, target, base)?
        } else {
            Vec::new()
        };
        report.tag_definitions.property_for(base, &assigned, key)
    } else {
        None
    };
    let stored = files.entry(path.clone()).or_default();
    let mut view = std::mem::take(&mut stored.view);
    let entry = if let Some(new_entry) = new_entry {
        let id = new_entry.id.clone();
        view.insert_by_id(new_entry);
        view.entries
            .iter_mut()
            .find(|entry| entry.id == id)
            .ok_or_else(stale)?
    } else {
        view.entries
            .iter_mut()
            .find(|entry| entry.id.as_deref() == Some(&target.entry))
            .ok_or_else(stale)?
    };
    let node = index
        .display_target(&target.file, &entry.anchor)
        .filter(|&i| outline.nodes[i].path == target.node)
        .ok_or_else(stale)?;
    if matches!(target.kind.writer(), EditKind::LocalDeclaration { .. }) {
        local_declaration::replace(root, report, entry, target, draft, &index)?;
    } else if target.plugin == TAG_VIEW {
        replace_tag_field(root, report, entry, target, draft, &index)?;
        check_formula_input(root, report, target, &view, index.node_type(&target.node))?;
    } else {
        let plugin = plugin.take().ok_or_else(stale)?;
        let source_nodes = || outline.nodes.iter().filter(|n| n.source_range().is_some());
        let source_index = source_nodes().position(|n| n.path == outline.nodes[node].path);
        let mut source = if source_index.is_some() {
            SourceInputs::from(
                format
                    .source_values(&bytes, source_nodes().count())
                    .map_err(io::Error::other)?,
            )
        } else {
            SourceInputs::default()
        };
        if let Some(i) = source_index {
            source.include_source(i, &outline.nodes[node], &bytes, &report.tag_definitions);
        }
        let properties = source_index
            .map(|i| source.for_view(i, &outline.nodes[node].type_tag))
            .unwrap_or_default();
        if let Some(key) = target.kind.unset_declaration()
            && (plugin.property_declaration(&target.row_name) != Some(key)
                || stored_definition.as_ref().is_none_or(|d| d.required))
        {
            return Err(stale());
        }
        let value_type = stored_definition
            .as_ref()
            .and_then(|definition| definition.kind());
        let validate = |text: &str| -> io::Result<()> {
            if stored_definition
                .as_ref()
                .is_some_and(|def| def.required && def.parse(text).is_none())
            {
                return Err(io::Error::other(format!("{} is required", target.row_name)));
            }
            if let Some(ValueType::Plugin(name)) = value_type {
                report.values.parse(&name, text).map_err(io::Error::other)?;
            }
            Ok(())
        };
        if target.kind.unset_declaration().is_none() {
            validate(draft)?;
        }
        stored::apply(
            plugin,
            entry,
            target,
            draft,
            &index,
            &format.namespace,
            &properties,
        )?;
        if matches!(target.kind, EditKind::Command { .. })
            && !matches!(entry.fields.get(&target.field),Some(FieldValue::Text(accepted)) if accepted==draft)
        {
            return Err(stale());
        }
        if let Some(FieldValue::Text(accepted)) = entry.fields.get(&target.field) {
            validate(accepted)?;
        }
    }
    let key = plugins
        .iter()
        .find(|p| p.name == target.plugin)
        .and_then(|p| p.property_declaration(&target.row_name))
        .unwrap_or(&target.field);
    crate::browse::check_view_rules(root, report, target, &view, key, draft)?;
    stored.save_checked(root, &path, view, MAX_SOURCE_BYTES, || {
        if !active() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "The edit closed.",
            ));
        }
        if (report.tag_definitions.has_invariants()
            || report.tag_definitions.has_preconditions()
            || first_save
            || target.kind.restoring()
            || matches!(target.kind, EditKind::Command { .. })
            || matches!(target.kind.writer(), EditKind::LocalDeclaration { .. }))
            && read_regular(project, Path::new(&target.file))? != bytes
        {
            return Err(stale());
        }
        Ok(())
    })
}

pub(super) fn snapshot(
    root: &Path,
    report: &Report,
    plugins: &mut [ViewPlugin],
    target: &EditTarget,
) -> io::Result<(Context, files::Files)> {
    let mut context = Context::read(root, &report.files)?;
    let mut errors = Vec::new();
    let (files, mut unreadable) = files::discover(root, CacheNames::default(), &mut errors)?;
    let path = view_path(&target.file, &target.plugin);
    let pending = files::pending_endpoints(root)?;
    if super::blocked(root, &path, &pending) {
        return Err(io::Error::other(
            "This view file has a pending move. Retry after sync recovers it.",
        ));
    }
    unreadable.extend(pending);
    super::children::project(
        root,
        &mut context,
        &files,
        &unreadable,
        &report.tag_definitions,
        report.outlines_complete,
    )?;
    let index = context.index();
    let candidates = resolve::entries(
        root,
        &files,
        &context,
        (&index, &report.tag_definitions),
        false,
        &mut unreadable,
        &mut errors,
    )?;
    let check_rules =
        report.tag_definitions.has_invariants() || report.tag_definitions.has_preconditions();
    if super::blocked(root, &path, &unreadable)
        || ((check_rules || matches!(target.kind.writer(), EditKind::UnsetStored { .. }))
            && super::blocked(root, &view_path(&target.file, TAG_VIEW), &unreadable))
    {
        return Err(stale());
    }
    if matches!(
        target.kind.writer(),
        EditKind::UnsetTag { .. } | EditKind::AssignedTags { .. } | EditKind::AddProperty { .. }
    ) {
        unset::validate(report, &context, &files, target)?;
    } else if target.plugin == TAG_VIEW || check_rules {
        let mut assignments = files
            .iter()
            .filter(|(path, _)| tags::is_tag_file(path))
            .flat_map(|(_, file)| &file.view.entries)
            .filter(|entry| {
                let mut link = entry.anchor.link.clone();
                resolve::anchor(&index, &mut link, report.outlines_complete).is_some()
                    && link.path == target.node
            });
        if let Some(entry) = assignments.next() {
            if assignments.next().is_some() {
                return Err(io::Error::other(tags::duplicate(&target.node)));
            }
            if check_rules {
                tags::assignment(
                    &report.tag_definitions,
                    index.node_type(&target.node),
                    entry,
                )
                .map_err(io::Error::other)?;
            }
        } else if target.plugin == TAG_VIEW {
            return Err(stale());
        }
    }
    context::install(&context, &candidates, plugins, &mut errors)?;
    Ok((context, files))
}

fn check_formula_input(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    view: &ardent_core::view::ViewFile,
    base: Option<&str>,
) -> io::Result<()> {
    if target.kind.restoring() || target.kind.unset_declaration().is_some() {
        return Ok(());
    }
    let definitions = &report.tag_definitions;
    let entry = view
        .entries
        .iter()
        .find(|entry| entry.anchor.link.path == target.node)
        .ok_or_else(stale)?;
    if definitions.required_on_entry(base, entry, &target.field)
        && definitions
            .entry_property_definition(entry, &target.field)
            .is_some_and(|def| definitions.custom_formula(&def).is_some())
    {
        let doc = crate::browse::requirement_candidate(
            root,
            report,
            definitions,
            &target.file,
            view.clone(),
        )?;
        crate::browse::check_calculation(&doc, &target.node, &target.field)?;
    }
    Ok(())
}

fn replace_tag_field(
    root: &Path,
    report: &Report,
    entry: &mut ViewEntry,
    target: &EditTarget,
    draft: &str,
    index: &AnchorIndex<'_>,
) -> io::Result<()> {
    let definitions = &report.tag_definitions;
    let assignment = tags::assignment(definitions, index.node_type(&target.node), entry)
        .map_err(io::Error::other)?;
    let EditKind::Tag {
        declaration,
        original,
    } = target.kind.writer()
    else {
        return Err(stale());
    };
    if target.row_name != target.field
        || entry.fields.get(&target.field) != Some(original)
        || !assignment
            .properties
            .iter()
            .any(|p| p.key == target.field && p.kind == *declaration && p.value == target.original)
    {
        return Err(stale());
    }
    let mut definition = definitions
        .entry_property_definition(entry, &target.field)
        .ok_or_else(stale)?;
    definition.required |=
        definitions.required_on_entry(index.node_type(&target.node), entry, &target.field);
    if let EditKind::RestoreValue { formula, .. } = &target.kind {
        if definitions.formula(&definition) != formula.as_deref() {
            return Err(stale());
        }
        entry.fields.shift_remove(&target.field);
        index.update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
        return Ok(());
    }
    if let Some(key) = target.kind.unset_declaration() {
        if key != target.field || definition.required {
            return Err(stale());
        }
        entry.fields.shift_remove(key);
        entry.owned_empty.insert(key.into());
        index.update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
        return Ok(());
    }
    definition.required &= definitions.custom_formula(&definition).is_none();
    super::reference_choices::validate(root, report, &definition, draft)?;
    if draft == target.original {
        return Ok(());
    }
    let value = definition.parse(draft).ok_or_else(|| {
        if draft.is_empty() && definition.required {
            io::Error::other(format!("{} is required", target.field))
        } else {
            io::Error::other(format!(
                "{}: expected a permitted {declaration} value",
                target.field
            ))
        }
    })?;
    entry.fields.insert(target.field.clone(), value);
    if target.original.contains("@[") || draft.contains("@[") {
        index.update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
    }
    Ok(())
}

fn replace_field(
    plugin: &mut ViewPlugin,
    entry: &mut ViewEntry,
    target: &EditTarget,
    draft: &str,
    index: &AnchorIndex<'_>,
) -> io::Result<()> {
    let Some(FieldValue::Text(value)) = entry.fields.get_mut(&target.field) else {
        return Err(stale());
    };
    if *value != target.original {
        return Err(stale());
    }
    *value = plugin
        .validate_edit(&target.field, draft)
        .map_err(io::Error::other)?;
    let checked = plugin.check(&entry.fields).map_err(io::Error::other)?;
    let Some(FieldValue::Text(accepted)) = checked.get(&target.field) else {
        return Err(stale());
    };
    entry
        .fields
        .insert(target.field.clone(), FieldValue::Text(accepted.clone()));
    if !entry.fields.iter().eq(checked.iter()) {
        return Err(io::Error::other(
            "Validating this edit would change additional stored data.",
        ));
    }
    if target.original.contains("@[") || accepted.contains("@[") {
        index.update_refs_after_edit(entry, None);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
