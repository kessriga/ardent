use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::layout;
use ardent_format::{FormatPlugin, InstalledPackages, PackageKind, PluginError};

pub(super) struct ReleasePlugin {
    pub(super) name: &'static str,
    pub(super) kind: PackageKind,
    required_files: &'static [&'static str],
}

pub(super) const RELEASE: &[ReleasePlugin] = &[
    ReleasePlugin {
        name: "markdown",
        kind: PackageKind::Format,
        required_files: &["plugin.yaml", "format.wasm"],
    },
    ReleasePlugin {
        name: "datetime",
        kind: PackageKind::Value,
        required_files: &["plugin.yaml", "value.wasm"],
    },
    ReleasePlugin {
        name: "markdown-task",
        kind: PackageKind::View,
        required_files: &["plugin.yaml", "view.wasm"],
    },
    ReleasePlugin {
        name: "rust",
        kind: PackageKind::Format,
        required_files: &["plugin.yaml", "format.wasm", "README.md"],
    },
    ReleasePlugin {
        name: "yaml",
        kind: PackageKind::Format,
        required_files: &["plugin.yaml", "format.wasm"],
    },
];

pub(super) fn release_dir() -> Result<PathBuf, (PathBuf, io::Error)> {
    let executable =
        env::current_exe().map_err(|err| (PathBuf::from("current executable"), err))?;
    let dir = match executable.canonicalize() {
        Ok(path) => path.with_file_name("plugins"),
        // Linux can report the old executable as deleted after a concurrent cargo install.
        #[cfg(target_os = "linux")]
        Err(err) if err.kind() == io::ErrorKind::NotFound => executable.with_file_name("plugins"),
        Err(err) => return Err((executable, err)),
    };
    #[cfg(debug_assertions)]
    match fs::symlink_metadata(&dir) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins"));
        }
        Err(err) => return Err((dir, err)),
        Ok(_) => {}
    }
    Ok(dir)
}

pub(super) fn settings_format(
    project_dir: &Path,
    cache: Option<&Path>,
) -> io::Result<FormatPlugin> {
    let dir = release_dir()
        .map_err(|(path, err)| io::Error::other(format!("{}: {err}", path.display())))?;
    let packages =
        InstalledPackages::for_sync(project_dir, None, cache).map_err(io::Error::other)?;
    read_release(&dir, || {
        require_directory(&dir)?;
        require_directory(&dir.join("yaml"))?;
        packages
            .load_bundled_format(&dir, "yaml")
            .map_err(|err| (dir.join("yaml"), io::Error::other(err)))
    })
    .map_err(|(path, err)| io::Error::other(format!("{}: {err}", path.display())))
}

impl ReleasePlugin {
    pub(super) fn installed(&self, packages: &InstalledPackages<'_>) -> Result<bool, PluginError> {
        match self.kind {
            PackageKind::Format => packages.contains_format(self.name),
            PackageKind::View => packages.contains_view(self.name),
            PackageKind::Value => Ok(packages
                .selected_package(self.name)?
                .is_some_and(|p| p.kind == PackageKind::Value)),
        }
    }

    pub(super) fn install(
        &self,
        source: &Path,
        project_ardent: &Path,
        destination_root: &Path,
    ) -> PackageResult<()> {
        read_release(source, || {
            let package = source.join(self.name);
            let files = self.release_entries(source, project_ardent)?;
            let target = Path::new("plugins").join(self.name);
            layout::create_dir(destination_root, &format!("plugins/{}", self.name))
                .map_err(|err| (destination_root.join(&target), err))?;
            for (relative, kind) in files {
                let destination = target.join(&relative);
                if kind.is_dir() {
                    let dir = destination_root.join(destination);
                    fs::create_dir(&dir).map_err(|err| (dir, err))?;
                } else {
                    let path = package.join(relative);
                    let bytes = fs::read(&path).map_err(|err| (path, err))?;
                    layout::write_atomic(destination_root, &destination, &bytes)
                        .map_err(|err| (destination_root.join(destination), err))?;
                }
            }
            Ok(())
        })
    }

    pub(super) fn differs(&self, release: &Path, project_ardent: &Path) -> PackageResult<bool> {
        read_release(release, || {
            let source = release.join(self.name);
            let installed = project_ardent.join("plugins").join(self.name);
            let bundled = self.release_entries(release, project_ardent)?;
            if entries(&installed, None, &[])? != bundled {
                return Ok(true);
            }
            for (path, kind) in bundled {
                if kind.is_file() && digest(&source.join(&path))? != digest(&installed.join(path))?
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }

    fn release_entries(
        &self,
        release: &Path,
        project: &Path,
    ) -> PackageResult<BTreeMap<PathBuf, fs::FileType>> {
        require_directory(release)?;
        entries(&release.join(self.name), Some(project), self.required_files)
    }
}

type PackageResult<T> = Result<T, (PathBuf, io::Error)>;

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn read_release<T>(packages: &Path, read: impl FnOnce() -> PackageResult<T>) -> PackageResult<T> {
    let bin = packages
        .parent()
        .ok_or_else(|| invalid_entry(packages, "release packages need a parent directory"))?;
    let lock = bin.join(".ardent-release.lock");
    let guard = match fs::File::open(&lock) {
        Ok(file) => {
            file.lock_shared().map_err(|err| (lock.clone(), err))?;
            Some(file)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err((lock, err)),
    };
    let stage = packages.join(".ardent-installing");
    match stage.symlink_metadata() {
        Ok(_) => {
            return Err(invalid_entry(
                &stage,
                "unfinished release installation; once the installer has stopped, move this directory aside and reinstall Ardent",
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err((stage, err)),
    }
    let result = read();
    // A first upgrade can introduce the lock while we read a legacy release. Discard that candidate.
    if guard.is_none() && lock.try_exists().map_err(|err| (lock.clone(), err))? {
        return Err(invalid_entry(
            &lock,
            "release changed while reading; retry the command",
        ));
    }
    result
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn read_release<T>(_: &Path, read: impl FnOnce() -> PackageResult<T>) -> PackageResult<T> {
    read()
}

fn digest(path: &Path) -> PackageResult<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    let file = fs::File::open(path).map_err(|err| (path.to_owned(), err))?;
    hash.update_reader(file)
        .map_err(|err| (path.to_owned(), err))?;
    Ok(hash.finalize())
}

/// Identify a complete staged package across renames and changes to the running release.
pub(super) fn package_digest(root: &Path) -> io::Result<blake3::Hash> {
    let mut hash = blake3::Hasher::new();
    for (path, kind) in entries(root, None, &[]).map_err(|(_, err)| err)? {
        for component in path.iter() {
            let bytes = component.as_encoded_bytes();
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
        hash.update(&0_u64.to_le_bytes());
        hash.update(&[u8::from(kind.is_file())]);
        if kind.is_file() {
            let content = digest(&root.join(path)).map_err(|(_, err)| err)?;
            hash.update(content.as_bytes());
        }
    }
    Ok(hash.finalize())
}

fn entries(
    root: &Path,
    skip: Option<&Path>,
    required: &[&str],
) -> PackageResult<BTreeMap<PathBuf, fs::FileType>> {
    require_directory(root)?;
    let mut files = BTreeMap::new();
    let mut dirs = vec![PathBuf::new()];
    while let Some(relative) = dirs.pop() {
        let dir = root.join(&relative);
        for entry in fs::read_dir(&dir).map_err(|err| (dir.clone(), err))? {
            let entry = entry.map_err(|err| (dir.clone(), err))?;
            let path = relative.join(entry.file_name());
            let kind = entry.file_type().map_err(|err| (entry.path(), err))?;
            if kind.is_dir() {
                if let Some(skip) = skip
                    && same_file::is_same_file(entry.path(), skip)
                        .map_err(|err| (entry.path(), err))?
                {
                    continue;
                }
                dirs.push(path.clone());
            } else if !kind.is_file() {
                return Err(invalid_entry(
                    &entry.path(),
                    "expected a regular file or directory",
                ));
            }
            files.insert(path, kind);
        }
    }
    for name in required {
        if !files
            .get(Path::new(name))
            .is_some_and(fs::FileType::is_file)
        {
            return Err(invalid_entry(
                &root.join(name),
                "missing regular package file with this exact name",
            ));
        }
    }
    Ok(files)
}

fn require_directory(path: &Path) -> PackageResult<()> {
    if !fs::symlink_metadata(path)
        .map_err(|err| (path.to_owned(), err))?
        .is_dir()
    {
        return Err(invalid_entry(path, "expected a package directory"));
    }
    Ok(())
}

fn invalid_entry(path: &Path, message: &'static str) -> (PathBuf, io::Error) {
    (
        path.to_path_buf(),
        io::Error::new(io::ErrorKind::InvalidData, message),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn first_upgrade_invalidates_a_legacy_read() -> io::Result<()> {
        let bin = tempfile::tempdir()?;
        let packages = bin.path().join("plugins");
        let lock = bin.path().join(".ardent-release.lock");
        let (path, err) = read_release(&packages, || {
            fs::File::create_new(&lock).map_err(|err| (lock.clone(), err))?;
            Ok(())
        })
        .expect_err("new installer started while reading");
        assert_eq!(path, lock);
        assert!(err.to_string().contains("retry"));
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn readers_report_an_unfinished_release_installation() -> io::Result<()> {
        let bin = tempfile::tempdir()?;
        let packages = bin.path().join("plugins");
        let stage = packages.join(".ardent-installing");
        fs::create_dir_all(&stage)?;
        let (path, err) = read_release(&packages, || Ok(())).expect_err("stale installer stage");
        assert_eq!(path, stage);
        assert!(err.to_string().contains("reinstall Ardent"));
        Ok(())
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn readers_wait_for_publication_before_reading_release_files() -> io::Result<()> {
        use std::sync::Barrier;
        use std::thread;
        use std::time::Duration;

        let bin = tempfile::tempdir()?;
        let project = tempfile::tempdir()?;
        let candidate = tempfile::tempdir()?;
        let packages = bin.path().join("plugins");
        fs::create_dir_all(project.path().join("plugins/markdown"))?;
        let staged = bin.path().join("staged");
        fs::create_dir_all(staged.join("markdown"))?;
        for file in ["plugin.yaml", "format.wasm"] {
            fs::write(staged.join("markdown").join(file), "published")?;
        }
        let writer = fs::File::create_new(bin.path().join(".ardent-release.lock"))?;
        writer.lock()?;
        let ready = Barrier::new(3);
        thread::scope(|scope| -> io::Result<()> {
            let compare = scope.spawn(|| {
                ready.wait();
                RELEASE[0].differs(&packages, project.path())
            });
            let copy = scope.spawn(|| {
                ready.wait();
                RELEASE[0].install(&packages, project.path(), candidate.path())
            });
            ready.wait();
            thread::sleep(Duration::from_millis(150));
            let waiting = !compare.is_finished() && !copy.is_finished();
            let published = fs::rename(staged, &packages);
            drop(writer);
            published?;
            assert!(waiting, "a reader inspected an unpublished release");
            assert!(
                compare
                    .join()
                    .expect("comparison completed")
                    .map_err(|(_, err)| err)?
            );
            copy.join().expect("copy completed").map_err(|(_, err)| err)
        })?;
        assert_eq!(
            fs::read(candidate.path().join("plugins/markdown/format.wasm"))?,
            b"published"
        );
        Ok(())
    }

    #[test]
    fn compares_the_whole_tree_even_when_versions_match() -> io::Result<()> {
        let release = tempfile::tempdir()?;
        let project = tempfile::tempdir()?;
        let plugin = &RELEASE[0];
        let source = release.path().join(plugin.name);
        fs::create_dir_all(source.join("docs/empty"))?;
        for name in ["plugin.yaml", "format.wasm", "docs/readme"] {
            fs::write(source.join(name), name)?;
        }
        plugin
            .install(release.path(), project.path(), project.path())
            .map_err(|(_, err)| err)?;
        let installed = project.path().join("plugins").join(plugin.name);
        let differs = || {
            plugin
                .differs(release.path(), project.path())
                .map_err(|(_, err)| err)
        };
        assert!(!differs()?);
        for name in ["format.wasm", "docs/readme"] {
            fs::write(installed.join(name), "changed")?;
            assert!(differs()?);
            fs::write(installed.join(name), name)?;
        }
        fs::remove_dir(installed.join("docs/empty"))?;
        assert!(differs()?);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&source, installed.join("linked"))?;
            assert!(differs().is_err());
        }
        Ok(())
    }
}
