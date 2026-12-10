use std::collections::BTreeSet;
use std::io;
use std::ops::Range;

use ardent_core::actions::{
    ArgumentEditor, Created, NodeAction, NodeActionOffer, NodeEditDeclaration, NodeEditRange,
};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::{self, Node, Outline};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_format::MAX_SOURCE_BYTES;

use super::source_edit::EditSource;
use super::{PreparedEdit, Project, Selection};

impl Selection {
    pub(crate) fn format_agent_contents(&self, value: &mut String) {
        if let Some(index) = self.index
            && let Some(formatted) =
                ardent_tui::format_agent_body(&self.outline.nodes[index], &self.bytes, value)
        {
            *value = formatted;
        }
    }
}

impl EditSource<'_> {
    fn node_edit(&mut self) -> io::Result<Option<(usize, NodeEditDeclaration, NodeEditRange)>> {
        let Some(index) = self.index else {
            return Ok(None);
        };
        let node = &self.outline.nodes[index];
        let Some(edit) = self
            .plugin
            .node_edits(self.bytes)
            .map_err(io::Error::other)?
            .remove(&index)
        else {
            return Ok(None);
        };
        if self
            .disabled_actions
            .get(&node.path)
            .is_some_and(|disabled| disabled.contains(edit.action.as_str()))
        {
            return Ok(None);
        }
        let Some(declaration) = self.definitions.edit_action(&node.type_tag) else {
            return Ok(None);
        };
        if declaration.action != edit.action.into() || !contains(&node.range, &edit.range) {
            return Err(io::Error::other(
                "source edit differs from the node's declaration or range",
            ));
        }
        Ok(Some((index, declaration, edit)))
    }

    pub(super) fn node_action_offers(&mut self) -> io::Result<Vec<NodeActionOffer>> {
        Ok(self
            .node_edit()?
            .into_iter()
            .map(|(index, decl, edit)| NodeActionOffer {
                node_path: self.outline.nodes[index].path.clone(),
                action: edit.action,
                editor: decl.editor,
            })
            .collect())
    }
}

impl Project {
    pub(crate) fn edit_node_at(
        &self,
        path: &str,
        revision: Option<&str>,
        action: NodeAction,
        value: &str,
        hosted: Option<&dyn Fn() -> bool>,
    ) -> io::Result<(Created, String)> {
        self.apply_node_edit(self.select(path, revision, hosted)?, action, value, None)
    }

    pub(crate) fn save_node_edit(
        &self,
        target: &EditTarget,
        value: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Created> {
        let EditKind::NodeSource {
            revision, action, ..
        } = &target.kind
        else {
            return Err(io::Error::other("expected a node source edit"));
        };
        let lock = crate::sync::edit_lock(&self.root.join(ARDENT_DIR), active)
            .map_err(|error| io::Error::other(error.to_string()))?;
        let selection = self.select_locked(&target.node, Some(revision), None, lock)?;
        Ok(self
            .apply_node_edit(selection, *action, value, Some((target, active)))?
            .0)
    }

    fn apply_node_edit(
        &self,
        selection: Selection,
        action: NodeAction,
        value: &str,
        draft: Option<(&EditTarget, &dyn Fn() -> bool)>,
    ) -> io::Result<(Created, String)> {
        selection
            .commit(self, |selected| {
                selected
                    .edit_source()
                    .prepare_contents(action, value, draft)
            })
            .map(|(created, revision, _)| (created, revision))
    }
}

impl EditSource<'_> {
    pub(super) fn prepare_contents(
        &mut self,
        action: NodeAction,
        value: &str,
        draft: Option<(&EditTarget, &dyn Fn() -> bool)>,
    ) -> io::Result<PreparedEdit> {
        let (index, declaration, edit) = self
            .node_edit()?
            .filter(|(_, decl, _)| decl.action == action.into())
            .ok_or_else(|| {
                io::Error::other(format!(
                    "{} is unavailable on the selected node",
                    action.as_str()
                ))
            })?;
        if declaration.editor == ArgumentEditor::SingleLine && value.contains(['\n', '\r']) {
            return Err(io::Error::other("this action requires one line of text"));
        }
        if let Some((target, _)) = draft
            && (!matches!(&target.kind, EditKind::NodeSource {editor, ..} if *editor == declaration.editor)
                || target.plugin != self.plugin.name
                || target.file != self.file
                || target.field != action.as_str()
                || target.row_name != action.as_str()
                || self.bytes.get(edit.range.clone()) != Some(target.original.as_bytes()))
        {
            return Err(io::Error::other(
                "The node's editable text changed. Reopen it before editing.",
            ));
        }
        let (range, replacement) = self
            .plugin
            .prepare_node_edit(self.bytes, index, action, value)
            .map_err(io::Error::other)?;
        if range != edit.range
            || replacement != value.as_bytes()
            || self.bytes.get(range.clone()).is_none()
            || (self.bytes.len() - range.len()).saturating_add(replacement.len()) > MAX_SOURCE_BYTES
        {
            return Err(io::Error::other(
                "node edit exceeds its permitted source range or requested text",
            ));
        }
        let added = range.start..range.start + replacement.len();
        let mut candidate = self.bytes.to_vec();
        candidate.splice(range.clone(), replacement);
        let after = self
            .plugin
            .outline(self.file, &candidate)
            .map_err(io::Error::other)?;
        let target = verify_structure(
            self.outline,
            index,
            range,
            &after,
            added.clone(),
            StructureChange::Contents,
        )?;
        let post = self
            .plugin
            .node_edits(&candidate)
            .map_err(io::Error::other)?
            .remove(&index);
        if !post.is_some_and(|p| p.action == action && p.range == added) {
            return Err(io::Error::other(
                "node edit did not produce the requested argument on its target",
            ));
        }
        if draft.is_some_and(|(_, active)| !active()) {
            return Err(io::Error::other("Source edit cancelled"));
        }
        Ok(PreparedEdit {
            stored: None,
            deleted: None,
            remapped: Default::default(),
            bytes: candidate,
            path: target.path.clone(),
            displaced: BTreeSet::new(),
        })
    }
}

fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StructureChange {
    Name,
    Contents,
}

pub(super) fn verify_structure<'a>(
    before: &Outline,
    index: usize,
    removed: Range<usize>,
    after: &'a Outline,
    added: Range<usize>,
    change: StructureChange,
) -> io::Result<&'a Node> {
    let bad = || io::Error::other("node edit changed another outline node or lost its target");
    let original = &before.nodes[index];
    let target = after.nodes.get(index).ok_or_else(bad)?;
    if original.kind != target.kind
        || original.type_tag != target.type_tag
        || original.range.start != target.range.start
        || original.range.end - removed.len() + added.len() != target.range.end
        || outline::parent_path(&original.path) != outline::parent_path(&target.path)
        || (change == StructureChange::Contents && original.path != target.path)
        || (change == StructureChange::Name && original.fingerprint != target.fingerprint)
    {
        return Err(bad());
    }

    let ancestors: BTreeSet<_> =
        std::iter::successors(Some(original.path.as_str()), |p| outline::parent_path(p)).collect();
    let old_prefix = format!("{}/", original.path);
    let new_prefix = format!("{}/", target.path);
    // Each surviving descendant of a renamed node must keep its relative path.
    // A contents edit can replace any descendants wholly inside its advertised text.
    let outside = |node: &Node, prefix: &str, span: &Range<usize>| {
        change != StructureChange::Contents
            || !node.path.starts_with(prefix)
            || !contains(span, &node.range)
    };
    let mut previous = before
        .nodes
        .iter()
        .filter(|n| outside(n, &old_prefix, &removed));
    let mut current = after
        .nodes
        .iter()
        .filter(|n| outside(n, &new_prefix, &added));
    loop {
        match (previous.next(), current.next()) {
            (None, None) => return Ok(target),
            (Some(old), Some(new)) => {
                let same_path = if old.path == original.path {
                    new.path == target.path
                } else if let Some(child) = old.path.strip_prefix(&old_prefix) {
                    new.path.strip_prefix(&new_prefix) == Some(child)
                } else {
                    old.path == new.path
                };
                let expected = shifted_range(
                    &old.range,
                    ancestors.contains(old.path.as_str()),
                    &removed,
                    added.len(),
                )
                .ok_or_else(bad)?;
                if !same_path
                    || old.type_tag != new.type_tag
                    || old.kind != new.kind
                    || new.range != expected
                {
                    return Err(bad());
                }
            }
            _ => return Err(bad()),
        }
    }
}

fn shifted_range(
    original: &Range<usize>,
    encloses_target: bool,
    removed: &Range<usize>,
    added: usize,
) -> Option<Range<usize>> {
    if encloses_target && contains(original, removed) {
        return Some(original.start..original.end - removed.len() + added);
    }
    if original.end <= removed.start {
        return Some(original.clone());
    }
    if original.start >= removed.end {
        return Some(original.start - removed.len() + added..original.end - removed.len() + added);
    }
    None
}
