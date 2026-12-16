//! Bind both ends of a subtree transfer to one projected workspace.
use super::lsp::movement::Semantic;
use super::{
    Project, Selection, SourcePreview, placement,
    workspace::{
        self, PreparedWorkspaceEdit, ProviderEdit, SourceReplacement, WorkspaceProvider,
        WorkspaceRegistration, WorkspaceResolver, WorkspaceScope, WorkspaceSnapshot,
    },
};
use ardent_core::actions::{ActionParameter, MoveTarget, WorkspaceActionOffer};
use ardent_core::outline::{self, Node, Outline};
use ardent_core::view::FieldValue;
use ardent_format::FormatPlugin;
use std::collections::BTreeMap;
use std::fs::File;
use std::io;
use std::ops::Range;
use std::sync::Arc;

pub(super) struct Relocation {
    project: Project,
    lock: File,
    plugin: FormatPlugin,
    semantic: Option<Semantic>,
}

fn invalid() -> io::Error {
    io::Error::other("The subtree cannot move to this parent without changing the outline.")
}

impl Selection {
    pub(super) fn register_relocation(&mut self, project: &Project) -> io::Result<()> {
        let Some(index) = self.movable_node()? else {
            return Ok(());
        };
        let Some(selection) = self
            .plugin
            .relocation(&self.bytes, &self.outline, index)
            .map_err(io::Error::other)?
        else {
            return Ok(());
        };
        let mut modes = Vec::new();
        if selection.structural {
            modes.push(None);
        }
        if let Some(local) = selection.semantic
            && let Some(provider) = Semantic::for_selection(project, self, &local)
        {
            modes.push(Some(provider));
        }
        for semantic in modes {
            let id = semantic
                .as_ref()
                .map_or_else(|| "move-node".to_owned(), |s| s.command.id.clone());
            let provider = Arc::new(Relocation {
                project: project.clone(),
                lock: self.lock.try_clone()?,
                plugin: self.plugin.clone(),
                semantic,
            });
            self.workspace.registrations.push(WorkspaceRegistration {
                id,
                resolver: provider.clone(),
                provider: provider.clone(),
            });
            self.relocation.push(provider);
        }
        Ok(())
    }
}

impl Relocation {
    pub(super) fn handles(&self, id: &str) -> bool {
        id == self
            .semantic
            .as_ref()
            .map_or("move-node", |s| s.command.id.as_str())
    }

    fn destination(
        &self,
        snapshot: &WorkspaceSnapshot,
        file: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Selection> {
        let root = Outline::build(&self.plugin.namespace, file, &[], &[])
            .nodes
            .remove(0)
            .path;
        let (selected, _) = self.project.select_bytes(
            &root,
            None,
            Some(active),
            self.lock.try_clone()?,
            Some(SourcePreview::Workspace(snapshot)),
            None,
        )?;
        if selected.plugin.name != self.plugin.name
            || selected.plugin.format_hash != self.plugin.format_hash
        {
            return Err(invalid());
        }
        Ok(selected)
    }

    pub(super) fn discover(
        &self,
        selected: &Selection,
        offers: &mut Vec<WorkspaceActionOffer>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let Some(offer) = offers.iter_mut().find(|o| self.handles(o.id.as_str())) else {
            return Ok(());
        };
        if !offer.enabled {
            return Ok(());
        }
        let node = selected
            .index
            .and_then(|i| selected.outline.nodes.get(i))
            .ok_or_else(invalid)?;
        let mut snapshot = WorkspaceSnapshot::capture(&self.project, "", active)?;
        snapshot.project(&selected.file, selected.bytes.clone())?;
        let mut parents = Vec::new();
        let mut requests = Vec::new();
        for file in snapshot.files().keys() {
            workspace::check_active(active)?;
            let Ok(dest) = self.destination(&snapshot, file, active) else {
                continue;
            };
            for (index, parent) in dest.outline.nodes.iter().enumerate() {
                workspace::check_active(active)?;
                let Ok(scope) = self.transfer(&snapshot, node, &dest, index) else {
                    continue;
                };
                if self.semantic.is_some() {
                    requests.push(Semantic::request(node, parent, &scope)?);
                    parents.push(parent.path.clone());
                } else if self
                    .projected(&snapshot, node, &parent.path, &scope, active)
                    .is_ok()
                {
                    parents.push(parent.path.clone());
                }
            }
        }
        workspace::check_active(active)?;
        if let Some(semantic) = &self.semantic
            && !requests.is_empty()
        {
            match semantic.eligible(&snapshot, &requests, active) {
                Ok(allowed) => {
                    parents = parents
                        .into_iter()
                        .zip(allowed)
                        .filter_map(|(path, ok)| ok.then_some(path))
                        .collect();
                }
                Err(_) => parents.clear(),
            }
            workspace::check_active(active)?;
        }
        if parents.is_empty() {
            offers.retain(|o| !self.handles(o.id.as_str()))
        } else if let Some(last) = offer.arguments.last_mut() {
            last.allowed_values = Some(parents.into_iter().map(FieldValue::Text).collect())
        }
        Ok(())
    }

    fn transfer(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        dest: &Selection,
        index: usize,
    ) -> io::Result<WorkspaceScope> {
        let parent = &dest.outline.nodes[index];
        if outline::parent_path(&node.path) == Some(&parent.path)
            || parent.path == node.path
            || parent
                .path
                .strip_prefix(&node.path)
                .is_some_and(|tail| tail.starts_with('/'))
        {
            return Err(invalid());
        }
        let denied =
            || io::Error::other(format!("{} cannot receive {}", parent.path, node.type_tag));
        if dest
            .disabled_actions
            .get(&parent.path)
            .is_some_and(|keys| keys.contains("move-node"))
        {
            return Err(denied());
        }
        let tags = dest.tags.lookup(&dest.file, dest.tag_outline()).assigned(
            parent,
            &dest.bytes,
            &dest.definitions,
        )?;
        if !dest
            .definitions
            .accepts_subtree(&parent.type_tag, &tags, &node.type_tag)
        {
            return Err(denied());
        }
        let file = outline::source_file(&node.path);
        let source = snapshot.source(&file)?;
        let payload = source.get(node.range.clone()).ok_or_else(invalid)?;
        let boundary = self
            .plugin
            .receiving_boundary(&dest.bytes, &dest.outline, index, payload)
            .map_err(io::Error::other)?
            .ok_or_else(invalid)?;
        let at = boundary.offset as usize;
        if file == dest.file && (node.range.start..=node.range.end).contains(&at) {
            return Err(invalid());
        }
        let old = std::str::from_utf8(payload)
            .map_err(io::Error::other)?
            .to_owned();
        let new = format!("{}{old}{}", boundary.prefix, boundary.suffix);
        Ok(WorkspaceScope {
            substitutions: vec![],
            semantic_digest: None,
            notes: vec![],
            moves: Vec::new(),
            replacements: vec![
                SourceReplacement {
                    file,
                    range: node.range.clone(),
                    old,
                    new: String::new(),
                },
                SourceReplacement {
                    file: dest.file.clone(),
                    range: at..at,
                    old: String::new(),
                    new,
                },
            ],
        })
    }

    fn projected(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        parent: &str,
        scope: &WorkspaceScope,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit> {
        let mut answer = ProviderEdit {
            moves: vec![],
            result_path: parent.into(),
            replacements: scope.replacements.clone(),
        };
        let checked = snapshot.validate(answer.clone(), scope, active)?;
        let paths = self.correspondence(&checked, node, parent, &scope.substitutions)?;
        answer.result_path = paths.get(&node.path).ok_or_else(invalid)?.clone();
        Ok(answer)
    }

    pub(super) fn verify(
        &self,
        edit: &PreparedWorkspaceEdit,
        node: &Node,
        arguments: &[String],
        substitutions: &[SourceReplacement],
    ) -> io::Result<BTreeMap<String, String>> {
        let parent = arguments.last().ok_or_else(invalid)?;
        let paths = self.correspondence(edit, node, parent, substitutions)?;
        if paths.get(&node.path) != Some(&edit.result_path) {
            return Err(invalid());
        }
        Ok(paths)
    }

    fn correspondence(
        &self,
        edit: &PreparedWorkspaceEdit,
        node: &Node,
        parent: &str,
        substitutions: &[SourceReplacement],
    ) -> io::Result<BTreeMap<String, String>> {
        let mut plugin = self.plugin.clone();
        let file = outline::source_file(&node.path);
        let destination = outline::source_file(parent);
        let source = edit.files.get(&file).ok_or_else(invalid)?;
        let original = plugin
            .outline(&file, &source.before)
            .map_err(io::Error::other)?;
        let start = original
            .nodes
            .iter()
            .position(|old| old == node)
            .ok_or_else(invalid)?;
        let moved = &original.nodes[start..placement::subtree_end(&original, start)];
        let receiving = &edit.files.get(&destination).ok_or_else(invalid)?.before;
        let outline = plugin
            .outline(&destination, receiving)
            .map_err(io::Error::other)?;
        let index = outline
            .nodes
            .iter()
            .position(|n| n.path == parent)
            .ok_or_else(invalid)?;
        let boundary = plugin
            .receiving_boundary(
                receiving,
                &outline,
                index,
                &source.before[node.range.clone()],
            )
            .map_err(io::Error::other)?
            .ok_or_else(invalid)?;
        let inserted = self.insertion_range(edit, node, &destination, boundary.offset as usize)?;
        let subtree = MovedSubtree {
            start,
            moved,
            substitutions,
            source: &file,
            destination: &destination,
            inserted,
        };
        let mut mapping = BTreeMap::new();
        for (path, change) in &edit.files {
            let other;
            let before = if path == &file {
                &original
            } else if path == &destination {
                &outline
            } else {
                other = plugin
                    .outline(path, &change.before)
                    .map_err(io::Error::other)?;
                &other
            };
            let after = plugin
                .outline(path, &change.after)
                .map_err(io::Error::other)?;
            let order = subtree.expected_order(path, before, &after)?;
            self.map_nodes(edit, path, (&subtree, parent), order, &after, &mut mapping)?;
        }
        mapping.retain(|old, new| old != new);
        Ok(mapping)
    }

    fn insertion_range(
        &self,
        edit: &PreparedWorkspaceEdit,
        node: &Node,
        destination: &str,
        boundary: usize,
    ) -> io::Result<Range<usize>> {
        let file = outline::source_file(&node.path);
        let insertion = edit
            .replacements
            .iter()
            .find(|r| r.file == destination && r.start == boundary && r.start == r.end)
            .ok_or_else(invalid)?;
        if self.semantic.is_none() && edit.replacements.len() != 2
            || !edit.moves.is_empty()
            || !edit.replacements.iter().any(|r| {
                r.file == file && (r.start..r.end) == node.range && r.new.as_bytes().is_empty()
            })
        {
            return Err(invalid());
        }
        let mut offset = insertion.start;
        for edit in edit
            .replacements
            .iter()
            .filter(|r| r.file == destination && r.start < insertion.start)
        {
            offset = offset
                .checked_sub(edit.old.as_bytes().len())
                .ok_or_else(invalid)?
                + edit.new.as_bytes().len();
        }
        Ok(offset..offset + insertion.new.as_bytes().len())
    }

    fn map_nodes(
        &self,
        edit: &PreparedWorkspaceEdit,
        path: &str,
        (subtree, parent): (&MovedSubtree, &str),
        order: Vec<&Node>,
        after: &Outline,
        mapping: &mut BTreeMap<String, String>,
    ) -> io::Result<()> {
        let node = subtree.moved.first().ok_or_else(invalid)?;
        for (old, new) in order.into_iter().zip(&after.nodes) {
            let expected = if old.path == node.path {
                Some(parent)
            } else {
                outline::parent_path(&old.path)
            };
            let expected = expected
                .map(|p| mapping.get(p).map(String::as_str).ok_or_else(invalid))
                .transpose()?;
            if !(old.name() == new.name()
                || self.semantic.is_some()
                    && (repaired_label(edit, path, old, new)
                        || subtree.repaired_descendant(edit, path, old, new)))
                || old.kind != new.kind
                || old.type_tag != new.type_tag
                || outline::parent_path(&new.path) != expected
            {
                return Err(invalid());
            }
            mapping.insert(old.path.clone(), new.path.clone());
        }
        Ok(())
    }
}

struct MovedSubtree<'a> {
    start: usize,
    moved: &'a [Node],
    substitutions: &'a [SourceReplacement],
    source: &'a str,
    destination: &'a str,
    inserted: Range<usize>,
}

impl<'a> MovedSubtree<'a> {
    // A predicate can use its entire source range as its label.
    fn repaired_descendant(
        &self,
        edit: &PreparedWorkspaceEdit,
        path: &str,
        old: &Node,
        new: &Node,
    ) -> bool {
        if self.substitutions.is_empty()
            || path != self.destination
            || !self.inserted.contains(&new.range.start)
            || new.range.end > self.inserted.end
            || !self.moved.iter().skip(1).any(|n| n.path == old.path)
        {
            return false;
        }
        let Some(before) = edit.files[self.source].before.get(old.range.clone()) else {
            return false;
        };
        let Some(after) = edit.files[path].after.get(new.range.clone()) else {
            return false;
        };
        let (Ok(before), Ok(after)) = (std::str::from_utf8(before), std::str::from_utf8(after))
        else {
            return false;
        };
        before.split_ascii_whitespace().eq(old.name().split(' '))
            && after.split_ascii_whitespace().eq(new.name().split(' '))
            && workspace::repaired_text(self.source, old.range.clone(), before, self.substitutions)
                .is_ok_and(|expected| expected != before && expected == after)
    }

    fn expected_order(
        &self,
        path: &str,
        before: &'a Outline,
        after: &Outline,
    ) -> io::Result<Vec<&'a Node>> {
        let mut order = before.nodes.iter().collect::<Vec<_>>();
        if path == self.source {
            order.drain(self.start..self.start + self.moved.len());
        }
        if path == self.destination {
            let slot = after
                .nodes
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, n)| self.inserted.contains(&n.range.start))
                .map(|(i, _)| i)
                .ok_or_else(invalid)?;
            if slot > order.len() || after.nodes[slot].range.end > self.inserted.end {
                return Err(invalid());
            }
            order.splice(slot..slot, self.moved);
        }
        if order.len() != after.nodes.len() {
            return Err(invalid());
        }
        Ok(order)
    }
}

// Qualified references can be part of a declaration label, as in an implementation header.
fn repaired_label(edit: &PreparedWorkspaceEdit, file: &str, old: &Node, new: &Node) -> bool {
    let mut label = old.name().to_owned();
    for change in edit.replacements.iter().filter(|r| {
        r.file == file && old.range.start <= r.start && r.start < r.end && r.end <= old.range.end
    }) {
        let (Ok(before), Ok(after)) = (
            std::str::from_utf8(change.old.as_bytes()),
            std::str::from_utf8(change.new.as_bytes()),
        ) else {
            return false;
        };
        if !after.is_empty() && label.contains(before) {
            label = label.replacen(before, after, 1);
            if label == new.name() {
                return true;
            }
        }
    }
    false
}

fn parent(arguments: &[FieldValue]) -> io::Result<&str> {
    match arguments {
        [FieldValue::Text(parent)] if !parent.is_empty() => Ok(parent),
        [FieldValue::Text(verb), FieldValue::Text(parent)]
            if verb == "into" && !parent.is_empty() =>
        {
            Ok(parent)
        }
        _ => Err(invalid()),
    }
}

impl WorkspaceResolver for Relocation {
    fn supports_projection(&self) -> bool {
        true
    }
    fn revision(
        &self,
        files: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        workspace::check_active(active)?;
        if let Some(semantic) = &self.semantic {
            return semantic.revision(files, active);
        }
        Ok(self.plugin.format_hash.clone())
    }
    fn resolve_write_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceScope> {
        let path = parent(args)?;
        let dest = self.destination(snapshot, &outline::source_file(path), active)?;
        let index = dest
            .outline
            .nodes
            .iter()
            .position(|n| n.path == path)
            .ok_or_else(invalid)?;
        let scope = self.transfer(snapshot, node, &dest, index)?;
        if let Some(semantic) = &self.semantic {
            return semantic.resolve(
                snapshot,
                node,
                &dest.outline.nodes[index],
                scope,
                active,
                |file| self.destination(snapshot, file, active),
            );
        }
        Ok(scope)
    }
    fn fresh_reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<WorkspaceScope>> {
        self.resolve_write_scope(snapshot, node, args, active)
            .map(Some)
    }
}

impl WorkspaceProvider for Relocation {
    fn parameters(&self) -> Vec<ActionParameter> {
        if let Some(semantic) = &self.semantic {
            return semantic.command.parameters.clone();
        }
        let [verb, mut parent] = MoveTarget::parent_parameters(vec![]);
        parent.allowed_values = None;
        vec![verb, parent]
    }
    fn result(&self) -> &str {
        "Moved subtree"
    }
    fn supports(&self, _: &Node, active: &dyn Fn() -> bool) -> bool {
        active() && self.semantic.as_ref().is_none_or(|s| s.supports(active))
    }
    fn supports_projection(&self) -> bool {
        true
    }
    fn prepare(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        args: &[FieldValue],
        scope: &WorkspaceScope,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit> {
        self.projected(snapshot, node, parent(args)?, scope, active)
    }
}
