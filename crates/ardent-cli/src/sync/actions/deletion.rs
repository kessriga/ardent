use std::collections::{BTreeSet, HashMap};
use std::io;
use std::ops::Range;

use ardent_core::actions::Created;
use ardent_core::highlight::{Category, Highlight};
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
            survivors(&self.outline, index, &range, &after, &self.bytes, |gap| {
                self.plugin
                    .highlight(&self.bytes)
                    .is_ok_and(|spans| only_comments_and_space(&self.bytes, gap, &spans))
            })
            .map(|(parent, displaced)| Deletion {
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

fn only_comments_and_space(source: &[u8], gap: Range<usize>, highlights: &[Highlight]) -> bool {
    let mut end = gap.start;
    for span in highlights
        .iter()
        .filter(|span| span.range.start < gap.end && gap.start < span.range.end)
    {
        if span.category != Category::Comment
            || span.range.start < end
            || span.range.end > gap.end
            || !source[end..span.range.start]
                .iter()
                .all(u8::is_ascii_whitespace)
        {
            return false;
        }
        end = span.range.end;
    }
    source[end..gap.end].iter().all(u8::is_ascii_whitespace)
}

/// Match by original order and parent correspondence. A sibling can inherit the deleted node's path.
fn survivors(
    before: &Outline,
    index: usize,
    range: &Range<usize>,
    after: &Outline,
    source: &[u8],
    mut comments_only: impl FnMut(Range<usize>) -> bool,
) -> Option<(String, BTreeSet<String>)> {
    let node = before.nodes.get(index)?;
    let target = &node.path;
    let parent = outline::parent_path(target)?;
    let prefix = format!("{target}/");
    let shift = |offset: usize| offset - offset.saturating_sub(range.start).min(range.len());
    // The guest can retain the final newline and the next block's marker inside the selected scan range.
    let shared_end = (range.end < node.range.end).then(|| shift(node.range.end));
    let matches_endpoint = |old: usize, new: usize| {
        new == shift(old) || (old == range.start && shared_end == Some(new))
    };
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
        {
            return None;
        }
        let is_parent = old.path == parent;
        if !matches_endpoint(old.range.start, new.range.start) {
            // Removing the first annotation can uncover indentation and comments before its owner's syntax.
            if !is_parent
                || old.range.start != node.range.start
                || !range.contains(&old.range.start)
                || new.range.is_empty()
                || new.range.end != shift(old.range.end)
            {
                return None;
            }
            let gap = range.end..new.range.start.checked_add(range.len())?;
            if !source.get(gap.clone())?.iter().all(u8::is_ascii_whitespace) && !comments_only(gap)
            {
                return None;
            }
        }
        if !matches_endpoint(old.range.end, new.range.end) {
            // A parent's final child can leave whitespace after its last remaining token (e.g. Rust `where`).
            if !is_parent
                || old.range.end > range.end
                || old.range.end < node.range.end
                || source
                    .get(new.range.end..range.start)?
                    .iter()
                    .any(|b| !b.is_ascii_whitespace())
            {
                return None;
            }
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
    fn a_new_owner_boundary_can_cross_only_whitespace_and_complete_comments() {
        let source = b" /* a */ ,b";
        let spans = [Highlight {
            range: 1..8,
            category: Category::Comment,
        }];
        assert!(only_comments_and_space(source, 0..9, &spans));
        for invalid in [0..7, 2..9, 0..10] {
            assert!(!only_comments_and_space(source, invalid, &spans));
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
            survivors(&before, 2, &(1..2), &valid, b"abcdef", |_| false),
            Some(("doc#outer".into(), ["doc#outer/first".into()].into()))
        );
        for invalid in [
            build(&[item("outer", 0..5, vec![])]),
            build(&[item("outer", 0..5, vec![]), last]),
            build(&[item("outer", 0..5, vec![item("last", 1..2, vec![])])]),
        ] {
            assert!(survivors(&before, 2, &(1..2), &invalid, b"abcdef", |_| false).is_none());
        }
    }
}
