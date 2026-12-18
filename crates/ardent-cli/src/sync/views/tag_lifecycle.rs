//! Count typed uses of a project tag and publish the reviewed definition and assignment edits together.
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config::FILE_NAME;
use ardent_core::layout;
use ardent_core::outline::Outline;
use ardent_core::structure::{self, Structure};
use ardent_core::tags::{DISABLED_ACTIONS, NODE, TagDefinitions, TagSource};
use ardent_core::view::{Status, ViewEntry};
use ardent_format::{FormatPlugin, MAX_SOURCE_BYTES};

use super::{Context, children, files, read_regular, rename, reorder, requirements, resolve};
use crate::sync::actions::discovery;
use crate::sync::{self, Report, definition_edit, hash_part};
use references::Edit;

mod config;
pub(crate) mod migration;
mod references;

fn stale() -> io::Error {
    io::Error::other("The tag or its uses changed. Review the current tag before editing it.")
}

type Writes = BTreeMap<PathBuf, (Option<String>, String)>;

struct Snapshot {
    config: String,
    files: files::Files,
    outlines: BTreeMap<String, Outline>,
    complete: bool,
    revision: String,
}

impl Snapshot {
    fn read(dir: &Path, report: &mut Report, name: &str) -> io::Result<Self> {
        let config = definition_edit::read_config(&dir.join(FILE_NAME))?;
        let files = rename::inventory(dir)?;
        let mut hash = blake3::Hasher::new();
        hash_part(&mut hash, name.as_bytes());
        hash_part(&mut hash, config.as_bytes());
        let mut catalog = DefaultHasher::new();
        report.tag_definitions.hash(&mut catalog);
        hash.update(&catalog.finish().to_le_bytes());
        let mut outlines = BTreeMap::new();
        let mut moved = false;
        let mut complete = report.outlines_complete;
        let tracked: BTreeMap<_, _> = report
            .tracked_files
            .iter()
            .map(|f| (f.path.as_str(), f.format))
            .collect();
        for (path, stored) in &files {
            hash_part(&mut hash, path.as_os_str().as_encoded_bytes());
            hash_part(
                &mut hash,
                stored.digest.as_ref().ok_or_else(stale)?.as_bytes(),
            );
            let file = path
                .parent()
                .and_then(|p| p.strip_prefix("views").ok())
                .and_then(Path::to_str)
                .ok_or_else(stale)?;
            let file = file.replace(std::path::MAIN_SEPARATOR, "/");
            let plugin = tracked
                .get(file.as_str())
                .and_then(|i| report.browse_formats.get_mut(*i));
            let outline = plugin
                .map(|plugin| source_outline(dir, &file, plugin, &mut hash))
                .transpose()?;
            let paths: BTreeSet<_> = outline
                .iter()
                .flat_map(|o| &o.nodes)
                .map(|n| &n.path)
                .collect();
            moved |= stored
                .view
                .entries
                .iter()
                .any(|e| !paths.contains(&e.anchor.link.path));
            if let Some(outline) = outline {
                outlines.insert(file, outline);
            }
        }
        // A missing anchor can move into a tracked source with no tag view of its own.
        if moved || report.tag_definitions.has_project_requirements() {
            for (file, format) in tracked {
                if outlines.contains_key(file) {
                    continue;
                }
                let plugin = report.browse_formats.get_mut(format).ok_or_else(stale)?;
                match source_outline(dir, file, plugin, &mut hash) {
                    Ok(outline) => {
                        outlines.insert(file.to_owned(), outline);
                    }
                    Err(_) => complete = false,
                }
            }
        }
        hash.update(&[u8::from(complete)]);
        for outline in outlines.values() {
            for node in &outline.nodes {
                hash_part(&mut hash, node.path.as_bytes());
                hash_part(&mut hash, node.type_tag.as_bytes());
                hash_part(&mut hash, node.fingerprint.as_bytes());
            }
        }
        Ok(Self {
            config,
            files,
            outlines,
            complete,
            revision: hash.finalize().to_hex().to_string(),
        })
    }

    fn change(
        mut self,
        dir: &Path,
        defs: &TagDefinitions,
        edit: &Edit<'_>,
        validate: impl FnOnce(&TagDefinitions, &Context, &files::Files) -> io::Result<()>,
    ) -> io::Result<(Writes, usize)> {
        let (updated, next, mut uses) = config::change(dir, &self.config, defs, edit)?;
        let mut writes = Writes::new();
        if self.config != updated {
            writes.insert(FILE_NAME.into(), (Some(self.config), updated));
        }
        let literals = next.fixed_string_fields();
        let mut context = Context {
            outlines: self.outlines.into(),
            source_hashes: BTreeMap::new(),
            incomplete_children: false,
            moved_parents: Default::default(),
        };
        if edit.new.is_none() {
            children::project(
                dir,
                &mut context,
                &self.files,
                &Default::default(),
                defs,
                self.complete,
            )?;
        }
        let index = context.index();
        for (path, stored) in &mut self.files {
            let mut changed = false;
            for entry in &mut stored.view.entries {
                let mut previous = entry.clone();
                let mut link = entry.anchor.link.clone();
                let ty = resolve::anchor(&index, &mut link, self.complete)
                    .filter(|_| link.status == Status::Confirmed)
                    .and_then(|_| index.node_type(&link.path));
                change_entry(entry, defs, &next, ty, edit)?;
                if *entry != previous {
                    uses += previous
                        .properties
                        .iter()
                        .filter(|(key, member)| entry.properties.get(*key) != Some(*member))
                        .count();
                    previous.properties.clone_from(&entry.properties);
                    uses += usize::from(*entry != previous);
                    if edit.new.is_none() && !entry.refs.is_empty() {
                        let refs: BTreeMap<_, _> = std::mem::take(&mut entry.refs)
                            .into_iter()
                            .map(|r| (r.path.clone(), r))
                            .collect();
                        entry.capture_references(Some(&literals), |path| refs.get(path).cloned());
                    }
                    changed = true;
                }
            }
            if changed {
                let bytes = read_regular(dir, path)?;
                if Some(structure::content_hash(&bytes)) != stored.digest {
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
        validate(&next, &context, &self.files)?;
        Ok((writes, uses))
    }
}

// A node's format type can supply a declaration independently of the tag being removed.
fn source_outline(
    dir: &Path,
    name: &str,
    plugin: &mut FormatPlugin,
    review: &mut blake3::Hasher,
) -> io::Result<Outline> {
    let path = layout::structure_path(name);
    let cached = match read_regular(dir, Path::new(&path)) {
        Ok(bytes) => Some(
            Structure::from_yaml(std::str::from_utf8(&bytes).map_err(io::Error::other)?)
                .map_err(io::Error::other)?,
        )
        .filter(|s| s.outline.matches_source_path(name)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    let root = dir.parent().ok_or_else(stale)?;
    let source = read_regular(root, Path::new(name))?;
    let digest = structure::content_hash(&source);
    hash_part(review, digest.as_bytes());
    let cached = cached.filter(|state| sync::built_by(&state.stamp, plugin));
    match cached {
        Some(state) if state.stamp.hash == digest => Ok(state.outline),
        // Sync retains the last valid structure when a source cannot be parsed.
        prior => plugin.outline(name, &source).or_else(|error| {
            prior
                .map(|s| s.outline)
                .ok_or_else(|| io::Error::other(error))
        }),
    }
}

fn change_entry(
    entry: &mut ViewEntry,
    defs: &TagDefinitions,
    next: &TagDefinitions,
    ty: Option<&str>,
    edit: &Edit<'_>,
) -> io::Result<()> {
    let before = entry.assigned_tags().to_vec();
    let after: Vec<_> = before
        .iter()
        .filter(|id| id.as_str() != edit.old)
        .cloned()
        .collect();
    let lost = |key: &str| -> io::Result<bool> {
        let Some((owner, _)) = key.rsplit_once('.') else {
            return Ok(false);
        };
        if edit.new.is_some() || owner == edit.old {
            return Ok(false);
        }
        let loses =
            |ty| defs.matches_tag(ty, &before, owner) && !next.matches_tag(ty, &after, owner);
        if let Some(ty) = ty {
            return Ok(loses(ty));
        }
        let generic = loses(NODE);
        if defs.tag_names().any(|id| {
            matches!(defs.tag_source(id), Some(TagSource::Format(_))) && loses(id) != generic
        }) {
            return Err(io::Error::other(format!(
                "Cannot determine whether {} still supplies {key}. Resolve its anchor before deleting the tag.",
                entry.anchor.link.path
            )));
        }
        Ok(generic)
    };
    for (name, member) in entry.properties.clone().iter() {
        let original = serde_json::to_value(member)?;
        let mut updated = original.clone();
        edit.member(&mut updated)?;
        if updated != original {
            entry
                .properties
                .insert(name.clone(), serde_json::from_value(updated)?);
        }
    }
    let restricted = entry.fields.contains_key(DISABLED_ACTIONS);
    for (key, value) in std::mem::take(&mut entry.fields) {
        if lost(&key)? {
            continue;
        }
        let definition = defs.entry_property_definition(entry, &key);
        let original = serde_json::to_value(&value)?;
        let mut raw = original.clone();
        if !edit.value(&key, definition, &mut raw) {
            continue;
        }
        let key = if edit.maps_key(&key) {
            edit.new_key(&key)
        } else {
            Some(key)
        };
        let value = if raw == original {
            value
        } else {
            serde_json::from_value(raw)?
        };
        if let Some(key) = key
            && entry.fields.insert(key.clone(), value).is_some()
        {
            return Err(io::Error::other(format!(
                "A saved value already uses {key}"
            )));
        }
    }
    if restricted && !entry.fields.contains_key(DISABLED_ACTIONS) {
        entry.disabled_action_candidates.clear();
    }
    let mut empty = BTreeSet::new();
    for key in std::mem::take(&mut entry.owned_empty) {
        if lost(&key)? {
            continue;
        }
        let key = if edit.maps_key(&key) {
            edit.new_key(&key)
        } else {
            Some(key)
        };
        if let Some(key) = key
            && (entry.fields.contains_key(&key) || !empty.insert(key.clone()))
        {
            return Err(io::Error::other(format!(
                "A saved value already uses {key}"
            )));
        }
    }
    entry.owned_empty = empty;
    Ok(())
}

pub(crate) fn revision(dir: &Path, report: &mut Report, name: &str) -> io::Result<String> {
    Ok(Snapshot::read(dir, report, name)?.revision)
}

pub(crate) fn preview(dir: &Path, report: &mut Report, name: &str) -> io::Result<(usize, String)> {
    let snapshot = Snapshot::read(dir, report, name)?;
    let revision = snapshot.revision.clone();
    let (_, count) = snapshot.change(
        dir,
        &report.tag_definitions,
        &Edit {
            old: name,
            new: None,
        },
        |_, _, _| Ok(()),
    )?;
    Ok((count, revision))
}

pub(crate) fn commit(
    dir: &Path,
    report: &mut Report,
    name: &str,
    replacement: Option<&str>,
    revision: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let snapshot = Snapshot::read(dir, report, name)?;
    if snapshot.revision != revision {
        return Err(stale());
    }
    if replacement.is_none() || report.tag_definitions.has_invariants() {
        discovery::load_required_views(dir, report)?;
    }
    let (writes, _) = snapshot.change(
        dir,
        &report.tag_definitions,
        &Edit {
            old: name,
            new: replacement,
        },
        |candidate, context, files| {
            crate::browse::validate_requirements(candidate, report).map_err(io::Error::other)?;
            requirements::check_invariants(dir, report, candidate, context, files)?;
            if replacement.is_some() || !candidate.has_project_requirements() {
                return Ok(());
            }
            let missing =
                requirements::missing_values(dir, report, candidate, context, files, None)?;
            if missing.is_empty() {
                return Ok(());
            }
            // An external edit can leave a node incomplete before this deletion.
            let before = requirements::missing_values(
                dir,
                report,
                &report.tag_definitions,
                context,
                &rename::inventory(dir)?,
                None,
            )?;
            for (field, error) in missing {
                if !before.contains_key(&field) {
                    return Err(error);
                }
            }
            Ok(())
        },
    )?;
    reorder::property::publish(dir, writes, active, || {
        if Snapshot::read(dir, report, name)?.revision != revision {
            return Err(stale());
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
