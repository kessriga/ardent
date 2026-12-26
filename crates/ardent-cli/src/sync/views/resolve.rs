use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::outline::Outline;
use ardent_core::structure;
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{AnchorIndex, Fields, Reference, ViewEntry};
use ardent_format::{MAX_SOURCE_BYTES, ViewPlugin};

use super::{Candidate, Candidates, Context, Files, blocked, plugin_name, view_path};

use crate::sync::{actions::StagedSource, source};

struct Quotes<'a> {
    project: &'a Path,
    context: &'a Context,
    last: Option<(String, Vec<u8>)>,
}

impl Quotes<'_> {
    fn source(&mut self, path: &str) -> io::Result<&[u8]> {
        if self.last.as_ref().is_none_or(|(file, _)| file != path) {
            let file = source::open_regular(&self.project.join(path))?;
            let size = file.metadata()?.len();
            let bytes = source::read(file, size, MAX_SOURCE_BYTES)?;
            if self.context.source_hashes.get(path) != Some(&structure::content_hash(&bytes)) {
                return Err(io::Error::other(format!(
                    "{path} changed since its outline was scanned"
                )));
            }
            self.last = Some((path.to_owned(), bytes));
        }
        self.last
            .as_ref()
            .map(|(_, bytes)| bytes.as_slice())
            .ok_or_else(|| io::Error::other("missing quote source"))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Document<'a> {
    pub file: &'a str,
    pub bytes: &'a [u8],
    pub staged: Option<&'a BTreeMap<String, StagedSource>>,
    pub original: &'a Outline,
    pub outlines_complete: bool,
}

pub(super) enum Scope<'a> {
    Project { complete: bool },
    Document(Document<'a>),
}

pub(super) fn entries(
    root: &Path,
    files: &Files,
    context: &Context,
    resolution: (&AnchorIndex<'_>, &TagDefinitions),
    scope: Scope<'_>,
    unreadable: &mut HashSet<PathBuf>,
    errors: &mut Vec<String>,
) -> io::Result<Candidates> {
    let (index, definitions) = resolution;
    let fixed_strings = definitions.fixed_string_fields();
    let mut quotes = Quotes {
        project: root
            .parent()
            .ok_or_else(|| io::Error::other("missing project root"))?,
        context,
        last: None,
    };
    let mut candidates = Vec::new();
    for (path, file) in files {
        if blocked(root, path, unreadable) {
            continue;
        }
        let plugin = plugin_name(path)?;
        let project = (plugin == TAG_VIEW).then_some(&fixed_strings);
        let mut entries = Vec::new();
        for original in &file.view.entries {
            let mut entry = original.clone();
            let complete = match scope {
                Scope::Document(Document {
                    file,
                    outlines_complete: false,
                    ..
                }) => {
                    index.resolve_file_refs(&mut entry, project, file);
                    ardent_core::outline::source_file(&entry.anchor.link.path) == file
                }
                Scope::Project { complete }
                | Scope::Document(Document {
                    outlines_complete: complete,
                    ..
                }) => {
                    resolve_refs(index, &mut entry, complete, project);
                    complete
                }
            };
            let target = anchor(index, &mut entry.anchor.link, complete);
            if plugin == TAG_VIEW {
                super::action_overrides::record_candidates(index, original, &mut entry, complete);
            }
            let mut destination = path.clone();
            if let Some(source) = target {
                destination = view_path(source, plugin);
                if entry.anchor.has_quote() {
                    let bytes = match scope {
                        Scope::Document(doc) if doc.file == source => Ok(doc.bytes),
                        Scope::Document(Document {
                            staged: Some(staged),
                            ..
                        }) if staged.contains_key(source) => Ok(staged[source].bytes.as_slice()),
                        _ => quotes.source(source),
                    }
                    .and_then(|source| {
                        index
                            .node_range(&entry.anchor.link.path)
                            .and_then(|range| source.get(range))
                            .ok_or_else(|| io::Error::other("quoted node is outside its source"))
                    });
                    match bytes {
                        Ok(bytes) => entry
                            .anchor
                            .resolve_quote(bytes, &original.anchor.link.path),
                        Err(err) => {
                            errors.push(format!("{}: {err}", root.join(path).display()));
                            unreadable.insert(path.clone());
                            break;
                        }
                    }
                }
            }
            entries.push(Candidate {
                resolved_fields: (matches!(scope, Scope::Document(_))
                    && !entry.fields.iter().eq(original.fields.iter()))
                .then(|| Box::new(entry.fields.clone())),
                entry,
                destination,
                valid: true,
            });
        }
        if !blocked(root, path, unreadable) {
            candidates.push((path.clone(), entries));
        }
    }
    // The schema orders files by their slash-separated bytes, not Path's component ordering.
    candidates.sort_by_cached_key(|(path, _)| file_order(path));
    Ok(candidates)
}

pub(super) fn file_order(path: &Path) -> Vec<u8> {
    path.as_os_str()
        .as_encoded_bytes()
        .iter()
        .map(|&c| {
            if c == std::path::MAIN_SEPARATOR as u8 {
                b'/'
            } else {
                c
            }
        })
        .collect()
}

pub(super) fn anchor<'a>(
    index: &AnchorIndex<'a>,
    link: &mut Reference,
    complete: bool,
) -> Option<&'a str> {
    if complete {
        index.resolve(link)
    } else {
        index.resolve_exact(link)
    }
}

fn resolve_refs(
    index: &AnchorIndex<'_>,
    entry: &mut ViewEntry,
    complete: bool,
    project: Option<&BTreeSet<String>>,
) {
    if complete {
        index.resolve_refs(entry, project);
    } else {
        index.resolve_exact_refs(entry, project);
    }
}

pub(super) fn field_update(
    index: &AnchorIndex<'_>,
    entry: &ViewEntry,
    fields: Fields,
    complete: bool,
) -> Option<ViewEntry> {
    if entry.fields.iter().eq(fields.iter()) {
        return None;
    }
    let mut next = entry.clone();
    next.fields = fields;
    resolve_refs(index, &mut next, complete, None);
    (next != *entry).then_some(next)
}

pub(super) fn normalize(
    index: &AnchorIndex<'_>,
    complete: bool,
    candidates: &mut Candidates,
    plugins: &mut [ViewPlugin],
    errors: &mut Vec<String>,
) -> io::Result<bool> {
    let mut changed = false;
    for (path, entries) in candidates {
        let name = plugin_name(path)?;
        let Some(plugin) = plugins.iter_mut().find(|p| p.name == name) else {
            continue;
        };
        for candidate in entries {
            let entry = &mut candidate.entry;
            let fields = plugin.check(&entry.fields);
            changed |= candidate.valid != fields.is_ok();
            candidate.valid = fields.is_ok();
            match fields {
                Ok(fields) => {
                    if let Some(next) = field_update(index, entry, fields, complete) {
                        *entry = next;
                        changed = true;
                    }
                }
                Err(err) => errors.push(format!(
                    "{}: entry {}: {err}",
                    path.display(),
                    entry.id.as_deref().unwrap_or("(without id)")
                )),
            }
        }
    }
    Ok(changed)
}
