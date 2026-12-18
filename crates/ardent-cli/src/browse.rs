//! Connect the terminal browser to project discovery, sync, and the source files on disk.

use ardent_core::project_tags::TagHost;
use ardent_core::properties::EditTarget;
use ardent_core::view::{DeletedSubtree, ViewFile};
pub(crate) use computed::inherited::{tag_results, validate_receivers, validate_requirements};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::process::ExitCode;
use std::sync::{Arc, Mutex, mpsc};

use ardent_core::config::{self, BrowserPreferences};
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::outline::{self, Outline};
use ardent_core::structure::{self, Structure};
use ardent_core::tags::{DeclarationValue, RequiredValueError, TagDefinitions, ValueType};
use ardent_format::{FormatPlugin, MAX_SOURCE_BYTES, NodeFunctions, ValuePlugins, ViewPlugin};
use ardent_tui::{BrowserTheme, BrowserUpdate, Document};

use crate::sync;

mod commands;
mod computed;
pub(crate) use computed::predicates;
#[cfg(test)]
mod computed_tests;
mod details;
mod properties;
mod refresh;
mod settings;
pub(crate) mod single;
mod source_edits;
#[cfg(test)]
mod tag_catalog;
mod theme;
mod watch;

use crate::sync::{source, views::SourceViews};
use details::{DocumentPlugins, Documents};
use refresh::{Preview, Refresh, Revision};
use theme::ThemeWatcher;

pub(crate) fn run(working_dir: &Path) -> io::Result<ExitCode> {
    ardent_tui::require_terminal()?;
    let root = sync::find_root(working_dir).map_err(|err| io::Error::other(err.to_string()))?;
    let project = sync::Project::new(root.clone());
    let mut themes = ThemeWatcher::start(Some(&project))?;
    let mut refresh = Refresh::start(project.clone())?;
    let mut invalid_selector = false;
    let mut failed = false;
    let settings_cache = Arc::new(Mutex::new(None));
    let settings_plugins = settings_cache.clone();
    let settings_root = root.clone();
    let settings_yaml = Mutex::new(None);
    let (observed, previews) = mpsc::channel();
    let save_project = project.clone();
    let catalog_project = project.clone();
    let (saved_definitions, after_save) = mpsc::channel();
    let documents = Arc::new(Documents::new(
        DocumentPlugins::with_positions(project.positions.clone()),
        after_save,
    ));
    let current = documents.clone();
    let mut actions = project.clone();
    actions.saved_tag_definitions = Some(saved_definitions.clone());
    actions.tag_edit_lock = sync::TagEditLock::Try;
    let browse_conflicts = project.browse_conflicts.clone();
    ardent_tui::run_with_agent(
        None,
        BrowserTheme::default(),
        user_preferences(crate::xdg::config_dir().as_deref()),
        move |path| {
            current.open(|plugins| {
                let mut document = if path == ardent_tui::COMMAND_CATALOG {
                    commands::open(&catalog_project, plugins)?
                } else if path == ardent_tui::TAG_CATALOG {
                    let catalog = catalog_project.catalog(&|| !ardent_execution::cancelled())?;
                    let (references, uses) =
                        property_services(&root, plugins, &catalog.definitions);
                    Document::tag_catalog(catalog, references, uses)
                } else {
                    let mut document = open_document(&root, path, plugins, |preview| {
                        if !ardent_execution::cancelled() {
                            let _ = observed.send(preview);
                        }
                    })?;
                    let project = catalog_project.clone();
                    document.tag_choices = Some(Arc::new(move || project.tag_choices()));
                    document
                };
                let project = catalog_project.clone();
                document.property_catalog =
                    Some(Arc::new(move |active| project.property_catalog(active)));
                Ok(document)
            })
        },
        |open_path| {
            if refresh.servers_ready() && open_path == Some(ardent_tui::COMMAND_CATALOG) {
                return Ok(Some(BrowserUpdate::CommandCatalogReady));
            }
            if open_path.is_none() {
                documents.clear();
            }
            if let Some(update) = themes.ready()? {
                invalid_selector = update.invalid_selector;
                return Ok(Some(BrowserUpdate::Theme(update.palette)));
            }
            Ok(refresh
                .ready(
                    open_path.filter(|path| {
                        !matches!(*path, ardent_tui::TAG_CATALOG | ardent_tui::COMMAND_CATALOG)
                    }),
                    previews.try_iter().last(),
                )?
                .map(|event| {
                    let (update, startup) = match event {
                        refresh::Event::StartupStatus(message) => {
                            return BrowserUpdate::StartupStatus(message);
                        }
                        refresh::Event::Files(update, startup) => (update, startup),
                        refresh::Event::Prepared { format, error } => {
                            return BrowserUpdate::Prepared { format, error };
                        }
                    };
                    failed = update.failed;
                    browse_conflicts
                        .write()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone_from(&update.conflicting_tag_nodes);
                    *settings_cache.lock().unwrap_or_else(|e| e.into_inner()) =
                        update.compilation_dir.clone();
                    let files = update.files.clone();
                    documents.update(update);
                    themes.recheck();
                    match startup {
                        Some(formats) => BrowserUpdate::Startup { files, formats },
                        None => BrowserUpdate::Files(files),
                    }
                }))
        },
        move |target, value, active| {
            sync::views::save_edit_with_result(
                &save_project,
                target,
                value,
                active,
                |definitions| {
                    let _ = saved_definitions.send(definitions);
                },
            )
        },
        (actions, project, move |scope| {
            let cache_dir = settings_plugins
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let mut yaml = ardent_execution::acquire(&settings_yaml)?;
            let yaml = match &mut *yaml {
                Some(format) => format,
                slot => slot.insert(crate::release::settings_format(
                    &settings_root.join(ARDENT_DIR),
                    cache_dir.as_deref(),
                )?),
            };
            settings::open(&settings_root, scope, yaml)
        }),
    )?;
    Ok(if failed || invalid_selector {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn user_preferences(user_dir: Option<&Path>) -> Result<BrowserPreferences, String> {
    let Some(dir) = user_dir else {
        return Ok(BrowserPreferences::default());
    };
    let path = dir.join(config::FILE_NAME);
    match fs::read_to_string(&path) {
        Ok(text) => BrowserPreferences::from_yaml(&text)
            .map_err(|error| format!("{}: browser: {error}", path.display())),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(BrowserPreferences::default()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

fn property_services(
    root: &Path,
    plugins: &DocumentPlugins,
    tag_definitions: &TagDefinitions,
) -> (ardent_tui::ReferenceChoices, ardent_tui::PropertyUses) {
    let reference_choices = sync::views::reference_choices::for_document(
        root.join(ARDENT_DIR),
        plugins.sources.clone(),
        tag_definitions.clone(),
    );
    let property_dir = root.join(ARDENT_DIR);
    let choice_sources = plugins.sources.clone();
    let uses = ardent_tui::PropertyUses::new(move |target| {
        sync::views::choice_edit::uses(&property_dir, target, &choice_sources)
    });
    (reference_choices, uses)
}

fn open_document(
    root: &Path,
    path: &str,
    plugins: &mut DocumentPlugins,
    observed: impl FnOnce(Preview),
) -> io::Result<Document> {
    // A successful definition save reloads the document before its watcher event arrives.
    let text = fs::read_to_string(root.join(ARDENT_DIR).join(config::FILE_NAME))?;
    let config =
        sync::settings::project(&root.join(ARDENT_DIR), &text, sync::settings::Read::Browse)
            .map_err(io::Error::other)?;
    let mut definitions = config.tag_definitions;
    definitions.use_format_metadata(&plugins.tag_definitions);
    plugins.tag_definitions = definitions;
    load(root, path, plugins, observed)
}

pub(crate) fn check_calculation(doc: &Document, path: &str, key: &str) -> io::Result<()> {
    if calculation_present(doc, path, key)? {
        return Ok(());
    }
    Err(missing_value(path, key))
}

pub(crate) fn missing_value(path: &str, key: &str) -> io::Error {
    io::Error::other(format!("{path}: {key}: {}", RequiredValueError::Missing))
}

pub(crate) fn calculation_present(doc: &Document, path: &str, key: &str) -> io::Result<bool> {
    let node = doc
        .outline
        .nodes
        .iter()
        .position(|node| node.path == path)
        .ok_or_else(|| io::Error::other(format!("Missing receiver {path}")))?;
    for (&(i, row), id) in doc.declarations.range((node, 0)..=(node, usize::MAX)) {
        let declaration = doc.view_declarations.get(id).unwrap_or(id);
        let local = key.strip_prefix("@self.").is_some_and(|name| {
            declaration
                .strip_prefix("@self:")
                .and_then(|id| id.split_once('.'))
                .is_some_and(|(_, member)| member == name)
        });
        if (declaration == key || local)
            && let Some(value) = doc.properties.get(&i).and_then(|rows| rows.get(row))
            && let Some((_, mut def)) = doc.property_definition(i, row)
        {
            match doc.requirement_errors.get(&(i, row)) {
                Some(RequiredValueError::Missing) => return Ok(false),
                Some(error) => return Err(io::Error::other(format!("{path}: {key}: {error}"))),
                None => {}
            }
            def.required = true;
            if def.parse(&value.value).is_some() {
                return Ok(true);
            }
        }
    }
    Err(io::Error::other(format!(
        "{path}: required calculation or provider for {key} has no valid result"
    )))
}

fn candidate_plugins(
    report: &sync::Report,
    definitions: &TagDefinitions,
    formats: Vec<FormatPlugin>,
    views: &[ViewPlugin],
) -> DocumentPlugins {
    let mut plugins = DocumentPlugins::new(formats);
    plugins.views = views.to_vec();
    plugins
        .conflicting_tag_nodes
        .clone_from(&report.conflicting_tag_nodes);
    plugins.tag_definitions = definitions.clone();
    plugins.compilation_dir.clone_from(&report.compilation_dir);
    plugins.computed.set_values(report.values.clone());
    plugins
}

pub(crate) fn source_candidate(
    root: Option<&Path>,
    file: &str,
    bytes: &[u8],
    outline: Outline,
    format: &FormatPlugin,
    report: &sync::Report,
    views: SourceViews,
) -> io::Result<Document> {
    action_candidate(root, file, bytes, outline, format, report, views).map(|(doc, _)| doc)
}

impl DocumentPlugins {
    fn take_context(&mut self) -> predicates::ActionContext {
        predicates::ActionContext {
            inputs: std::mem::take(&mut self.receiver),
            programs: std::mem::take(&mut self.computed),
        }
    }
}

pub(crate) fn action_candidate(
    root: Option<&Path>,
    file: &str,
    bytes: &[u8],
    outline: Outline,
    format: &FormatPlugin,
    report: &sync::Report,
    views: SourceViews,
) -> io::Result<(Document, predicates::ActionContext)> {
    let mut plugins = candidate_plugins(
        report,
        &report.tag_definitions,
        report.browse_formats.clone(),
        &report.views,
    );
    plugins.stored_candidate = views.stored;
    let stamp = structure::Stamp {
        size: bytes.len() as u64,
        mtime: std::time::SystemTime::UNIX_EPOCH,
        hash: structure::content_hash(bytes),
        format: format.name.clone(),
        format_version: format.version.clone(),
        format_hash: format.format_hash.clone(),
    };
    let structure = Structure::new(stamp, outline);
    let revision = structure.action_revision();
    let doc = assemble(
        root,
        file,
        bytes.to_owned(),
        structure,
        &mut plugins,
        revision,
        Some((None, views.tags)),
    )?;
    Ok((doc, plugins.take_context()))
}

pub(crate) fn check_view_rules(
    dir: &Path,
    report: &sync::Report,
    target: &EditTarget,
    view: &ViewFile,
    declaration: &str,
    draft: &str,
) -> io::Result<()> {
    use ardent_core::tags::TAG_VIEW;
    let defs = &report.tag_definitions;
    if !defs.has_invariants() && !defs.has_preconditions() {
        return Ok(());
    }
    let mut plugins = candidate_plugins(report, defs, report.browse_formats.clone(), &report.views);
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing project root"))?;
    let before = load(root, &target.file, &mut plugins, |_| {})?;
    let args = [declaration.to_owned(), draft.to_owned()];
    let mut context = plugins.take_context();
    for id in predicates::edit_actions(target, draft) {
        predicates::check(
            &before,
            &mut context,
            &target.node,
            predicates::Invocation {
                id,
                arguments: &args,
            },
            predicates::Phase::Execution,
        )?;
    }
    if !defs.has_invariants() {
        return Ok(());
    }
    plugins.computed = context.programs;
    let candidate = if target.plugin == TAG_VIEW {
        Some((None, view.clone()))
    } else {
        plugins
            .stored_candidate
            .insert(target.plugin.clone(), view.clone());
        None
    };
    let after = load_candidate(root, &target.file, &mut plugins, |_| {}, candidate)?;
    predicates::validate_change(
        &before.invariant_failures,
        &after.invariant_failures,
        Some(&target.node),
    )
}

pub(crate) fn requirement_candidate(
    dir: &Path,
    report: &sync::Report,
    defs: &TagDefinitions,
    path: &str,
    view: ViewFile,
) -> io::Result<Document> {
    requirement_candidates(dir, report, defs)?(path, view)
}

pub(crate) fn requirement_candidates<'a>(
    dir: &'a Path,
    report: &sync::Report,
    defs: &TagDefinitions,
) -> io::Result<impl FnMut(&str, ViewFile) -> io::Result<Document> + use<'a>> {
    let mut plugins = candidate_plugins(report, defs, report.browse_formats.clone(), &report.views);
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing project root"))?;
    Ok(
        move |path: &str, view| {
            load_candidate(root, path, &mut plugins, |_| {}, Some((None, view)))
        },
    )
}

/// Only load the previous values if a changed default could have broken a calculation.
pub(crate) fn check_child_calculations(
    dir: &Path,
    report: &sync::Report,
    file: &str,
    candidate: &Document,
    changed: &BTreeSet<String>,
) -> io::Result<()> {
    check_calculations(
        candidate,
        |path| changed.contains(path),
        None,
        (&BTreeMap::new(), None),
        || {
            let root = dir
                .parent()
                .ok_or_else(|| io::Error::other("missing project root"))?;
            let mut plugins = candidate_plugins(
                report,
                &report.tag_definitions,
                report.browse_formats.clone(),
                &report.views,
            );
            load(root, file, &mut plugins, |_| {})
        },
    )
}

/// Compare only failed calculations so an unrelated pre-existing failure does not block repairs.
pub(crate) fn check_calculations(
    candidate: &Document,
    affected: impl Fn(&str) -> bool,
    edited: Option<&str>,
    (remapped, deleted): (&BTreeMap<String, String>, Option<&DeletedSubtree>),
    previous: impl FnOnce() -> io::Result<Document>,
) -> io::Result<()> {
    fn failures(doc: &Document) -> impl Iterator<Item = (&str, &str, &RequiredValueError)> {
        doc.requirement_errors
            .iter()
            .filter_map(|(&position, error)| {
                doc.expressions.get(&position)?;
                Some((
                    doc.outline.nodes[position.0].path.as_str(),
                    doc.declarations.get(&position)?.as_str(),
                    error,
                ))
            })
    }
    let survives = |path: &str| !deleted.is_some_and(|subtree| subtree.contains(path));
    let previous = std::cell::LazyCell::new(|| {
        let mut doc = previous()?;
        if !remapped.is_empty() || deleted.is_some() {
            doc.invariant_failures = doc
                .invariant_failures
                .into_iter()
                .filter(|((path, _), _)| survives(path))
                .map(|((path, rule), failure)| {
                    let path = outline::remap_path(remapped, &path).unwrap_or(path);
                    ((path, rule), failure)
                })
                .collect();
        }
        Ok::<_, io::Error>(doc)
    });
    let load_previous = || {
        previous
            .as_ref()
            .map_err(|error| io::Error::other(error.to_string()))
    };
    if !candidate.invariant_failures.is_empty() {
        predicates::validate_change(
            &load_previous()?.invariant_failures,
            &candidate.invariant_failures,
            edited,
        )?;
    }
    let mut errors = failures(candidate)
        .filter(|(path, _, _)| affected(path))
        .peekable();
    if errors.peek().is_none() {
        return Ok(());
    }
    let previous = load_previous()?;
    let before: BTreeMap<_, _> = failures(previous)
        .filter(|(path, _, _)| survives(path))
        .map(|(path, key, error)| {
            let path = outline::remap_path(remapped, path).unwrap_or_else(|| path.to_owned());
            ((path, key), error)
        })
        .collect();
    for (path, key, error) in errors {
        if before.get(&(path.to_owned(), key)) != Some(&error) {
            return Err(io::Error::other(format!("{path}: {key}: {error}")));
        }
    }
    Ok(())
}

pub(crate) fn validate_restore(
    dir: &Path,
    report: &sync::Report,
    format: &FormatPlugin,
    views: &[ViewPlugin],
    target: &EditTarget,
    candidate: ViewFile,
) -> io::Result<()> {
    let mut plugins =
        candidate_plugins(report, &report.tag_definitions, vec![format.clone()], views);
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing project root"))?;
    load_candidate(
        root,
        &target.file,
        &mut plugins,
        |_| {},
        Some((Some(target), candidate)),
    )?;
    Ok(())
}

fn load(
    root: &Path,
    path: &str,
    plugins: &mut DocumentPlugins,
    observed: impl FnOnce(Preview),
) -> io::Result<Document> {
    load_candidate(root, path, plugins, observed, None)
}

/// Read the source and its cached structure as a pair. A failed scan can leave an older structure
/// with ranges that still fit inside the current file. Only a matching source hash makes them usable.
fn load_candidate(
    root: &Path,
    path: &str,
    plugins: &mut DocumentPlugins,
    observed: impl FnOnce(Preview),
    restore: Option<(Option<&EditTarget>, ViewFile)>,
) -> io::Result<Document> {
    let cached = root.join(ARDENT_DIR).join(layout::structure_path(path));
    let structure = Structure::from_yaml(&io::read_to_string(source::open_regular(&cached)?)?)
        .map_err(io::Error::other)?;
    if !structure.outline.matches_source_path(path) {
        return Err(io::Error::other(
            "structure belongs to a different source file",
        ));
    }
    let file = match source::open_regular(&root.join(path)) {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            observed(Preview::recheck(path));
            return Err(err);
        }
        result => result?,
    };
    let metadata = file.metadata()?;
    let bytes = sync::source::read(file, metadata.len(), MAX_SOURCE_BYTES)?;
    let hash = structure::content_hash(&bytes);
    if hash != structure.stamp.hash {
        observed(Preview::recheck(path));
        return Err(io::Error::other(
            "source changed since its last successful scan",
        ));
    }
    if structure
        .outline
        .nodes
        .iter()
        .any(|node| bytes.get(node.range.clone()).is_none())
    {
        return Err(io::Error::other("node range is outside the source file"));
    }
    observed(Preview::loaded(
        path,
        Revision::from_source(&metadata, hash),
    ));
    let revision = plugins
        .positions
        .revision(path, structure.action_revision());
    assemble(
        Some(root),
        path,
        bytes,
        structure,
        plugins,
        revision,
        restore,
    )
}

fn assemble(
    project: Option<&Path>,
    path: &str,
    bytes: Vec<u8>,
    mut structure: Structure,
    plugins: &mut DocumentPlugins,
    action_revision: String,
    restore: Option<(Option<&EditTarget>, ViewFile)>,
) -> io::Result<Document> {
    let (target, candidate) = restore.unzip();
    let target = target.flatten();
    let ardent_dir = project.map(|root| root.join(ARDENT_DIR));
    let mut details = plugins.details(&structure.stamp, &bytes, &structure.outline);
    let (tag_definitions, metadata_error) = match plugins
        .document_tags(&structure.stamp, &structure.outline)
    {
        Ok(definitions) => (definitions, None),
        Err(error)
            if project.is_none() && plugins.formats.iter().any(FormatPlugin::declares_rules) =>
        {
            return Err(error);
        }
        Err(error) => (plugins.tag_definitions.clone(), Some(error.to_string())),
    };
    if let Some(dir) = &ardent_dir {
        let source_count = structure.outline.nodes.len();
        sync::views::children::document(
            dir,
            path,
            candidate.as_ref(),
            &mut structure.outline,
            &tag_definitions,
            &plugins.conflicting_tag_nodes,
        )?;
        if source_count != structure.outline.nodes.len() {
            details.remap(&structure.outline);
        }
    }
    let mut source_inputs = sync::views::SourceInputs {
        rows: details.properties.clone(),
        declarations: details.declarations.clone(),
        members: details.members.clone(),
        ..Default::default()
    };
    for (i, node) in structure.outline.nodes.iter().enumerate() {
        source_inputs.include_source(i, node, &bytes, &tag_definitions);
    }
    details.properties = source_inputs.rows.clone();
    details.declarations = source_inputs.declarations.clone();
    let source = sync::views::ViewSource::new(path, &structure);
    let mut stored = sync::views::StoredInputs::default();
    let mut view = match &ardent_dir {
        Some(dir) => sync::views::properties(
            &mut plugins.views,
            dir,
            &source,
            &source_inputs,
            // Node-local formulas can read a view even when no tag declares a formula.
            Some(&mut stored),
            &plugins.stored_candidate,
        ),
        None => sync::views::ViewProperties {
            rows: source_inputs.rows.clone(),
            ..Default::default()
        },
    };
    if metadata_error.is_some() {
        view.view_declarations.clear();
        view.unset = Default::default();
    }
    let mut tag_rows = ardent_dir.as_ref().map_or_else(Default::default, |dir| {
        sync::views::tag_properties(
            dir,
            &source,
            (&tag_definitions, &plugins.conflicting_tag_nodes),
            candidate,
            &mut view.rows,
            &mut view.edits,
            &mut view.declarations,
        )
    });
    let mut diagnostics: Vec<_> = metadata_error.into_iter().collect();
    diagnostics.extend(details.edit_error.take());
    let defaults =
        sync::views::Defaults::resolve(&tag_definitions, &structure.outline, &tag_rows.labels);
    let mut hidden_empty_nodes = properties::hidden_empty_nodes(
        &structure.outline,
        &bytes,
        &plugins.authored_view_nodes,
        &defaults,
        &view.rows,
        &view.declarations,
    );
    hidden_empty_nodes.retain(|node| {
        tag_rows
            .local
            .get(node)
            .is_none_or(|members| members.is_empty())
    });
    tag_rows.apply_required(&tag_definitions, &structure.outline, &mut view);
    tag_rows.record_errors(&mut stored);
    diagnostics.append(&mut tag_rows.diagnostics);
    let projection = properties::finish(&structure, &details, &tag_rows, &defaults, &mut view);
    let (reference_choices, property_uses) = project
        .map(|root| property_services(root, plugins, &tag_definitions))
        .unwrap_or_default();
    let mut document = Document {
        source_unsets: details.unsets,
        property_uses,
        reference_choices,
        tag_choices: None,
        property_catalog: None,
        orphaned_references: plugins.orphaned_references.clone(),
        action_revision,
        hidden_empty_nodes,
        tag_definitions,
        property_definitions: projection.definitions,
        value_types: Default::default(),
        invariant_failures: Default::default(),
        requirement_errors: Default::default(),
        tag_results: Default::default(),
        local_values: projection.local_values,
        empty_strings: projection.empty_strings,
        view_declarations: view.view_declarations,
        local_members: tag_rows
            .local
            .into_iter()
            .filter_map(|(node, members)| {
                Some((
                    tag_rows.writable_entries.get(&node)?.clone(),
                    (node, members),
                ))
            })
            .collect(),
        tag_entries: tag_rows.writable_entries,
        tags: tag_rows.labels,
        declarations: view.declarations,
        names: Default::default(),
        expressions: Default::default(),
        diagnostics,
        highlights: details.highlights,
        properties: view.rows,
        edits: view.edits,
        outline: structure.outline,
        bytes,
    };
    properties::attach_unset(&mut document, path);
    let disabled = match &ardent_dir {
        Some(dir) => sync::views::disabled_actions(
            dir,
            path,
            &document.outline,
            &document.tag_definitions,
            &plugins.conflicting_tag_nodes,
        ),
        None => Ok(Default::default()),
    };
    if let Err(error) = disabled.and_then(|disabled| {
        plugins.source_edit_targets(
            &mut document,
            &structure.stamp,
            &disabled,
            &source_inputs.fallback_content,
        )
    }) {
        document
            .diagnostics
            .push(format!("Source property edits unavailable: {error}"));
    }
    document.resolve_edit_actions();
    plugins
        .computed
        .set_cache_dir(plugins.compilation_dir.as_deref());
    let functions = plugins
        .formats
        .iter()
        .find(|p| p.name == structure.stamp.format && p.format_hash == structure.stamp.format_hash)
        .and_then(|plugin| {
            match NodeFunctions::for_document(plugin, &document.bytes, &document.outline) {
                Ok(functions) => functions.map(Arc::new),
                Err(error) => {
                    document
                        .diagnostics
                        .push(format!("Format functions unavailable: {error}"));
                    None
                }
            }
        });
    let restored = target
        .map(|target| {
            document
                .edits
                .iter()
                .find_map(|(&position, edit)| {
                    (edit.entry == target.entry
                        && edit.node == target.node
                        && edit.field == target.field)
                        .then_some(position)
                })
                .ok_or_else(|| io::Error::other("restored property is unavailable"))
        })
        .transpose()?;
    let mut receiver = predicates::ReceiverInputs {
        source: source_inputs,
        stored,
        source_error: details.property_error,
        functions,
        ..Default::default()
    };
    plugins
        .computed
        .present_tags(&mut document, &mut receiver, restored)
        .map_err(io::Error::other)?;
    if document.tag_definitions.has_preconditions() {
        plugins.receiver = receiver;
    }
    present_values(&mut document, &plugins.computed.values);
    Ok(document)
}

fn present_defaults(document: &mut Document, providers: &ValuePlugins) {
    // Defaults can be expanded before any node stores the same value.
    let project = document
        .tag_definitions
        .plugin_properties()
        .filter_map(|(key, _)| document.tag_definitions.declared_property_definition(&key));
    let local = document
        .property_definitions
        .values()
        .filter(|d| d.default.is_some())
        .cloned();
    for definition in project.chain(local) {
        if let Some(ValueType::Plugin(id)) = definition.kind()
            && let Some(DeclarationValue::Text(text)) = definition.default
            && let Some(ty) = document.value_types.get_mut(id.as_str())
            && !ty.values.contains_key(&text)
            && let Ok(fields) = providers.parse(id.as_str(), &text)
        {
            ty.values.insert(text, fields);
        }
    }
}

fn present_values(document: &mut Document, providers: &ValuePlugins) {
    use ardent_core::commands::PropertyCommand;
    use ardent_format::RuntimeError;
    use ardent_tui::ValuePresentation;

    for (name, ty) in providers.types() {
        let provider = providers.clone();
        let kind = name.clone();
        let commands = providers
            .commands(&name)
            .iter()
            .filter_map(|command| {
                let (plugin, _) = name.split_once('.')?;
                let id = format!("{plugin}.{}", command.name);
                let revision = providers.command_revision(&name, &id)?.to_owned();
                Some((
                    id,
                    PropertyCommand {
                        revision,
                        arguments: command.arguments.action_parameters(),
                    },
                ))
            })
            .collect();
        document.value_types.insert(
            name,
            ValuePresentation {
                commands,
                run_command: Some(Arc::new(move |id, text, arguments, ui| {
                    let provider = provider.clone();
                    let kind = kind.clone();
                    Box::pin(async move {
                        provider
                            .run_command(&kind, &id, &text, &arguments, ui)
                            .await
                            .map_err(|err| match err {
                                RuntimeError::Command(error) => error,
                                _ => io::Error::other(err).into(),
                            })
                    })
                })),
                hint: ty.hint.clone(),
                fields: ty
                    .fields
                    .iter()
                    .map(|f| (f.name.clone(), f.required))
                    .collect(),
                ..Default::default()
            },
        );
    }
    present_defaults(document, providers);
    for &(node, row) in document.declarations.keys() {
        let Some((key, definition)) = document.property_definition(node, row) else {
            continue;
        };
        let Some(ValueType::Plugin(kind)) = definition.kind() else {
            continue;
        };
        let key = key.to_owned();
        let Some(ty) = document.value_types.get_mut(kind.as_str()) else {
            document.edits.remove(&(node, row));
            let reason = format!("unknown value type {kind}");
            if definition.required {
                document
                    .requirement_errors
                    .insert((node, row), RequiredValueError::Invalid(reason.clone()));
            }
            document.diagnostics.push(format!("{key}: {reason}"));
            continue;
        };
        let text = &document.properties[&node][row].value;
        if (text.is_empty() && !document.empty_strings.contains(&(node, row)))
            || ty.values.contains_key(text)
            || (document.expressions.contains_key(&(node, row)) && text.starts_with("<error: "))
        {
            continue;
        }
        match providers.parse(&kind, text) {
            Ok(fields) => {
                ty.values.insert(text.clone(), fields);
            }
            Err(error) => {
                if definition.required {
                    document
                        .requirement_errors
                        .insert((node, row), RequiredValueError::Invalid(error.to_string()));
                }
                document
                    .diagnostics
                    .push(format!("{key}: invalid stored {kind} value"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::highlight::Category;
    use ardent_core::outline::{Outline, ScannedNode};
    use ardent_core::structure::Stamp;
    use ardent_format::FormatPlugin;
    use std::collections::BTreeMap;
    use std::fs;
    use std::sync::Arc;
    use std::time::{Duration, SystemTime};

    #[test]
    fn another_open_can_finish_before_a_stalled_open_without_losing_its_snapshot() -> io::Result<()>
    {
        let (_, saved) = mpsc::channel();
        let docs = Arc::new(Documents::new(DocumentPlugins::default(), saved));
        let other = docs.clone();
        let (started, waiting) = mpsc::channel();
        let (release, stalled) = mpsc::channel();
        let slow = ardent_execution::spawn(move || {
            other.open(|plugins| {
                started.send(()).expect("announce open");
                stalled
                    .recv_timeout(Duration::from_secs(3))
                    .map_err(io::Error::other)?;
                plugins.compilation_dir = Some("old".into());
                Ok(())
            })
        })?;
        waiting
            .recv_timeout(Duration::from_secs(3))
            .map_err(io::Error::other)?;
        docs.open(|plugins| {
            plugins.compilation_dir = Some("new".into());
            Ok(())
        })?;
        release.send(()).expect("first open still waiting");
        slow.join()??;
        docs.open(|plugins| {
            assert_eq!(plugins.compilation_dir.as_deref(), Some(Path::new("new")));
            Ok(())
        })
    }

    #[test]
    fn refresh_reuses_details_only_for_matching_source_and_verified_format()
    -> Result<(), Box<dyn std::error::Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(ARDENT_DIR);
        let installed = dir.join("plugins/markdown");
        fs::create_dir_all(&installed)?;
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
        for file in ["format.wasm", "plugin.yaml"] {
            fs::copy(release.join(file), installed.join(file))?;
        }
        let mut plugin = FormatPlugin::load(&dir, "markdown")?.expect("installed Markdown package");
        let path = "sample.md";
        let source = b"# Title\n\n- [ ] One\n";
        let stamp = Stamp {
            size: source.len() as u64,
            mtime: SystemTime::UNIX_EPOCH,
            hash: structure::content_hash(source),
            format: plugin.name.clone(),
            format_version: plugin.version.clone(),
            format_hash: plugin.format_hash.clone(),
        };
        fs::write(project.path().join(path), source)?;
        let mut structure = Structure::new(stamp, plugin.outline(path, source)?);
        let mut plugins = DocumentPlugins::new(vec![plugin]);
        // A property group outside the supplied outline fails validation; highlighting still succeeds.
        let mut truncated = structure.outline.clone();
        truncated.nodes.truncate(1);
        let partial = plugins.details(&structure.stamp, source, &truncated);
        let retried = plugins.details(&structure.stamp, source, &truncated);
        assert_eq!(partial.highlights.len(), 1);
        assert!(Arc::ptr_eq(&partial.highlights, &retried.highlights));
        assert!(partial.properties.is_empty() && retried.properties.is_empty());
        let preview =
            |structure: &Structure, plugins: &mut DocumentPlugins| -> io::Result<Document> {
                layout::write_atomic(
                    &dir,
                    layout::structure_path(path),
                    structure.to_yaml()?.as_bytes(),
                )?;
                load(project.path(), path, plugins, |_| {})
            };
        let first = preview(&structure, &mut plugins)?;
        assert_eq!(first.highlights.len(), 1);
        assert!(Arc::ptr_eq(&partial.highlights, &first.highlights));
        let checkbox = |document: &Document| {
            assert_eq!(document.properties.len(), document.outline.nodes.len());
            let (&index, properties) = document
                .properties
                .iter()
                .find(|(_, rows)| rows.iter().any(|p| p.name == "checked"))
                .expect("checkbox properties");
            assert_eq!(document.outline.nodes[index].kind, "item");
            assert_eq!(
                document.outline.nodes[index].range,
                document.outline.nodes[index - 1].range
            );
            assert_eq!(properties[0].name, "base");
            assert_eq!(properties[1].name, "tags");
            assert_eq!(properties[2].name, "description");
            assert_eq!(properties[3].name, "show-when-empty");
            assert_eq!(properties[3].value, "true");
            assert_eq!(properties[4].name, "commands");
            assert_eq!(properties[5].name, "name");
            assert_eq!(properties[5].value, document.outline.nodes[index].name());
            let declared_value = |key| {
                let (row, _) = properties
                    .iter()
                    .enumerate()
                    .find(|(row, _)| {
                        document
                            .declarations
                            .get(&(index, *row))
                            .is_some_and(|id| id == key)
                    })
                    .expect("inherited checkbox declaration");
                properties[row].value.clone()
            };
            assert_eq!(declared_value("system.tag.final"), "false");
            declared_value("markdown.checkbox.checked")
        };
        assert_eq!(checkbox(&first), "false");
        let checkbox_tag = first
            .tag_definitions
            .inspect_tag("markdown.checkbox")
            .expect("opened format tag");
        assert!(
            checkbox_tag
                .properties
                .iter()
                .any(|key| key == "markdown.checkbox.checked")
        );
        // An unrelated save replaces the installed formats with freshly verified handles.
        plugins.formats = FormatPlugin::load(&dir, "markdown")?.into_iter().collect();
        let refreshed = preview(&structure, &mut plugins)?;
        assert!(Arc::ptr_eq(&first.highlights, &refreshed.highlights));
        assert_eq!(first.properties, refreshed.properties);
        let cached = plugins.details(&structure.stamp, source, &structure.outline);
        let reused = plugins.details(&structure.stamp, source, &structure.outline);
        assert!(Arc::ptr_eq(&cached.properties, &reused.properties));
        let formats = std::mem::take(&mut plugins.formats);
        let absent = preview(&structure, &mut plugins)?;
        let only_host_properties = |document: &Document| {
            document.properties.values().all(|rows| {
                rows.iter().map(|row| row.name.as_str()).eq([
                    "base",
                    "tags",
                    "description",
                    "show-when-empty",
                    "commands",
                    "name",
                    "source-range",
                    "content",
                ])
            })
        };
        assert!(absent.highlights.is_empty());
        assert!(only_host_properties(&absent));
        plugins.formats = formats;
        let changed = b"A `code`\n\n- [x] One\n";
        fs::write(project.path().join(path), changed)?;
        assert!(preview(&structure, &mut plugins).is_err());
        structure.stamp.hash = structure::content_hash(changed);
        structure.outline = plugins.formats[0].outline(path, changed)?;
        let document = preview(&structure, &mut plugins)?;
        assert_eq!(checkbox(&document), "true");
        let changed_spans = document.highlights;
        assert_eq!(changed_spans[0].range, 2..8);
        assert_eq!(changed_spans[0].category, Category::Code);
        // An empty Wasm custom section gives the installed component a new digest.
        let component = installed.join("format.wasm");
        let mut rebuilt = fs::read(&component)?;
        rebuilt.extend_from_slice(&[0, 1, 0]);
        fs::write(component, &rebuilt)?;
        plugins.formats = FormatPlugin::load(&dir, "markdown")?.into_iter().collect();
        let plain = preview(&structure, &mut plugins)?;
        assert!(plain.highlights.is_empty());
        assert!(only_host_properties(&plain));
        assert_eq!(plain.bytes, changed);
        structure.stamp.format_hash = structure::content_hash(&rebuilt);
        let refreshed = preview(&structure, &mut plugins)?;
        assert_eq!(checkbox(&refreshed), "true");
        assert!(!Arc::ptr_eq(&document.properties, &refreshed.properties));
        let updated = refreshed.highlights;
        assert_eq!(updated, changed_spans);
        assert!(!Arc::ptr_eq(&updated, &changed_spans));
        Ok(())
    }

    #[test]
    fn reopened_nodes_display_required_tags_and_child_defaults_without_writing_assignments()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::tags::FormatTag;
        let project = tempfile::tempdir()?;
        let project_root = project.path();
        let dir = project_root.join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        let path = "sample.demo";
        let bytes = b"";
        fs::write(project_root.join(path), bytes)?;
        let config = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  layout:
    color: '#123461'
    children: [slot]
    child-defaults: {slot: {review.priority: 2}}
  review: {color: '#123462', properties: {priority: {type: integer, required: true}}}
  optional: {color: '#123463'}
tag-extensions:
  demo.file: {tags: [{tag: layout, required: true}]}
  demo.part:
    show-when-empty: false
    tags: [{tag: review, required: true}, {tag: optional, required: false}]
"##;
        let config_path = dir.join(config::FILE_NAME);
        fs::write(&config_path, config)?;
        let slot = ScannedNode {
            kind: "part".into(),
            label: "slot".into(),
            declared_name: true,
            range: 0..0,
            label_ranges: Vec::new(),
            children: Vec::new(),
        };
        let structure = Structure::new(
            Stamp {
                size: 0,
                mtime: SystemTime::UNIX_EPOCH,
                hash: structure::content_hash(bytes),
                format: "demo".into(),
                format_version: "1".into(),
                format_hash: String::new(),
            },
            Outline::build("demo", path, bytes, &[slot]),
        );
        layout::write_atomic(
            &dir,
            layout::structure_path(path),
            structure.to_yaml()?.as_bytes(),
        )?;
        let reload = || -> Result<Document, Box<dyn std::error::Error>> {
            let mut definitions = sync::settings::project(
                &dir,
                &fs::read_to_string(&config_path)?,
                sync::settings::Read::Browse,
            )?
            .tag_definitions;
            definitions.resolve_formats(
                BTreeMap::from([
                    ("demo.file".into(), FormatTag::default()),
                    ("demo.part".into(), FormatTag::default()),
                ]),
                Default::default(),
            )?;
            let mut plugins = DocumentPlugins::default();
            plugins.tag_definitions = definitions;
            Ok(load(project_root, path, &mut plugins, |_| {})?)
        };
        let row = |doc: &Document, node, key| -> String {
            let (_, r) = doc
                .declarations
                .iter()
                .find(|((n, _), k)| *n == node && *k == key)
                .map(|(position, _)| *position)
                .expect("displayed declaration");
            doc.properties[&node][r].value.clone()
        };
        let sidecar = "views/sample.demo/@tags.yaml";
        for _ in 0..2 {
            let doc = reload()?;
            assert_eq!(row(&doc, 0, "system.root.tags"), "#layout");
            assert_eq!(row(&doc, 1, "system.root.tags"), "#review");
            assert_eq!(row(&doc, 1, "review.priority"), "2");
            assert_eq!(doc.tags[&1][0], "review");
            assert!(doc.hidden_empty_nodes.contains(&1));
            assert!(!dir.join(sidecar).exists());
        }
        let stored = format!(
            "schema: 1\nentries:\n  - anchor: {{path: 'sample.demo#slot', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [optional, review]}}\n",
            structure.outline.nodes[1].fingerprint
        );
        layout::write_atomic(&dir, sidecar, stored.as_bytes())?;
        let doc = reload()?;
        assert_eq!(row(&doc, 1, "system.root.tags"), "#optional #review");
        assert_eq!(doc.tags[&1].len(), 2);
        assert!(!doc.hidden_empty_nodes.contains(&1));
        assert_eq!(fs::read_to_string(dir.join(sidecar))?, stored);
        assert_eq!(fs::read_to_string(config_path)?, config);
        Ok(())
    }

    #[test]
    fn preview_uses_only_matching_source_bytes_and_valid_ranges() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let path = "notes.md";
        let source = "é\nhello";
        let child = ScannedNode {
            kind: "paragraph".into(),
            declared_name: false,
            label: "hello".into(),
            range: 3..8,
            label_ranges: vec![],
            children: vec![],
        };
        let stamp = Stamp {
            size: 8,
            mtime: SystemTime::UNIX_EPOCH,
            hash: structure::content_hash(source.as_bytes()),
            format: "markdown".into(),
            format_version: "1".into(),
            format_hash: String::new(),
        };
        let mut structure = Structure::new(
            stamp,
            Outline::build("markdown", path, source.as_bytes(), &[child]),
        );
        let dir = project.path().join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        let store = |s: &Structure| {
            layout::write_atomic(&dir, layout::structure_path(path), s.to_yaml()?.as_bytes())
        };
        let mut plugins = DocumentPlugins::default();
        store(&structure)?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        fs::write(project.path().join(path), source)?;
        let document = load(project.path(), path, &mut plugins, |_| {})?;
        assert_eq!(
            document.bytes.get(document.outline.nodes[1].range.clone()),
            Some(b"hello".as_slice())
        );
        fs::write(project.path().join(path), "é\nworld")?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        fs::write(project.path().join(path), source)?;
        structure.outline.nodes[1].range.end += 1;
        store(&structure)?;
        assert!(load(project.path(), path, &mut plugins, |_| {}).is_err());
        structure.outline = Outline::build("markdown", path, b"", &[]);
        structure.stamp.hash = structure::content_hash(b"");
        fs::write(project.path().join(path), "")?;
        store(&structure)?;
        assert_eq!(
            load(project.path(), path, &mut plugins, |_| {})?
                .outline
                .nodes[0]
                .range,
            0..0
        );
        Ok(())
    }
}
