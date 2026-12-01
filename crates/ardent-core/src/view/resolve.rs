use std::collections::{BTreeMap, HashMap};

use indexmap::IndexMap;

use super::{FieldValue, Reference, Status, ViewEntry};
use crate::outline::{self, Node, Outline};

#[derive(Clone, Copy)]
struct Target<'a> {
    file: &'a str,
    root: &'a str,
    node: &'a Node,
}

/// Lookup across the successfully scanned outlines of the project at one sync.
pub struct AnchorIndex<'a> {
    paths: HashMap<&'a str, Target<'a>>,
    moved_parents: Option<&'a BTreeMap<String, String>>,
    fingerprints: HashMap<&'a str, Vec<Target<'a>>>,
}

impl<'a> AnchorIndex<'a> {
    pub fn new(outlines: impl IntoIterator<Item = (&'a str, &'a Outline)>) -> Self {
        let mut paths = HashMap::new();
        let mut fingerprints = HashMap::<_, Vec<_>>::new();
        let mut files: Vec<_> = outlines.into_iter().collect();
        files.sort_unstable_by_key(|(file, _)| *file);
        for (file, outline) in files {
            let Some(root) = outline.nodes.first() else {
                continue;
            };
            for node in &outline.nodes {
                let target = Target {
                    file,
                    root: &root.path,
                    node,
                };
                paths.insert(node.path.as_str(), target);
                fingerprints
                    .entry(node.fingerprint.as_str())
                    .or_default()
                    .push(target);
            }
        }
        Self {
            paths,
            fingerprints,
            moved_parents: None,
        }
    }

    /// Reuse confirmed parent relocations for project children, which all have the fingerprint of empty content.
    pub fn with_moved_parents(mut self, moves: &'a BTreeMap<String, String>) -> Self {
        self.moved_parents = Some(moves);
        self
    }

    fn exact_target(&self, path: &str) -> Option<&Target<'a>> {
        self.paths.get(path).or_else(|| {
            let path = outline::relocated_child(path, self.moved_parents?)?;
            self.paths
                .get(path.as_str())
                .filter(|target| target.node.source_range().is_none())
        })
    }

    /// The source byte range for an already resolved node path.
    pub fn node_range(&self, path: &str) -> Option<std::ops::Range<usize>> {
        self.paths.get(path).map(|target| target.node.range.clone())
    }

    pub fn node_type(&self, path: &str) -> Option<&'a str> {
        self.paths
            .get(path)
            .map(|target| target.node.type_tag.as_str())
    }

    /// Refresh a surviving path without drawing conclusions from missing or unreadable outlines.
    pub fn resolve_exact(&self, link: &mut Reference) -> Option<&'a str> {
        let target = self.exact_target(link.path.as_str())?;
        link.path.clone_from(&target.node.path);
        link.fingerprint.clone_from(&target.node.fingerprint);
        if link.status == Status::Orphan {
            link.status = Status::Confirmed;
        }
        Some(target.file)
    }

    /// Refresh a link and return the source that owns its target, retrying previously orphaned links.
    pub fn resolve(&self, link: &mut Reference) -> Option<&'a str> {
        if let Some(file) = self.resolve_exact(link) {
            return Some(file);
        }
        let Some(matches) = self.fingerprints.get(link.fingerprint.as_str()) else {
            link.status = Status::Orphan;
            link.was = None;
            return None;
        };
        let target = matches.iter().rev().max_by_key(|target| {
            let same_file = link
                .path
                .strip_prefix(target.root)
                .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('#'));
            let prefix = target
                .node
                .path
                .bytes()
                .zip(link.path.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            (same_file, prefix)
        })?;
        if matches.len() > 1 && link.status != Status::Unconfirmed {
            link.was = Some(link.path.clone());
            link.status = Status::Unconfirmed;
        } else if link.status != Status::Unconfirmed {
            link.status = Status::Confirmed;
        }
        link.path.clone_from(&target.node.path);
        link.fingerprint.clone_from(&target.node.fingerprint);
        Some(target.file)
    }

    /// Rewrite inline node paths and rebuild refs in their order of first appearance.
    pub fn resolve_refs(&self, entry: &mut ViewEntry) {
        self.rebuild_refs(entry, Self::resolve);
    }

    /// Update only references whose exact paths exist in the available outlines.
    pub fn resolve_exact_refs(&self, entry: &mut ViewEntry) {
        self.rebuild_refs(entry, Self::resolve_exact);
    }

    /// Rebuild the list after a field edit, retaining the metadata of references still present.
    pub fn update_refs_after_edit(&self, entry: &mut ViewEntry) {
        self.rebuild_refs(entry, |_, _| None);
    }

    fn rebuild_refs(
        &self,
        entry: &mut ViewEntry,
        resolve: fn(&Self, &mut Reference) -> Option<&'a str>,
    ) {
        let previous = std::mem::take(&mut entry.refs)
            .into_iter()
            .map(|mut link| {
                let old = link.path.clone();
                resolve(self, &mut link);
                (old, link)
            })
            .collect();
        let mut refs = IndexMap::new();
        for field in entry.fields.values_mut() {
            match field {
                FieldValue::Text(text) => self.rewrite_text(text, &previous, &mut refs),
                FieldValue::Texts(texts) => {
                    for text in texts {
                        self.rewrite_text(text, &previous, &mut refs);
                    }
                }
                _ => {}
            }
        }
        entry.refs = refs.into_values().collect();
    }

    fn rewrite_text(
        &self,
        text: &mut String,
        previous: &HashMap<String, Reference>,
        refs: &mut IndexMap<String, Reference>,
    ) {
        let mut rewritten = String::new();
        let mut copied = 0;
        let mut scan = 0;
        while let Some(start) = text[scan..].find("@[") {
            let start = scan + start + 2;
            let Some(end) = reference_end(&text[start..]) else {
                break;
            };
            let end = start + end;
            let path = &text[start..end];
            scan = end + 1;
            let link = if let Some(link) = previous.get(path) {
                link.clone()
            } else if let Some(target) = self.exact_target(path) {
                Reference {
                    path: target.node.path.clone(),
                    fingerprint: target.node.fingerprint.clone(),
                    status: Status::Confirmed,
                    was: None,
                }
            } else {
                continue;
            };
            if link.path != path {
                rewritten.push_str(&text[copied..start]);
                rewritten.push_str(&link.path);
                copied = end;
            }
            refs.entry(link.path.clone()).or_insert(link);
        }
        if copied != 0 {
            rewritten.push_str(&text[copied..]);
            *text = rewritten;
        }
    }
}

fn reference_end(text: &str) -> Option<usize> {
    let mut chars = text.char_indices();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '\\' => {
                chars.next();
            }
            ']' => return Some(index),
            _ => {}
        }
    }
    None
}
