//! Reconcile stored view entries against the completed source scan under the project lock.

use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::properties::NodeProperties;
use ardent_core::structure::Structure;
use ardent_core::view::{self, AnchorIndex, ViewEntry, ViewFile};
use ardent_format::{MAX_SOURCE_BYTES, ViewPlugin};

use super::{CacheNames, Report, source};
use crate::tracked::TrackedFile;

mod context;
mod files;

use context::Context;
use files::Files;

fn view_path(source: &str, plugin: &str) -> PathBuf {
    Path::new("views")
        .join(source)
        .join(format!("{plugin}.yaml"))
}

fn plugin_name(path: &Path) -> io::Result<&str> {
    path.file_stem()
        .and_then(|p| p.to_str())
        .ok_or_else(|| io::Error::other(format!("invalid view name {}", path.display())))
}

struct Candidate {
    entry: ViewEntry,
    destination: PathBuf,
}

type Candidates = BTreeMap<PathBuf, Vec<Candidate>>;

fn resolve(files: &Files, context: &Context, complete: bool) -> io::Result<Candidates> {
    let index = AnchorIndex::new(
        context
            .outlines
            .iter()
            .map(|(path, outline)| (path.as_str(), outline)),
    );
    files
        .iter()
        .map(|(path, file)| {
            let plugin = plugin_name(path)?;
            let entries = file
                .view
                .entries
                .iter()
                .cloned()
                .map(|mut entry| {
                    let mut destination = path.clone();
                    let source = if complete {
                        index.resolve_refs(&mut entry);
                        index.resolve(&mut entry.anchor.link)
                    } else {
                        index.resolve_exact_refs(&mut entry);
                        index.resolve_exact(&mut entry.anchor.link)
                    };
                    if let Some(source) = source {
                        destination = view_path(source, plugin);
                    }
                    Candidate { entry, destination }
                })
                .collect();
            Ok((path.clone(), entries))
        })
        .collect()
}

pub(super) fn sync(
    root: &Path,
    tracked: &[TrackedFile],
    plugins: &mut [ViewPlugin],
    complete: bool,
    mode: &super::Run<'_>,
    report: &mut Report,
) -> io::Result<()> {
    files::recover(root)?;
    let (mut files, unreadable) =
        files::discover(root, CacheNames::from_files(tracked), &mut report.errors)?;
    if files.is_empty() {
        return Ok(());
    }
    let context = Context::read(root, &report.files, plugins, complete)?;
    let signature = context.signature(&files);
    let verified = context::cached(root, &signature);
    if verified && matches!(mode, super::Run::Once) {
        return Ok(());
    }
    let candidates = resolve(&files, &context, complete)?;
    context::install(&context, &candidates, plugins, &mut report.errors)?;
    if verified {
        return Ok(());
    }
    reconcile(root, &mut files, &unreadable, candidates, plugins, report)?;
    let current = context.signature(&files);
    if current != signature {
        // Moving or inserting an entry can change the order of a backlink query.
        let candidates = resolve(&files, &context, complete)?;
        context::install(&context, &candidates, plugins, &mut report.errors)?;
        for (path, entries) in candidates {
            if let Some(plugin) = plugins
                .iter_mut()
                .find(|p| path.file_stem().is_some_and(|s| s == p.name.as_str()))
            {
                for candidate in entries {
                    check_entry(root, &path, &candidate.entry, plugin, &mut report.errors);
                }
            }
        }
    }
    if report.errors.is_empty() {
        context::save(root, &current)?;
    }
    Ok(())
}

fn check_entry(
    root: &Path,
    path: &Path,
    entry: &ViewEntry,
    plugin: &mut ViewPlugin,
    errors: &mut Vec<String>,
) -> bool {
    match plugin.check(&entry.fields) {
        Ok(_) => true,
        Err(err) => {
            let message = format!(
                "{}: entry {}: {err}",
                root.join(path).display(),
                entry.id.as_deref().unwrap_or("(without id)")
            );
            if !errors.contains(&message) {
                errors.push(message);
            }
            false
        }
    }
}

fn reconcile(
    root: &Path,
    files: &mut Files,
    unreadable: &HashSet<PathBuf>,
    candidates: Candidates,
    plugins: &mut [ViewPlugin],
    report: &mut Report,
) -> io::Result<()> {
    let mut used = files
        .values()
        .flat_map(|file| file.view.entries.iter().filter_map(|e| e.id.clone()))
        .collect::<HashSet<_>>();
    let mut owners = BTreeMap::<String, PathBuf>::new();
    let mut moves = Vec::new();
    let created = view::creation_time();
    for (path, entries) in candidates {
        let mut plugin = plugins
            .iter_mut()
            .find(|p| path.file_stem().is_some_and(|s| s == p.name.as_str()));
        let stored = files
            .get_mut(&path)
            .ok_or_else(|| io::Error::other("missing source view"))?;
        let mut next = ViewFile::default();
        let mut insert = Vec::new();
        for (old, candidate) in stored.view.entries.iter().zip(entries) {
            let duplicate = old
                .id
                .as_ref()
                .and_then(|id| match owners.entry(id.clone()) {
                    Entry::Occupied(first) => Some(first.get().clone()),
                    Entry::Vacant(slot) => {
                        slot.insert(path.clone());
                        None
                    }
                });
            let mut entry = candidate.entry;
            if let Some(plugin) = plugin.as_deref_mut()
                && !check_entry(root, &path, &entry, plugin, &mut report.errors)
            {
                next.entries.push(old.clone());
                continue;
            }
            let new_id = entry.id.is_none() || duplicate.is_some();
            if new_id {
                if let Some(first) = duplicate {
                    report.warnings.push(format!(
                        "duplicate entry {} in {} and {}; assigned a new ID in the latter",
                        entry.id.as_deref().unwrap_or_default(),
                        root.join(first).display(),
                        root.join(&path).display()
                    ));
                }
                entry.id = Some(view::fresh_id(&mut used));
            }
            entry.created.get_or_insert_with(|| created.clone());
            if candidate.destination != path && !unreadable.contains(&candidate.destination) {
                moves.push((path.clone(), candidate.destination, entry.clone()));
            }
            if new_id {
                insert.push(entry);
            } else {
                next.entries.push(entry);
            }
        }
        for entry in insert {
            next.insert_by_id(entry);
        }
        if next != stored.view || next.entries.is_empty() {
            stored.save(root, &path, next)?;
        }
    }
    // Persist each destination before removing its source, including when files exchange entries.
    for (path, destination, entry) in moves {
        files::move_entry(root, files, &path, &destination, &entry)?;
    }
    Ok(())
}

fn parse(bytes: &[u8]) -> io::Result<ViewFile> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    ViewFile::from_yaml(text).map_err(io::Error::other)
}

fn read_regular(root: &Path, relative: &Path) -> io::Result<Vec<u8>> {
    // View files can arrive in a clone. Only traverse real directories inside .ardent.
    let mut path = root.to_owned();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        path.push(part);
        if !path.symlink_metadata()?.is_dir() {
            return Err(io::Error::other(format!(
                "{} is not a directory",
                path.display()
            )));
        }
    }
    let path = root.join(relative);
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other("expected a regular view file"));
    }
    let file = source::open_regular(&path)?;
    let size = file.metadata()?.len();
    source::read(file, size, MAX_SOURCE_BYTES)
}

pub(crate) fn properties(
    views: &mut [ViewPlugin],
    root: &Path,
    path: &str,
    structure: &Structure,
    source: Arc<NodeProperties>,
) -> Arc<NodeProperties> {
    let mut combined = Arc::clone(&source);
    for plugin in views {
        let Ok(file) =
            read_regular(root, &view_path(path, &plugin.name)).and_then(|bytes| parse(&bytes))
        else {
            continue;
        };
        for entry in file.entries {
            let Some(index) = entry.anchor.target(&structure.outline) else {
                continue;
            };
            let props = source.get(&index).map(Vec::as_slice).unwrap_or_default();
            if let Ok(fields) = plugin.check(&entry.fields)
                && let Ok(values) = plugin.properties(&fields, &structure.stamp.format, props)
                && !values.is_empty()
            {
                Arc::make_mut(&mut combined)
                    .entry(index)
                    .or_default()
                    .extend(values);
            }
        }
    }
    combined
}
