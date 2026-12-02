//! The tracked files of a project (spec `ardent-layout`, "Tracked files"): each file that the patterns of exactly one
//! enabled format match, outside git's ignore rules, the `exclude` patterns, `.ardent/`, and nested projects.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ardent_core::layout::ARDENT_DIR;
use ardent_format::patterns::{self, PatternError};
use ignore::gitignore::Gitignore;
use ignore::{DirEntry, WalkBuilder};

/// A tracked file: its source path, relative to the project root with `/` between parts, and the index of its format.
#[derive(Debug, PartialEq, Eq)]
pub struct TrackedFile {
    pub path: String,
    pub format: usize,
}

/// A file or directory that the walk skipped, and that the sync reports.
#[derive(Debug, PartialEq, Eq)]
pub enum Warning {
    TwoFormats {
        path: String,
        formats: Vec<String>,
    },
    NotUtf8(PathBuf),
    NestedProject(PathBuf),
    /// A line of a `.gitignore` or `.git/info/exclude` file that the `ignore` crate cannot parse, with its location.
    IgnoreRule(String),
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TwoFormats { path, formats } => write!(
                f,
                "{path} matches the formats {}; Ardent tracks it under none of them",
                formats.join(" and ")
            ),
            Self::NotUtf8(path) => write!(
                f,
                "{} is not a UTF-8 path; Ardent does not track it",
                path.display()
            ),
            Self::NestedProject(dir) => write!(
                f,
                "{}/ is a nested Ardent project; Ardent does not track its files",
                dir.display()
            ),
            Self::IgnoreRule(error) => write!(f, "{error}; Ardent skips this rule"),
        }
    }
}

/// The result of a walk. `errors` lists the paths that the walk could not read; the file list is then incomplete.
#[derive(Debug, Default)]
pub struct Walk {
    pub files: Vec<TrackedFile>,
    pub warnings: Vec<Warning>,
    pub errors: Vec<String>,
    linked_worktrees: Vec<PathBuf>,
}

impl Walk {
    /// The entry of a walk step, after it records the errors of the step. Only an I/O error makes the file list
    /// incomplete. An ignore rule that cannot be parsed gives a warning, wherever its file is: git accepts such lines.
    fn record_errors(&mut self, entry: Result<DirEntry, ignore::Error>) -> Option<DirEntry> {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) if err.is_io() => {
                self.errors.push(err.to_string());
                return None;
            }
            Err(err) => {
                self.warnings.push(Warning::IgnoreRule(err.to_string()));
                return None;
            }
        };
        if let Some(err) = entry.error() {
            self.warnings.push(Warning::IgnoreRule(err.to_string()));
        }
        Some(entry)
    }
}

/// The compiled patterns of `config.yaml`: the `files` patterns of each enabled format, and the `exclude` patterns.
pub struct Patterns<'a> {
    formats: Vec<(&'a str, Gitignore)>,
    exclude: Gitignore,
}

impl<'a> Patterns<'a> {
    /// Fails when a pattern is not valid gitignore syntax.
    pub fn new(root: &Path, exclude: &[String]) -> Result<Self, PatternError> {
        Ok(Self {
            formats: Vec::new(),
            exclude: patterns::compile(root, exclude)?,
        })
    }

    pub fn add(&mut self, name: &'a str, files: Gitignore) {
        self.formats.push((name, files));
    }

    /// The indexes of the formats whose `files` patterns match `relative` itself, not one of its parent directories.
    fn formats_of(&self, relative: &Path) -> Vec<usize> {
        self.formats
            .iter()
            .enumerate()
            .filter(|(_, (_, files))| files.matched(relative, false).is_ignore())
            .map(|(i, _)| i)
            .collect()
    }
}

/// Lists the tracked files under `root`, sorted by path.
pub fn walk(root: &Path, patterns: &Patterns) -> Walk {
    let filter = Filter {
        root: root.to_path_buf(),
        exclude: patterns.exclude.clone(),
        nested_projects: Arc::new(Mutex::new(Vec::new())),
        scope: None,
    };
    let nested_projects = Arc::clone(&filter.nested_projects);
    let mut walk = Walk::default();
    for entry in walker(root, filter) {
        let Some(entry) = walk.record_errors(entry) else {
            continue;
        };
        if linked_worktree(&entry) {
            walk.linked_worktrees.push(entry.path().to_owned());
        }
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(relative) = entry.path().strip_prefix(root) else {
            continue;
        };
        let matching = patterns.formats_of(relative);
        let Some(path) = source_path(relative) else {
            if !matching.is_empty() {
                walk.warnings.push(Warning::NotUtf8(relative.to_path_buf()));
            }
            continue;
        };
        match matching[..] {
            [] => {}
            [format] => walk.files.push(TrackedFile { path, format }),
            _ => walk.warnings.push(Warning::TwoFormats {
                path,
                formats: matching
                    .iter()
                    .map(|&i| patterns.formats[i].0.to_string())
                    .collect(),
            }),
        }
    }
    if let Ok(mut nested) = nested_projects.lock() {
        walk.warnings
            .extend(nested.drain(..).map(Warning::NestedProject));
    }
    walk.files.sort_by(|a, b| a.path.cmp(&b.path));
    walk
}

fn linked_worktree(entry: &DirEntry) -> bool {
    entry.depth() > 0
        && entry.file_type().is_some_and(|t| t.is_dir())
        && entry.path().join(".git").is_file()
}

/// Enumerate project files for read-only access independently of scanner coverage.
pub(crate) fn project_files(
    root: &Path,
    exclude: Gitignore,
    scope: Option<&str>,
) -> std::io::Result<Vec<String>> {
    let filter = Filter {
        root: root.into(),
        exclude,
        nested_projects: Arc::default(),
        scope: scope.map(|path| root.join(path)),
    };
    let mut files = Vec::new();
    for entry in walker(root, filter) {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error)
                if error
                    .io_error()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied) =>
            {
                continue;
            }
            Err(error) => return Err(std::io::Error::other(error)),
        };
        if entry.file_type().is_some_and(|ty| ty.is_file())
            && let Some(path) = entry.path().strip_prefix(root).ok().and_then(source_path)
        {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PathKind {
    File,
    Directory,
}

/// The last sync's membership and compiled patterns, used to classify browser notifications.
pub(crate) struct Discovery {
    paths: BTreeMap<PathBuf, PathKind>,
    pub(crate) linked_worktrees: Vec<PathBuf>,
    formats: Vec<Gitignore>,
    exclude: Gitignore,
}

impl Discovery {
    pub(crate) fn from_walk(walk: &Walk, patterns: &Patterns) -> Self {
        let paths = walk
            .files
            .iter()
            .map(|file| (PathBuf::from(&file.path), PathKind::File));
        let warnings = walk.warnings.iter().filter_map(|warning| match warning {
            Warning::TwoFormats { path, .. } => Some((PathBuf::from(path), PathKind::File)),
            Warning::NotUtf8(path) => Some((path.clone(), PathKind::File)),
            Warning::NestedProject(dir) => Some((dir.join(ARDENT_DIR), PathKind::Directory)),
            Warning::IgnoreRule(_) => None,
        });
        Self {
            paths: paths.chain(warnings).collect(),
            linked_worktrees: walk.linked_worktrees.clone(),
            formats: patterns.formats.iter().map(|(_, p)| p.clone()).collect(),
            exclude: patterns.exclude.clone(),
        }
    }

    /// A background sync can discover a new file immediately before the old watcher sees its removal.
    pub(crate) fn lost_new_paths(&self, root: &Path, previous: &Self) -> bool {
        self.paths.iter().any(|(path, kind)| {
            previous.paths.get(path) != Some(kind)
                && !root
                    .join(path)
                    .symlink_metadata()
                    .is_ok_and(|metadata| match kind {
                        PathKind::File => metadata.is_file(),
                        PathKind::Directory => metadata.is_dir(),
                    })
        })
    }

    /// A removed subtree can contain previous sources. A new subtree can arrive already populated.
    pub(crate) fn affects_files(&self, root: &Path, relative: &Path) -> bool {
        if self
            .paths
            .range(relative.to_owned()..)
            .next()
            .is_some_and(|(p, _)| p.starts_with(relative))
        {
            return true;
        }
        let path = root.join(relative);
        if !path.is_dir() && !self.matches_format(relative) {
            return false;
        }
        self.scope(root, path.clone()).any(|entry| match entry {
            Ok(entry) => {
                entry.path().starts_with(&path)
                    && (linked_worktree(&entry)
                        || (entry.file_type().is_some_and(|t| t.is_file())
                            && entry
                                .path()
                                .strip_prefix(root)
                                .is_ok_and(|p| self.matches_format(p))))
            }
            Err(_) => true,
        })
    }

    pub(crate) fn visible_directory(&self, root: &Path, relative: &Path) -> bool {
        let path = root.join(relative);
        self.scope(root, path.clone())
            .any(|entry| entry.is_ok_and(|e| e.path() == path))
    }

    fn matches_format(&self, path: &Path) -> bool {
        self.formats
            .iter()
            .any(|pattern| pattern.matched(path, false).is_ignore())
    }

    fn scope(&self, root: &Path, path: PathBuf) -> ignore::Walk {
        walker(
            root,
            Filter {
                root: root.to_owned(),
                exclude: self.exclude.clone(),
                nested_projects: Arc::default(),
                scope: Some(path),
            },
        )
    }
}

/// A walker with git's ignore rules. Inside a git repository, it also reads the `.gitignore` files above the root up to
/// the repository root, and applies no outer rule inside a nested repository, as git does. Outside a git repository,
/// it reads only the `.gitignore` files of the project. Hidden files count; `.ignore` files and the global excludes
/// file of git do not.
fn walker(root: &Path, filter: Filter) -> ignore::Walk {
    let in_git_repository = git_root(root).is_some();
    WalkBuilder::new(root)
        .hidden(false)
        .ignore(false)
        .git_global(false)
        .git_ignore(true)
        .git_exclude(true)
        .require_git(in_git_repository)
        .parents(in_git_repository)
        .follow_links(false)
        .filter_entry(move |entry| filter.keep(entry))
        .build()
}

/// The nearest Git boundary controls the ignore files inherited by the project.
pub(crate) fn git_root(root: &Path) -> Option<&Path> {
    root.ancestors().find(|dir| dir.join(".git").exists())
}

/// The entries that the walk does not enter: `.git`, the project's `.ardent/`, excluded paths, and nested projects,
/// which it records. Excluded directories are never read, so an unreadable or nested project inside one is no error.
struct Filter {
    root: PathBuf,
    exclude: Gitignore,
    nested_projects: Arc<Mutex<Vec<PathBuf>>>,
    scope: Option<PathBuf>,
}

impl Filter {
    fn keep(&self, entry: &DirEntry) -> bool {
        if entry.depth() == 0 {
            return true;
        }
        let path = entry.path();
        if let Some(scope) = &self.scope
            && !path.starts_with(scope)
            && !scope.starts_with(path)
        {
            return false;
        }
        let name = entry.file_name();
        if name == ".git" || (name == ARDENT_DIR && entry.depth() == 1) {
            return false;
        }
        let Ok(relative) = entry.path().strip_prefix(&self.root) else {
            return true;
        };
        let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
        if self.exclude.matched(relative, is_dir).is_ignore() {
            return false;
        }
        if !is_dir || !entry.path().join(ARDENT_DIR).is_dir() {
            return true;
        }
        if let Ok(mut nested) = self.nested_projects.lock() {
            nested.push(relative.to_path_buf());
        }
        false
    }
}

/// The source path of `relative` with `/` between its parts on every platform, or `None` when it is not UTF-8.
fn source_path(relative: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = relative
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect();
    parts.map(|parts| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::io;

    use super::*;

    fn write(root: &Path, path: &str) -> io::Result<()> {
        let path = root.join(path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, "# Title\n")
    }

    fn patterns(patterns: &[&str]) -> Vec<String> {
        patterns.iter().map(|p| p.to_string()).collect()
    }

    fn tracked(root: &Path, exclude: &[&str]) -> Result<Walk, Box<dyn Error>> {
        let markdown = patterns(&["*.md", "*.markdown"]);
        let mut rules = Patterns::new(root, &patterns(exclude))?;
        rules.add("markdown", patterns::compile(root, &markdown)?);
        Ok(walk(root, &rules))
    }

    fn paths(walk: &Walk) -> Vec<&str> {
        walk.files.iter().map(|file| file.path.as_str()).collect()
    }

    #[test]
    fn project_reads_find_unformatted_sources_and_apply_the_same_boundaries_on_direct_requests()
    -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        for path in [
            "scripts/caller.py",
            "ignored/hidden.py",
            "excluded/hidden.py",
            ".git/config",
            ".ardent/config.yaml",
            "nested/.ardent/config.yaml",
            "nested/src/hidden.py",
        ] {
            write(root, path)?;
        }
        fs::write(root.join(".gitignore"), "ignored/\n")?;
        let exclude = patterns::compile(root, &patterns(&["excluded/"]))?;
        let files = |scope| project_files(root, exclude.clone(), scope);
        assert_eq!(files(None)?, [".gitignore", "scripts/caller.py"]);
        assert_eq!(files(Some("scripts/caller.py"))?, ["scripts/caller.py"]);
        for path in [
            ".git/config",
            ".ardent/config.yaml",
            "nested/src/hidden.py",
            "excluded/hidden.py",
            "ignored/hidden.py",
            "../outside.py",
        ] {
            assert!(files(Some(path))?.is_empty(), "{path}");
        }
        #[cfg(unix)]
        {
            let other = tempfile::tempdir()?;
            write(other.path(), "outside.py")?;
            std::os::unix::fs::symlink(other.path(), root.join("alias"))?;
            assert!(files(Some("alias/outside.py"))?.is_empty());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_subtrees_do_not_block_reads_elsewhere() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt;
        let project = tempfile::tempdir()?;
        let root = project.path();
        write(root, "visible.rs")?;
        write(root, "unreadable/hidden.rs")?;
        let exclude = patterns::compile(root, &[])?;
        let private = root.join("unreadable");
        fs::set_permissions(&private, fs::Permissions::from_mode(0o000))?;
        let scoped = project_files(root, exclude.clone(), Some("visible.rs"));
        let listed = project_files(root, exclude, None);
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700))?;
        assert_eq!(scoped?, ["visible.rs"]);
        assert!(listed?.iter().any(|file| file == "visible.rs"));
        Ok(())
    }

    #[test]
    fn tracks_matching_files_sorted_by_path() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        for path in [
            "README.md",
            "docs/guide/intro.md",
            "docs/a.markdown",
            ".github/CONTRIBUTING.md",
            "src/main.rs",
        ] {
            write(project.path(), path)?;
        }
        let walk = tracked(project.path(), &[])?;
        assert_eq!(
            paths(&walk),
            [
                ".github/CONTRIBUTING.md",
                "README.md",
                "docs/a.markdown",
                "docs/guide/intro.md"
            ]
        );
        assert!(walk.warnings.is_empty() && walk.errors.is_empty());
        Ok(())
    }

    #[test]
    fn skips_files_that_git_ignores() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        fs::write(project.path().join(".gitignore"), "target/\n")?;
        write(project.path(), "target/doc/notes.md")?;
        write(project.path(), "notes.md")?;
        assert_eq!(paths(&tracked(project.path(), &[])?), ["notes.md"]);
        Ok(())
    }

    #[test]
    fn reads_gitignore_files_above_the_root_only_inside_a_git_repository()
    -> Result<(), Box<dyn Error>> {
        let outer = tempfile::tempdir()?;
        let root = outer.path().join("project");
        fs::write(outer.path().join(".gitignore"), "*.md\n")?;
        write(&root, "README.md")?;
        assert_eq!(paths(&tracked(&root, &[])?), ["README.md"]);
        fs::create_dir(outer.path().join(".git"))?;
        assert!(tracked(&root, &[])?.files.is_empty());
        Ok(())
    }

    #[test]
    fn ignores_gitignore_files_above_the_git_repository() -> Result<(), Box<dyn Error>> {
        let outer = tempfile::tempdir()?;
        let repo = outer.path().join("repo");
        fs::write(outer.path().join(".gitignore"), "*.md\n")?;
        fs::create_dir_all(repo.join(".git"))?;
        write(&repo, "README.md")?;
        assert_eq!(paths(&tracked(&repo, &[])?), ["README.md"]);
        Ok(())
    }

    #[test]
    fn warns_about_a_gitignore_line_it_cannot_parse() -> Result<(), Box<dyn Error>> {
        let outer = tempfile::tempdir()?;
        let root = outer.path().join("project");
        fs::create_dir_all(outer.path().join(".git"))?;
        fs::write(outer.path().join(".gitignore"), "[z-a]\n")?;
        write(&root, "README.md")?;
        fs::write(root.join(".gitignore"), "[y-b]\n")?;
        let walk = tracked(&root, &[])?;
        assert_eq!(paths(&walk), ["README.md"]);
        assert!(walk.errors.is_empty(), "{:?}", walk.errors);
        let messages: Vec<String> = walk.warnings.iter().map(ToString::to_string).collect();
        assert_eq!(messages.len(), 2, "{messages:?}");
        assert!(
            messages[0].contains("[z-a]") || messages[1].contains("[z-a]"),
            "{messages:?}"
        );
        assert!(
            messages[0].contains("[y-b]") || messages[1].contains("[y-b]"),
            "{messages:?}"
        );
        Ok(())
    }

    #[test]
    fn applies_no_outer_gitignore_inside_a_nested_git_repository() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        fs::create_dir_all(project.path().join(".git"))?;
        fs::create_dir_all(project.path().join("lib/.git"))?;
        fs::write(project.path().join(".gitignore"), "notes.md\n")?;
        write(project.path(), "notes.md")?;
        write(project.path(), "lib/notes.md")?;
        assert_eq!(paths(&tracked(project.path(), &[])?), ["lib/notes.md"]);
        Ok(())
    }

    #[test]
    fn matches_format_patterns_against_the_file_path_only() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        write(project.path(), "notes.md/image.png")?;
        write(project.path(), "README.md")?;
        assert_eq!(paths(&tracked(project.path(), &[])?), ["README.md"]);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn does_not_enter_excluded_directories() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs::PermissionsExt;

        let project = tempfile::tempdir()?;
        fs::create_dir_all(project.path().join("vendor/lib/.ardent"))?;
        write(project.path(), "vendor/lib/README.md")?;
        let secret = project.path().join("vendor/secret");
        fs::create_dir(&secret)?;
        write(project.path(), "README.md")?;
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o000))?;
        let walk = tracked(project.path(), &["vendor/"]);
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o755))?;
        let walk = walk?;
        assert_eq!(paths(&walk), ["README.md"]);
        assert!(walk.warnings.is_empty(), "{:?}", walk.warnings);
        assert!(walk.errors.is_empty(), "{:?}", walk.errors);
        Ok(())
    }

    #[test]
    fn skips_excluded_files() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        write(project.path(), "vendor/lib/README.md")?;
        write(project.path(), "README.md")?;
        assert_eq!(
            paths(&tracked(project.path(), &["vendor/"])?),
            ["README.md"]
        );
        Ok(())
    }

    #[test]
    fn reports_a_file_that_two_formats_match() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        write(project.path(), "notes.md")?;
        let (markdown, notes) = (patterns(&["*.md"]), patterns(&["notes.*"]));
        let mut rules = Patterns::new(project.path(), &[])?;
        rules.add("markdown", patterns::compile(project.path(), &markdown)?);
        rules.add("notes", patterns::compile(project.path(), &notes)?);
        let walk = walk(project.path(), &rules);
        assert!(walk.files.is_empty());
        assert_eq!(
            walk.warnings,
            [Warning::TwoFormats {
                path: "notes.md".to_string(),
                formats: patterns(&["markdown", "notes"]),
            }]
        );
        Ok(())
    }

    #[test]
    fn skips_and_reports_nested_projects() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        fs::create_dir_all(project.path().join("tools/.ardent"))?;
        write(project.path(), "tools/README.md")?;
        write(project.path(), "README.md")?;
        let walk = tracked(project.path(), &[])?;
        assert_eq!(paths(&walk), ["README.md"]);
        assert_eq!(
            walk.warnings,
            [Warning::NestedProject(PathBuf::from("tools"))]
        );
        Ok(())
    }

    #[test]
    fn never_tracks_files_in_ardent_or_git() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        write(project.path(), ".ardent/notes.md")?;
        write(project.path(), ".git/notes.md")?;
        assert!(tracked(project.path(), &[])?.files.is_empty());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn skips_symbolic_links() -> Result<(), Box<dyn Error>> {
        use std::os::unix::fs as unix_fs;

        let project = tempfile::tempdir()?;
        write(project.path(), "README.md")?;
        unix_fs::symlink(
            project.path().join("README.md"),
            project.path().join("LINK.md"),
        )?;
        assert_eq!(paths(&tracked(project.path(), &[])?), ["README.md"]);
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn reports_a_path_that_is_not_utf8() -> Result<(), Box<dyn Error>> {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let project = tempfile::tempdir()?;
        let name = OsStr::from_bytes(b"caf\xe9.md");
        fs::write(project.path().join(name), "# Title\n")?;
        let walk = tracked(project.path(), &[])?;
        assert!(walk.files.is_empty());
        assert_eq!(walk.warnings, [Warning::NotUtf8(PathBuf::from(name))]);
        Ok(())
    }

    #[test]
    fn rejects_an_invalid_pattern() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        assert!(Patterns::new(project.path(), &patterns(&["[z-a]"])).is_err());
        Ok(())
    }
}
