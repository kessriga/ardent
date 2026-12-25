use std::cell::{OnceCell, RefCell};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::config::{self, CompilationCache, Config, ConfigError, ConfigScope};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::structure;
use ardent_format::InstalledPackages;

use crate::plugin::dependencies::Resolution;
use crate::xdg;

use super::{SyncError, project_patterns};

pub(crate) fn compilation_dir(root: &Path, scope: CompilationCache) -> Option<PathBuf> {
    let compiled = xdg::home("XDG_CACHE_HOME", ".cache")?.join("ardent/compiled");
    let root = root.canonicalize().ok()?;
    let directory = match scope {
        CompilationCache::User => compiled.join("shared"),
        CompilationCache::Project => {
            let id = structure::content_hash(root.as_os_str().as_encoded_bytes());
            compiled.join("projects").join(id)
        }
    };
    let resolved = resolve_cache_directory(&directory)?;
    (!resolved.starts_with(root)).then_some(resolved)
}

// Resolve aliases before allowing Wasmtime to create any missing directories.
fn resolve_cache_directory(directory: &Path) -> Option<PathBuf> {
    for ancestor in directory.ancestors() {
        match ancestor.canonicalize() {
            Ok(path) => {
                let suffix = directory.strip_prefix(ancestor).ok()?;
                if !path.is_dir()
                    || !suffix
                        .components()
                        .all(|part| matches!(part, Component::Normal(_)))
                {
                    return None;
                }
                return Some(path.join(suffix));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                // A dangling symlink is not a directory we can safely create.
                if ancestor.symlink_metadata().is_ok() {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
    None
}

pub(super) fn read(
    path: &Path,
    parse: impl FnOnce(&str) -> Result<Config, ConfigError>,
) -> Result<Config, SyncError> {
    let text = fs::read_to_string(path).map_err(|source| SyncError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse(&text).map_err(|source| SyncError::Config {
        path: path.to_owned(),
        source,
    })
}

#[derive(Clone, Copy)]
pub(crate) enum Read {
    Full,
    Browse,
}

pub(crate) fn project(dir: &Path, text: &str, mode: Read) -> Result<Config, ConfigError> {
    project_with_user(
        dir,
        xdg::config_dir().as_deref(),
        text,
        mode,
        Access::Inspect,
    )
    .map(|(config, _)| config)
}

enum Access {
    Inspect,
    Recover,
}

pub(crate) fn startup_project(dir: &Path, text: &str) -> Result<Config, ConfigError> {
    project_with_user(
        dir,
        xdg::config_dir().as_deref(),
        text,
        Read::Full,
        Access::Recover,
    )
    .map(|(config, _)| config)
}

fn project_with_user(
    dir: &Path,
    user: Option<&Path>,
    text: &str,
    mode: Read,
    access: Access,
) -> Result<(Config, Resolution), ConfigError> {
    let recover = match access {
        Access::Inspect => None,
        Access::Recover => user,
    };
    let packages = OnceCell::new();
    let dependencies = RefCell::new(Resolution::default());
    let namespace = |name: &str| {
        packages
            .get_or_init(|| InstalledPackages::for_sync(dir, user, None).ok())
            .as_ref()
            .map(|packages| {
                dependencies
                    .borrow_mut()
                    .include(name, dir, packages, recover)
            })
            .unwrap_or_default()
    };
    let config = match mode {
        Read::Full => ConfigScope::Project.parse_with_namespaces(text, &namespace),
        Read::Browse => ConfigScope::Project.browse_with_namespaces(text, &namespace),
    }?;
    Ok((config, dependencies.into_inner()))
}

pub(super) fn load(root: &Path, user_dir: Option<&Path>, mode: Read) -> Result<Config, SyncError> {
    load_snapshot(root, user_dir, mode).map(|(config, _)| config)
}

pub(super) fn load_snapshot(
    root: &Path,
    user_dir: Option<&Path>,
    mode: Read,
) -> Result<(Config, String), SyncError> {
    resolved_snapshot(root, user_dir, mode).map(|(config, text, _)| (config, text))
}

pub(super) fn resolved_snapshot(
    root: &Path,
    user_dir: Option<&Path>,
    mode: Read,
) -> Result<(Config, String, Resolution), SyncError> {
    let dir = root.join(ARDENT_DIR);
    let path = dir.join(config::FILE_NAME);
    let text = fs::read_to_string(&path).map_err(|source| SyncError::Io {
        path: path.clone(),
        source,
    })?;
    let (project, dependencies) = resolve_text(root, user_dir, &text, mode)?;
    Ok((project, text, dependencies))
}

pub(super) fn resolve_text(
    root: &Path,
    user_dir: Option<&Path>,
    text: &str,
    mode: Read,
) -> Result<(Config, Resolution), SyncError> {
    let dir = root.join(ARDENT_DIR);
    let path = dir.join(config::FILE_NAME);
    let (mut project, dependencies) =
        project_with_user(&dir, user_dir, text, mode, Access::Recover)
            .map_err(|source| SyncError::Config { path, source })?;
    dependencies.enable(&mut project);
    if let Some(dir) = user_dir {
        let path = dir.join(config::FILE_NAME);
        match read(&path, |text| match mode {
            Read::Full => ConfigScope::User.parse(text),
            Read::Browse => ConfigScope::User.browse_settings(text),
        }) {
            Ok(user) => {
                project_patterns(root, &user)
                    .map_err(|source| SyncError::Pattern { path, source })?;
                project.inherit(user);
            }
            Err(SyncError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Ok((project, dependencies))
}
