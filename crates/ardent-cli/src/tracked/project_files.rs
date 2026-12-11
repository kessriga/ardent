//! Read authorization needs the actual ignore rules. The sync walker tolerates unreadable rule files.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::actions::ReviewedMove;
use ardent_core::layout::ARDENT_DIR;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

use crate::sync::source;

pub(super) fn check(active: &dyn Fn() -> bool) -> io::Result<()> {
    if active() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Planning cancelled",
        ))
    }
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match path.symlink_metadata() {
        Ok(found) => Ok(Some(found)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn add_rules(
    rules: &mut Vec<Arc<Gitignore>>,
    base: &Path,
    path: &Path,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    if metadata(path)?.is_none() {
        return Ok(());
    }
    let file = source::open_regular(path)?;
    let mut builder = GitignoreBuilder::new(base);
    for (index, line) in BufReader::new(file).lines().enumerate() {
        let line = line?;
        let line = if index == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            &line
        };
        check(active)?;
        // Sync and Git skip malformed globs, but a failure to read any line denies this subtree.
        let _ = builder.add_line(Some(path.to_owned()), line);
    }
    rules.push(Arc::new(builder.build().map_err(io::Error::other)?));
    Ok(())
}

fn git_directory(repo: &Path) -> io::Result<Option<PathBuf>> {
    let path = repo.join(".git");
    let Some(marker) = metadata(&path)? else {
        return Ok(None);
    };
    if marker.is_dir() {
        return Ok(Some(path));
    }
    let pointer = io::read_to_string(source::open_regular(&path)?)?;
    let dir = pointer
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("gitdir: "))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::other("invalid Git directory pointer"))?;
    let git = repo.join(dir);
    if !git.metadata()?.is_dir() {
        return Err(io::Error::other("expected a Git directory"));
    }
    let common = git.join("commondir");
    if metadata(&common)?.is_none() {
        return Ok(Some(git));
    }
    let pointer = io::read_to_string(source::open_regular(&common)?)?;
    let common = pointer
        .lines()
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::other("invalid Git common directory"))?;
    let common = git.join(common);
    if !common.metadata()?.is_dir() {
        return Err(io::Error::other("expected a Git common directory"));
    }
    Ok(Some(common))
}

fn enter(dir: &Path, rules: &mut Vec<Arc<Gitignore>>, active: &dyn Fn() -> bool) -> io::Result<()> {
    if let Some(git) = git_directory(dir)? {
        rules.clear();
        add_rules(rules, dir, &git.join("info/exclude"), active)?;
    }
    add_rules(rules, dir, &dir.join(".gitignore"), active)
}

fn ignored(path: &Path, is_dir: bool, rules: &[Arc<Gitignore>]) -> bool {
    rules
        .iter()
        .rev()
        .map(|rules| rules.matched(path, is_dir))
        .find(|result| !result.is_none())
        .is_some_and(|result| result.is_ignore())
}

#[derive(Debug, Default)]
pub(crate) struct ReadableFiles {
    pub paths: Vec<String>,
    pub errors: Vec<String>,
}

fn inherited_rules(
    root: &Path,
    active: &dyn Fn() -> bool,
) -> io::Result<Option<Vec<Arc<Gitignore>>>> {
    let mut inherited = Vec::new();
    let mut ancestors = Vec::new();
    for dir in root.ancestors() {
        if metadata(&dir.join(".git"))?.is_some() {
            if dir != root {
                enter(dir, &mut inherited, active)?;
                for &ancestor in ancestors.iter().rev() {
                    if ignored(ancestor, true, &inherited) {
                        return Ok(None);
                    }
                    if ancestor != root {
                        enter(ancestor, &mut inherited, active)?;
                    }
                }
            }
            break;
        }
        ancestors.push(dir);
    }
    Ok(Some(inherited))
}

/// Check the future names with the same project and Git rules used for existing source files.
/// A directory carries its own .gitignore with it, so its patterns are rooted at the new location.
pub(crate) fn check_move_destination(
    root: &Path,
    change: &ReviewedMove,
    exclude: &Gitignore,
    directories: &BTreeSet<String>,
    files: &BTreeMap<String, String>,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let source = Path::new(&change.from);
    for dest in [source, Path::new(&change.to)] {
        let denied = |path: &Path| {
            io::Error::other(format!(
                "{} is outside the project write policy",
                path.display()
            ))
        };
        let mut rules = inherited_rules(root, active)?.ok_or_else(|| denied(dest))?;
        enter(root, &mut rules, active)?;
        let parent = dest.parent().ok_or_else(|| denied(dest))?;
        let mut base = root.to_path_buf();
        for component in parent.components() {
            base.push(component);
            let relative = base.strip_prefix(root).map_err(io::Error::other)?;
            if exclude.matched(relative, true).is_ignore()
                || ignored(&base, true, &rules)
                || metadata(&base.join(ARDENT_DIR))?.is_some_and(|m| m.is_dir())
            {
                return Err(denied(relative));
            }
            enter(&base, &mut rules, active)?;
        }
        let mut nested = BTreeMap::from([(parent.to_owned(), rules)]);
        for (name, is_dir) in directories
            .iter()
            .map(|d| (d, true))
            .chain(files.keys().map(|f| (f, false)))
        {
            check(active)?;
            let Ok(suffix) = Path::new(name).strip_prefix(source) else {
                continue;
            };
            let path = if suffix.as_os_str().is_empty() {
                dest.to_owned()
            } else {
                dest.join(suffix)
            };
            let parent = path
                .parent()
                .and_then(|p| nested.get(p))
                .ok_or_else(|| denied(&path))?;
            if path.components().any(
                |c| matches!(c, std::path::Component::Normal(v) if v == ".git" || v == ".ardent"),
            ) {
                return Err(denied(&path));
            }
            if exclude.matched(&path, is_dir).is_ignore()
                || ignored(&root.join(&path), is_dir, parent)
            {
                return Err(denied(&path));
            }
            if is_dir {
                let mut child = parent.clone();
                add_rules(
                    &mut child,
                    &root.join(&path),
                    &root.join(name).join(".gitignore"),
                    active,
                )?;
                nested.insert(path, child);
            }
        }
    }
    Ok(())
}

pub(crate) fn project_files(
    root: &Path,
    exclude: Gitignore,
    scope: Option<&str>,
    active: &dyn Fn() -> bool,
) -> io::Result<ReadableFiles> {
    project_files_with_skips(root, exclude, scope, active, |_, _| {})
}

/// Report pruned paths without opening ignored files or descending into nested projects.
pub(crate) fn project_files_with_skips(
    root: &Path,
    exclude: Gitignore,
    scope: Option<&str>,
    active: &dyn Fn() -> bool,
    mut skipped: impl FnMut(&Path, bool),
) -> io::Result<ReadableFiles> {
    check(active)?;
    let Some(inherited) = inherited_rules(root, active)? else {
        skipped(Path::new(""), true);
        return Ok(ReadableFiles::default());
    };
    let scope = scope.map(|path| root.join(path));
    let mut pending = vec![(root.to_owned(), inherited)];
    let mut files = ReadableFiles::default();
    while let Some((dir, mut rules)) = pending.pop() {
        check(active)?;
        let entries = match enter(&dir, &mut rules, active).and_then(|()| fs::read_dir(&dir)) {
            Ok(entries) => entries,
            Err(error) if dir == root || error.kind() == io::ErrorKind::Interrupted => {
                return Err(error);
            }
            Err(error) => {
                files.errors.push(format!("{}: {error}", dir.display()));
                continue;
            }
        };
        for entry in entries {
            check(active)?;
            let entry = entry?;
            let path = entry.path();
            if scope
                .as_ref()
                .is_some_and(|scope| !scope.starts_with(&path) && !path.starts_with(scope))
                || entry.file_name() == ".git"
                || (dir == root && entry.file_name() == ARDENT_DIR)
            {
                continue;
            }
            let relative = path.strip_prefix(root).map_err(io::Error::other)?;
            let ty = entry.file_type()?;
            if exclude.matched(relative, ty.is_dir()).is_ignore()
                || ignored(&path, ty.is_dir(), &rules)
            {
                skipped(relative, ty.is_dir() || ty.is_symlink());
                continue;
            }
            if ty.is_dir() {
                match fs::metadata(path.join(ARDENT_DIR)) {
                    Ok(marker) if marker.is_dir() => skipped(relative, true),
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        files.errors.push(format!("{}: {error}", path.display()));
                    }
                    _ => pending.push((path, rules.clone())),
                }
            } else if ty.is_symlink() {
                skipped(relative, true);
            } else if ty.is_file() {
                if let Some(file) = super::source_path(relative) {
                    files.paths.push(file);
                } else {
                    skipped(relative, false);
                }
            }
        }
    }
    files.paths.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn unreadable_rules_close_only_the_affected_subtree() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir_all(root.join("sub/.gitignore"))?;
        fs::write(root.join("sub/file.rs"), "")?;
        fs::write(root.join("visible.rs"), "")?;
        fs::create_dir(root.join("examples"))?;
        fs::write(root.join("examples/.ardent"), "")?;
        fs::write(root.join("examples/lib.rs"), "")?;
        let files = |scope| project_files(root, Gitignore::empty(), scope, &|| true);
        assert_eq!(
            files(None)?.paths,
            ["examples/.ardent", "examples/lib.rs", "visible.rs"]
        );
        assert!(files(Some("sub/file.rs"))?.paths.is_empty());
        fs::create_dir_all(root.join(".git/info/exclude"))?;
        assert!(files(Some("visible.rs")).is_err());
        Ok(())
    }

    #[test]
    fn inherits_worktree_excludes_and_nearer_gitignore_overrides() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let repo = temp.path().join("checkout");
        let project = repo.join("project");
        fs::create_dir_all(&project)?;
        let git = temp.path().join("git");
        fs::create_dir_all(git.join("worktrees/child"))?;
        fs::create_dir(git.join("info"))?;
        fs::write(repo.join(".git"), "gitdir: ../git/worktrees/child\n")?;
        fs::write(git.join("worktrees/child/commondir"), "../..\n")?;
        fs::write(git.join("info/exclude"), "*.txt\n")?;
        fs::write(repo.join(".gitignore"), "\u{feff}/project/private.rs\n")?;
        fs::write(project.join(".gitignore"), "[z-a]\n!keep.txt\n")?;
        for file in ["keep.txt", "skip.txt", "private.rs"] {
            fs::write(project.join(file), "")?;
        }
        let files = || project_files(&project, Gitignore::empty(), None, &|| true);
        assert_eq!(files()?.paths, [".gitignore", "keep.txt"]);
        fs::write(git.join("info/exclude"), [0xff])?;
        assert!(files().is_err());
        Ok(())
    }

    #[test]
    fn cancellation_interrupts_discovery_even_without_matching_files() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        for i in 0..50 {
            fs::create_dir(temp.path().join(i.to_string()))?;
        }
        for scope in [None, Some("absent.rs")] {
            let calls = Cell::new(0);
            let error = project_files(temp.path(), Gitignore::empty(), scope, &|| {
                calls.set(calls.get() + 1);
                calls.get() < 5
            })
            .expect_err("cancelled");
            assert_eq!(error.kind(), io::ErrorKind::Interrupted);
            assert_eq!(calls.get(), 5);
        }
        Ok(())
    }
}
