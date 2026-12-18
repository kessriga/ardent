//! Verify a sibling permutation against a fresh scan before publishing it.
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::ops::Range;

use ardent_core::actions::{MoveDirection, SiblingPlacement};
use ardent_core::outline::{self, Node, Outline};
use ardent_core::tags::ActionVerb;
use ardent_format::RuntimeError;

use super::{PreparedEdit, Selection};

mod gaps;

impl Selection {
    pub(super) fn movable_node(&self) -> io::Result<Option<usize>> {
        let Some(index) = self.index else {
            return Ok(None);
        };
        Ok(self.movable_at(index)?.then_some(index))
    }

    pub(super) fn movable_at(&self, index: usize) -> io::Result<bool> {
        let node = &self.outline.nodes[index];
        if index == 0
            || node.range.is_empty()
            || self
                .disabled_actions
                .get(&node.path)
                .is_some_and(|keys| keys.contains("move-node"))
            || !self
                .tags
                .lookup(&self.file, self.tag_outline())
                .action_declarations(node, &self.bytes, &self.definitions)?
                .iter()
                .any(|grant| grant.verb == ActionVerb::MoveNode)
        {
            return Ok(false);
        }
        Ok(true)
    }

    fn movable_siblings(&self) -> io::Result<Option<(usize, Vec<usize>)>> {
        let Some(index) = self.movable_node()? else {
            return Ok(None);
        };
        let node = &self.outline.nodes[index];
        let parent = outline::parent_path(&node.path);
        let siblings = self
            .outline
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (outline::parent_path(&n.path) == parent).then_some(i))
            .collect::<Vec<_>>();
        Ok(siblings
            .iter()
            .position(|&i| i == index)
            .map(|pos| (pos, siblings)))
    }

    pub(super) fn sibling_placements(
        &mut self,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<SiblingPlacement>> {
        let Some((from, siblings)) = self.movable_siblings()? else {
            return Ok(Vec::new());
        };
        if siblings.len() < 2 {
            return Ok(Vec::new());
        }
        let Some(independent) = self
            .plugin
            .independent_siblings(&self.bytes, &siblings)
            .map_err(io::Error::other)?
        else {
            return Ok(Vec::new());
        };
        let mut moves = Vec::new();
        let mut previous = None;
        for (anchor, &index) in siblings.iter().enumerate() {
            if anchor == from || self.outline.nodes[index].range.is_empty() {
                continue;
            }
            for direction in [MoveDirection::Before, MoveDirection::After] {
                if !active() {
                    return Err(io::Error::other("Action discovery cancelled"));
                }
                if independent
                    || self
                        .placement(&siblings, from, anchor, direction, &mut previous)?
                        .is_some()
                {
                    moves.push(SiblingPlacement {
                        direction,
                        sibling: self.outline.nodes[index].path.clone(),
                    });
                }
            }
        }
        Ok(moves)
    }

    pub(super) fn prepare_move(
        &mut self,
        placement: &SiblingPlacement,
    ) -> io::Result<PreparedEdit> {
        let unavailable =
            || io::Error::other("The selected subtree cannot move to this sibling position.");
        let (from, siblings) = self.movable_siblings()?.ok_or_else(unavailable)?;
        let anchor = siblings
            .iter()
            .position(|&i| self.outline.nodes[i].path == placement.sibling)
            .filter(|&i| i != from && !self.outline.nodes[siblings[i]].range.is_empty())
            .ok_or_else(unavailable)?;
        let path = self.outline.nodes[siblings[from]].path.clone();
        self.edit_source().check_call(
            &path,
            "move-node",
            &[
                placement.direction.as_str().into(),
                placement.sibling.clone(),
            ],
            &|| true,
        )?;
        let mut edit = self
            .placement(&siblings, from, anchor, placement.direction, &mut None)?
            .ok_or_else(unavailable)?;
        self.check_prepared(&mut edit)?;
        Ok(edit)
    }

    fn placement(
        &mut self,
        siblings: &[usize],
        from: usize,
        anchor: usize,
        direction: MoveDirection,
        previous: &mut Option<(Vec<u8>, Option<Outline>)>,
    ) -> io::Result<Option<PreparedEdit>> {
        let to = match direction {
            MoveDirection::Before => anchor - usize::from(from < anchor),
            MoveDirection::After => anchor + usize::from(from > anchor),
        };
        // Include the anchor even when the requested placement is already satisfied.
        let start = from.min(anchor);
        let interval = &siblings[start..=from.max(anchor)];
        let from = from - start;
        let to = to - start;
        let Some(ranges) = self
            .plugin
            .sibling_payloads(&self.bytes, interval, from, to)
            .map_err(io::Error::other)?
        else {
            return Ok(None);
        };
        let Some(rotation) = Rotation::new(&self.bytes, &self.outline, interval, &ranges, from, to)
        else {
            return Err(io::Error::other(
                "The format supplied an invalid sibling payload.",
            ));
        };
        // Before one sibling and after its neighbor often produce the same candidate bytes.
        let after = if rotation.bytes == self.bytes {
            &self.outline
        } else {
            if previous
                .as_ref()
                .is_none_or(|(bytes, _)| *bytes != rotation.bytes)
            {
                let after = match self.plugin.outline(&self.file, &rotation.bytes) {
                    Ok(outline) => Some(outline),
                    Err(RuntimeError::Syntax { .. }) => None,
                    Err(error) => return Err(io::Error::other(error)),
                };
                *previous = Some((rotation.bytes.clone(), after));
            }
            let Some(after) = previous.as_ref().and_then(|(_, after)| after.as_ref()) else {
                return Ok(None);
            };
            after
        };
        let Some((path, remapped)) = rotation.correspondence(&self.outline, after, interval[from])
        else {
            return Ok(None);
        };
        Ok(Some(PreparedEdit {
            rewritten: None,
            creation_rules: None,
            stored: None,
            deleted: None,
            displaced: remapped.keys().cloned().collect(),
            remapped,
            bytes: rotation.bytes,
            path,
        }))
    }
}

struct Rotation {
    bytes: Vec<u8>,
    // The preceding node can include the first payload's leading indentation in its scanner span.
    preceding_indent_ends: (usize, usize),
    // Original node index and the original and new payload slots containing it.
    order: Vec<(usize, Option<usize>)>,
    slots: Vec<(usize, Range<usize>, Range<usize>)>,
}

pub(super) fn subtree_end(outline: &Outline, root: usize) -> usize {
    let path = &outline.nodes[root].path;
    root + 1
        + outline.nodes[root + 1..]
            .iter()
            .take_while(|node| {
                node.path
                    .strip_prefix(path)
                    .is_some_and(|suffix| suffix.starts_with('/'))
            })
            .count()
}

fn covers_node(bytes: &[u8], range: &Range<usize>, payload: &Range<usize>) -> bool {
    // A scanner may put a bullet's indentation in the preceding item's range.
    if payload.end > range.end
        || range.start >= payload.end
        || !bytes
            .get(payload.start..range.start)
            .is_some_and(|prefix| prefix.iter().all(|b| matches!(b, b' ' | b'\t')))
    {
        return false;
    }
    let Some(tail) = bytes.get(payload.end..range.end) else {
        return false;
    };
    // Markdown can include blank lines and the enclosing quote's next prefix in its scanner span.
    tail.is_empty()
        || tail
            .strip_prefix(b"\r\n")
            .or_else(|| tail.strip_prefix(b"\n"))
            .is_some_and(|rest| {
                rest.iter()
                    .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n' | b'>'))
            })
}

fn contains_child(source: &[u8], payload: &Range<usize>, child: &Range<usize>) -> bool {
    if child.start < payload.start {
        return false;
    }
    if child.end <= payload.end {
        return true;
    }
    // A child's scanner span can share the trailing blank lines excluded from the parent.
    covers_node(source, child, &(child.start..payload.end))
}

impl Rotation {
    fn new(
        source: &[u8],
        outline: &Outline,
        siblings: &[usize],
        payloads: &ardent_format::SiblingPayloads,
        from: usize,
        to: usize,
    ) -> Option<Self> {
        let ranges = &payloads.ranges;
        if ranges.len() != siblings.len()
            || ranges.is_empty()
            || from >= ranges.len()
            || to >= ranges.len()
        {
            return None;
        }
        let mut permutation: Vec<_> = (0..ranges.len()).collect();
        let mover = permutation.remove(from);
        permutation.insert(to, mover);
        let mut gaps = vec![Vec::new(); ranges.len() + 1];
        for (i, pair) in ranges.windows(2).enumerate() {
            gaps[i + 1] = source.get(pair[0].end..pair[1].start)?.to_vec();
        }
        if let Some(separator) = &payloads.separator {
            gaps::retain_intervening_source(&mut gaps, from, to, separator)?;
        }
        let mut bytes = source.get(..ranges[0].start)?.to_vec();
        let mut slots = Vec::with_capacity(ranges.len());
        let mut order: Vec<_> = (0..siblings[0]).map(|i| (i, None)).collect();
        for (at, &original) in permutation.iter().enumerate() {
            let payload = &ranges[original];
            let root = siblings[original];
            let end = subtree_end(outline, root);
            if !covers_node(source, &outline.nodes.get(root)?.range, payload)
                || outline.nodes[root + 1..end]
                    .iter()
                    .any(|child| !contains_child(source, payload, &child.range))
            {
                return None;
            }
            bytes.extend_from_slice(&gaps[at]);
            let start = bytes.len();
            bytes.extend_from_slice(source.get(payload.clone())?);
            slots.push((root, payload.clone(), start..bytes.len()));
            order.extend((root..end).map(|i| (i, Some(at))));
        }
        bytes.extend_from_slice(gaps.last()?);
        let end_before = ranges.last()?.end;
        bytes.extend_from_slice(source.get(end_before..)?);
        if bytes.len() > ardent_format::MAX_SOURCE_BYTES {
            return None;
        }
        order.extend(
            (subtree_end(outline, *siblings.last()?)..outline.nodes.len()).map(|i| (i, None)),
        );
        let start = ranges[0].start;
        let end_of_indent = |source: &[u8]| {
            start
                + source[start..]
                    .iter()
                    .take_while(|b| matches!(b, b' ' | b'\t'))
                    .count()
        };
        let preceding_indent_ends = (end_of_indent(source), end_of_indent(&bytes));
        Some(Self {
            bytes,
            preceding_indent_ends,
            order,
            slots,
        })
    }

    fn correspondence(
        &self,
        before: &Outline,
        after: &Outline,
        moved: usize,
    ) -> Option<(String, BTreeMap<String, String>)> {
        if before.nodes.len() != after.nodes.len() || self.order.len() != after.nodes.len() {
            return None;
        }
        let mut parents = HashMap::new();
        let mut changes = BTreeMap::new();
        let mut result = None;
        for (&(index, slot), new) in self.order.iter().zip(&after.nodes) {
            let old = &before.nodes[index];
            let parent = match outline::parent_path(&old.path) {
                Some(path) => Some(*parents.get(path)?),
                None => None,
            };
            if old.name() != new.name()
                || old.kind != new.kind
                || old.type_tag != new.type_tag
                || outline::parent_path(&new.path) != parent
                || !self.matches_range(index, old, new, slot)
            {
                return None;
            }
            if index == moved {
                result = Some(new.path.clone());
            }
            if old.path != new.path {
                changes.insert(old.path.clone(), new.path.clone());
            }
            parents.insert(old.path.as_str(), new.path.as_str());
        }
        Some((result?, changes))
    }

    fn matches_range(&self, index: usize, old: &Node, new: &Node, slot: Option<usize>) -> bool {
        let Some(slot) = slot else {
            return old.range == new.range
                || (old.range.start == new.range.start
                    && (old.range.end, new.range.end) == self.preceding_indent_ends);
        };
        let (root, from, to) = &self.slots[slot];
        let covered = if index == *root {
            covers_node(&self.bytes, &new.range, to)
        } else {
            contains_child(&self.bytes, to, &new.range)
        };
        if index == *root {
            return covered;
        }
        if !covered {
            return false;
        }
        let relative = |node: &Range<usize>, payload: &Range<usize>| {
            let offset = |p: usize| p.clamp(payload.start, payload.end) - payload.start;
            offset(node.start)..offset(node.end)
        };
        relative(&old.range, from) == relative(&new.range, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::outline::ScannedNode;

    fn payloads(ranges: &[Range<usize>]) -> ardent_format::SiblingPayloads {
        ardent_format::SiblingPayloads {
            ranges: ranges.to_vec(),
            separator: None,
        }
    }

    fn item(range: Range<usize>, children: Vec<ScannedNode>) -> ScannedNode {
        ScannedNode {
            kind: "item".into(),
            label: "item".into(),
            range,
            children,
            declared_name: false,
            label_ranges: vec![],
        }
    }

    #[test]
    fn verifies_descendants_even_when_displaced_items_share_the_same_label() -> io::Result<()> {
        let old = Outline::build(
            "demo",
            "doc",
            b"AA,BBBB",
            &[item(0..2, vec![item(1..2, vec![])]), item(3..7, vec![])],
        );
        let rotation = Rotation::new(b"AA,BBBB", &old, &[1, 3], &payloads(&[0..2, 3..7]), 1, 0)
            .ok_or_else(|| io::Error::other("expected rotation"))?;
        assert_eq!(rotation.bytes, b"BBBB,AA");
        let new = |nodes: &[ScannedNode]| Outline::build("demo", "doc", &rotation.bytes, nodes);
        let valid = new(&[item(0..4, vec![]), item(5..7, vec![item(6..7, vec![])])]);
        let (moved, paths) = rotation
            .correspondence(&old, &valid, 3)
            .ok_or_else(|| io::Error::other("expected permutation"))?;
        assert_eq!(moved, "doc#item.1");
        assert_eq!(
            paths.get("doc#item.1/item.1").map(String::as_str),
            Some("doc#item.2/item.1")
        );
        for invalid in [
            new(&[item(0..4, vec![item(2..3, vec![])]), item(5..7, vec![])]),
            new(&[item(0..4, vec![]), item(5..7, vec![item(5..6, vec![])])]),
            new(&[item(0..4, vec![]), item(5..7, vec![])]),
        ] {
            assert!(rotation.correspondence(&old, &invalid, 3).is_none());
        }
        Ok(())
    }

    #[test]
    fn preceding_node_can_claim_only_the_following_indent() -> io::Result<()> {
        let source = b"x\nA\n B\n";
        let old = Outline::build(
            "demo",
            "doc",
            source,
            &[item(0..2, vec![]), item(2..5, vec![]), item(5..7, vec![])],
        );
        let rotation = Rotation::new(source, &old, &[2, 3], &payloads(&[2..3, 4..6]), 1, 0)
            .ok_or_else(|| io::Error::other("expected rotation"))?;
        assert_eq!(rotation.bytes, b"x\n B\nA\n");
        for (end, valid) in [(3, true), (4, false)] {
            let new = Outline::build(
                "demo",
                "doc",
                &rotation.bytes,
                &[item(0..end, vec![]), item(3..5, vec![]), item(5..7, vec![])],
            );
            assert_eq!(rotation.correspondence(&old, &new, 3).is_some(), valid);
        }
        Ok(())
    }

    #[test]
    fn rejects_a_payload_that_leaves_an_empty_quote_child_behind() {
        let bytes = b"# A\n\n>\n\n# B\n\n>  \n";
        let outline = Outline::build(
            "demo",
            "doc",
            bytes,
            &[
                item(0..8, vec![item(5..7, vec![])]),
                item(8..17, vec![item(13..17, vec![])]),
            ],
        );
        assert!(Rotation::new(bytes, &outline, &[1, 3], &payloads(&[0..3, 8..11]), 1, 0).is_none());
    }

    #[test]
    fn payloads_can_drop_a_container_line_ending_but_not_part_of_the_node() {
        let source = b"x >,\r\n> \r\n";
        assert!(covers_node(source, &(0..source.len()), &(0..4)));
        for shortened in [0..0, 0..1, 0..2, 0..3, 1..4, 0..20] {
            assert!(!covers_node(source, &(0..source.len()), &shortened));
        }
    }
}
