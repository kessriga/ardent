//! Helpers for the integration tests: temporary directories outside any project, and snapshots of directory trees.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

/// Every file and directory under a root, with the content of each file. A directory has no content.
pub type Tree = BTreeMap<PathBuf, Option<Vec<u8>>>;

/// Creates an empty directory for one test. Fails when a directory above it is already an Ardent project, because the
/// commands would then find that project.
pub fn temp_dir() -> io::Result<TempDir> {
    let dir = tempfile::tempdir()?;
    if let Some(root) = dir.path().ancestors().find(|d| d.join(".ardent").is_dir()) {
        return Err(io::Error::other(format!(
            "{} is an Ardent project; remove its .ardent/ or set TMPDIR to a directory outside any project",
            root.display()
        )));
    }
    Ok(dir)
}

pub fn test_home() -> PathBuf {
    Path::new(env!("CARGO_BIN_EXE_ardent")).with_file_name("ardent-test-home")
}

/// Isolate child processes from the developer's Ardent settings, packages and compilation cache.
pub fn ardent_command(binary: impl AsRef<Path>) -> Command {
    let home = test_home();
    let mut command = Command::new(binary.as_ref());
    command
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"));
    command
}

/// Set up a project and its format packages directly for tests of other commands.
pub fn create_project(project: &Path, names: &[&str]) -> io::Result<()> {
    let root = project.join(".ardent");
    fs::create_dir(&root)?;
    let mut config = String::from("schema: 1\nformats:");
    if names.is_empty() {
        config.push_str(" {}\n");
    } else {
        config.push('\n');
        for name in names
            .iter()
            .copied()
            .chain(names.contains(&"markdown-task").then_some("datetime"))
        {
            if name != "datetime" {
                config.push_str(&format!("  {name}: {{}}\n"));
            }
            let source = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../plugins")
                .join(name);
            let dest = root.join("plugins").join(name);
            fs::create_dir_all(&dest)?;
            for (path, contents) in snapshot(&source)? {
                match contents {
                    Some(bytes) => fs::write(dest.join(path), bytes)?,
                    None => fs::create_dir(dest.join(path))?,
                }
            }
        }
    }
    config.push_str("views: {}\nexclude: []\n");
    fs::write(root.join(".gitignore"), "/cache/\n")?;
    fs::write(root.join("config.yaml"), config)
}

pub fn snapshot(root: &Path) -> io::Result<Tree> {
    let mut tree = Tree::new();
    collect(root, root, &mut tree)?;
    Ok(tree)
}

fn collect(root: &Path, dir: &Path, tree: &mut Tree) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let relative = path.strip_prefix(root).map_err(io::Error::other)?;
        if path.is_dir() {
            tree.insert(relative.to_path_buf(), None);
            collect(root, &path, tree)?;
        } else {
            tree.insert(relative.to_path_buf(), Some(fs::read(&path)?));
        }
    }
    Ok(())
}
