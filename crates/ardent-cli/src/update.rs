use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::plugin::{self, Package, Scope, dependencies::Resolution};
use crate::staging::Stage;
use ardent_core::layout::{self, ARDENT_DIR, LOCK_FILE};
use ardent_format::{InstalledPackages, PackageKind, patterns};

use crate::release::{self, RELEASE, ReleasePlugin};
use crate::{sync, xdg};

mod transaction;
pub(crate) use transaction::previous;

#[cfg(unix)]
mod unix;
#[cfg(windows)]
use crate::windows_access as windows;
#[cfg(all(test, windows))]
mod windows_tests;

type Result<T> = std::result::Result<T, String>;

fn path_error((path, error): (PathBuf, io::Error)) -> String {
    format!("{}: {error}", path.display())
}

fn package_error(name: &str, error: impl fmt::Display) -> String {
    format!("cannot update {name}: {error}")
}

#[derive(Default)]
pub(super) struct Report {
    packages: Vec<&'static ReleasePlugin>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pending: bool,
}

impl Report {
    pub fn names(&self) -> Option<String> {
        (!self.packages.is_empty()).then(|| {
            self.packages
                .iter()
                .map(|plugin| plugin.name)
                .collect::<Vec<_>>()
                .join(", ")
        })
    }
}

/// An interrupted install can leave a private stage that another project member cannot enumerate.
pub(crate) fn is_internal_entry(root: &Path, name: &str) -> bool {
    if transaction::is_journal(root, name) {
        return true;
    }
    let suffix = name
        .strip_prefix(".ardent-access-")
        .or_else(|| name.strip_prefix(".ardent-"));
    suffix.is_some_and(|suffix| {
        suffix.len() == 6 && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
    }) && root
        .join("plugins")
        .join(name)
        .read_dir()
        .is_err_and(|err| err.kind() == io::ErrorKind::PermissionDenied)
}

fn inspect(ardent: &Path, release: &Path) -> Result<Report> {
    let installed = InstalledPackages::discover(ardent).map_err(|e| e.to_string())?;
    let mut report = Report::default();
    for plugin in RELEASE {
        match transaction::pending(ardent, plugin.name) {
            Ok(pending) => report.pending |= pending,
            Err(err) => {
                report.errors.push(package_error(plugin.name, err));
                continue;
            }
        }
        let changed = plugin
            .installed(&installed)
            .map_err(|e| e.to_string())
            .and_then(|present| {
                if present {
                    plugin.differs(release, ardent).map_err(path_error)
                } else {
                    Ok(false)
                }
            });
        match changed {
            Ok(true) => report.packages.push(plugin),
            Ok(false) => {}
            Err(error) => report.errors.push(package_error(plugin.name, error)),
        }
    }
    Ok(report)
}

fn validate_project(root: &Path, ardent: &Path) -> Result<()> {
    sync::validate_config(root).map_err(|err| err.to_string())?;
    let installed = InstalledPackages::discover(ardent).map_err(|err| err.to_string())?;
    let errors = installed.check_other_manifests(|name| {
        RELEASE.iter().any(|plugin| plugin.name == name) || is_internal_entry(ardent, name)
    });
    if !errors.is_empty() {
        return Err(errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"));
    }
    Ok(())
}

/// Compare under a shared lock when the project already has one. A fresh project needs no cache.
pub(crate) fn read_locked<T>(path: &Path, inspect: impl Fn() -> Result<T>) -> Result<T> {
    read_guarded(path, inspect).map(|(value, _)| value)
}

/// Keep an existing shared lock alive when publication depends on the inspected snapshot.
pub(crate) fn read_guarded<T>(
    path: &Path,
    inspect: impl Fn() -> Result<T>,
) -> Result<(T, Option<fs::File>)> {
    let existing = || match fs::File::open(path) {
        Ok(file) => Ok(Some(file)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(path_error((path.to_owned(), err))),
    };
    let lock = match existing()? {
        Some(file) => file,
        None => {
            let initial = inspect();
            // A writer may have created the lock during the first comparison.
            let Some(file) = existing()? else {
                return initial.map(|value| (value, None));
            };
            file
        }
    };
    crate::execution::lock(|| lock.try_lock_shared())
        .map_err(|e| path_error((path.to_owned(), e)))?;
    inspect().map(|value| (value, Some(lock)))
}

pub(super) fn available(root: &Path) -> Result<Report> {
    let ardent = root.join(ARDENT_DIR);
    let release = release::release_dir().map_err(path_error)?;
    read_locked(&ardent.join(LOCK_FILE), || inspect(&ardent, &release))
}

pub(super) fn run(working_dir: &Path) -> Result<Report> {
    let root = sync::find_root(working_dir).map_err(|e| e.to_string())?;
    let release = release::release_dir().map_err(path_error)?;
    apply(&root, &release, publish)
}

fn apply(
    root: &Path,
    release: &Path,
    publish: impl Fn(&Path, &Path, &mut Vec<String>) -> io::Result<()>,
) -> Result<Report> {
    let ardent = root.join(ARDENT_DIR);
    if !fs::symlink_metadata(&ardent)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err(format!("{} must be a directory", ardent.display()));
    }
    let mut initial = read_locked(&ardent.join(LOCK_FILE), || {
        validate_project(root, &ardent)?;
        inspect(&ardent, release)
    })?;
    if initial.packages.is_empty() && !initial.pending {
        return Ok(initial);
    }
    let _lock = match sync::lock(&ardent) {
        Ok(lock) => lock,
        Err(err) => {
            for plugin in std::mem::take(&mut initial.packages) {
                initial.errors.push(package_error(plugin.name, &err));
            }
            if initial.pending {
                initial
                    .errors
                    .push(format!("cannot recover plugin update: {err}"));
            }
            return Ok(initial);
        }
    };
    validate_project(root, &ardent)?;
    let mut warnings = Vec::new();
    let mut errors = Vec::new();
    let blocked = recover(&ardent, &mut warnings, &mut errors);
    let mut report = inspect(&ardent, release)?;
    report.warnings = warnings;
    report.errors.extend(errors);
    for plugin in std::mem::take(&mut report.packages) {
        if blocked.contains(&plugin.name) {
            continue;
        }
        match replace(
            plugin,
            &ardent,
            release,
            Scope::Project,
            &publish,
            &mut report.warnings,
        ) {
            Ok(()) => report.packages.push(plugin),
            Err(e) => report.errors.push(package_error(plugin.name, e)),
        }
    }
    Ok(report)
}

fn supply_dependencies(
    plugin: &ReleasePlugin,
    stage: &Path,
    root: &Path,
    release: &Path,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let candidate = InstalledPackages::discover(stage)
        .and_then(|packages| packages.selected_package(plugin.name))
        .map_err(|e| e.to_string())?
        .ok_or("missing staged package")?;
    if candidate.dependencies.is_empty() {
        return Ok(());
    }
    let source = release.parent().ok_or("missing release directory")?;
    let bundled = InstalledPackages::for_sync(source, None, None).map_err(|e| e.to_string())?;
    let user = xdg::config_dir();
    let mut missing = Vec::new();
    let graph = Resolution::resolve([plugin.name], |name| {
        if name == plugin.name {
            return Ok(Some(candidate.clone()));
        }
        let dependency = RELEASE.iter().find(|p| p.name == name);
        if let Some(dependency) = dependency {
            recover_one(root, dependency, warnings)?;
        }
        let installed =
            InstalledPackages::for_sync(root, user.as_deref(), None).map_err(|e| e.to_string())?;
        let existing = plugin::read_selected(&installed, user.as_deref(), name, || {
            verified_package(&installed, name)
        })?;
        if existing.is_some() {
            return Ok(existing);
        }
        let Some(dependency) = dependency else {
            return Ok(None);
        };
        missing.push(dependency);
        verified_package(&bundled, name)
    });
    if !graph.errors.is_empty() {
        return Err(graph.errors.join("\n"));
    }
    for dependency in missing.into_iter().rev() {
        install(dependency, root, release, Scope::Project, warnings)
            .map_err(|e| format!("{}: {e}", graph.chain(dependency.name)))?;
    }
    Ok(())
}

fn verified_package(packages: &InstalledPackages<'_>, name: &str) -> Result<Option<Package>> {
    let package = packages.selected_package(name).map_err(|e| e.to_string())?;
    if let Some(package) = &package {
        packages
            .verify_dependency(name, package.kind)
            .map_err(|e| e.to_string())?;
    }
    Ok(package)
}

fn replace(
    plugin: &ReleasePlugin,
    root: &Path,
    release: &Path,
    scope: Scope,
    publish: &impl Fn(&Path, &Path, &mut Vec<String>) -> io::Result<()>,
    warnings: &mut Vec<String>,
) -> Result<()> {
    let stage_dir = match scope {
        Scope::Project => "cache/tmp",
        Scope::User => "plugins",
    };
    let tmp = layout::create_dir(root, stage_dir).map_err(|e| e.to_string())?;
    let stage = Stage::new(&tmp).map_err(|e| e.to_string())?;
    let result = stage_candidate(plugin, root, release, stage.path()).and_then(|candidate| {
        if scope == Scope::Project {
            supply_dependencies(plugin, stage.path(), root, release, warnings)?;
        }
        let installed = root.join("plugins").join(plugin.name);
        prepare_access(&candidate, &installed)?;
        publish(&candidate, &installed, warnings).map_err(|e| e.to_string())
    });
    close_stage(stage, plugin.name, warnings);
    result
}

pub(crate) fn prepare_access(candidate: &Path, reference: &Path) -> Result<()> {
    #[cfg(unix)]
    let result = unix::preserve_access(candidate, reference);
    #[cfg(windows)]
    let result = windows::prepare_access(candidate, reference);
    result.map_err(|e| e.to_string())
}

pub(crate) fn install(
    plugin: &ReleasePlugin,
    root: &Path,
    release: &Path,
    scope: Scope,
    warnings: &mut Vec<String>,
) -> Result<()> {
    if InstalledPackages::discover(root)
        .and_then(|packages| plugin.installed(&packages))
        .map_err(|e| e.to_string())?
    {
        if plugin.differs(release, root).map_err(path_error)? {
            replace(plugin, root, release, scope, &publish, warnings)?;
        }
        return Ok(());
    }
    let plugins = root.join("plugins");
    if scope == Scope::Project {
        match layout::create_shared_dir(&plugins) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(path_error((plugins, err))),
        }
    }
    layout::create_dir(root, "plugins").map_err(|e| e.to_string())?;
    let destination = plugins.join(plugin.name);
    match destination.symlink_metadata() {
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(path_error((destination, err))),
        Ok(_) => {
            return Err(format!(
                "{} already belongs to another package",
                destination.display()
            ));
        }
    }
    let stage = Stage::new(&plugins).map_err(|e| e.to_string())?;
    let candidate = stage_candidate(plugin, root, release, stage.path())?;
    // A private staging directory has different inheritance from the installed package's parent.
    let mut template = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        template.permissions(fs::Permissions::from_mode(0o777));
    }
    let reference = template
        .prefix(".ardent-access-")
        .tempdir_in(&plugins)
        .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    if scope == Scope::Project {
        layout::inherit_directory_access(reference.path()).map_err(|err| err.to_string())?;
    }
    prepare_access(&candidate, reference.path())?;
    layout::publish_directory(&candidate, &destination)
        .map_err(|e| path_error((destination, e)))?;
    close_stage(stage, plugin.name, warnings);
    Ok(())
}

pub(crate) fn pending(root: &Path, name: &str) -> Result<bool> {
    transaction::pending(root, name).map_err(|e| e.to_string())
}

pub(crate) fn recover_one(
    root: &Path,
    plugin: &ReleasePlugin,
    warnings: &mut Vec<String>,
) -> Result<()> {
    if pending(root, plugin.name)? {
        transaction::recover(root, plugin, warnings).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn close_stage(stage: Stage, name: &str, warnings: &mut Vec<String>) {
    let path = stage.outer_path().to_owned();
    if let Err(err) = stage.close() {
        warnings.push(format!(
            "could not clean up staging files for {name} at {}: {err}",
            path.display()
        ));
    }
}

pub(crate) fn recover(
    ardent: &Path,
    warnings: &mut Vec<String>,
    errors: &mut Vec<String>,
) -> HashSet<&'static str> {
    let mut blocked = HashSet::new();
    for plugin in RELEASE {
        let result = recover_one(ardent, plugin, warnings);
        if let Err(err) = result {
            errors.push(format!("cannot recover {}: {err}", plugin.name));
            blocked.insert(plugin.name);
        }
    }
    blocked
}

fn stage_candidate(
    plugin: &ReleasePlugin,
    root: &Path,
    release: &Path,
    stage: &Path,
) -> Result<PathBuf> {
    plugin.install(release, root, stage).map_err(path_error)?;
    let packages = InstalledPackages::for_sync(stage, None, None).map_err(|e| e.to_string())?;
    match plugin.kind {
        PackageKind::Value => {
            packages
                .load_value(plugin.name)
                .map_err(|e| e.to_string())?
                .ok_or("missing staged value plugin")?;
        }
        PackageKind::View => {
            packages
                .load_view(plugin.name)
                .map_err(|e| e.to_string())?
                .ok_or("missing staged view")?;
        }
        PackageKind::Format => {
            let format = packages
                .load_format(plugin.name)
                .map_err(|e| e.to_string())?
                .ok_or("missing staged format")?;
            patterns::compile_defaults(
                root.parent().unwrap_or(root),
                &format.default_files,
                &format.default_prefixes,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(stage.join("plugins").join(plugin.name))
}

fn publish(candidate: &Path, installed: &Path, warnings: &mut Vec<String>) -> io::Result<()> {
    #[cfg(any(target_vendor = "apple", target_os = "linux", target_os = "android"))]
    {
        use rustix::fs::{self, CWD, RenameFlags};
        use rustix::io::Errno;
        match fs::renameat_with(CWD, candidate, CWD, installed, RenameFlags::EXCHANGE) {
            Ok(()) => return Ok(()),
            Err(Errno::NOTSUP | Errno::NOSYS | Errno::INVAL) => {}
            Err(err) => return Err(err.into()),
        }
    }
    transaction::portable(candidate, installed, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format::FormatPlugin;
    use std::fs::TryLockError;

    #[test]
    fn publication_holds_the_project_lock_and_a_failed_rename_preserves_the_package()
    -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let ardent = root.join(ARDENT_DIR);
        fs::create_dir(&ardent)?;
        fs::write(
            ardent.join("config.yaml"),
            "schema: 1\nformats: {}\nviews: {}\nexclude: []\n",
        )?;
        let release = release::release_dir().map_err(|(_, e)| e)?;
        let plugin = &RELEASE[0];
        plugin
            .install(&release, &ardent, &ardent)
            .map_err(|(_, e)| e)?;
        let installed = ardent.join("plugins").join(plugin.name);
        fs::write(installed.join("custom"), "local")?;
        let called = std::cell::Cell::new(false);
        let report = apply(root, &release, |candidate, target, warnings| {
            called.set(true);
            let lock = fs::File::open(ardent.join(LOCK_FILE))?;
            assert!(matches!(
                lock.try_lock_shared(),
                Err(TryLockError::WouldBlock)
            ));
            let marker = transaction::start(target, release::package_digest(candidate)?)?;
            fs::remove_dir_all(candidate)?;
            transaction::publish(candidate, target, &marker, warnings)
        })
        .map_err(io::Error::other)?;
        assert!(called.get());
        assert!(report.names().is_none());
        assert!(
            report
                .errors
                .iter()
                .any(|e| e.contains("cannot update markdown"))
        );
        assert_eq!(fs::read(installed.join("custom"))?, b"local");
        assert!(
            FormatPlugin::load(&ardent, plugin.name)
                .map_err(io::Error::other)?
                .is_some()
        );
        Ok(())
    }

    #[test]
    fn portable_publication_preserves_unrelated_files() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let installed = project.path().join("markdown");
        let stage = tempfile::tempdir_in(project.path())?;
        let candidate = stage.path().join("markdown");
        fs::create_dir(&installed)?;
        fs::create_dir(&candidate)?;
        fs::write(installed.join("old"), "old")?;
        fs::write(candidate.join("new"), "new")?;
        let collision = project.path().join(".ardent-update-markdown");
        fs::create_dir(&collision)?;
        fs::write(collision.join("local"), "mine")?;
        let mut warnings = Vec::new();
        assert_eq!(
            transaction::portable(&candidate, &installed, &mut warnings)
                .expect_err("collision")
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(collision.join("local"))?, b"mine");
        assert_eq!(fs::read(installed.join("old"))?, b"old");
        fs::rename(&collision, project.path().join("mine"))?;
        transaction::portable(&candidate, &installed, &mut warnings)?;
        assert!(warnings.is_empty());
        assert_eq!(fs::read(installed.join("new"))?, b"new");
        assert!(!installed.join("old").try_exists()?);
        assert!(!collision.try_exists()?);
        Ok(())
    }

    #[test]
    fn cleanup_warning_names_the_directory_left_behind() -> io::Result<()> {
        let parent = tempfile::tempdir()?;
        let stage = Stage::new(parent.path())?;
        let path = stage.outer_path().to_owned();
        #[cfg(unix)]
        {
            fs::rename(&path, parent.path().join("saved"))?;
            fs::write(&path, "occupied")?;
        }
        #[cfg(windows)]
        let _open = windows::pin_directory(stage.path())?;
        let mut warnings = Vec::new();
        close_stage(stage, "markdown", &mut warnings);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains(&path.display().to_string()));
        Ok(())
    }
}
