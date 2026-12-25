//! Open a real source file for the terminal or an embedded browser view.
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ardent_core::config::CompilationCache;
use ardent_core::properties::{EditKind, EditTarget, SaveError, SaveResult};
use ardent_core::structure::{self, Stamp, Structure};
use ardent_core::tags::TagDefinitions;
use ardent_format::{FormatPlugin, InstalledPackages, MAX_SOURCE_BYTES, PackageKind, patterns};
use ardent_tui::{Document, SingleFile};

use super::DocumentPlugins;
use crate::sync::Report;
use crate::sync::{actions, settings, source};
use crate::{plugin, xdg};
use ardent_eval::inherited;

#[cfg(test)]
mod tests;

pub(crate) fn run(path: &Path) -> io::Result<()> {
    ardent_tui::require_terminal()?;
    let result = (|| {
        let path = path.to_owned();
        let mut themes = super::ThemeWatcher::start(None)?;
        let mut invalid_selector = false;
        ardent_tui::load_single_file(
            move || open(&path, select_format(&path)?, |_| Ok(())),
            Default::default(),
            super::user_preferences(xdg::config_dir().as_deref()),
            || {
                Ok(themes.ready()?.map(|update| {
                    invalid_selector = update.invalid_selector;
                    update.palette
                }))
            },
        )?;
        if invalid_selector {
            return Err(io::Error::other("invalid user theme selector"));
        }
        Ok(())
    })();
    result.map_err(|error: io::Error| {
        io::Error::new(error.kind(), format!("{}: {error}", path.display()))
    })
}

fn select_format(path: &Path) -> io::Result<FormatPlugin> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("expected a file path"))?;
    let user = xdg::config_dir()
        .ok_or_else(|| io::Error::other("cannot locate user-installed formats"))?;
    let inventory = plugin::available_for_init(None).map_err(io::Error::other)?;
    let mut matching = Vec::new();
    for (name, package) in inventory {
        if package.kind == PackageKind::Format
            && patterns::compile(directory, &package.files)
                .map_err(io::Error::other)?
                .matched(path, false)
                .is_ignore()
        {
            matching.push(name);
        }
    }
    let name = match matching.as_slice() {
        [name] => name,
        [] => {
            return Err(io::Error::other(
                "no user-installed format matches this file",
            ));
        }
        _ => {
            return Err(io::Error::other(format!(
                "multiple user-installed formats match: {}",
                matching.join(", ")
            )));
        }
    };
    plugin::read_user(&user, name, || {
        let cache = settings::compilation_dir(directory, CompilationCache::User);
        let format = InstalledPackages::for_sync(&user, None, cache.as_deref())
            .and_then(|packages| packages.load_standalone_format(name))
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("format {name} disappeared"))?;
        if !patterns::compile(directory, &format.default_files)
            .map_err(|error| error.to_string())?
            .matched(path, false)
            .is_ignore()
        {
            return Err(format!("format {name} changed during selection"));
        }
        Ok(format)
    })
    .map_err(io::Error::other)
}

/// Open an embedded document and validate its complete proposed bytes before each source write.
pub(crate) fn open(
    path: &Path,
    plugin: FormatPlugin,
    validate: impl Fn(&[u8]) -> io::Result<()> + Send + Sync + 'static,
) -> io::Result<SingleFile> {
    let (session, document) = Session::start(path, plugin)?;
    let inspected_path = session.path.clone();
    let inspected_plugin = session.plugin.clone();
    let definitions = Arc::clone(&session.definitions);
    let session = Arc::new(Mutex::new(session));
    let loader = Arc::clone(&session);
    Ok(SingleFile::new(
        document,
        move || {
            let mut session = ardent_execution::acquire(&*loader)?;
            match session.refreshed.take() {
                Some(document) => Ok(document),
                None => session.reload(),
            }
        },
        move |node, revision| {
            let bytes = read_revision(&inspected_path, &inspected_plugin, revision)?;
            actions::inspect_single(
                inspected_plugin.clone(),
                &definitions,
                name(&inspected_path)?,
                &bytes,
                node,
                revision,
            )
        },
        move |target, value, active| {
            ardent_execution::acquire(&*session)?.save(target, value, active, &validate)
        },
    ))
}

struct Session {
    path: PathBuf,
    plugin: FormatPlugin,
    document_plugins: DocumentPlugins,
    definitions: Arc<TagDefinitions>,
    handle: File,
    refreshed: Option<Document>,
}

fn name(path: &Path) -> io::Result<&str> {
    path.file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::other("expected a UTF-8 file name"))
}

fn read_document(
    path: &Path,
    plugin: &mut FormatPlugin,
    document_plugins: &mut DocumentPlugins,
) -> io::Result<(Document, File)> {
    let name = name(path)?;
    let handle = source::open_regular(path)?;
    let metadata = handle.metadata()?;
    let bytes = source::read(&handle, metadata.len(), MAX_SOURCE_BYTES)?;
    let outline = plugin.outline(name, &bytes).map_err(io::Error::other)?;
    let stamp = Stamp {
        size: bytes.len() as u64,
        mtime: metadata.modified()?,
        hash: structure::content_hash(&bytes),
        format: plugin.name.clone(),
        format_version: plugin.version.clone(),
        format_hash: plugin.format_hash.clone(),
    };
    let structure = Structure::new(stamp, outline);
    let revision = source::file_revision(&handle, &structure.action_revision())?;
    let document = super::assemble(
        None,
        name,
        bytes,
        structure,
        document_plugins,
        revision,
        Default::default(),
    )?;
    Ok((document.render(None, name, document_plugins), handle))
}

fn read_revision(path: &Path, plugin: &FormatPlugin, revision: &str) -> io::Result<Vec<u8>> {
    let current = source::open_regular(path)?;
    let bytes = source::read(&current, current.metadata()?.len(), MAX_SOURCE_BYTES)?;
    let digest = structure::namespaced_action_revision(
        &structure::content_hash(&bytes),
        &plugin.name,
        &plugin.format_hash,
        &plugin.namespace,
    );
    if source::file_revision(&current, &digest)? != revision {
        return Err(io::Error::other("The source changed. Reopen the file."));
    }
    Ok(bytes)
}

impl Session {
    fn start(path: &Path, mut plugin: FormatPlugin) -> io::Result<(Self, Document)> {
        let path = std::path::absolute(path)?;
        let mut document_plugins = DocumentPlugins::new(vec![plugin.clone()]);
        document_plugins.compilation_dir = path
            .parent()
            .and_then(|directory| settings::compilation_dir(directory, CompilationCache::User));
        let (document, handle) = read_document(&path, &mut plugin, &mut document_plugins)?;
        if plugin.declares_formulas() || plugin.uses_list_tags() {
            let mut report = Report::default();
            report.browse_formats.push(plugin.clone());
            report
                .compilation_dir
                .clone_from(&document_plugins.compilation_dir);
            inherited::validate_requirements(&document.tag_definitions, &report)
                .map_err(io::Error::other)?;
        }
        Ok((
            Self {
                path,
                plugin,
                document_plugins,
                definitions: Arc::new(document.tag_definitions.clone()),
                handle,
                refreshed: None,
            },
            document,
        ))
    }

    fn reload(&mut self) -> io::Result<Document> {
        let (document, handle) =
            read_document(&self.path, &mut self.plugin, &mut self.document_plugins)?;
        self.handle = handle;
        Ok(document)
    }

    fn save(
        &mut self,
        target: &EditTarget,
        value: &str,
        active: &dyn Fn() -> bool,
        validate: &dyn Fn(&[u8]) -> io::Result<()>,
    ) -> SaveResult {
        let node = match target.kind.writer() {
            EditKind::Source { revision, .. } => {
                let bytes = read_revision(&self.path, &self.plugin, revision)?;
                let edit = actions::prepare_single_edit(
                    self.plugin.clone(),
                    &self.definitions,
                    name(&self.path)?,
                    &bytes,
                    target,
                    value,
                    active,
                )?;
                validate(&edit.bytes)?;
                source::replace_opened(&self.path, &self.handle, &bytes, &edit, || {
                    if active() {
                        Ok(())
                    } else {
                        Err(io::Error::other("Source edit cancelled"))
                    }
                })?;
                edit.path
            }
            EditKind::SyncDirectory(directory) => {
                let parent = self
                    .path
                    .parent()
                    .ok_or_else(|| io::Error::other("Missing source directory"))?;
                source::retry_directory(parent, directory, Some(&target.node))?;
                target.node.clone()
            }
            EditKind::RefreshSource => target.node.clone(),
            _ => return Err(io::Error::other("This edit requires a project.").into()),
        };
        self.refreshed = Some(self.reload().map_err(|error| SaveError::Reload {
            node_path: node.clone(),
            error: error.to_string(),
        })?);
        Ok(Some(node))
    }
}
