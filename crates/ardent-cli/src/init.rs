//! Select the plugins enabled in a new or existing project.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use same_file::Handle;

use ardent_core::config::{self, Config};
use ardent_core::layout::{self, ARDENT_DIR};

use crate::picker::{self, Mode, Row};
use crate::plugin::{self, Package};
use crate::staging::Stage;
use crate::{project_root, sync, update};
use ardent_format::PackageKind;

mod enablement;

const INITIAL: &str = "schema: 1\nformats: {}\nviews: {}\nexclude: []\n";

pub fn run(project: &Path) -> Result<(), String> {
    let root = Path::new(".").join(ARDENT_DIR);
    let root = root.as_path();
    let existing = project_handle(project, root)?;
    picker::require_terminal("init")?;
    let path = root.join(config::FILE_NAME);
    let original = if existing.is_some() {
        read_config(&path)?
    } else {
        INITIAL.to_owned()
    };
    let parse = |text: &str| sync::settings::project(root, text, sync::settings::Read::Full);
    let config = parse(&original).map_err(|err| format!("{}: {err}", path.display()))?;
    sync::validate_patterns(project, &config)
        .map_err(|err| format!("{}: {err}", project.join(&path).display()))?;
    let installed = plugin::available_for_init(existing.as_ref().map(|_| root))?;
    let mut rows = enabled_rows(&config, &installed);
    loop {
        picker::checklist("Enabled plugins", &mut rows, Mode::Enable(&installed))?;
        let selection = picker::dependencies(&rows, &installed);
        if !selection.errors.is_empty() {
            report_errors(selection.errors)?;
            continue;
        }
        if env::current_dir().map_err(|err| err.to_string())? != project {
            return Err(format!(
                "working directory {} moved during plugin selection; run init again",
                project.display()
            ));
        }
        if project_handle(project, root)? != existing {
            return Err(format!(
                "{} changed during plugin selection; run init again",
                root.display()
            ));
        }
        let mut selected = config.clone();
        apply_selection(&mut selected, &rows, &installed);
        let unchanged = existing.is_some() && selected == config;
        let local = existing.as_ref().map(|_| root);
        let _project_guard = local
            .filter(|_| !unchanged)
            .map(sync::lock)
            .transpose()
            .map_err(|err| err.to_string())?;
        let (errors, _user_guard) = plugin::verify_for_init(root, &installed, &selection)?;
        if !errors.is_empty() {
            report_errors(errors)?;
            continue;
        }
        if unchanged {
            return Ok(());
        }
        let contents = enablement::edit_with(&original, &config, &selected, parse)
            .map_err(|err| format!("{}: {err}", path.display()))?;
        if let Some(identity) = existing {
            return update_config(root, &identity, &path, &original, &contents);
        }
        return create_project(root, &contents).map_err(|err| format!("{}: {err}", root.display()));
    }
}

fn report_errors(errors: Vec<String>) -> Result<(), String> {
    writeln!(io::stderr(), "{}", errors.join("\n")).map_err(|e| e.to_string())
}

fn project_handle(project: &Path, root: &Path) -> Result<Option<Handle>, String> {
    match fs::symlink_metadata(root) {
        Ok(meta) if meta.is_dir() => {
            return Handle::from_path(root)
                .map(Some)
                .map_err(|err| format!("{}: {err}", root.display()));
        }
        Ok(_) => {
            return Err(format!(
                "{} already exists and is not a project directory",
                root.display()
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => return Err(format!("{}: {err}", root.display())),
    }
    if let Some(parent) = project.parent()
        && let Some(outer) = project_root::find(parent)
            .map_err(|(path, err)| format!("{}: {err}", path.display()))?
    {
        return Err(format!(
            "this directory is inside the Ardent project at {}",
            outer.display()
        ));
    }
    Ok(None)
}

fn read_config(path: &Path) -> Result<String, String> {
    let metadata =
        fs::symlink_metadata(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!("{} must be a regular file", path.display()));
    }
    fs::read_to_string(path).map_err(|err| format!("{}: {err}", path.display()))
}

fn enabled_rows(config: &Config, installed: &BTreeMap<String, Package>) -> Vec<Row> {
    let names: BTreeSet<_> = installed
        .keys()
        .chain(config.formats.keys())
        .chain(config.views.keys())
        .chain(config.value_plugins.keys())
        .collect();
    names
        .into_iter()
        .map(|name| Row {
            name: name.clone(),
            checked: config.formats.contains_key(name)
                || config.views.contains_key(name)
                || config.value_plugins.contains_key(name),
            missing: installed.get(name).is_none_or(|package| {
                (config.formats.contains_key(name) && package.kind != PackageKind::Format)
                    || (config.value_plugins.contains_key(name)
                        && package.kind != PackageKind::Value)
                    || (config.views.contains_key(name) && package.kind != PackageKind::View)
            }),
        })
        .collect()
}

fn apply_selection(config: &mut Config, rows: &[Row], installed: &BTreeMap<String, Package>) {
    for row in rows {
        let name = &row.name;
        let was_enabled = config.formats.contains_key(name)
            || config.views.contains_key(name)
            || config.value_plugins.contains_key(name);
        if row.missing || row.checked == was_enabled {
            continue;
        }
        if !row.checked {
            config.formats.remove(name);
            config.views.remove(name);
            config.value_plugins.remove(name);
            continue;
        }
        match installed[name].kind {
            PackageKind::Value => {
                config.value_plugins.entry(name.clone()).or_default();
            }
            PackageKind::View => {
                config.views.entry(name.clone()).or_default();
            }
            PackageKind::Format => {
                config.formats.entry(name.clone()).or_default();
            }
        }
    }
}

fn update_config(
    root: &Path,
    identity: &Handle,
    path: &Path,
    original: &str,
    contents: &str,
) -> Result<(), String> {
    let tmp = layout::create_dir(root, "cache/tmp").map_err(|err| err.to_string())?;
    let stage = Stage::new(&tmp).map_err(|err| format!("{}: {err}", tmp.display()))?;
    let staged = stage.path().join(config::FILE_NAME);
    let mut candidate = fs::File::create_new(&staged).map_err(|err| err.to_string())?;
    candidate
        .write_all(contents.as_bytes())
        .map_err(|err| err.to_string())?;
    candidate.sync_all().map_err(|err| err.to_string())?;
    drop(candidate);
    update::prepare_access(&staged, path)?;
    let current = Handle::from_path(root).map_err(|err| format!("{}: {err}", root.display()))?;
    if &current != identity || read_config(path)? != original {
        return Err(format!(
            "{} changed during plugin selection; run init again",
            path.display()
        ));
    }
    fs::rename(&staged, path).map_err(|err| format!("{}: {err}", path.display()))?;
    #[cfg(unix)]
    fs::File::open(root)
        .and_then(|dir| dir.sync_all())
        .map_err(|err| err.to_string())?;
    Ok(())
}

fn create_project(root: &Path, contents: &str) -> io::Result<()> {
    // Publish both files together. A concurrent init can never observe a half-created project.
    let stage = tempfile::tempdir_in(".")?;
    let candidate = stage.path().join(ARDENT_DIR);
    fs::create_dir(&candidate)?;
    layout::write_atomic(&candidate, ".gitignore", layout::PROJECT_GITIGNORE)?;
    layout::write_atomic(&candidate, config::FILE_NAME, contents.as_bytes())?;
    layout::remove_empty_cache(&candidate)?;
    layout::publish_directory(&candidate, root)
}
