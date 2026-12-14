use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use ardent_core::{config, layout};
use ardent_format::InstalledPackages;
pub(crate) use ardent_format::Package;
use same_file::Handle;

use crate::release::{self, RELEASE, ReleasePlugin};
use crate::staging::Stage;
use crate::{project_root, sync, update, xdg};

pub(crate) mod dependencies;

type Result<T> = std::result::Result<T, String>;
const USER_LOCK: &str = "plugins.lock";

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Scope {
    User,
    Project,
}

impl Scope {
    pub(crate) fn from_project_flag(project: bool) -> Self {
        if project { Self::Project } else { Self::User }
    }

    fn location(self, cwd: &Path) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(cwd.to_owned()),
            Self::User => {
                xdg::config_dir().ok_or_else(|| "cannot locate user configuration".to_owned())
            }
        }
    }

    fn root(self, location: &Path) -> Result<PathBuf> {
        match self {
            Self::Project => Ok(sync::find_root(location)
                .map_err(|e| e.to_string())?
                .join(layout::ARDENT_DIR)),
            Self::User => resolve_user_root(location),
        }
    }
}

fn scope_root(cwd: &Path, scope: Scope) -> Result<PathBuf> {
    scope.root(&scope.location(cwd)?)
}

fn resolve_user_root(root: &Path) -> Result<PathBuf> {
    for ancestor in root.ancestors() {
        match ancestor.canonicalize() {
            Ok(path) => {
                return Ok(path.join(root.strip_prefix(ancestor).map_err(|e| e.to_string())?));
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("{}: {err}", ancestor.display())),
        }
    }
    Err(format!("cannot resolve {}", root.display()))
}

fn inventory(root: &Path, user: &BTreeMap<String, Package>) -> Result<BTreeMap<String, Package>> {
    let packages = InstalledPackages::discover(root).map_err(|e| e.to_string())?;
    let warn = |error| {
        let _ = writeln!(io::stderr().lock(), "ardent: warning: {error}");
    };
    let mut available = packages.inventory(|name| update::is_internal_entry(root, name), warn);
    for (name, package) in user {
        match packages.allows_user_package(name) {
            Ok(true) => {
                available.insert(name.clone(), package.clone());
            }
            Ok(false) => {}
            Err(error) => warn(error),
        }
    }
    Ok(available)
}

pub(crate) fn available_for_init(project: Option<&Path>) -> Result<BTreeMap<String, Package>> {
    let user = match xdg::config_dir() {
        Some(root) => scoped_inventory(&root, Scope::User)?,
        None => BTreeMap::new(),
    };
    match project {
        Some(root) => {
            update::read_locked(&lock_path(root, Scope::Project), || inventory(root, &user))
        }
        None => Ok(user),
    }
}

/// Keep the user installation stable through publication under the project lock.
pub(crate) fn verify_for_init(
    root: &Path,
    expected: &BTreeMap<String, Package>,
    selection: &dependencies::Resolution,
) -> Result<(Vec<String>, Option<File>)> {
    let user = xdg::config_dir();
    let inspect = || {
        let user_packages = match &user {
            Some(dir) => inventory(dir, &BTreeMap::new())?,
            None => BTreeMap::new(),
        };
        if &inventory(root, &user_packages)? != expected {
            return Err("installed plugins changed during selection; run init again".into());
        }
        let mut errors = Vec::new();
        let packages =
            InstalledPackages::for_sync(root, user.as_deref(), None).map_err(|e| e.to_string())?;
        for name in selection.required_by.keys() {
            let package = expected
                .get(name)
                .ok_or_else(|| format!("missing dependency {name}"))?;
            if let Err(error) = packages.verify_dependency(name, package.kind) {
                errors.push(format!("{}: {error}", selection.chain(name)));
            }
        }
        Ok(errors)
    };
    match &user {
        Some(dir) => update::read_guarded(&dir.join(USER_LOCK), inspect),
        None => Ok((inspect()?, None)),
    }
}

fn scoped_inventory(root: &Path, scope: Scope) -> Result<BTreeMap<String, Package>> {
    update::read_locked(&lock_path(root, scope), || {
        inventory(root, &BTreeMap::new())
    })
}

fn lock_path(root: &Path, scope: Scope) -> PathBuf {
    root.join(match scope {
        Scope::Project => layout::LOCK_FILE,
        Scope::User => USER_LOCK,
    })
}

pub(crate) fn list(cwd: &Path) -> Result<()> {
    let user = scope_root(cwd, Scope::User)?;
    let mut scopes = vec![("user", scoped_inventory(&user, Scope::User)?)];
    if let Some(project) =
        project_root::find(cwd).map_err(|(p, e)| format!("{}: {e}", p.display()))?
    {
        let root = project.join(layout::ARDENT_DIR);
        scopes.push(("project", scoped_inventory(&root, Scope::Project)?));
    }
    let mut out = io::stdout().lock();
    for (scope, packages) in scopes {
        for (name, package) in packages {
            writeln!(out, "{name}\t{}\t{scope}", package.version.escape_debug())
                .map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn lock(root: &Path, scope: Scope) -> Result<File> {
    if scope == Scope::Project {
        if !root.symlink_metadata().map_err(|e| e.to_string())?.is_dir() {
            return Err(format!("{} must be a directory", root.display()));
        }
        return sync::lock(root).map_err(|e| e.to_string());
    }
    let path = root.join(USER_LOCK);
    let lock = layout::open_lock(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    crate::execution::lock(|| lock.try_lock()).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(lock)
}

fn bundled(name: &str) -> Option<&'static ReleasePlugin> {
    RELEASE.iter().find(|p| p.name == name)
}

fn report_warnings(warnings: Vec<String>) {
    for warning in warnings {
        let _ = writeln!(io::stderr(), "ardent: warning: {warning}");
    }
}

fn recover(root: &Path, plugin: &ReleasePlugin) -> Result<()> {
    let mut warnings = Vec::new();
    let result = update::recover_one(root, plugin, &mut warnings);
    report_warnings(warnings);
    result
}

/// Recover the effective user copy before inspecting its manifest or component.
pub(crate) fn read_selected<T>(
    packages: &InstalledPackages<'_>,
    user: Option<&Path>,
    name: &str,
    read: impl Fn() -> Result<T>,
) -> Result<T> {
    if let Some(user) = user
        && packages
            .allows_user_package(name)
            .map_err(|e| e.to_string())?
    {
        return read_user(user, name, read);
    }
    read()
}

/// Readers of an older installation retry under the lock if its first writer arrived during discovery.
pub(crate) fn read_user<T>(root: &Path, name: &str, read: impl Fn() -> Result<T>) -> Result<T> {
    let user = resolve_user_root(root)?;
    let root = user.as_path();
    let plugin = bundled(name);
    let snapshot = update::read_locked(&root.join(USER_LOCK), || {
        if plugin.is_some() && update::pending(root, name)? {
            return Ok(None);
        }
        read().map(Some)
    })?;
    if let Some(value) = snapshot {
        return Ok(value);
    }
    let _lock = lock(root, Scope::User)?;
    if let Some(plugin) = plugin {
        recover(root, plugin)?;
    }
    read()
}

fn protect_release(root: &Path, release: &Path) -> Result<()> {
    let destination = root.join("plugins");
    if destination.try_exists().map_err(|e| e.to_string())?
        && release.try_exists().map_err(|e| e.to_string())?
        && same_file::is_same_file(&destination, release).map_err(|e| e.to_string())?
    {
        return Err(format!(
            "{} is the running release's package source",
            destination.display()
        ));
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Action<'a> {
    Install(&'a str),
    Remove(&'a str),
}

impl<'a> Action<'a> {
    fn name(self) -> &'a str {
        match self {
            Self::Install(name) | Self::Remove(name) => name,
        }
    }

    fn apply(self, root: &Path, release: &Path, scope: Scope) -> Result<()> {
        match self {
            Self::Install(name) => {
                let plugin =
                    bundled(name).ok_or_else(|| format!("unknown release plugin {name:?}"))?;
                install(root, release, plugin, scope)
            }
            Self::Remove(name) => remove(root, name),
        }
    }
}

/// Hold each directory's identity while the reader reviews the package checklist.
pub(crate) struct Selection {
    root: PathBuf,
    scope: Scope,
    location: PathBuf,
    anchor: (PathBuf, Handle),
    pub(crate) installed: BTreeMap<String, Package>,
    copies: BTreeMap<String, Handle>,
}

fn directory_handle(path: &Path) -> io::Result<Handle> {
    if !path.symlink_metadata()?.is_dir() {
        return Err(io::Error::other(format!(
            "{} must be a directory",
            path.display()
        )));
    }
    Handle::from_path(path)
}

fn handle(path: &Path) -> Result<Handle> {
    directory_handle(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn anchor(root: &Path) -> Result<(PathBuf, Handle)> {
    for dir in root.ancestors() {
        match directory_handle(dir) {
            Ok(handle) => return Ok((dir.to_owned(), handle)),
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("{}: {err}", dir.display())),
        }
    }
    Err(format!("cannot locate {}", root.display()))
}

impl Selection {
    pub(crate) fn capture(cwd: &Path, scope: Scope) -> Result<Self> {
        Self::at(scope.location(cwd)?, scope)
    }

    fn at(location: PathBuf, scope: Scope) -> Result<Self> {
        let root = scope.root(&location)?;
        update::read_locked(&lock_path(&root, scope), || {
            let anchor = anchor(&root)?;
            let installed = inventory(&root, &BTreeMap::new())?;
            let copies = installed
                .keys()
                .map(|name| Ok((name.clone(), handle(&root.join("plugins").join(name))?)))
                .collect::<Result<_>>()?;
            Ok(Self {
                root: root.clone(),
                scope,
                location: location.clone(),
                anchor,
                installed,
                copies,
            })
        })
    }

    pub(crate) fn apply(self, actions: &[Action<'_>]) -> Result<()> {
        if actions.is_empty() {
            return Ok(());
        }
        let changed = || {
            format!(
                "{} changed during plugin selection; reopen the picker",
                self.root.display()
            )
        };
        if self.scope.root(&self.location)? != self.root || anchor(&self.root)? != self.anchor {
            return Err(changed());
        }
        if self.anchor.0 != self.root {
            let parent = self.root.parent().ok_or_else(changed)?;
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            // An installation another process created after selection belongs to that process.
            fs::create_dir(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        }
        let confirmed = handle(&self.root)?;
        let verify = || {
            if handle(&self.scope.root(&self.location)?)? != confirmed
                || handle(&self.root)? != confirmed
                || handle(&self.anchor.0)? != self.anchor.1
            {
                return Err(changed());
            }
            Ok(())
        };
        let _lock = lock(&self.root, self.scope)?;
        verify()?;
        for action in actions {
            let name = action.name();
            let path = self.root.join("plugins").join(name);
            match (self.copies.get(name), directory_handle(&path)) {
                (Some(original), Ok(current)) if *original == current => {}
                (None, Err(err)) if err.kind() == io::ErrorKind::NotFound => {}
                _ => {
                    return Err(format!(
                        "{} changed during plugin selection; reopen the picker",
                        path.display()
                    ));
                }
            }
        }
        drop(self.copies);
        let release = release_path(&self.root)?;
        for action in actions {
            verify()?;
            action.apply(&self.root, &release, self.scope)?;
        }
        Ok(())
    }
}

fn release_path(root: &Path) -> Result<PathBuf> {
    let release = release::release_dir().map_err(|(p, e)| format!("{}: {e}", p.display()))?;
    protect_release(root, &release)?;
    Ok(release)
}

pub(crate) fn run(cwd: &Path, scope: Scope, action: Action<'_>) -> Result<()> {
    let name = action.name();
    config::check_plugin_name(name).map_err(|e| e.to_string())?;
    let root = scope_root(cwd, scope)?;
    if matches!(action, Action::Install(_)) {
        if bundled(name).is_none() {
            return Err(format!("unknown release plugin {name:?}"));
        }
        if scope == Scope::User {
            fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
        }
    } else if !root.try_exists().map_err(|e| e.to_string())? {
        return Err(format!(
            "plugin {name:?} is not installed at {}",
            root.display()
        ));
    }
    let _lock = lock(&root, scope)?;
    action.apply(&root, &release_path(&root)?, scope)
}

/// Keep bundled user packages on the same release when different Cargo roots install concurrently.
pub(crate) fn refresh_bundled(cwd: &Path) -> Result<()> {
    let root = scope_root(cwd, Scope::User)?;
    fs::create_dir_all(&root).map_err(|e| format!("{}: {e}", root.display()))?;
    let _lock = lock(&root, Scope::User)?;
    let release = release_path(&root)?;
    for plugin in RELEASE {
        install(&root, &release, plugin, Scope::User)?;
    }
    Ok(())
}

fn install(root: &Path, release: &Path, plugin: &ReleasePlugin, scope: Scope) -> Result<()> {
    recover(root, plugin)?;
    let mut warnings = Vec::new();
    let result = update::install(plugin, root, release, scope, &mut warnings);
    report_warnings(warnings);
    result.map_err(|e| format!("cannot install {}: {e}", plugin.name))
}

fn remove(root: &Path, name: &str) -> Result<()> {
    if let Some(plugin) = bundled(name) {
        recover(root, plugin)?;
    }
    let present = InstalledPackages::discover(root)
        .and_then(|packages| packages.contains_package(name))
        .map_err(|e| e.to_string())?;
    if !present {
        return Err(format!(
            "plugin {name:?} is not installed at {}",
            root.display()
        ));
    }
    let plugins = root.join("plugins");
    let stage = Stage::new(&plugins).map_err(|e| e.to_string())?;
    let path = plugins.join(name);
    fs::rename(&path, stage.path().join(name)).map_err(|e| format!("{}: {e}", path.display()))?;
    stage
        .close()
        .map_err(|e| format!("removed {name}, could not clean up its files: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn view(root: &Path) -> io::Result<PathBuf> {
        let package = root.join("plugins/comments");
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("plugin.yaml"),
            "schema: 1\nkind: view\nname: comments\nversion: '1'\ncomponent: view.wasm\n",
        )?;
        Ok(package)
    }

    #[test]
    fn picker_cannot_remove_a_copy_from_a_replacement_project() -> Result<()> {
        let project = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = project.path().join(layout::ARDENT_DIR);
        view(&root).map_err(|e| e.to_string())?;
        let selection = Selection::capture(project.path(), Scope::Project)?;
        fs::rename(&root, project.path().join("previous")).map_err(|e| e.to_string())?;
        let replacement = view(&root).map_err(|e| e.to_string())?;
        assert!(selection.apply(&[Action::Remove("comments")]).is_err());
        assert!(replacement.join("plugin.yaml").is_file());
        assert!(!root.join("cache").exists());
        Ok(())
    }

    #[test]
    fn concurrent_reinstall_at_the_same_version_invalidates_removal() -> Result<()> {
        let project = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = project.path().join(layout::ARDENT_DIR);
        let original = view(&root).map_err(|e| e.to_string())?;
        let selection = Selection::capture(project.path(), Scope::Project)?;
        fs::rename(original, project.path().join("old")).map_err(|e| e.to_string())?;
        let replacement = view(&root).map_err(|e| e.to_string())?;
        assert!(selection.apply(&[Action::Remove("comments")]).is_err());
        assert!(replacement.join("plugin.yaml").is_file());
        Ok(())
    }

    #[test]
    fn a_new_user_installation_invalidates_an_empty_picker() -> Result<()> {
        let parent = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = parent.path().join("config/ardent");
        let selection = Selection::at(root.clone(), Scope::User)?;
        assert!(!root.exists());
        view(&root).map_err(|e| e.to_string())?;
        assert!(selection.apply(&[Action::Install("rust")]).is_err());
        assert!(!root.join(USER_LOCK).exists());
        assert!(!root.join("plugins/rust").exists());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn a_redirected_user_configuration_cannot_remove_either_copy() -> Result<()> {
        let parent = tempfile::tempdir().map_err(|e| e.to_string())?;
        let link = parent.path().join("ardent");
        let first = parent.path().join("first");
        let second = parent.path().join("second");
        let first_copy = view(&first).map_err(|e| e.to_string())?;
        let second_copy = view(&second).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(&first, &link).map_err(|e| e.to_string())?;
        let selection = Selection::at(link.clone(), Scope::User)?;
        fs::remove_file(&link).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(second, link).map_err(|e| e.to_string())?;
        assert!(selection.apply(&[Action::Remove("comments")]).is_err());
        assert!(first_copy.is_dir() && second_copy.is_dir());
        Ok(())
    }

    #[test]
    fn a_reader_retries_a_legacy_installation_when_its_first_writer_arrives() -> Result<()> {
        let user = tempfile::tempdir().map_err(|e| e.to_string())?;
        let reads = Cell::new(0);
        let version = read_user(user.path(), "markdown", || {
            reads.set(reads.get() + 1);
            if reads.get() == 1 {
                let _writer = lock(user.path(), Scope::User)?;
                return Ok("before");
            }
            let probe = File::options()
                .write(true)
                .open(user.path().join(USER_LOCK))
                .map_err(|e| e.to_string())?;
            assert!(matches!(
                probe.try_lock(),
                Err(fs::TryLockError::WouldBlock)
            ));
            Ok("after")
        })?;
        assert_eq!(version, "after");
        assert_eq!(reads.get(), 2);
        Ok(())
    }
}
