use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::ops::Range;

use ardent_core::outline::{self, Node, Outline};

fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum StructureChange<'a> {
    Name(&'a BTreeMap<String, String>),
    Contents(&'a [u8]),
}

pub(super) fn rename_paths(
    before: &Outline,
    after: &Outline,
    index: usize,
) -> BTreeMap<String, String> {
    let original = &before.nodes[index];
    let parent = outline::parent_path(&original.path);
    before
        .nodes
        .iter()
        .zip(&after.nodes)
        .filter(|(old, new)| {
            old.path != new.path
                && (old.path == original.path
                    || (old.name() == original.name()
                        && old.name() != old.label
                        && new.name() == old.name()
                        && old.fingerprint == new.fingerprint
                        && outline::parent_path(&old.path) == parent
                        && outline::parent_path(&new.path) == parent))
        })
        .map(|(old, new)| (old.path.clone(), new.path.clone()))
        .collect()
}

pub(super) fn verify_structure(
    before: &Outline,
    index: usize,
    removed: Range<usize>,
    after: &Outline,
    added: Range<usize>,
    change: StructureChange<'_>,
) -> io::Result<BTreeSet<String>> {
    let bad = || io::Error::other("node edit changed another outline node or lost its target");
    let original = &before.nodes[index];
    let target = after.nodes.get(index).ok_or_else(bad)?;
    let expected_end = original.range.end - removed.len() + added.len();
    // A block value can gain or lose ownership of the unchanged separator after its editable text.
    let separator_changed = if let StructureChange::Contents(bytes) = change {
        let suffix = bytes.get(added.end..).ok_or_else(bad)?;
        let separator = match suffix {
            [b'\r', b'\n', ..] => 2,
            [b'\r' | b'\n', ..] => 1,
            _ => 0,
        };
        expected_end != target.range.end
            && expected_end.min(target.range.end) == added.end
            && expected_end.max(target.range.end) == added.end + separator
    } else {
        false
    };
    if original.kind != target.kind
        || original.type_tag != target.type_tag
        || original.range.start != target.range.start
        || (expected_end != target.range.end && !separator_changed)
        || outline::parent_path(&original.path) != outline::parent_path(&target.path)
        || (matches!(change, StructureChange::Contents(_)) && original.path != target.path)
        || (matches!(change, StructureChange::Name(_))
            && original.fingerprint != target.fingerprint)
    {
        return Err(bad());
    }

    let ancestors: BTreeSet<_> =
        std::iter::successors(Some(original.path.as_str()), |p| outline::parent_path(p)).collect();
    let old_prefix = format!("{}/", original.path);
    let new_prefix = format!("{}/", target.path);
    // Each surviving descendant of a renamed node must keep its relative path.
    // A contents edit can replace any descendants wholly inside its advertised text.
    let outside =
        |node: &Node, prefix: &str, span: &Range<usize>, displaced: &mut BTreeSet<String>| {
            if matches!(change, StructureChange::Contents(_))
                && node.path.starts_with(prefix)
                && contains(span, &node.range)
            {
                displaced.insert(node.path.clone());
                return false;
            }
            true
        };
    let mut removed_paths = BTreeSet::new();
    let mut added_paths = BTreeSet::new();
    let mut previous = before
        .nodes
        .iter()
        .filter(|n| outside(n, &old_prefix, &removed, &mut removed_paths));
    let mut current = after
        .nodes
        .iter()
        .filter(|n| outside(n, &new_prefix, &added, &mut added_paths));
    loop {
        match (previous.next(), current.next()) {
            (None, None) => {
                removed_paths.append(&mut added_paths);
                return Ok(removed_paths);
            }
            (Some(old), Some(new)) => {
                let same_path = match change {
                    StructureChange::Name(paths) if old.path != new.path => {
                        outline::remap_path(paths, &old.path).as_ref() == Some(&new.path)
                    }
                    _ => old.path == new.path,
                };
                let mut expected = shifted_range(
                    &old.range,
                    ancestors.contains(old.path.as_str()),
                    &removed,
                    added.len(),
                )
                .ok_or_else(bad)?;
                if separator_changed
                    && ancestors.contains(old.path.as_str())
                    && old.range.end == original.range.end
                {
                    expected.end = target.range.end;
                }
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
