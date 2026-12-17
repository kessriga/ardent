//! Directory navigation for the project's tracked source files.

use std::collections::{HashMap, HashSet};

use crate::keymap::Action;

#[derive(Clone)]
pub(super) struct Entry {
    /// Full project-relative path. Files with the same name in different directories stay distinct.
    pub(super) path: String,
    pub(super) depth: usize,
    pub(super) directory: bool,
}

/// The explorer cursor and expanded directories belong to the sidebar, independently of the open file.
#[derive(Clone, Default)]
pub(super) struct Explorer {
    children: HashMap<String, Vec<Entry>>,
    expanded: HashSet<String>,
    rows: Vec<Entry>,
    selected: usize,
}

impl Explorer {
    pub(super) fn new(files: &[(String, Option<String>)]) -> Self {
        let mut explorer = Self::default();
        explorer.refresh(files);
        explorer
    }

    pub(super) fn rows(&self) -> &[Entry] {
        &self.rows
    }

    /// Walk from the entry towards the root. Folding hides whole sibling groups at once.
    pub(super) fn siblings<'a>(&'a self, mut path: &'a str) -> impl Iterator<Item = bool> + 'a {
        std::iter::from_fn(move || {
            let (parent, _) = path.rsplit_once('/')?;
            let last = self.children.get(parent)?.last()?;
            let more = last.path != path;
            path = parent;
            Some(more)
        })
    }

    pub(super) fn selected(&self) -> usize {
        self.selected
    }

    pub(super) fn selected_entry(&self) -> Option<&Entry> {
        self.rows.get(self.selected)
    }

    pub(super) fn reveal(&mut self, file: &str) {
        self.expanded
            .extend(file.match_indices('/').map(|(i, _)| file[..i].to_owned()));
        self.rows = self.visible_children("");
        if let Some(row) = self.rows.iter().position(|entry| entry.path == file) {
            self.selected = row;
        }
    }

    pub(super) fn is_expanded(&self, directory: &str) -> bool {
        self.expanded.contains(directory)
    }

    /// Preserve the selected path across a sync. If it disappeared, prefer a surviving ancestor.
    pub(super) fn refresh(&mut self, files: &[(String, Option<String>)]) {
        let previous = self.selected_entry().map(|entry| entry.path.clone());
        self.children.clear();
        for (path, _) in files {
            self.insert_file(path);
        }
        for siblings in self.children.values_mut() {
            siblings.sort_unstable_by(|a, b| {
                b.directory
                    .cmp(&a.directory)
                    .then_with(|| a.path.cmp(&b.path))
            });
        }
        self.expanded
            .retain(|path| self.children.contains_key(path));
        self.rows = self.visible_children("");
        self.selected = previous
            .and_then(|path| {
                self.rows.iter().rposition(|entry| {
                    entry.path == path
                        || path
                            .strip_prefix(&entry.path)
                            .is_some_and(|rest| rest.starts_with('/'))
                })
            })
            .unwrap_or_else(|| self.selected.min(self.rows.len().saturating_sub(1)));
    }

    fn insert_file(&mut self, mut path: &str) {
        let mut depth = path.bytes().filter(|&byte| byte == b'/').count();
        let mut directory = false;
        loop {
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let entry = Entry {
                path: path.to_owned(),
                depth,
                directory,
            };
            // A known parent already has an entry in its own parent directory.
            if let Some(siblings) = self.children.get_mut(parent) {
                siblings.push(entry);
                break;
            }
            self.children.insert(parent.to_owned(), vec![entry]);
            if parent.is_empty() {
                break;
            }
            path = parent;
            depth -= 1;
            directory = true;
        }
    }

    fn visible_children(&self, directory: &str) -> Vec<Entry> {
        let mut rows = Vec::new();
        let mut pending: Vec<_> = self
            .children
            .get(directory)
            .into_iter()
            .flatten()
            .rev()
            .collect();
        while let Some(entry) = pending.pop() {
            rows.push(entry.clone());
            if entry.directory
                && self.is_expanded(&entry.path)
                && let Some(children) = self.children.get(&entry.path)
            {
                pending.extend(children.iter().rev());
            }
        }
        rows
    }

    pub(super) fn navigate(&mut self, action: Action) {
        let Some(entry) = self.selected_entry() else {
            return;
        };
        let expanded = entry.directory && self.is_expanded(&entry.path);
        match action {
            Action::Previous => self.selected = self.selected.saturating_sub(1),
            Action::Next => self.selected = (self.selected + 1).min(self.rows.len() - 1),
            Action::Left | Action::Fold | Action::Open | Action::ToggleBranch if expanded => {
                let depth = entry.depth;
                let path = entry.path.clone();
                self.expanded.remove(&path);
                let start = self.selected + 1;
                let count = self.rows[start..]
                    .iter()
                    .take_while(|row| row.depth > depth)
                    .count();
                self.rows.drain(start..start + count);
            }
            Action::Right | Action::Unfold | Action::Open | Action::ToggleBranch
                if entry.directory && !expanded =>
            {
                let children = self.visible_children(&entry.path);
                let path = entry.path.clone();
                self.expanded.insert(path);
                let start = self.selected + 1;
                self.rows.splice(start..start, children);
            }
            Action::Right if expanded => self.selected += 1,
            Action::Left => {
                if let Some(parent) = self.rows[..self.selected]
                    .iter()
                    .rposition(|row| row.depth < entry.depth)
                {
                    self.selected = parent;
                }
            }
            Action::CollapseAll => {
                let root = entry
                    .path
                    .split('/')
                    .next()
                    .unwrap_or(&entry.path)
                    .to_owned();
                self.expanded.clear();
                self.rows = self.visible_children("");
                self.selected = self
                    .rows
                    .iter()
                    .position(|entry| entry.path == root)
                    .unwrap_or(0);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(paths: &[&str]) -> Vec<(String, Option<String>)> {
        paths
            .iter()
            .map(|path| ((*path).to_owned(), None))
            .collect()
    }

    fn paths(explorer: &Explorer) -> Vec<&str> {
        explorer
            .rows()
            .iter()
            .map(|entry| entry.path.as_str())
            .collect()
    }

    #[test]
    fn directories_start_closed_and_collapse_all_also_folds_hidden_descendants() {
        let mut explorer = Explorer::new(&files(&["docs/sub/file.md", "docs/file.md", "aa.md"]));
        assert_eq!(paths(&explorer), ["docs", "aa.md"]);
        for action in [
            Action::ToggleBranch,
            Action::Next,
            Action::ToggleBranch,
            Action::Next,
        ] {
            explorer.navigate(action);
        }
        assert_eq!(
            explorer.selected_entry().map(|e| e.path.as_str()),
            Some("docs/sub/file.md")
        );
        explorer.navigate(Action::CollapseAll);
        assert_eq!(
            explorer.selected_entry().map(|e| e.path.as_str()),
            Some("docs")
        );
        explorer.navigate(Action::ToggleBranch);
        assert_eq!(
            paths(&explorer),
            ["docs", "docs/sub", "docs/file.md", "aa.md"]
        );
    }

    #[test]
    fn directional_folds_keep_selection_on_the_entry() {
        let mut explorer = Explorer::new(&files(&["docs/a.md", "last.md"]));
        for (action, path) in [
            (Action::Unfold, "docs"),
            (Action::Unfold, "docs"),
            (Action::Next, "docs/a.md"),
            (Action::Fold, "docs/a.md"),
            (Action::Unfold, "docs/a.md"),
            (Action::Previous, "docs"),
            (Action::Fold, "docs"),
            (Action::Fold, "docs"),
            (Action::Next, "last.md"),
        ] {
            explorer.navigate(action);
            assert_eq!(
                explorer.selected_entry().map(|e| e.path.as_str()),
                Some(path),
                "{action:?}"
            );
        }
    }

    #[test]
    fn sibling_guides_follow_directory_order_after_refresh() {
        let path = "src/sub/code.rs";
        let mut explorer = Explorer::new(&files(&["src/a.rs", path]));
        explorer.reveal(path);
        assert!(explorer.siblings(path).eq([false, true]));
        explorer.refresh(&files(&[path, "src/sub/test.rs"]));
        assert!(explorer.siblings(path).eq([true, false]));
        assert!(explorer.siblings("src").next().is_none());
    }

    #[test]
    fn sync_preserves_folds_and_selection_then_recovers_from_removal() {
        let mut explorer = Explorer::new(&files(&["src/α.md", "src/sub/code.rs", "top.md"]));
        explorer.navigate(Action::Right);
        explorer.navigate(Action::Next);
        explorer.navigate(Action::Next);
        explorer.refresh(&files(&[
            "aardvark/new.md",
            "src/α.md",
            "src/sub/new.rs",
            "top.md",
        ]));
        assert_eq!(
            explorer.selected_entry().map(|e| e.path.as_str()),
            Some("src/α.md")
        );
        assert!(!explorer.is_expanded("src/sub"));
        explorer.refresh(&files(&["aardvark/new.md", "src/sub/new.rs", "top.md"]));
        assert_eq!(
            explorer.selected_entry().map(|e| e.path.as_str()),
            Some("src")
        );
        explorer.refresh(&files(&["single.md"]));
        assert_eq!(
            explorer.selected_entry().map(|e| e.path.as_str()),
            Some("single.md")
        );
        explorer.refresh(&[]);
        explorer.navigate(Action::Next);
        assert!(explorer.selected_entry().is_none());
    }
}
