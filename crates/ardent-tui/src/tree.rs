//! Keyboard navigation over the nodes of one outline in document order.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;

use crate::keymap::Action;
use ardent_core::actions::MoveDirection;
use ardent_core::outline::{self, Outline};

struct Row {
    node: usize,
    depth: usize,
    parent: Option<usize>,
    /// Exclusive end of the subtree in document order. A closed branch skips straight to this index.
    end: usize,
    shown: bool,
    expanded: bool,
    properties_open: bool,
}

pub(crate) struct OpenRows(HashMap<String, (bool, bool)>);

impl OpenRows {
    pub(crate) fn remap(self, paths: &BTreeMap<String, String>) -> Self {
        Self(
            self.0
                .into_iter()
                .map(|(path, state)| (outline::remap_path(paths, &path).unwrap_or(path), state))
                .collect(),
        )
    }

    pub(crate) fn apply(&self, tree: &mut Tree, outline: &Outline) {
        for row in &mut tree.rows {
            let node = &outline.nodes[row.node];
            (row.expanded, row.properties_open) =
                self.0.get(&node.path).copied().unwrap_or_default();
        }
    }
}

pub(crate) struct Tree {
    rows: Vec<Row>,
    first_row: usize,
    projection: Option<Projection>,
    pub(crate) selected: usize,
    revealed_parent: Option<usize>,
}

struct Projection {
    row_by_node: HashMap<usize, usize>,
    source_ends: Vec<usize>,
}

impl Tree {
    /// Index the parent links in node paths. A parent and child can cover the same source range.
    pub(crate) fn new(outline: &Outline, hidden_empty_nodes: &BTreeSet<usize>) -> io::Result<Self> {
        let order = outline
            .nodes
            .iter()
            .enumerate()
            .map(|(index, node)| (index, outline::parent_path(&node.path)));
        Self::from_order(outline, hidden_empty_nodes, order, 0)
    }

    /// Each section starts with a folded heading. Lengths include the heading itself.
    pub(super) fn sections(lengths: impl Iterator<Item = usize>) -> Option<Self> {
        let mut rows = Vec::new();
        for len in lengths {
            let start = rows.len();
            for node in start..start + len {
                let heading = node == start;
                rows.push(Row {
                    node,
                    depth: usize::from(!heading),
                    parent: (!heading).then_some(start),
                    end: if heading { start + len } else { node + 1 },
                    shown: true,
                    expanded: false,
                    properties_open: false,
                });
            }
        }
        (!rows.is_empty()).then_some(Self {
            rows,
            first_row: 0,
            projection: None,
            selected: 0,
            revealed_parent: None,
        })
    }

    /// Build a navigation tree in provider order, retaining the file's own child relationships for inspection.
    pub(super) fn grouped<'a>(
        &self,
        outline: &'a Outline,
        hidden: &BTreeSet<usize>,
        order: impl ExactSizeIterator<Item = (usize, Option<&'a str>)>,
    ) -> io::Result<Self> {
        let mut tree = Self::from_order(outline, hidden, order, 1)?;
        tree.projection = Some(Projection {
            row_by_node: tree
                .rows
                .iter()
                .enumerate()
                .map(|(index, row)| (row.node, index))
                .collect(),
            source_ends: self.rows.iter().map(|row| row.end).collect(),
        });
        Ok(tree)
    }

    fn from_order<'a>(
        outline: &Outline,
        hidden: &BTreeSet<usize>,
        order: impl ExactSizeIterator<Item = (usize, Option<&'a str>)>,
        first_row: usize,
    ) -> io::Result<Self> {
        let invalid =
            || io::Error::new(io::ErrorKind::InvalidData, "invalid node path in structure");
        let count = order.len();
        if first_row >= count {
            return Err(invalid());
        }
        let mut rows: Vec<Row> = Vec::with_capacity(count);
        let mut ancestors: Vec<usize> = Vec::new();
        for (index, (node, parent_path)) in order.enumerate() {
            while let Some(&ancestor) = ancestors.last() {
                if Some(outline.nodes[rows[ancestor].node].path.as_str()) == parent_path {
                    break;
                }
                rows[ancestor].end = index;
                ancestors.pop();
            }
            let parent = ancestors.last().copied();
            if (index == 0) != parent.is_none() || parent.is_some() != parent_path.is_some() {
                return Err(invalid());
            }
            rows.push(Row {
                node,
                parent,
                depth: ancestors.len(),
                end: count,
                shown: index == 0 || !hidden.contains(&node),
                expanded: index == 0,
                properties_open: false,
            });
            ancestors.push(index);
        }
        // An empty parent still leads to any visible descendant.
        for index in (1..rows.len()).rev() {
            if rows[index].shown
                && let Some(parent) = rows[index].parent
            {
                rows[parent].shown = true;
            }
        }
        Ok(Self {
            selected: rows[first_row].node,
            rows,
            first_row,
            projection: None,
            revealed_parent: None,
        })
    }

    fn row_for(&self, node: usize) -> Option<usize> {
        match &self.projection {
            Some(projection) => projection.row_by_node.get(&node).copied(),
            None => (node < self.rows.len()).then_some(node),
        }
    }

    fn row_for_path(&self, outline: &Outline, path: &str) -> Option<usize> {
        outline
            .nodes
            .iter()
            .position(|node| node.path == path)
            .and_then(|node| self.row_for(node))
    }

    fn shown(&self, index: usize) -> bool {
        let row = &self.rows[index];
        row.shown
            || self
                .revealed_parent
                .is_some_and(|parent| (index..row.end).contains(&parent))
    }

    fn shown_from(&self, mut index: usize, end: usize) -> Option<usize> {
        while index < end {
            if self.shown(index) {
                return Some(index);
            }
            index = self.rows[index].end;
        }
        None
    }

    /// All direct children in outline order, including ones hidden in the tree.
    pub(crate) fn direct_children(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        let end = self.subtree_end(index);
        std::iter::successors((index + 1 < end).then_some(index + 1), move |&child| {
            let next = self.subtree_end(child);
            (next < end).then_some(next)
        })
    }

    pub(crate) fn adjacent_sibling(&self, direction: MoveDirection) -> Option<usize> {
        let current = self.row_for(self.selected)?;
        let row = &self.rows[current];
        let parent = row.parent?;
        let sibling = match direction {
            MoveDirection::Before => (parent + 1..current)
                .rev()
                .find(|&index| self.rows[index].parent == Some(parent)),
            MoveDirection::After => (row.end < self.rows[parent].end).then_some(row.end),
        }?;
        Some(self.rows[sibling].node)
    }

    fn first_child(&self, index: usize) -> Option<usize> {
        self.shown_from(index + 1, self.rows[index].end)
    }

    fn next_sibling(&self, index: usize) -> Option<usize> {
        let row = &self.rows[index];
        self.shown_from(
            row.end,
            row.parent.map_or(self.rows.len(), |i| self.rows[i].end),
        )
    }

    /// Walk from the row to its displayed root, including a draft appended to a tag group.
    pub(crate) fn siblings(
        &self,
        index: usize,
        draft_parent: Option<usize>,
    ) -> impl Iterator<Item = bool> + '_ {
        let mut current = self.row_for(index);
        std::iter::from_fn(move || {
            let i = current?;
            let row = &self.rows[i];
            if row.depth <= self.first_row {
                return None;
            }
            let parent = row.parent?;
            current = Some(parent);
            Some(self.next_sibling(i).is_some() || Some(self.rows[parent].node) == draft_parent)
        })
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = usize> + '_ {
        self.visible_rows().map(|index| self.rows[index].node)
    }

    fn visible_rows(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(self.first_row), |&i| {
            let row = &self.rows[i];
            let next = if row.expanded { i + 1 } else { row.end };
            self.shown_from(next, self.rows.len())
        })
    }

    pub(crate) fn properties_open(&self, index: usize) -> bool {
        self.row_for(index)
            .is_some_and(|row| self.rows[row].properties_open)
    }

    pub(crate) fn subtree_end(&self, index: usize) -> usize {
        match &self.projection {
            Some(projection) => projection
                .source_ends
                .get(index)
                .copied()
                .unwrap_or(index + 1),
            None => self.rows[index].end,
        }
    }

    pub(crate) fn has_visible_child(&self, index: usize) -> bool {
        let Some(index) = self.row_for(index) else {
            return false;
        };
        let row = &self.rows[index];
        row.expanded && self.first_child(index).is_some()
    }

    pub(crate) fn row_prefix(&self, index: usize) -> (usize, char) {
        let Some(index) = self.row_for(index) else {
            return (0, ' ');
        };
        let row = &self.rows[index];
        let marker = if self.first_child(index).is_none() {
            ' '
        } else if row.expanded {
            '-'
        } else {
            '+'
        };
        (row.depth.saturating_sub(self.first_row), marker)
    }

    pub(crate) fn navigate(&mut self, action: Action) {
        let Some(i) = self.row_for(self.selected) else {
            return;
        };
        let row = &self.rows[i];
        let child = self.first_child(i);
        let branch = child.is_some();
        let next = match action {
            Action::ToggleProperties => {
                self.rows[i].properties_open = !row.properties_open;
                None
            }
            Action::Right | Action::Unfold if branch && !row.expanded => {
                self.rows[i].expanded = true;
                None
            }
            Action::Right if branch => child,
            Action::Left | Action::Fold if branch && row.expanded => {
                self.rows[i].expanded = false;
                None
            }
            Action::Left | Action::Parent => row.parent.filter(|parent| *parent >= self.first_row),
            Action::FirstChild if branch => {
                self.rows[i].expanded = true;
                child
            }
            Action::ToggleBranch if branch => {
                self.rows[i].expanded = !row.expanded;
                None
            }
            Action::CollapseAll => {
                for row in &mut self.rows {
                    row.expanded = false;
                }
                Some(self.first_row)
            }
            Action::Next => self.visible_rows().find(|&j| j > i),
            Action::Previous => self.visible_rows().take_while(|&j| j < i).last(),
            Action::NextSibling => self.next_sibling(i),
            Action::PreviousSibling => (0..i)
                .rev()
                .find(|&j| self.shown(j) && self.rows[j].parent == row.parent),
            _ => None,
        };
        if let Some(next) = next {
            self.select(next);
        }
    }

    /// Keep a concrete action target selectable without changing its saved visibility preference.
    pub(crate) fn show_hidden_target(&mut self, outline: &Outline, path: &str) {
        let Some(index) = self.row_for_path(outline, path) else {
            return;
        };
        self.revealed_parent = (!self.rows[index].shown).then_some(index);
    }

    pub(crate) fn reveal(&mut self, outline: &Outline, path: &str) -> bool {
        let Some(index) = self.row_for_path(outline, path) else {
            return false;
        };
        let selected = self.select(index);
        self.expand_ancestors(selected);
        true
    }

    fn expand_ancestors(&mut self, row: usize) {
        let mut parent = self.rows[row].parent;
        while let Some(index) = parent {
            self.rows[index].expanded = true;
            parent = self.rows[index].parent;
        }
    }

    fn select(&mut self, mut index: usize) -> usize {
        if self.revealed_parent != Some(index) {
            self.revealed_parent = None;
            while !self.rows[index].shown {
                index = self.rows[index].parent.unwrap_or(0);
            }
        }
        let row = index.max(self.first_row);
        self.selected = self.rows[row].node;
        row
    }

    pub(crate) fn open_rows(&self, outline: &Outline) -> OpenRows {
        OpenRows(
            self.rows
                .iter()
                .filter(|row| row.expanded || row.properties_open)
                .map(|row| {
                    (
                        outline.nodes[row.node].path.clone(),
                        (row.expanded, row.properties_open),
                    )
                })
                .collect(),
        )
    }

    /// Carry expansion and selection across a sync by node path. Row indices belong to one outline.
    pub(crate) fn restore(&mut self, outline: &Outline, old: &Tree, previous: &Outline) {
        old.open_rows(previous).apply(self, outline);
        let selected = &previous.nodes[old.selected].path;
        let row = self
            .row_for_path(outline, selected)
            .unwrap_or(self.first_row);
        if old.revealed_parent.is_some() && old.revealed_parent == old.row_for(old.selected) {
            self.show_hidden_target(outline, selected);
        }
        let selected = self.select(row);
        if self.projection.is_some() {
            self.expand_ancestors(selected);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::outline::Node;

    fn outline(paths: &[&str]) -> Outline {
        Outline {
            nodes: paths
                .iter()
                .map(|s| Node {
                    path: s.to_string(),
                    label: String::new(),
                    kind: "test".into(),
                    named_sibling: None,
                    type_tag: "test.test".into(),
                    range: 0..5,
                    fingerprint: String::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn deletion_reveals_its_empty_parent_while_selected() -> io::Result<()> {
        let paths = ["a.rs", "a.rs#fn f", "a.rs#fn f/params", "a.rs#fn f/body"];
        let outline = outline(&paths);
        let hidden = BTreeSet::from([2]);
        let mut tree = Tree::new(&outline, &hidden)?;
        assert!(tree.reveal(&outline, paths[2]));
        assert_eq!(tree.selected, 1);
        tree.show_hidden_target(&outline, paths[2]);
        assert!(tree.reveal(&outline, paths[2]));
        assert_eq!(tree.selected, 2);
        assert!(tree.visible().any(|i| i == 2));
        let mut refreshed = Tree::new(&outline, &hidden)?;
        refreshed.restore(&outline, &tree, &outline);
        assert_eq!(refreshed.selected, 2);
        refreshed.navigate(Action::NextSibling);
        assert_eq!(refreshed.selected, 3);
        assert!(!refreshed.visible().any(|i| i == 2));
        refreshed.navigate(Action::Previous);
        assert_eq!(refreshed.selected, 1);
        let mut reopened = Tree::new(&outline, &hidden)?;
        reopened.restore(&outline, &refreshed, &outline);
        assert!(!reopened.visible().any(|i| i == 2));
        Ok(())
    }

    #[test]
    fn leaving_the_deletion_parent_hides_its_temporary_ancestors() -> io::Result<()> {
        let paths = [
            "a",
            "a#scope",
            "a#scope/group",
            "a#scope/group/item",
            "a#peer",
        ];
        let outline = outline(&paths);
        let mut tree = Tree::new(&outline, &BTreeSet::from([2, 3]))?;
        let reveal_item = |tree: &mut Tree| {
            tree.show_hidden_target(&outline, paths[3]);
            assert!(tree.reveal(&outline, paths[3]));
            assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
        };
        reveal_item(&mut tree);
        tree.navigate(Action::Parent);
        assert_eq!(tree.selected, 1);
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 4]);
        reveal_item(&mut tree);
        assert!(tree.reveal(&outline, paths[4]));
        assert_eq!(tree.selected, 4);
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 4]);
        Ok(())
    }

    #[test]
    fn hidden_rows_preserve_indices_and_ancestors_across_navigation_and_refresh() -> io::Result<()>
    {
        use Action::*;
        let outline = outline(&[
            "a.rs",
            "a.rs#fn a",
            "a.rs#fn a/generic-params",
            "a.rs#fn a/params",
            "a.rs#fn a/review",
            "a.rs#fn a/where",
            "a.rs#fn a/body",
            "a.rs#fn a/body/review",
            "a.rs#fn b",
            "a.rs#fn b/body",
        ]);
        let mut hidden = BTreeSet::from([2, 3, 5, 6, 9]);
        let mut tree = Tree::new(&outline, &hidden)?;
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 8]);
        assert_eq!(tree.row_prefix(8), (1, ' '));
        for (action, selected) in [
            (FirstChild, 1),
            (Right, 1),
            (Right, 4),
            (NextSibling, 6),
            (PreviousSibling, 4),
            (PreviousSibling, 4),
            (Previous, 1),
            (FirstChild, 4),
            (Next, 6),
            (FirstChild, 7),
            (Next, 8),
            (Previous, 7),
        ] {
            tree.navigate(action);
            assert_eq!(tree.selected, selected, "{action:?}");
        }
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 4, 6, 7, 8]);
        assert_eq!(tree.siblings(4, None).collect::<Vec<_>>(), [true, true]);
        hidden.insert(7);
        let mut refreshed = Tree::new(&outline, &hidden)?;
        refreshed.restore(&outline, &tree, &outline);
        assert_eq!(refreshed.selected, 1);
        assert_eq!(refreshed.visible().collect::<Vec<_>>(), [0, 1, 4, 8]);
        assert_eq!(
            refreshed.siblings(4, None).collect::<Vec<_>>(),
            [false, true]
        );
        hidden.remove(&7);
        let mut restored = Tree::new(&outline, &hidden)?;
        restored.restore(&outline, &refreshed, &outline);
        assert_eq!(restored.visible().collect::<Vec<_>>(), [0, 1, 4, 6, 7, 8]);
        Ok(())
    }

    #[test]
    fn nested_navigation_uses_paths_even_for_equal_ranges() -> io::Result<()> {
        use Action::*;
        let names = [
            r"docs/C\#.md",
            r"docs/C\#.md#a\/b",
            r"docs/C\#.md#a\/b/x.1",
            r"docs/C\#.md#a\/b/x.2",
            r"docs/C\#.md#last",
        ];
        let outline = outline(&names);
        let mut tree = Tree::new(&outline, &BTreeSet::new())?;
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 4]);
        for (key, expected) in [
            (Previous, 0),
            (Right, 1),
            (Right, 1),
            (Right, 2),
            (NextSibling, 3),
            (NextSibling, 3),
            (Left, 1),
            (NextSibling, 4),
            (PreviousSibling, 1),
            (Left, 1),
            (Next, 4),
            (Next, 4),
            (Previous, 1),
            (Left, 0),
        ] {
            tree.navigate(key);
            assert_eq!(tree.selected, expected, "{key:?}");
        }
        for (action, expected) in [
            (CollapseAll, 0),
            (FirstChild, 1),
            (FirstChild, 2),
            (Parent, 1),
            (ToggleBranch, 1),
            (NextSibling, 4),
            (CollapseAll, 0),
            (ToggleBranch, 0),
        ] {
            tree.navigate(action);
            assert_eq!(tree.selected, expected);
        }
        assert_eq!(tree.visible().collect::<Vec<_>>(), [0, 1, 4]);
        for (action, selected) in [
            (Next, 1),
            (Unfold, 1),
            (Unfold, 1),
            (Next, 2),
            (Fold, 2),
            (Unfold, 2),
            (Next, 3),
            (Next, 4),
            (Previous, 3),
            (Previous, 2),
            (Previous, 1),
            (Fold, 1),
            (Fold, 1),
            (Next, 4),
        ] {
            tree.navigate(action);
            assert_eq!(tree.selected, selected, "{action:?}");
        }
        Ok(())
    }
}
