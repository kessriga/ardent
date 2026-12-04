use std::collections::{BTreeSet, HashMap};
use std::io;
use std::ops::Range;

use ardent_core::actions::Created;
use ardent_core::outline::{self, Outline};
use ardent_core::structure;
use ardent_format::RuntimeError;

use super::{Project, Selection, action_revision, refresh_after_edit, source_insertion};

pub(super) struct Deletion {
    candidate: Vec<u8>,
    parent: String,
    displaced: BTreeSet<String>,
}

impl Selection {
    pub(super) fn deletion(&mut self) -> io::Result<Option<Deletion>> {
        let Some(index) = self.index.filter(|index| *index != 0) else {
            return Ok(None);
        };
        let node = &self.outline.nodes[index];
        let Some(span) = node.source_range().filter(|range| !range.is_empty()) else {
            return Ok(None);
        };
        if self
            .disabled_actions
            .get(&node.path)
            .is_some_and(|keys| keys.contains("delete-node"))
            || !self
                .definitions
                .grants_delete(&node.type_tag)
                .map_err(io::Error::other)?
        {
            return Ok(None);
        }
        let Some(range) = self
            .plugin
            .deletion_extent(&self.bytes, index, span)
            .map_err(io::Error::other)?
        else {
            return Ok(None);
        };
        let mut candidate = self.bytes.clone();
        candidate.drain(range.clone());
        let after = match self.plugin.outline(&self.file, &candidate) {
            Ok(outline) => outline,
            Err(RuntimeError::Syntax { .. }) => return Ok(None),
            Err(error) => return Err(io::Error::other(error)),
        };
        Ok(
            survivors(&self.outline, index, &range, &after).map(|(parent, displaced)| Deletion {
                candidate,
                parent,
                displaced,
            }),
        )
    }

    fn require_deletion(&mut self) -> io::Result<Deletion> {
        self.deletion()?
            .ok_or_else(|| io::Error::other("The selected subtree cannot be deleted."))
    }
}

/// Match by original order and parent correspondence. A sibling can inherit the deleted node's path.
fn survivors(
    before: &Outline,
    index: usize,
    range: &Range<usize>,
    after: &Outline,
) -> Option<(String, BTreeSet<String>)> {
    let target = &before.nodes.get(index)?.path;
    let parent = outline::parent_path(target)?;
    let prefix = format!("{target}/");
    let shift = |offset: usize| offset - offset.saturating_sub(range.start).min(range.len());
    let mut paths = HashMap::new();
    let mut displaced = BTreeSet::new();
    let mut remaining = after.nodes.iter();
    for old in &before.nodes {
        if old.path == *target || old.path.starts_with(&prefix) {
            displaced.insert(old.path.clone());
            continue;
        }
        let new = remaining.next()?;
        let expected_parent = match outline::parent_path(&old.path) {
            Some(path) => Some(*paths.get(path)?),
            None => None,
        };
        if outline::parent_path(&new.path) != expected_parent
            || old.name() != new.name()
            || old.kind != new.kind
            || old.type_tag != new.type_tag
            || new.range != (shift(old.range.start)..shift(old.range.end))
        {
            return None;
        }
        paths.insert(old.path.as_str(), new.path.as_str());
        if old.path != new.path {
            displaced.insert(old.path.clone());
        }
    }
    if remaining.next().is_some() {
        return None;
    }
    Some((paths.get(parent)?.to_string(), displaced))
}

impl Project {
    pub(crate) fn review_delete(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<(String, String, BTreeSet<String>)> {
        let mut selection = self.select(path, revision, active)?;
        let deletion = selection.require_deletion()?;
        Ok((
            deletion.parent,
            action_revision(
                &selection.plugin,
                &structure::content_hash(&selection.bytes),
            ),
            deletion.displaced,
        ))
    }

    pub(crate) fn delete_at(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        let mut selection = self.select(path, revision, active)?;
        let deletion = selection.require_deletion()?;
        if active.is_some_and(|active| !active()) {
            return Err(io::Error::other("Deletion cancelled"));
        }
        source_insertion::publish(
            &self.root,
            &selection.file,
            &selection.bytes,
            &deletion.candidate,
        )?;
        let revision = action_revision(
            &selection.plugin,
            &structure::content_hash(&deletion.candidate),
        );
        let refresh_error = refresh_after_edit(self, &selection.file, selection.lock)
            .err()
            .map(|error| error.to_string());
        Ok((
            Created {
                node_path: deletion.parent,
                refresh_error,
            },
            revision,
            deletion.displaced,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::outline::ScannedNode;

    fn item(name: &str, range: Range<usize>, children: Vec<ScannedNode>) -> ScannedNode {
        ScannedNode {
            kind: "item".into(),
            label: name.into(),
            declared_name: true,
            range,
            label_ranges: vec![],
            children,
        }
    }

    #[test]
    fn only_removing_the_selected_subtree_preserves_parent_correspondence() {
        let before = Outline::build(
            "demo",
            "doc",
            b"abcdef",
            &[item(
                "outer",
                0..6,
                vec![item("first", 1..2, vec![]), item("last", 3..4, vec![])],
            )],
        );
        fn build(nodes: &[ScannedNode]) -> Outline {
            Outline::build("demo", "doc", b"acdef", nodes)
        }
        let last = item("last", 2..3, vec![]);
        let valid = build(&[item("outer", 0..5, vec![last.clone()])]);
        assert_eq!(
            survivors(&before, 2, &(1..2), &valid),
            Some(("doc#outer".into(), ["doc#outer/first".into()].into()))
        );
        for invalid in [
            build(&[item("outer", 0..5, vec![])]),
            build(&[item("outer", 0..5, vec![]), last]),
            build(&[item("outer", 0..5, vec![item("last", 1..2, vec![])])]),
        ] {
            assert!(survivors(&before, 2, &(1..2), &invalid).is_none());
        }
    }
}
