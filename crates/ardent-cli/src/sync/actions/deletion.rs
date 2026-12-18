use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::ops::Range;

use ardent_core::actions::Created;
use ardent_core::highlight::{Category, Highlight};
use ardent_core::outline::{self, Outline};
use ardent_core::view::DeletedSubtree;
use ardent_format::RuntimeError;

use super::{PreparedEdit, Project, Selection};

pub(super) struct VerifiedDeletion {
    root: String,
    bytes: Vec<u8>,
    survivors: Survivors,
}

impl Selection {
    pub(super) fn deletion(&mut self) -> io::Result<Option<VerifiedDeletion>> {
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
        Ok(survivors(&self.outline, index, &range, &after, |gap| {
            self.bytes.get(gap.clone()).is_some_and(|bytes| {
                bytes.iter().all(u8::is_ascii_whitespace)
                    || self
                        .plugin
                        .highlight(&self.bytes)
                        .is_ok_and(|spans| only_comments_and_space(&self.bytes, gap, &spans))
            })
        })
        .map(|survivors| VerifiedDeletion {
            root: node.path.clone(),
            bytes: candidate,
            survivors,
        }))
    }

    pub(crate) fn prepare_delete(&mut self) -> io::Result<PreparedEdit> {
        let deletion = self
            .deletion()?
            .ok_or_else(|| io::Error::other("The selected subtree cannot be deleted."))?;
        self.edit_source()
            .check_call(&deletion.root, "delete-node", &[], &|| true)?;
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).map_err(io::Error::other)?;
        let prefix = format!("{}/", deletion.root);
        let fingerprints = self
            .tag_outline()
            .nodes
            .iter()
            .filter(|node| node.path == deletion.root || node.path.starts_with(&prefix))
            .map(|node| (node.path.clone(), node.fingerprint.clone()))
            .collect();
        let mut edit = PreparedEdit {
            rewritten: None,
            creation_rules: None,
            stored: None,
            deleted: Some(Box::new(DeletedSubtree {
                root: deletion.root,
                id: format!("{:032x}", u128::from_be_bytes(salt)),
                fingerprints,
            })),
            bytes: deletion.bytes,
            path: deletion.survivors.parent,
            remapped: deletion.survivors.remapped,
            displaced: deletion.survivors.displaced,
        };
        self.check_prepared(&mut edit)?;
        Ok(edit)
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

struct Survivors {
    parent: String,
    remapped: BTreeMap<String, String>,
    displaced: BTreeSet<String>,
}

/// Match by original order and parent correspondence. A sibling can inherit the deleted node's path.
fn survivors(
    before: &Outline,
    index: usize,
    range: &Range<usize>,
    after: &Outline,
    mut is_trivia: impl FnMut(Range<usize>) -> bool,
) -> Option<Survivors> {
    let node = before.nodes.get(index)?;
    let target = &node.path;
    let parent = outline::parent_path(target)?;
    let prefix = format!("{target}/");
    let shift = |offset: usize| offset - offset.saturating_sub(range.start).min(range.len());
    // The guest can retain the final newline and the next block's marker inside the selected scan range.
    let shared_end = (range.end < node.range.end).then(|| shift(node.range.end));
    let matches_endpoint = |old: usize, new: usize| {
        new == shift(old)
            || ((old == range.start || old == node.range.start) && shared_end == Some(new))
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
            if !is_trivia(gap) {
                return None;
            }
        }
        // A trailing child's removal can leave comments outside the parent's rescanned range.
        if !matches_endpoint(old.range.end, new.range.end)
            && (!is_parent
                || old.range.end > range.end
                || old.range.end < node.range.end
                || !is_trivia(new.range.end..range.start))
        {
            return None;
        }
        paths.insert(old.path.as_str(), new.path.as_str());
    }
    if remaining.next().is_some() {
        return None;
    }
    let parent = paths.get(parent)?.to_string();
    let remapped: BTreeMap<_, _> = paths
        .into_iter()
        .filter(|(old, new)| old != new)
        .map(|(old, new)| (old.to_owned(), new.to_owned()))
        .collect();
    displaced.extend(remapped.keys().cloned());
    Some(Survivors {
        parent,
        remapped,
        displaced,
    })
}

impl Project {
    pub(crate) fn delete_at(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        self.select(path, revision, active)?
            .commit(self, |selected| {
                let deletion = selected.prepare_delete()?;
                if active.is_some_and(|active| !active()) {
                    return Err(io::Error::other("Deletion cancelled"));
                }
                Ok(deletion)
            })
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
    fn surviving_siblings_keep_their_identity_when_deleted_positions_are_reused() {
        let duplicates = |count| {
            (0..count)
                .map(|i| item("same", i..i + 1, vec![]))
                .collect::<Vec<_>>()
        };
        let before = Outline::build("demo", "doc", b"aaa", &duplicates(3));
        let after = Outline::build("demo", "doc", b"aa", &duplicates(2));
        let kept = survivors(&before, 1, &(0..1), &after, |_| false).expect("valid deletion");
        assert_eq!(kept.parent, "doc");
        assert_eq!(
            kept.remapped,
            [
                ("doc#same.2".into(), "doc#same.1".into()),
                ("doc#same.3".into(), "doc#same.2".into()),
            ]
            .into()
        );
        assert_eq!(
            kept.displaced,
            [
                "doc#same.1".into(),
                "doc#same.2".into(),
                "doc#same.3".into()
            ]
            .into()
        );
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
        let kept = survivors(&before, 2, &(1..2), &valid, |_| false).expect("valid deletion");
        assert_eq!(kept.parent, "doc#outer");
        assert_eq!(kept.displaced, ["doc#outer/first".to_owned()].into());
        assert!(kept.remapped.is_empty());
        for invalid in [
            build(&[item("outer", 0..5, vec![])]),
            build(&[item("outer", 0..5, vec![]), last]),
            build(&[item("outer", 0..5, vec![item("last", 1..2, vec![])])]),
        ] {
            assert!(survivors(&before, 2, &(1..2), &invalid, |_| false).is_none());
        }
    }
}
