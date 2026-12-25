//! View packages that can contribute to the proposed heading edit.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::Path;

use ardent_format::{InstalledPackages, PluginError, ViewPlugin};

use crate::sync::{
    self, settings,
    views::{Files, plugin_name, tags},
};
use crate::{update, xdg};

#[derive(Default)]
pub(super) struct ViewPlugins {
    pub loaded: Vec<ViewPlugin>,
    pub invalid: HashSet<String>,
}

impl ViewPlugins {
    pub fn load(dir: &Path, text: &str, files: &Files) -> io::Result<Self> {
        let names = files
            .keys()
            .filter(|path| !tags::is_tag_file(path))
            .map(|path| plugin_name(path))
            .collect::<io::Result<BTreeSet<_>>>()?;
        let mut plugins = Self::default();
        if names.is_empty() {
            return Ok(plugins);
        }
        let root = dir
            .parent()
            .ok_or_else(|| io::Error::other("Missing project root"))?;
        let user = xdg::config_dir();
        let (config, _) =
            settings::resolve_text(root, user.as_deref(), text, settings::Read::Browse)
                .map_err(|e| io::Error::other(e.to_string()))?;
        let cache = settings::compilation_dir(root, config.compilation_cache.unwrap_or_default());
        let packages = InstalledPackages::for_sync(dir, user.as_deref(), cache.as_deref())
            .map_err(io::Error::other)?;
        for error in packages
            .check_other_manifests(|name| !names.contains(name) || config.views.contains_key(name))
        {
            if let PluginError::Manifest { path, .. } = error
                && let Some(name) = path
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|n| n.to_str())
            {
                plugins.invalid.insert(name.to_owned());
            }
        }
        // A plugin can read an outline or backlink without a literal reference to that file.
        for name in names {
            if update::pending(dir, name).map_err(io::Error::other)? {
                plugins.invalid.insert(name.to_owned());
            } else if config.views.contains_key(name) {
                match sync::read_package(root, user.as_deref(), name, &mut plugins.invalid, || {
                    packages.load_view(name)
                }) {
                    Ok(Some(plugin)) => plugins.loaded.push(plugin),
                    Ok(None) => {}
                    Err(_) => {
                        plugins.invalid.insert(name.to_owned());
                    }
                }
            }
        }
        Ok(plugins)
    }

    pub fn revisions(&self, contributors: &BTreeSet<String>) -> BTreeMap<&str, &str> {
        self.loaded
            .iter()
            .filter(|plugin| contributors.contains(&plugin.name))
            .map(|view| (view.name.as_str(), view.revision_hash.as_str()))
            .collect()
    }
}
