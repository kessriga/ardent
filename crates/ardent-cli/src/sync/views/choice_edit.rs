//! Preview and publish a fixed-choice edit using the declaration's qualified identity.
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config::{self, Config};
use ardent_core::properties::{ChoiceUses, EditKind, EditTarget};
use ardent_core::structure;
use ardent_core::tags::{ChoiceEdit, MemberDefinition, TAG_VIEW, ValueType};
use ardent_core::view::{FieldValue, Status, ViewEntry};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Context, children, files, read_regular, reference_choices, reorder, tags, view_path};
use crate::sync::{CacheNames, Report, definition_edit, settings};

fn stale() -> io::Error {
    io::Error::other(
        "The declaration or its saved uses changed. Reopen the list to review the current values.",
    )
}

struct Snapshot {
    config: Config,
    text: String,
    files: files::Files,
    uses: ChoiceUses,
}

fn field(target: &EditTarget) -> String {
    if target.plugin == TAG_VIEW {
        format!("@self.{}", target.field)
    } else {
        target.field.clone()
    }
}

fn applies(target: &EditTarget, entry: &ViewEntry) -> bool {
    target.plugin != TAG_VIEW || entry.id.as_deref() == Some(target.entry.as_str())
}

impl Snapshot {
    fn read(
        root: &Path,
        target: &EditTarget,
        member: &MemberDefinition,
        sources: &[(String, Option<String>)],
    ) -> io::Result<Self> {
        let text = definition_edit::read_config(&root.join(config::FILE_NAME))?;
        let config =
            settings::project(root, &text, settings::Read::Browse).map_err(io::Error::other)?;
        let mut errors = Vec::new();
        let (files, unreadable) =
            files::discover_matching(root, CacheNames::default(), &mut errors, tags::is_tag_file)?;
        if !unreadable.is_empty() {
            return Err(io::Error::other(errors.join("\n")));
        }
        if files::pending_endpoints(root)?
            .iter()
            .any(|path| tags::is_tag_file(path))
        {
            return Err(io::Error::other(
                "A stored tag entry is moving. Sync before editing this list.",
            ));
        }
        let mut uses = ChoiceUses::default();
        uses.revisions.insert(
            config::FILE_NAME.into(),
            structure::content_hash(text.as_bytes()),
        );
        let reference = member
            .property_definition()
            .kind()
            .map(ValueType::choice_kind)
            == Some(ValueType::Reference);
        if reference {
            let project = root.parent().ok_or_else(stale)?;
            let context = Context::read(root, sources)?;
            for (file, hash) in context.source_hashes {
                if structure::content_hash(&read_regular(project, Path::new(&file))?) != hash {
                    return Err(stale());
                }
                uses.revisions.insert(format!("source/{file}"), hash);
            }
            for (path, stored) in &files {
                uses.revisions.insert(
                    path.to_string_lossy().into_owned(),
                    stored.digest.clone().ok_or_else(stale)?,
                );
            }
        }
        let local = target.plugin == TAG_VIEW;
        if !local {
            if config
                .tag_definitions
                .project_property_source(&target.field)
                != Some((target.entry.as_str(), member))
            {
                return Err(stale());
            }
            uses.values.extend(
                config
                    .tag_definitions
                    .configured_property_values(&target.field)
                    .map(|(_, value)| value),
            );
        }
        let key = field(target);
        let mut found = false;
        for (path, stored) in &files {
            for entry in stored.view.entries.iter().filter(|e| applies(target, e)) {
                if local {
                    if found
                        || *path != view_path(&target.file, TAG_VIEW)
                        || entry.anchor.link.path != target.node
                        || entry.anchor.link.status != Status::Confirmed
                        || entry.properties.get(&target.field) != Some(member)
                    {
                        return Err(stale());
                    }
                    found = true;
                }
                if let Some(value) = entry.fields.get(&key) {
                    uses.values.push(value.clone());
                }
                if local || entry.fields.contains_key(&key) {
                    uses.revisions.insert(
                        path.to_string_lossy().into_owned(),
                        stored.digest.clone().ok_or_else(stale)?,
                    );
                }
            }
        }
        if local && !found {
            return Err(stale());
        }
        if let Some(kind) = member
            .property_definition()
            .kind()
            .filter(|kind| kind.item_type().is_some())
        {
            let mut items = Vec::new();
            for value in uses.values {
                items.extend(kind.list_items(&value).ok_or_else(stale)?);
            }
            uses.values = items;
        }
        Ok(Self {
            config,
            text,
            files,
            uses,
        })
    }
}

pub(crate) fn uses(
    root: &Path,
    target: &EditTarget,
    sources: &[(String, Option<String>)],
) -> io::Result<ChoiceUses> {
    let EditKind::FixedChoices { member, .. } = &target.kind else {
        return Err(stale());
    };
    Ok(Snapshot::read(root, target, member, sources)?.uses)
}

pub(in crate::sync) fn commit(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let EditKind::FixedChoices {
        member,
        changes: Some(changes),
    } = &target.kind
    else {
        return Err(stale());
    };
    let mut snapshot = Snapshot::read(root, target, member, &report.files)?;
    if snapshot.uses != changes.uses {
        return Err(stale());
    }
    let edit = ChoiceEdit::new(
        member,
        &changes.baseline,
        &changes.items,
        &changes.replacements,
    )
    .map_err(io::Error::other)?;
    let updated = edit.updated();
    let local = target.plugin == TAG_VIEW;
    let key = field(target);
    let name = key.rsplit_once('.').ok_or_else(stale)?.1;
    report
        .tag_definitions
        .validate_new_member(name, updated)
        .map_err(io::Error::other)?;
    let mut context = Context::read(root, &report.files)?;
    children::project(
        root,
        &mut context,
        &snapshot.files,
        &HashSet::new(),
        &report.tag_definitions,
        false,
    )?;
    let index = context.index();
    if local
        && !snapshot
            .files
            .values()
            .flat_map(|f| &f.view.entries)
            .any(|e| {
                applies(target, e)
                    && index
                        .reference(&target.node)
                        .is_some_and(|r| r.fingerprint == e.anchor.link.fingerprint)
            })
    {
        return Err(stale());
    }
    let reference = member
        .property_definition()
        .kind()
        .map(ValueType::choice_kind)
        == Some(ValueType::Reference);
    let initial = member
        .property_definition()
        .allowed_values
        .unwrap_or_else(|| {
            let kind = member
                .property_definition()
                .kind()
                .map(ValueType::choice_kind);
            let mut seen = std::collections::BTreeSet::new();
            changes
                .uses
                .values
                .iter()
                .filter(|v| seen.insert(kind.and_then(|k| k.display(v))))
                .cloned()
                .collect()
        });
    if initial != changes.baseline {
        return Err(stale());
    }
    if reference {
        let definition = updated.property_definition();
        for (i, (origin, value)) in changes.items.iter().enumerate() {
            if origin.and_then(|i| changes.baseline.get(i)) != Some(value)
                || changes
                    .replacements
                    .values()
                    .any(|&replacement| replacement == i)
            {
                let FieldValue::Text(marker) = value else {
                    return Err(stale());
                };
                reference_choices::validate_choice(root, report, &definition, marker)?;
            }
        }
    }
    let remap = |value: &FieldValue| {
        let remap_item = |item: &FieldValue| {
            edit.remap(item)
                .map_err(|why| io::Error::other(format!("{why:?}")))
        };
        let kind = member.property_definition().kind().ok_or_else(stale)?;
        if kind.item_type().is_some() {
            let items = kind
                .list_items(value)
                .ok_or_else(stale)?
                .iter()
                .map(remap_item)
                .collect::<io::Result<Vec<_>>>()?;
            kind.collect_list(items).ok_or_else(stale)
        } else {
            remap_item(value)
        }
    };
    let mut writes = BTreeMap::<PathBuf, _>::new();
    if !local {
        let mut text = definition_edit::choice_yaml::edit(
            &snapshot.text,
            &key,
            &target.entry,
            updated,
            remap,
        )?;
        snapshot.config =
            settings::project(root, &text, settings::Read::Browse).map_err(io::Error::other)?;
        if reference {
            text = crate::sync::config_references::resolve_text(&text, &index, false)?;
        }
        if text != snapshot.text {
            writes.insert(
                PathBuf::from(config::FILE_NAME),
                (Some(snapshot.text), text),
            );
        }
    }
    snapshot
        .config
        .tag_definitions
        .use_format_metadata(&report.tag_definitions);
    let defs = &snapshot.config.tag_definitions;
    let literals = defs.fixed_string_fields();
    for (path, mut stored) in snapshot.files {
        let mut changed = false;
        for entry in stored
            .view
            .entries
            .iter_mut()
            .filter(|e| applies(target, e))
        {
            let mut edited = false;
            if local && member != updated {
                entry
                    .properties
                    .insert(target.field.clone(), updated.clone());
                edited = true;
            }
            if let Some(value) = entry.fields.get_mut(&key) {
                let next = remap(value)?;
                if next != *value {
                    *value = next;
                    edited = true;
                }
            }
            if edited && reference {
                index.update_refs_after_edit(entry, Some(&literals));
            }
            changed |= edited;
        }
        if changed {
            let original = read_regular(root, &path)?;
            if stored.digest.as_ref() != Some(&structure::content_hash(&original)) {
                return Err(stale());
            }
            let text = files::serialize(&stored.view, MAX_SOURCE_BYTES)?;
            writes.insert(
                path,
                (
                    Some(String::from_utf8(original).map_err(io::Error::other)?),
                    text,
                ),
            );
        }
    }
    reorder::property::publish(root, writes, active, || {
        if uses(root, target, &report.files)? != changes.uses {
            return Err(stale());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
