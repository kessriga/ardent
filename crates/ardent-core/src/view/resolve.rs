use crate::tags::local;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use std::convert::Infallible;

use indexmap::IndexMap;

use super::{
    Anchor, DeletedSubtree, FieldValue, Reference, Status, ViewEntry, ViewFile, deleted,
    deleted_original_path,
};
use crate::outline::{self, Node, Outline};
use crate::tags::{DeclarationValue, MemberDefinition, Members, ValueType};

#[derive(Clone, Copy)]
struct Target<'a> {
    file: &'a str,
    root: &'a str,
    node: &'a Node,
    index: usize,
}

fn fixed_string_field(project: Option<&BTreeSet<String>>, local: &Members, key: &str) -> bool {
    let Some(project) = project else { return false };
    match local::name(key) {
        Some(name) => local
            .get(name)
            .is_some_and(MemberDefinition::keeps_reference_markers_literal),
        None => project.contains(key),
    }
}

/// Source assignments recovered before their project children are composed.
#[derive(Default)]
pub struct ParentMoves(BTreeMap<String, Reference>);

impl ParentMoves {
    pub fn record(&mut self, original: &str, recovered: &Reference) {
        if original != recovered.path && !recovered.status.is_orphan() {
            self.0.insert(original.into(), recovered.clone());
        }
    }

    /// Follow the nearest moved ancestor, carrying uncertainty over to its descendants.
    pub fn child(&self, path: &str) -> Option<(String, Status)> {
        if self.0.is_empty() {
            return None;
        }
        let mut parent = outline::parent_path(path)?;
        loop {
            if let Some(link) = self.0.get(parent) {
                return Some((
                    format!("{}{}", link.path, &path[parent.len()..]),
                    link.status,
                ));
            }
            parent = outline::parent_path(parent)?;
        }
    }
}

/// Lookup across the successfully scanned outlines of the project at one sync.
pub struct AnchorIndex<'a> {
    paths: HashMap<&'a str, Target<'a>>,
    moved_parents: Option<&'a ParentMoves>,
    deferred_fingerprint: Option<String>,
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
            for (index, node) in outline.nodes.iter().enumerate() {
                let target = Target {
                    index,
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
            deferred_fingerprint: None,
        }
    }

    /// Find a display row in this file without moving the anchor or reviving an orphan.
    pub fn display_target(&self, file: &str, anchor: &Anchor) -> Option<usize> {
        let link = &anchor.link;
        if link.status.is_orphan() {
            return None;
        }
        let local = |target: &&Target<'_>| target.file == file && link.same_source(target.root);
        self.paths
            .get(link.path.as_str())
            .filter(local)
            .or_else(|| {
                self.fingerprints
                    .get(link.fingerprint.as_str())?
                    .iter()
                    .rev()
                    .filter(local)
                    .max_by_key(|target| link.shared_prefix(target.node))
            })
            .map(|target| target.index)
    }

    /// Reuse source parent relocations for project children, which all have the fingerprint of empty content.
    pub fn with_moved_parents(mut self, moves: &'a ParentMoves) -> Self {
        self.moved_parents = Some(moves);
        self
    }

    /// Keep a missing empty-content target pending while some tag-defined children are unavailable.
    pub fn defer_missing_empty_nodes(&mut self) {
        self.deferred_fingerprint = Some(outline::fingerprint(&[], 0..0, &[]));
    }

    fn exact_target(&self, path: &str, fingerprint: Option<&str>) -> Option<(&Target<'a>, Status)> {
        if path.starts_with(deleted::PREFIX) {
            return None;
        }
        if let Some(target) = self.paths.get(path) {
            return Some((target, Status::Confirmed));
        }
        let (path, status) = self.moved_parents?.child(path)?;
        let target = self.paths.get(path.as_str())?;
        (target.node.source_range().is_none()
            || fingerprint == Some(target.node.fingerprint.as_str()))
        .then_some((target, status))
    }

    /// Capture the current target when a reference is first authored.
    pub fn reference(&self, path: &str) -> Option<Reference> {
        let (target, status) = self.exact_target(path, None)?;
        Some(Reference {
            path: target.node.path.clone(),
            fingerprint: target.node.fingerprint.clone(),
            status,
            was: (status == Status::Unconfirmed).then(|| path.to_owned()),
        })
    }

    /// All current node paths sharing a fingerprint, across the indexed outlines.
    pub fn matching_paths(&self, fingerprint: &str) -> impl Iterator<Item = &'a str> {
        self.fingerprints
            .get(fingerprint)
            .into_iter()
            .flatten()
            .map(|target| target.node.path.as_str())
    }

    /// The source byte range for an already resolved node path.
    pub fn node_range(&self, path: &str) -> Option<std::ops::Range<usize>> {
        self.paths.get(path).map(|target| target.node.range.clone())
    }

    /// Iterate over the same nodes that can receive an exact anchor.
    pub fn nodes(&self) -> impl Iterator<Item = &'a Node> + '_ {
        self.paths.values().map(|target| target.node)
    }

    pub fn node_type(&self, path: &str) -> Option<&'a str> {
        self.paths
            .get(path)
            .map(|target| target.node.type_tag.as_str())
    }

    /// Refresh a surviving path without drawing conclusions from missing or unreadable outlines.
    pub fn resolve_exact(&self, link: &mut Reference) -> Option<&'a str> {
        if link.path.starts_with(deleted::PREFIX) {
            return None;
        }
        let (target, status) = self
            .exact_target(&link.path, Some(&link.fingerprint))
            .or_else(|| {
                let moved = self.moved_parents?.0.get(&link.path)?;
                let target = self.paths.get(moved.path.as_str())?;
                (target.node.fingerprint == link.fingerprint).then_some((target, moved.status))
            })?;
        if status == Status::Unconfirmed && link.status != Status::Unconfirmed {
            link.was = Some(link.path.clone());
            link.status = Status::Unconfirmed;
        }
        link.path.clone_from(&target.node.path);
        link.fingerprint.clone_from(&target.node.fingerprint);
        if link.status == Status::Orphan {
            link.status = Status::Confirmed;
        }
        Some(target.file)
    }

    /// Refresh a link and return the source that owns its target, retrying previously orphaned links.
    pub fn resolve(&self, link: &mut Reference) -> Option<&'a str> {
        if link.path.starts_with(deleted::PREFIX) {
            return None;
        }
        if let Some(file) = self.resolve_exact(link) {
            return Some(file);
        }
        if self.deferred_fingerprint.as_deref() == Some(&link.fingerprint) {
            return None;
        }
        let Some(matches) = self.fingerprints.get(link.fingerprint.as_str()) else {
            link.status = Status::Orphan;
            link.was = None;
            return None;
        };
        let target = matches.iter().rev().max_by_key(|target| {
            (
                link.same_source(target.root),
                link.shared_prefix(target.node),
            )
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
    pub fn resolve_refs(&self, entry: &mut ViewEntry, project: Option<&BTreeSet<String>>) {
        self.rebuild_refs(entry, project, Self::resolve);
    }

    /// Update only references whose exact paths exist in the available outlines.
    pub fn resolve_exact_refs(&self, entry: &mut ViewEntry, project: Option<&BTreeSet<String>>) {
        self.rebuild_refs(entry, project, Self::resolve_exact);
    }

    /// Recover references in the proposed document without matching a different file's
    /// fingerprints against this partial index.
    pub fn resolve_file_refs(
        &self,
        entry: &mut ViewEntry,
        project: Option<&BTreeSet<String>>,
        file: &str,
    ) {
        self.rebuild_refs(entry, project, |index, link| {
            if outline::source_file(&link.path) == file {
                index.resolve(link)
            } else {
                index.resolve_exact(link)
            }
        });
    }

    /// Rebuild the list after a field edit, retaining the metadata of references still present.
    pub fn update_refs_after_edit(
        &self,
        entry: &mut ViewEntry,
        project: Option<&BTreeSet<String>>,
    ) {
        self.rebuild_refs(entry, project, |_, _| None);
    }

    fn rebuild_refs(
        &self,
        entry: &mut ViewEntry,
        project: Option<&BTreeSet<String>>,
        resolve: impl Fn(&Self, &mut Reference) -> Option<&'a str>,
    ) {
        let previous: HashMap<_, _> = std::mem::take(&mut entry.refs)
            .into_iter()
            .map(|mut link| {
                let old = link.path.clone();
                resolve(self, &mut link);
                (old, link)
            })
            .collect();
        entry.capture_references(project, |path| {
            previous.get(path).cloned().or_else(|| self.reference(path))
        });
    }
}

impl ViewFile {
    /// Move only authored links with the heading. Leave cached links on untouched entries for sync.
    pub fn remap_heading(
        &mut self,
        paths: &BTreeMap<String, String>,
        project: Option<&BTreeSet<String>>,
    ) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            let saved = std::mem::take(&mut entry.refs);
            if !saved.is_empty() {
                let markers = entry.reference_markers(project);
                entry.refs = saved
                    .iter()
                    .filter(|link| {
                        link.status == Status::Deleted || markers.contains(link.path.as_str())
                    })
                    .cloned()
                    .collect();
            }
            if entry.remap_node_paths(paths, None, project) {
                changed = true;
            } else {
                entry.refs = saved;
            }
        }
        changed
    }

    /// Apply a verified sibling permutation once to links in this file, including project-defined children.
    pub fn remap_node_paths(&mut self, paths: &BTreeMap<String, String>) -> bool {
        self.remap_after_deletion(paths, None, None)
    }

    /// Apply deletion and survivor correspondence against the same original addresses.
    pub fn remap_after_deletion(
        &mut self,
        paths: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        project: Option<&BTreeSet<String>>,
    ) -> bool {
        let mut changed = false;
        for entry in &mut self.entries {
            changed |= entry.remap_node_paths(paths, deleted, project);
        }
        changed
    }
}

impl ViewEntry {
    /// Capture each marker's target once, rewriting its path when the resolved node moved.
    pub fn capture_references(
        &mut self,
        project: Option<&BTreeSet<String>>,
        mut lookup: impl FnMut(&str) -> Option<Reference>,
    ) {
        let mut refs = IndexMap::new();
        self.visit_reference_texts_mut(project, |text| {
            rewrite_paths(text, |path| {
                let link = lookup(path)?;
                let replacement = (link.path != path).then(|| link.path.clone());
                refs.entry(link.path.clone()).or_insert(link);
                replacement
            });
        });
        self.refs = refs.into_values().collect();
    }

    /// Visit each node path whose position an authored entry can distinguish, in stored order.
    pub fn visit_node_paths(
        &self,
        project: Option<&BTreeSet<String>>,
        mut visit: impl FnMut(&str),
    ) {
        let mut stored = |path: &str| {
            if !path.starts_with(deleted::PREFIX) {
                visit(path);
            }
        };
        stored(&self.anchor.link.path);
        for path in &self.disabled_action_candidates {
            stored(path);
        }
        for reference in &self.refs {
            stored(&reference.path);
        }
        self.visit_reference_markers(project, visit);
    }

    /// The targets still named in fields and declarations, even before sync rebuilds `refs`.
    pub fn reference_markers(&self, project: Option<&BTreeSet<String>>) -> BTreeSet<&str> {
        let mut markers = BTreeSet::new();
        self.visit_reference_markers(project, |path| {
            markers.insert(path);
        });
        markers
    }

    /// Visit each authored marker in field and declaration order.
    pub fn visit_reference_markers<'a>(
        &'a self,
        project: Option<&BTreeSet<String>>,
        mut visit: impl FnMut(&'a str),
    ) {
        let mut visit_text = |text: &'a str| {
            for range in reference_ranges(text) {
                let path = &text[range];
                if !path.starts_with(deleted::PREFIX) {
                    visit(path);
                }
            }
        };
        for (key, field) in &self.fields {
            if fixed_string_field(project, &self.properties, key) {
                continue;
            }
            match field {
                FieldValue::Text(text) => visit_text(text),
                FieldValue::Texts(texts) => texts.iter().for_each(|s| visit_text(s)),
                _ => {}
            }
        }
        for member in self.properties.values() {
            if let MemberDefinition::Detailed {
                kind,
                allowed_values,
                default,
                ..
            } = member
                && kind.kind().choice_kind() == ValueType::Reference
            {
                let defaults = default.iter().flat_map(DeclarationValue::items);
                for choice in allowed_values.iter().flatten().chain(defaults) {
                    if let DeclarationValue::Text(text) = choice {
                        visit_text(text);
                    }
                }
            }
        }
    }

    pub(super) fn remap_node_paths(
        &mut self,
        paths: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        project: Option<&BTreeSet<String>>,
    ) -> bool {
        if paths.is_empty() && deleted.is_none() {
            return false;
        }
        let survivor = |path: &str| {
            if path.starts_with(deleted::PREFIX) {
                None
            } else {
                outline::remap_path(paths, path)
            }
        };
        let mut changed = false;
        for link in std::iter::once(&mut self.anchor.link).chain(&mut self.refs) {
            if deleted.is_some_and(|subtree| link.retire(subtree)) {
                changed = true;
            } else if let Some(new) = survivor(&link.path) {
                link.path = new;
                changed = true;
            }
        }
        let candidates = std::mem::take(&mut self.disabled_action_candidates);
        for path in candidates {
            if self.anchor.link.status == Status::Deleted
                || deleted.is_some_and(|d| d.address(&path).is_some())
            {
                changed = true;
                continue;
            }
            if let Some(new) = survivor(&path) {
                changed = true;
                self.disabled_action_candidates.insert(new);
            } else {
                self.disabled_action_candidates.insert(path);
            }
        }
        let mut added = HashMap::new();
        self.visit_reference_texts_mut(project, |text| {
            changed |= rewrite_paths(text, |path| {
                if let Some(link) = deleted.and_then(|subtree| subtree.reference(path)) {
                    let address = link.path.clone();
                    added.entry(address.clone()).or_insert(link);
                    Some(address)
                } else {
                    survivor(path)
                }
            });
        });
        for link in &self.refs {
            added.remove(&link.path);
        }
        if !added.is_empty() || (changed && project.is_some()) {
            self.refs.extend(added.into_values());
            // Metadata captured before the first sync must still follow marker order in the journaled view.
            AnchorIndex::new([]).update_refs_after_edit(self, project);
        }
        changed
    }

    fn visit_reference_texts_mut(
        &mut self,
        project: Option<&BTreeSet<String>>,
        mut visit: impl FnMut(&mut String),
    ) {
        for (key, field) in &mut self.fields {
            if fixed_string_field(project, &self.properties, key) {
                continue;
            }
            match field {
                FieldValue::Text(text) => visit(text),
                FieldValue::Texts(texts) => texts.iter_mut().for_each(&mut visit),
                _ => {}
            }
        }
        for member in self.properties.values_mut() {
            if let MemberDefinition::Detailed {
                kind,
                allowed_values,
                default,
                ..
            } = member
                && kind.kind().choice_kind() == ValueType::Reference
            {
                let defaults = default.iter_mut().flat_map(DeclarationValue::items_mut);
                for choice in allowed_values.iter_mut().flatten().chain(defaults) {
                    if let DeclarationValue::Text(text) = choice {
                        visit(text);
                    }
                }
            }
        }
    }
}

impl FieldValue {
    pub(crate) fn resolve_markers(
        &mut self,
        mut resolve: impl FnMut(&str) -> Result<Option<String>, String>,
    ) -> Result<(), String> {
        let mut visit = |text: &mut String| -> Result<(), String> {
            try_rewrite_paths(text, |path| Ok(resolve(path)?.filter(|new| new != path))).map(|_| ())
        };
        match self {
            Self::Text(text) => visit(text),
            Self::Texts(texts) => texts.iter_mut().try_for_each(visit),
            _ => Ok(()),
        }
    }
}

fn rewrite_paths(text: &mut String, mut target: impl FnMut(&str) -> Option<String>) -> bool {
    let Ok(changed) = try_rewrite_paths(text, |path| Ok::<_, Infallible>(target(path)));
    changed
}

fn try_rewrite_paths<E>(
    text: &mut String,
    mut target: impl FnMut(&str) -> Result<Option<String>, E>,
) -> Result<bool, E> {
    let mut rewritten = String::new();
    let mut copied = 0;
    for range in reference_ranges(text) {
        let (start, end) = (range.start, range.end);
        if let Some(new) = target(&text[range])? {
            rewritten.push_str(&text[copied..start]);
            rewritten.push_str(&new);
            copied = end;
        }
    }
    if copied == 0 {
        return Ok(false);
    }
    rewritten.push_str(&text[copied..]);
    *text = rewritten;
    Ok(true)
}

/// Byte ranges of node paths inside inline `@[...]` markers, excluding the delimiters.
pub fn reference_ranges(text: &str) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut scan = 0;
    std::iter::from_fn(move || {
        let start = scan + text[scan..].find("@[")? + 2;
        let end = start + reference_end(&text[start..])?;
        scan = end + 1;
        Some(start..end)
    })
}

impl Reference {
    /// Read the node path when the entire field contains a single stored reference.
    pub fn path_in_text(text: &str) -> Option<&str> {
        let body = text.strip_prefix("@[")?;
        let end = reference_end(body)?;
        let path = &body[..end];
        (end > 0
            && end + 1 == body.len()
            && (!path.starts_with(deleted::PREFIX) || deleted_original_path(path).is_some()))
        .then_some(path)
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
