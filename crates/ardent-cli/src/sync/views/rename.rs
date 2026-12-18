//! Rename or remove a declaration and its saved uses under the project write lock.
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::structure;
use ardent_core::tags::{DISABLED_ACTIONS, MemberDefinition, TAG_VIEW, TagDefinitions};
use ardent_core::view::{FieldValue, Status, ViewEntry};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Context, children, files, read_regular, reorder, requirements, tags, view_path};
use crate::sync::{Report, config_references, definition_edit, settings};

fn stale() -> io::Error {
    io::Error::other("The property or its saved uses changed. Reopen its declaration.")
}

fn collision(name: &str) -> io::Error {
    io::Error::other(format!("A declaration or saved value already uses {name}"))
}

type Writes = BTreeMap<PathBuf, (Option<String>, String)>;

pub(super) fn inventory(root: &Path) -> io::Result<files::Files> {
    let mut errors = Vec::new();
    let (files, unreadable) =
        files::discover_matching(root, Default::default(), &mut errors, tags::is_tag_file)?;
    if !errors.is_empty() || !unreadable.is_empty() {
        return Err(io::Error::other(errors.join("\n")));
    }
    if files::pending_endpoints(root)?
        .iter()
        .any(|p| tags::is_tag_file(p))
    {
        return Err(io::Error::other(
            "Sync pending tag view moves before editing a property declaration",
        ));
    }
    Ok(files)
}

fn remove_fields(entry: &mut ViewEntry, key: &str) -> bool {
    let removed = entry.fields.shift_remove(key).is_some();
    let empty = entry.owned_empty.remove(key);
    let Some(FieldValue::Texts(actions)) = entry.fields.get_mut(DISABLED_ACTIONS) else {
        return removed || empty;
    };
    let before = actions.len();
    actions.retain(|action| {
        !action
            .split_once(' ')
            .is_some_and(|(verb, field)| matches!(verb, "set" | "set-property") && field == key)
    });
    let changed = actions.len() != before;
    if changed && actions.is_empty() {
        entry.fields.shift_remove(DISABLED_ACTIONS);
        entry.disabled_action_candidates.clear();
    }
    removed || empty || changed
}

fn rename_fields(entry: &mut ViewEntry, old: &str, new: &str) -> io::Result<bool> {
    if entry.fields.contains_key(new) || entry.owned_empty.contains(new) {
        return Err(collision(new));
    }
    let mut changed = false;
    if let Some(index) = entry.fields.get_index_of(old) {
        entry
            .fields
            .replace_index(index, new.into())
            .map_err(|_| collision(new))?;
        changed = true;
    }
    if entry.owned_empty.remove(old) {
        entry.owned_empty.insert(new.into());
        changed = true;
    }
    if let Some(FieldValue::Texts(actions)) = entry.fields.get_mut(DISABLED_ACTIONS) {
        for action in actions {
            if let Some((verb, key)) = action.split_once(' ')
                && matches!(verb, "set" | "set-property")
            {
                if key == new {
                    return Err(collision(new));
                }
                if key == old {
                    *action = format!("{verb} {new}");
                    changed = true;
                }
            }
        }
    }
    Ok(changed)
}

fn project_config(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    member: &MemberDefinition,
    name: Option<&str>,
    text: &str,
) -> io::Result<(Option<String>, String, TagDefinitions)> {
    let (owner, previous) = target.field.rsplit_once('.').ok_or_else(stale)?;
    if target.row_name != target.field || previous != target.original || !target.plugin.is_empty() {
        return Err(stale());
    }
    let parse = |text| {
        let mut config =
            settings::project(root, text, settings::Read::Browse).map_err(io::Error::other)?;
        config
            .tag_definitions
            .use_format_metadata(&report.tag_definitions);
        Ok::<_, io::Error>(config)
    };
    let config = parse(text)?;
    let defs = &config.tag_definitions;
    if defs.project_property_source(&target.field) != Some((target.entry.as_str(), member)) {
        return Err(stale());
    }
    if name == Some(previous) {
        return Ok((
            Some(target.field.clone()),
            text.to_owned(),
            config.tag_definitions,
        ));
    }
    let new = name.map(|name| format!("{owner}.{name}"));
    if let Some(new) = &new
        && defs.declared_property_definition(new).is_some()
    {
        return Err(collision(new));
    }
    let mut updated =
        definition_edit::rename_yaml::edit(text, &target.entry, &target.field, new.as_deref())?;
    if new.is_none() && !config.refs.is_empty() {
        let original = config_references::yaml::paths(text)?;
        let remaining = config_references::yaml::paths(&updated)?;
        let kept: Vec<_> = config
            .refs
            .into_iter()
            .filter(|reference| {
                !original.contains(&reference.path) || remaining.contains(&reference.path)
            })
            .collect();
        updated = config_references::yaml::rewrite(&updated, &BTreeMap::new(), &kept)?;
    }
    let mut candidate = parse(&updated)?.tag_definitions;
    candidate
        .resolve_with_metadata(&report.tag_definitions)
        .map_err(io::Error::other)?;
    crate::browse::validate_requirements(&candidate, report).map_err(io::Error::other)?;
    if new.as_deref().is_some_and(|new| {
        candidate.project_property_source(new) != Some((target.entry.as_str(), member))
    }) || candidate.project_property_source(&target.field).is_some()
    {
        return Err(stale());
    }
    Ok((new, updated, candidate))
}

fn local_anchor(
    root: &Path,
    report: &Report,
    files: &files::Files,
    target: &EditTarget,
) -> io::Result<(String, String, String)> {
    if target.field != target.original
        || target.row_name != format!("@self:{}.{}", target.entry, target.field)
        || target.entry.is_empty()
    {
        return Err(stale());
    }
    let mut context = Context::read(root, &report.files)?;
    children::project(
        root,
        &mut context,
        files,
        &HashSet::new(),
        &report.tag_definitions,
        false,
    )?;
    let project = root.parent().ok_or_else(stale)?;
    let hash = structure::content_hash(&read_regular(project, Path::new(&target.file))?);
    if context.source_hashes.get(&target.file) != Some(&hash) {
        return Err(stale());
    }
    let index = context.index();
    let mut matched = false;
    for (path, stored) in files {
        for entry in &stored.view.entries {
            let mut link = entry.anchor.link.clone();
            if index.resolve_exact(&mut link) == Some(target.file.as_str())
                && link.path == target.node
            {
                if matched
                    || entry.id.as_deref() != Some(&target.entry)
                    || *path != view_path(&target.file, TAG_VIEW)
                {
                    return Err(stale());
                }
                matched = true;
            }
        }
    }
    if !matched {
        return Err(stale());
    }
    let base = index.node_type(&target.node).ok_or_else(stale)?;
    index
        .reference(&target.node)
        .map(|r| (r.fingerprint, hash, base.to_owned()))
        .ok_or_else(stale)
}

pub(in crate::sync) fn commit(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    name: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let (member, name) = match &target.kind {
        EditKind::RenameProperty { member } => {
            report
                .tag_definitions
                .validate_member(name, member)
                .map_err(io::Error::other)?;
            (member, Some(name))
        }
        EditKind::DeleteProperty { member } => (member, None),
        _ => return Err(stale()),
    };
    let literal_fields = report.tag_definitions.fixed_string_fields();
    let local = target.plugin == TAG_VIEW;
    let text = definition_edit::read_config(&root.join(config::FILE_NAME))?;
    let mut files = inventory(root)?;
    let revisions = |files: &files::Files| {
        files
            .iter()
            .map(|(p, f)| (p.clone(), f.digest.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let originals = revisions(&files);
    let mut writes = Writes::new();
    let unchanged = name == Some(target.original.as_str());
    let candidate;
    let mut defs = &report.tag_definitions;
    let (old, new, fingerprint) = if local {
        (
            format!("@self.{}", target.field),
            name.map(|name| format!("@self.{name}")),
            Some(local_anchor(root, report, &files, target)?),
        )
    } else {
        let (new, updated, schema) = project_config(root, report, target, member, name, &text)?;
        candidate = schema;
        defs = &candidate;
        if !unchanged {
            writes.insert(config::FILE_NAME.into(), (Some(text.clone()), updated));
        }
        (target.field.clone(), new, None)
    };
    if !unchanged && new.is_some() {
        crate::browse::predicates::check_property_rename(report, &old)?;
    }
    let mut found = false;
    for (path, stored) in &mut files {
        let mut changed = false;
        for entry in &mut stored.view.entries {
            if let Some((fingerprint, _, base)) = &fingerprint {
                if entry.id.as_deref() != Some(&target.entry) {
                    continue;
                }
                if found
                    || *path != view_path(&target.file, TAG_VIEW)
                    || entry.anchor.link.path != target.node
                    || entry.anchor.link.fingerprint != *fingerprint
                    || entry.anchor.link.status != Status::Confirmed
                    || entry.properties.get(&target.field) != Some(member)
                {
                    return Err(stale());
                }
                found = true;
                if unchanged {
                    continue;
                }
                if let Some(position) = entry.requires.iter().position(|key| key == &old) {
                    if let Some(key) = &new {
                        entry.requires[position] = key.clone();
                    } else {
                        entry.requires.remove(position);
                    }
                }
                if let Some(name) = name {
                    if !entry.properties.rename(&target.field, name) {
                        return Err(collision(name));
                    }
                } else {
                    entry.properties.remove(&target.field);
                }
                if !entry.requires.is_empty() {
                    requirements::check_entries(
                        &report.tag_definitions,
                        report,
                        [(base.as_str(), Some(&*entry))],
                    )?;
                }
                changed = true;
            }
            if !unchanged {
                if let Some(new) = &new {
                    changed |= rename_fields(entry, &old, new)?;
                } else {
                    let removed = remove_fields(entry, &old);
                    if (removed || local) && !entry.refs.is_empty() {
                        let refs: BTreeMap<_, _> = std::mem::take(&mut entry.refs)
                            .into_iter()
                            .map(|r| (r.path.clone(), r))
                            .collect();
                        entry.capture_references(Some(&literal_fields), |path| {
                            refs.get(path).cloned()
                        });
                    }
                    changed |= removed;
                }
            }
        }
        if changed {
            let bytes = read_regular(root, path)?;
            if stored.digest.as_ref() != Some(&structure::content_hash(&bytes)) {
                return Err(stale());
            }
            let candidate = files::serialize(&stored.view, MAX_SOURCE_BYTES)?;
            writes.insert(
                path.clone(),
                (
                    Some(String::from_utf8(bytes).map_err(io::Error::other)?),
                    candidate,
                ),
            );
        }
    }
    if local && !found {
        return Err(stale());
    }
    if local && name.is_none() && defs.has_preconditions() {
        let view = &files
            .get(&view_path(&target.file, TAG_VIEW))
            .ok_or_else(stale)?
            .view;
        crate::browse::check_view_rules(root, report, target, view, &old, "")?;
    }
    if defs.has_invariants() {
        let context = Context::read(root, &report.files)?;
        requirements::check_invariants(root, report, defs, &context, &files)?;
    }
    reorder::property::publish(root, writes, active, || {
        if let Some((_, hash, _)) = fingerprint {
            let project = root.parent().ok_or_else(stale)?;
            if structure::content_hash(&read_regular(project, Path::new(&target.file))?) != hash {
                return Err(stale());
            }
        }
        if definition_edit::read_config(&root.join(config::FILE_NAME))? != text
            || revisions(&inventory(root)?) != originals
        {
            return Err(stale());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
