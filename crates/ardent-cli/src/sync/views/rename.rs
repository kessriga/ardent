//! Rename a declaration by owner identity and migrate its saved uses under the project write lock.
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::structure;
use ardent_core::tags::{DISABLED_ACTIONS, MemberDefinition, TAG_VIEW, TagDefinitions};
use ardent_core::view::{FieldValue, Status, ViewEntry};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Context, children, files, read_regular, reorder, tags, view_path};
use crate::sync::{Report, definition_edit, settings};

fn stale() -> io::Error {
    io::Error::other("The property or its saved uses changed. Reopen its declaration to rename it.")
}

fn collision(name: &str) -> io::Error {
    io::Error::other(format!("A declaration or saved value already uses {name}"))
}

type Writes = BTreeMap<PathBuf, (Option<String>, String)>;

fn inventory(root: &Path) -> io::Result<files::Files> {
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
            "Sync pending tag view moves before renaming a property",
        ));
    }
    Ok(files)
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
    name: &str,
    text: &str,
) -> io::Result<(String, String)> {
    let (owner, previous) = target.field.rsplit_once('.').ok_or_else(stale)?;
    if target.row_name != target.field || previous != target.original || !target.plugin.is_empty() {
        return Err(stale());
    }
    let parse = |text| -> io::Result<TagDefinitions> {
        let mut defs = settings::project(root, text, settings::Read::Browse)
            .map_err(io::Error::other)?
            .tag_definitions;
        defs.use_format_metadata(&report.tag_definitions);
        Ok(defs)
    };
    let defs = parse(text)?;
    if defs.project_property_source(&target.field) != Some((target.entry.as_str(), member)) {
        return Err(stale());
    }
    if name == previous {
        return Ok((target.field.clone(), text.to_owned()));
    }
    let new = format!("{owner}.{name}");
    if defs.declared_property_definition(&new).is_some() {
        return Err(collision(&new));
    }
    let updated = definition_edit::rename_yaml::edit(text, &target.entry, &target.field, &new)?;
    let candidate = parse(&updated)?;
    if candidate.project_property_source(&new) != Some((target.entry.as_str(), member))
        || candidate.project_property_source(&target.field).is_some()
    {
        return Err(stale());
    }
    Ok((new, updated))
}

fn local_anchor(
    root: &Path,
    report: &Report,
    files: &files::Files,
    target: &EditTarget,
) -> io::Result<(String, String)> {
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
    index
        .reference(&target.node)
        .map(|r| (r.fingerprint, hash))
        .ok_or_else(stale)
}

pub(in crate::sync) fn commit(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    name: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let EditKind::RenameProperty { member } = &target.kind else {
        return Err(stale());
    };
    report
        .tag_definitions
        .validate_new_member(name, member)
        .map_err(io::Error::other)?;
    let local = target.plugin == TAG_VIEW;
    let text = definition_edit::read_config(&root.join(config::FILE_NAME))?;
    let files = inventory(root)?;
    let revisions = |files: &files::Files| {
        files
            .iter()
            .map(|(p, f)| (p.clone(), f.digest.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    let originals = revisions(&files);
    let mut writes = Writes::new();
    let unchanged = name == target.original;
    let (old, new, fingerprint) = if local {
        (
            format!("@self.{}", target.field),
            format!("@self.{name}"),
            Some(local_anchor(root, report, &files, target)?),
        )
    } else {
        let (new, updated) = project_config(root, report, target, member, name, &text)?;
        if !unchanged {
            writes.insert(config::FILE_NAME.into(), (Some(text.clone()), updated));
        }
        (target.field.clone(), new, None)
    };
    let mut found = false;
    for (path, mut stored) in files {
        let mut changed = false;
        for entry in &mut stored.view.entries {
            if let Some((fingerprint, _)) = &fingerprint {
                if entry.id.as_deref() != Some(&target.entry) {
                    continue;
                }
                if found
                    || path != view_path(&target.file, TAG_VIEW)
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
                if !entry.properties.rename(&target.field, name) {
                    return Err(collision(name));
                }
                changed = true;
            }
            if !unchanged {
                changed |= rename_fields(entry, &old, &new)?;
            }
        }
        if changed {
            let bytes = read_regular(root, &path)?;
            if stored.digest.as_ref() != Some(&structure::content_hash(&bytes)) {
                return Err(stale());
            }
            let candidate = files::serialize(&stored.view, MAX_SOURCE_BYTES)?;
            writes.insert(
                path,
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
    reorder::property::publish(root, writes, active, || {
        if let Some((_, hash)) = fingerprint {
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
