//! `ardent sync`: brings the structure files in `.ardent/cache/` up to date with the tracked source files (spec `sync`,
//! decision-2). Enabled stored views validate their entries under the same project lock.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::error::Error;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock, mpsc};
use std::time::SystemTime;

use ardent_core::config::{self, Config, ConfigError};
use ardent_core::layout::{self, ARDENT_DIR, CACHE_DIR, FILES_DIR, LOCK_FILE, STRUCTURE_FILE};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, PropertyOwner};
use ardent_core::structure::{self, Stamp, Structure};
use ardent_core::tags::{ReferenceType, TagDefinitions};
use ardent_core::view::Reference;
use ardent_format::patterns::{self, PatternError};
use ardent_format::{
    FormatPlugin, FormatSession, InstalledPackages, MAX_SOURCE_BYTES, PluginError, ValuePlugins,
    ViewPlugin,
};
use ignore::gitignore::Gitignore;

pub(crate) mod actions;
mod cache_names;
mod config_references;
mod definition_edit;
mod project_reads;
pub(crate) use project_reads::SourceSnapshots;
pub(crate) mod settings;
pub(crate) mod source;
mod source_insertion;
pub(crate) use startup::Event as StartupEvent;
mod startup;
pub(crate) mod tag_definitions;
pub(crate) mod views;
use cache_names::CacheNames;
pub(crate) use views::creation_store;

use crate::project_root;
use crate::tracked::{self, Patterns, TrackedFile};

/// Why a sync did not run. Nothing in `.ardent/` changed, except that the lock file may exist.
pub enum SyncError {
    /// The caller withdrew the edit before it acquired the publication lock.
    EditCancelled,
    NoProject(PathBuf),
    Io {
        path: PathBuf,
        source: io::Error,
    },
    /// A directory in `.ardent/` could not be created. The error names it.
    CreateDir(io::Error),
    Config {
        path: PathBuf,
        source: ConfigError,
    },
    Pattern {
        path: PathBuf,
        source: PatternError,
    },
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EditCancelled => f.write_str("The edit closed."),
            Self::NoProject(dir) => write!(
                f,
                "{} is not inside an Ardent project; run `ardent init` in the project root first",
                dir.display()
            ),
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::CreateDir(source) => write!(f, "{source}"),
            Self::Config { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Pattern { path, source } => write!(f, "{}: {source}", path.display()),
        }
    }
}

impl From<SyncError> for io::Error {
    fn from(error: SyncError) -> Self {
        match error {
            SyncError::EditCancelled => Self::new(io::ErrorKind::Interrupted, error.to_string()),
            _ => Self::other(error.to_string()),
        }
    }
}

/// Results of a sync. A project error or a per-file error means that the sync is incomplete.
/// Warnings alone permit a successful exit.
#[derive(Default)]
pub struct Report {
    /// Tracked source paths in sorted order, including files that failed to scan.
    pub files: Vec<(String, Option<String>)>,
    /// The membership snapshot a live browser uses to filter filesystem events.
    pub discovery: Option<tracked::Discovery>,
    /// Sources that could be retried after read permission is restored.
    pub read_denied: Vec<String>,
    /// Verified formats available to highlight documents from this browser sync.
    pub browse_formats: Vec<FormatPlugin>,
    pub(crate) tracked_files: Vec<tracked::TrackedFile>,
    pub(crate) views: Vec<ViewPlugin>,
    pub(crate) values: ValuePlugins,
    pub(crate) compilation_dir: Option<PathBuf>,
    pub(crate) tag_definitions: TagDefinitions,
    pub(crate) authored_view_nodes: BTreeSet<String>,
    pub(crate) orphaned_references: BTreeSet<String>,
    pub(crate) conflicting_tag_nodes: BTreeSet<String>,
    // A hosted plan supplies approved tag revisions and receives the revisions written by sync.
    reviewed_tags: actions::TagRevisions,
    positions: BTreeMap<String, String>,
    outlines_complete: bool,
    structure_inputs: blake3::Hasher,
    config_reference_source: Option<String>,
    pub scanned: usize,
    pub removed: usize,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

enum Outcome {
    Unchanged,
    Restamped,
    Scanned,
}

fn hash_part(hash: &mut blake3::Hasher, bytes: &[u8]) {
    hash.update(&(bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

#[derive(Clone, Copy)]
pub(crate) enum TagEditLock {
    Wait,
    Try,
}

/// The project and the format instances shared by its sync, preview and action workers.
#[derive(Clone)]
pub(crate) struct Project {
    pub(crate) language_servers: actions::lsp::Connections,
    pub(crate) workspace: actions::WorkspaceActions,
    pub(crate) root: PathBuf,
    formats: Arc<FormatSession>,
    pub(crate) browse_conflicts: Arc<RwLock<BTreeSet<String>>>,
    pub(crate) positions: views::identity::Snapshot,
    pub(crate) saved_tag_definitions: Option<mpsc::Sender<TagDefinitions>>,
    pub(crate) tag_edit_lock: TagEditLock,
}

impl Project {
    pub(crate) fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            language_servers: Default::default(),
            workspace: Default::default(),
            formats: Arc::default(),
            browse_conflicts: Arc::default(),
            positions: Default::default(),
            saved_tag_definitions: None,
            tag_edit_lock: TagEditLock::Wait,
        }
    }
}

/// Runs a sync in the project of `working_dir`.
pub fn run(working_dir: &Path) -> Result<Report, SyncError> {
    run_at(&Project::new(find_root(working_dir)?), Run::Once)
}

pub(crate) enum Run<'a> {
    Once,
    Browse {
        verify: Option<&'a str>,
    },
    Edit {
        target: &'a EditTarget,
        value: &'a str,
        active: &'a dyn Fn() -> bool,
    },
}

/// Sync this project even if an enclosing directory is also a project. A browser can request a
/// content check for one source when its open preview has evidence that the stamp is stale.
pub(crate) fn run_at(project: &Project, mode: Run) -> Result<Report, SyncError> {
    let ardent_dir = project.root.join(ARDENT_DIR);
    // Saving rechecks ownership and enablement after any competing project write.
    let edit_lock = match mode {
        Run::Edit { active, .. } => Some(edit_lock(&ardent_dir, active)?),
        _ => None,
    };
    run_with_lock(project, mode, edit_lock, None, &BTreeMap::new())
}

/// Publish progress for verification and scanning before the initial file list is available.
pub(crate) fn initial_browse(
    project: &Project,
    status: &dyn Fn(StartupEvent<'_>),
) -> Result<Report, SyncError> {
    run_with_lock(
        project,
        Run::Browse { verify: None },
        None,
        Some(status),
        &BTreeMap::new(),
    )
}

/// Finish structural journals under the project lock before inspecting or writing tag views.
fn recover_interrupted_edits(root: &Path) -> io::Result<()> {
    actions::require_workspace_settled(root)?;
    creation_store::recover(root)?;
    views::reorder::recover(root)
}

fn run_with_lock(
    project: &Project,
    mode: Run,
    held_lock: Option<File>,
    startup_status: Option<&dyn Fn(StartupEvent<'_>)>,
    track_tags: &actions::TagRevisions,
) -> Result<Report, SyncError> {
    let root = project.root.as_path();
    let ardent_dir = root.join(ARDENT_DIR);
    let user_dir = crate::xdg::config_dir();
    let parse = match mode {
        Run::Once => settings::Read::Full,
        Run::Browse { .. } | Run::Edit { .. } => settings::Read::Browse,
    };
    let settings = || {
        let result = settings::resolved_snapshot(root, user_dir.as_deref(), parse);
        project
            .language_servers
            .reconcile(root, result.as_ref().ok().map(|(config, _, _)| config));
        result
    };
    let pattern_error = |source| SyncError::Pattern {
        path: ardent_dir.join(config::FILE_NAME),
        source,
    };
    // Retire disabled language servers before waiting for a busy action to release the lock.
    if held_lock.is_none() {
        let initial = settings();
        if !ardent_dir.join(CACHE_DIR).exists() {
            let (config, _, _) = initial?;
            project_patterns(root, &config).map_err(pattern_error)?;
        }
    }
    let project_lock = match held_lock {
        Some(lock) => lock,
        None => lock(&ardent_dir)?,
    };
    let active: &dyn Fn() -> bool = match mode {
        Run::Edit { active, .. } => active,
        _ => &|| true,
    };
    actions::recover_workspace(project, &project_lock, active)
        .and_then(|()| recover_interrupted_edits(root))
        .map_err(|source| SyncError::Io {
            path: ardent_dir.clone(),
            source,
        })?;
    // Recovery can change implicit dependencies without changing the config text.
    let mut report = Report {
        reviewed_tags: track_tags.clone(),
        ..Report::default()
    };
    let blocked = crate::update::recover(&ardent_dir, &mut report.warnings, &mut report.errors);
    let (config, text, dependencies) = settings()?;
    let (mut patterns, overrides) = project_patterns(root, &config).map_err(pattern_error)?;
    let cache_dir = settings::compilation_dir(root, config.compilation_cache.unwrap_or_default());
    report.config_reference_source = (matches!(mode, Run::Edit { .. })
        || config_references::has_references(&config))
    .then_some(text);
    let packages =
        match InstalledPackages::for_sync(&ardent_dir, user_dir.as_deref(), cache_dir.as_deref()) {
            Ok(packages) => packages,
            Err(err) if matches!(mode, Run::Edit { .. }) => {
                return Err(SyncError::Io {
                    path: ardent_dir,
                    source: io::Error::other(err),
                });
            }
            Err(err) => {
                report.errors.push(err.to_string());
                return Ok(report);
            }
        };
    let mut invalid_views = blocked
        .iter()
        .map(|name| (*name).to_owned())
        .collect::<HashSet<_>>();
    let resolved = dependencies.errors.is_empty();
    for error in &dependencies.errors {
        report
            .errors
            .push(format!("{}: {error}", ardent_dir.join("plugins").display()));
    }
    for name in config
        .value_plugins
        .keys()
        .filter(|name| !blocked.contains(name.as_str()))
    {
        let chain = dependencies.chain(name);
        match read_package(root, user_dir.as_deref(), name, &mut invalid_views, || {
            packages.load_value(name)
        }) {
            Ok(Some(provider)) => report.values.insert(provider),
            Ok(None) => report.errors.push(format!("{chain}: missing value plugin")),
            Err(error) => report.errors.push(format!("{chain}: {error}")),
        }
    }
    report.errors.extend(
        report
            .values
            .conflicts()
            .map(|name| format!("conflicting CEL function {name}")),
    );
    for error in packages.check_other_manifests(|name| {
        config.formats.contains_key(name)
            || config.views.contains_key(name)
            || config.value_plugins.contains_key(name)
            || blocked.contains(name)
            || crate::update::is_internal_entry(&ardent_dir, name)
    }) {
        if let PluginError::Manifest { path, .. } = &error
            && let Some(name) = path
                .parent()
                .and_then(Path::file_name)
                .and_then(|n| n.to_str())
        {
            invalid_views.insert(name.to_owned());
        }
        report.errors.push(error.to_string());
    }
    let mut views = Vec::new();
    for name in config
        .views
        .keys()
        .filter(|name| !blocked.contains(name.as_str()))
    {
        match read_package(root, user_dir.as_deref(), name, &mut invalid_views, || {
            packages.load_view(name)
        }) {
            Ok(Some(plugin)) => views.push(plugin),
            Ok(None) => report
                .warnings
                .push(format!("view plugin {name} is missing")),
            Err(err) => {
                invalid_views.insert(name.clone());
                report
                    .errors
                    .push(format!("view plugin {}: {err}", dependencies.chain(name)));
            }
        }
    }
    let (mut plugins, unavailable) = load_plugins(
        project,
        cache_dir.as_deref(),
        overrides,
        &mut patterns,
        &mut report,
        blocked,
        |name| {
            read_package(root, user_dir.as_deref(), name, &mut invalid_views, || {
                packages.load_format_with_verification(name, || {
                    if let Some(status) = startup_status {
                        status(StartupEvent::Status(format!("Verifying format {name}")));
                    }
                })
            })
            .map_err(|error| {
                if dependencies.required_by.contains_key(name) {
                    format!("{}: {error}", dependencies.chain(name))
                } else {
                    error
                }
            })
        },
    );
    if let Some(notify) = startup_status {
        notify(StartupEvent::VerifiedFormats(&plugins));
    }
    let files_dir = create_dir(&ardent_dir, FILES_DIR)?;
    let walk = tracked::walk(root, &patterns);
    if matches!(mode, Run::Browse { .. }) {
        report.discovery = Some(tracked::Discovery::from_walk(&walk, &patterns));
    }
    report
        .warnings
        .extend(walk.warnings.iter().map(ToString::to_string));
    report.errors.extend(walk.errors.iter().cloned());
    let stale = if resolved && unavailable.is_empty() && walk.errors.is_empty() {
        StaleStructures::Remove
    } else {
        StaleStructures::Keep
    };
    report.removed = reconcile_cache(&files_dir, &walk.files, stale, &mut report.errors);
    let mut preparation =
        startup_status.map(|status| startup::Preparation::new(&walk.files, &plugins, status));
    let reference_file = match mode {
        Run::Edit { value, .. } => Reference::path_in_text(value).map(actions::source_file),
        _ => None,
    };
    for file in &walk.files {
        if ardent_execution::cancelled() {
            return Err(SyncError::Io {
                path: root.to_owned(),
                source: io::ErrorKind::Interrupted.into(),
            });
        }
        ardent_execution::yield_work();
        let plugin = &mut plugins[file.format];
        let verify = match mode {
            Run::Browse { verify } => verify,
            Run::Edit { target, .. } => Some(target.file.as_str()),
            Run::Once => None,
        };
        let same_file = Some(file.path.as_str());
        let check = if verify == same_file || reference_file.as_deref() == same_file {
            SourceCheck::Content
        } else {
            SourceCheck::Stamp
        };
        let outcome = match source::open_regular(&root.join(&file.path)) {
            Ok(source) => sync_file(
                source,
                &ardent_dir,
                &file.path,
                plugin,
                &unavailable,
                check,
                preparation.as_mut(),
            ),
            Err(error) => {
                if error.kind() == io::ErrorKind::PermissionDenied {
                    report.read_denied.push(file.path.clone());
                }
                Err(error.into())
            }
        };
        let error = match outcome {
            Ok((outcome, digest)) => {
                report.scanned += usize::from(matches!(outcome, Outcome::Scanned));
                hash_part(&mut report.structure_inputs, file.path.as_bytes());
                report.structure_inputs.update(digest.as_bytes());
                None
            }
            Err(err) => Some(format!("{err} (format {})", plugin.name)),
        };
        report.files.push((file.path.clone(), error));
    }
    report.outlines_complete =
        stale == StaleStructures::Remove && report.files.iter().all(|(_, error)| error.is_none());
    report.tag_definitions = config.tag_definitions;
    // A first visibility override can target a format tag the project has never referenced.
    let stored_node_type = match mode {
        Run::Edit { target, .. } if matches!(target.kind, EditKind::UnsetStored { .. }) => walk
            .files
            .iter()
            .find(|file| file.path == target.file)
            .and_then(|file| {
                let (text, _) =
                    read_structure_text(&ardent_dir.join(layout::structure_path(&file.path)))?;
                let structure = Structure::from_yaml(&text).ok()?;
                structure
                    .outline
                    .nodes
                    .into_iter()
                    .find(|node| node.path == target.node)
                    .map(|node| node.type_tag)
            }),
        _ => None,
    };
    let edited_format_tag = match &mode {
        Run::Edit { target, .. } if let EditKind::AddProperty { owner, .. } = &target.kind => {
            Some(match owner {
                PropertyOwner::Tag(id) => id.as_str(),
                PropertyOwner::Node { type_tag, .. } => type_tag.as_str(),
            })
        }
        Run::Edit { target, .. }
            if let EditKind::UnsetTag { type_tag, .. }
            | EditKind::AssignedTags { type_tag, .. } = target.kind.writer() =>
        {
            Some(type_tag.as_str()).filter(|id| id.contains('.'))
        }
        Run::Edit { target, .. } if matches!(target.kind, EditKind::UnsetStored { .. }) => {
            stored_node_type.as_deref()
        }
        Run::Edit { target, .. } if let EditKind::ChildDefault { owner, .. } = &target.kind => {
            Some(owner.as_str())
        }
        Run::Edit { target, .. }
            if target.entry == "property-overrides"
                && matches!(
                    target.kind,
                    EditKind::Declaration {
                        field: DeclarationField::PropertyShowWhenEmpty,
                        ..
                    }
                ) =>
        {
            target.field.rsplit_once('.').map(|(owner, _)| owner)
        }

        Run::Edit { target, .. }
            if matches!(
                target.kind,
                EditKind::Declaration {
                    field: DeclarationField::TagShowWhenEmpty,
                    ..
                }
            ) =>
        {
            Some(target.field.as_str())
        }
        _ => None,
    }
    .filter(|id| !report.tag_definitions.contains_tag(id));
    tag_definitions::resolve(
        &mut report.tag_definitions,
        match &mode {
            Run::Edit { target, .. }
                if matches!(
                    target.kind.writer(),
                    EditKind::AssignedTags { .. } | EditKind::AppendDeclaredTag { .. }
                ) =>
            {
                tag_definitions::Catalog::All
            }
            Run::Edit { target, .. }
                if matches!(
                    target.kind,
                    EditKind::FixedChoices { .. }
                        | EditKind::RenameProperty { .. }
                        | EditKind::DeleteProperty { .. }
                        | EditKind::AddProperty { .. }
                        | EditKind::Declaration {
                            field: DeclarationField::ValueTypeSetting {
                                setting: ReferenceType::TARGET_TAG,
                                ..
                            },
                            ..
                        }
                        | EditKind::LocalDeclaration {
                            field: DeclarationField::ValueTypeSetting {
                                setting: ReferenceType::TARGET_TAG,
                                ..
                            },
                            ..
                        }
                ) =>
            {
                tag_definitions::Catalog::All
            }
            _ => tag_definitions::Catalog::Referenced(edited_format_tag),
        },
        tag_definitions::Packages {
            formats: &mut plugins,
            views: tag_definitions::ViewDeclarations::from_plugins(&views, &report.values)
                .map_err(|reason| SyncError::Config {
                    path: ardent_dir.join(config::FILE_NAME),
                    source: ConfigError::InvalidTags(reason),
                })?,
        },
        &ardent_dir,
        &walk,
        tag_definitions::Sources::Synced(&report.files),
        &mut report.errors,
    )
    .map_err(|reason| SyncError::Config {
        path: ardent_dir.join(config::FILE_NAME),
        source: ConfigError::InvalidTags(reason),
    })?;
    let types: BTreeSet<_> = report.values.types().map(|(name, _)| name).collect();
    for (key, kind) in report.tag_definitions.plugin_properties() {
        if !types.contains(kind.as_str()) {
            report
                .errors
                .push(format!("{key}: unknown value type {kind}"));
        }
    }
    if let Run::Edit {
        target,
        value,
        active,
    } = mode
    {
        let tracked = walk.files.iter().find(|file| file.path == target.file);
        let format = tracked.and_then(|file| plugins.get_mut(file.format));
        match target.kind.writer() {
            EditKind::Declaration {
                field: DeclarationField::PropertyInheritValue,
                ..
            } if target.original != value => {
                views::inheritance::commit(&ardent_dir, &report, target, value, active)
            }
            EditKind::ChangeInheritance { .. } => {
                Err(io::Error::other("Invalid nested inheritance edit"))
            }
            EditKind::RenameProperty { .. } | EditKind::DeleteProperty { .. } => {
                views::rename::commit(&ardent_dir, &report, target, value, active)
            }
            EditKind::FixedChoices { .. } => {
                views::choice_edit::commit(&ardent_dir, &report, target, active)
            }
            EditKind::Command { .. }
            | EditKind::ResetValue { .. }
            | EditKind::UnsetValue { .. }
            | EditKind::Source { .. }
            | EditKind::ReviewedSource { .. }
            | EditKind::ActionEnabled { .. }
            | EditKind::RefreshSource => Err(io::Error::other(
                "Source properties require a source action",
            )),
            EditKind::Stored
            | EditKind::UnsetStored { .. }
            | EditKind::AssignedTags { .. }
            | EditKind::Tag { .. }
            | EditKind::UnsetTag { .. }
            | EditKind::LocalDeclaration { .. }
            | EditKind::AddProperty {
                owner: PropertyOwner::Node { .. },
                ..
            } => views::commit(
                &ardent_dir,
                &report,
                format,
                &mut views,
                target,
                value,
                active,
            ),
            EditKind::ChildDefault { .. } | EditKind::TagField { .. } => {
                let definition = report.tag_definitions.property_definition(&target.field);
                let check = match definition.filter(|_| !value.is_empty()) {
                    Some(definition) => {
                        views::reference_choices::validate(&ardent_dir, &report, &definition, value)
                    }
                    None => Ok(()),
                };
                check.and_then(|()| {
                    definition_edit::commit(&ardent_dir, target, value, active, &report)
                })
            }
            EditKind::Declaration { .. }
            | EditKind::AppendDeclaredTag { .. }
            | EditKind::AddProperty {
                owner: PropertyOwner::Tag(_),
                ..
            } => definition_edit::commit(&ardent_dir, target, value, active, &report),
        }
        .map_err(|source| SyncError::Io {
            path: ardent_dir,
            source,
        })?;
        return Ok(report);
    }
    if let Err(err) = views::sync(
        &ardent_dir,
        &walk.files,
        &mut views,
        &invalid_views,
        &config.refs,
        &mode,
        &mut report,
    ) {
        report.errors.push(err.to_string());
    }
    if matches!(mode, Run::Browse { .. }) {
        project.positions.replace(report.positions.clone());
        report.tracked_files = walk.files;
        report.browse_formats = plugins;
        report.views = views;
        report.compilation_dir = cache_dir;
    }
    Ok(report)
}

pub(crate) fn find_root(working_dir: &Path) -> Result<PathBuf, SyncError> {
    match project_root::find(working_dir) {
        Ok(Some(root)) => Ok(root),
        Ok(None) => Err(SyncError::NoProject(working_dir.to_path_buf())),
        Err((path, source)) => Err(SyncError::Io { path, source }),
    }
}

pub(super) fn validate_config(root: &Path) -> Result<(), SyncError> {
    let dir = root.join(ARDENT_DIR);
    let config = settings::read(
        &dir.join(config::FILE_NAME),
        |text| match settings::project(&dir, text, settings::Read::Full) {
            Err(error @ ConfigError::InvalidTags(_)) => {
                views::tag_lifecycle::migration::preview_update_config(&dir, text)
                    .map_err(|_| error)
            }
            result => result,
        },
    )?;
    validate_patterns(root, &config).map_err(|source| SyncError::Pattern {
        path: dir.join(config::FILE_NAME),
        source,
    })
}

pub(crate) fn validate_patterns(root: &Path, config: &Config) -> Result<(), PatternError> {
    project_patterns(root, config).map(|_| ())
}

fn project_patterns<'a>(
    root: &Path,
    config: &'a Config,
) -> Result<(Patterns, Vec<ConfiguredFormat<'a>>), PatternError> {
    Ok((
        Patterns::new(root, config.exclude.as_deref().unwrap_or_default())?,
        configured_patterns(root, config)?,
    ))
}

struct ConfiguredFormat<'a> {
    name: &'a str,
    files: Option<Gitignore>,
}

/// Validate project overrides before creating the lock or verification records.
fn configured_patterns<'a>(
    root: &Path,
    config: &'a Config,
) -> Result<Vec<ConfiguredFormat<'a>>, PatternError> {
    let mut overrides = Vec::new();
    for (name, settings) in &config.formats {
        if let Some(prefixes) = &settings.prefixes {
            for files in prefixes.values() {
                patterns::compile(root, files)?;
            }
        }
        let files = settings
            .files
            .as_ref()
            .map(|files| patterns::compile(root, files))
            .transpose()?;
        overrides.push(ConfiguredFormat { name, files });
    }
    Ok(overrides)
}

fn read_package<T>(
    root: &Path,
    user_dir: Option<&Path>,
    name: &str,
    invalid_manifests: &mut HashSet<String>,
    load: impl Fn() -> Result<Option<T>, PluginError>,
) -> Result<Option<T>, String> {
    let local = root.join(ARDENT_DIR).join("plugins").join(name);
    let package = match user_dir {
        Some(user) if matches!(local.symlink_metadata(), Err(e) if e.kind() == io::ErrorKind::NotFound) => {
            crate::plugin::read_user(user, name, || Ok(load()))?
        }
        _ => load(),
    };
    package.map_err(|err| {
        if matches!(err, PluginError::Manifest { .. }) {
            invalid_manifests.insert(name.to_owned());
        }
        err.to_string()
    })
}

fn load_plugins<'a>(
    project: &Project,
    cache_dir: Option<&Path>,
    overrides: Vec<ConfiguredFormat<'a>>,
    patterns: &mut Patterns,
    report: &mut Report,
    mut unavailable: HashSet<&'a str>,
    mut load: impl FnMut(&str) -> Result<Option<FormatPlugin>, String>,
) -> (Vec<FormatPlugin>, HashSet<&'a str>) {
    let mut plugins = Vec::new();
    for ConfiguredFormat { name, files } in overrides {
        if unavailable.contains(name) {
            continue;
        }
        let plugin = match load(name) {
            Ok(Some(plugin)) => plugin,
            Ok(None) => {
                report.warnings.push(format!(
                    "the format `{name}` has no plugin; Ardent tracks no file for it"
                ));
                continue;
            }
            Err(err) => {
                unavailable.insert(name);
                report.errors.push(format!("format plugin {name}: {err}"));
                continue;
            }
        };
        match patterns::compile_defaults(
            &project.root,
            &plugin.default_files,
            &plugin.default_prefixes,
        ) {
            Ok(defaults) => {
                patterns.add(name, files.unwrap_or(defaults));
                plugins.push(plugin);
            }
            Err(err) => {
                unavailable.insert(name);
                report.errors.push(format!("format plugin {name}: {err}"));
            }
        }
    }
    project.formats.retain_verified(&mut plugins, cache_dir);
    (plugins, unavailable)
}

/// Takes the lock of the spec `ardent-layout`, which the operating system releases when the process ends.
pub(crate) fn lock(ardent_dir: &Path) -> Result<File, SyncError> {
    let (path, file) = open_project_lock(ardent_dir)?;
    crate::execution::lock(|| file.try_lock()).map_err(|source| SyncError::Io { path, source })?;
    Ok(file)
}

fn open_project_lock(ardent_dir: &Path) -> Result<(PathBuf, File), SyncError> {
    create_dir(ardent_dir, CACHE_DIR)?;
    let path = ardent_dir.join(LOCK_FILE);
    let file = layout::open_lock(&path).map_err(|source| SyncError::Io {
        path: path.clone(),
        source,
    })?;
    Ok((path, file))
}

fn edit_lock(ardent_dir: &Path, active: &dyn Fn() -> bool) -> Result<File, SyncError> {
    let (path, file) = open_project_lock(ardent_dir)?;
    if !crate::execution::lock_while(|| file.try_lock(), active).map_err(|source| {
        SyncError::Io {
            path: path.clone(),
            source,
        }
    })? {
        return Err(SyncError::EditCancelled);
    }
    settled_edit_lock(ardent_dir, file).map_err(|source| SyncError::Io { path, source })
}

/// Only sync may resume a pending workspace action. Ordinary edits must wait for its outcome.
fn settled_edit_lock(ardent_dir: &Path, lock: File) -> io::Result<File> {
    let root = ardent_dir
        .parent()
        .ok_or_else(|| io::Error::other("Missing project root"))?;
    actions::require_workspace_settled(root)?;
    Ok(lock)
}

/// Creates the directory `relative_path` in `.ardent/`, and fails when a part of it is a symlink.
fn create_dir(ardent_dir: &Path, relative_path: &str) -> Result<PathBuf, SyncError> {
    layout::create_dir(ardent_dir, relative_path).map_err(SyncError::CreateDir)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SourceCheck {
    Stamp,
    Content,
}

/// Brings the structure file of the tracked file `path` up to date: keeps it when the stamp matches, updates only the
/// stamp when the content hash matches, and scans the file otherwise.
fn sync_file(
    file: File,
    ardent_dir: &Path,
    path: &str,
    plugin: &mut FormatPlugin,
    unavailable: &HashSet<&str>,
    check: SourceCheck,
    preparation: Option<&mut startup::Preparation>,
) -> Result<(Outcome, blake3::Hash), Box<dyn Error>> {
    let metadata = file.metadata()?;
    let (size, mtime) = (metadata.len(), metadata.modified()?);
    let structure_path = layout::structure_path(path);
    let cached = read_structure_text(&ardent_dir.join(&structure_path));
    if let Some((text, _)) = &cached
        && let Err(error) = check_cached_owner(text, unavailable)
    {
        return match check {
            SourceCheck::Stamp => Ok((Outcome::Unchanged, blake3::hash(text.as_bytes()))),
            SourceCheck::Content => Err(error.into()),
        };
    }
    // The cache directory can have its new spelling while the last good outline still has its old path.
    let previous = cached.and_then(|(text, written)| {
        let old = Structure::from_yaml(&text).ok()?;
        if !built_by(&old.stamp, plugin)
            || old.outline.format_namespace() != Some(&plugin.namespace)
            || !old.outline.matches_source_path(path)
            || old.outline.needs_name_rescan()
        {
            return None;
        }
        let stamp_matches = is_unchanged(&old.stamp, size, mtime, written);
        Some((old, text, stamp_matches))
    });
    if check == SourceCheck::Stamp
        && let Some((_, text, true)) = &previous
    {
        return Ok((Outcome::Unchanged, blake3::hash(text.as_bytes())));
    }
    let source = source::read(file, size, MAX_SOURCE_BYTES)?;
    let stamp = Stamp {
        size: source.len() as u64,
        mtime,
        hash: structure::content_hash(&source),
        format: plugin.name.clone(),
        format_version: plugin.version.clone(),
        format_hash: plugin.format_hash.clone(),
    };
    let (outline, outcome) = match previous {
        Some((old, text, true)) if old.stamp.hash == stamp.hash => {
            return Ok((Outcome::Unchanged, blake3::hash(text.as_bytes())));
        }
        Some((old, _, _)) if old.stamp.hash == stamp.hash => (old.outline, Outcome::Restamped),
        _ => {
            if let Some(progress) = preparation {
                progress.prepare(plugin)?;
            }
            (plugin.outline(path, &source)?, Outcome::Scanned)
        }
    };
    let yaml = Structure::new(stamp, outline).to_yaml()?;
    if ardent_execution::cancelled() {
        return Err(ardent_format::RuntimeError::Cancelled.into());
    }
    layout::write_atomic(ardent_dir, &structure_path, yaml.as_bytes())?;
    Ok((outcome, blake3::hash(yaml.as_bytes())))
}

// Incomplete discovery can hide a pattern conflict with the cached owner.
fn check_cached_owner(text: &str, unavailable: &HashSet<&str>) -> io::Result<()> {
    if !unavailable.is_empty()
        && Stamp::from_structure_yaml(text)
            .ok()
            .is_some_and(|stamp| unavailable.contains(stamp.format.as_str()))
    {
        return Err(io::Error::other(
            "cannot refresh the outline while its format plugin is unavailable",
        ));
    }
    Ok(())
}

/// The structure file at `path` and the time it was written, or `None` when it is missing or cannot be read, so that
/// the sync builds it again.
fn read_structure_text(path: &Path) -> Option<(String, SystemTime)> {
    let file = source::open_regular(path).ok()?;
    let written = file.metadata().and_then(|m| m.modified()).ok()?;
    let text = io::read_to_string(file).ok()?;
    Some((text, written))
}

/// Whether a source file with `size` and `mtime` still has the content of `stamp`, without reading it. A file whose
/// mtime is not older than its structure file may have changed again within one tick of a coarse clock, so the sync
/// compares its content hash.
fn is_unchanged(stamp: &Stamp, size: u64, mtime: SystemTime, written: SystemTime) -> bool {
    stamp.size == size && stamp.mtime == mtime && mtime < written
}

fn built_by(stamp: &Stamp, plugin: &FormatPlugin) -> bool {
    stamp.format == plugin.name
        && stamp.format_version == plugin.version
        && stamp.format_hash == plugin.format_hash
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StaleStructures {
    Remove,
    Keep,
}

/// Aligns directory spelling with tracked paths before pruning or scanning. A failed scan keeps its previous structure.
fn reconcile_cache(
    files_dir: &Path,
    files: &[TrackedFile],
    stale: StaleStructures,
    errors: &mut Vec<String>,
) -> usize {
    let tracked = files.iter().map(|file| file.path.as_str()).collect();
    let mut pruner = Pruner {
        tracked,
        names: CacheNames::from_files(files),
        stale,
        removed: 0,
        errors,
    };
    pruner.prune(files_dir, "");
    pruner.removed
}

struct Pruner<'a> {
    tracked: HashSet<&'a str>,
    names: CacheNames<'a>,
    stale: StaleStructures,
    removed: usize,
    errors: &'a mut Vec<String>,
}

impl Pruner<'_> {
    fn prune(&mut self, dir: &Path, source_path: &str) {
        if self.stale == StaleStructures::Keep && !self.names.has_children(source_path) {
            return;
        }
        let entries = fs::read_dir(dir).and_then(|dir| {
            dir.map(|entry| {
                let entry = entry?;
                Ok((entry.file_type()?, entry.path()))
            })
            .collect::<io::Result<Vec<_>>>()
        });
        let mut entries = match entries {
            Ok(entries) => entries,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return,
            Err(err) => return self.errors.push(format!("{}: {err}", dir.display())),
        };
        if let Err(err) = self.names.align(dir, source_path, &mut entries) {
            return self.errors.push(format!("{}: {err}", dir.display()));
        }
        for (file_type, path) in entries {
            self.prune_entry(file_type, &path, source_path);
        }
        if self.stale == StaleStructures::Remove && !source_path.is_empty() {
            let _ = fs::remove_dir(dir);
        }
    }

    fn prune_entry(&mut self, file_type: fs::FileType, path: &Path, source_path: &str) {
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            return;
        };
        if file_type.is_dir() {
            let child = match source_path {
                "" => name.to_string(),
                parent => format!("{parent}/{name}"),
            };
            self.prune(path, &child);
        } else if self.stale == StaleStructures::Remove
            && name == STRUCTURE_FILE
            && !self.tracked.contains(source_path)
        {
            match fs::remove_file(path) {
                Ok(()) => self.removed += 1,
                Err(err) => self.errors.push(format!("{}: {err}", path.display())),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_verification_hashes_the_exact_structure_bytes_on_scans_and_cache_hits()
    -> Result<(), Box<dyn Error>> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        let package = root.join("plugins/probe");
        fs::create_dir_all(&package)?;
        fs::write(
            package.join("plugin.yaml"),
            "schema: 1\nname: probe\nversion: 0.1.0\nkind: format\ncomponent: format.wasm\nfiles: ['*.probe']\n",
        )?;
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/components/test-scanner.wasm");
        fs::copy(fixture, package.join("format.wasm"))?;
        let mut plugin = InstalledPackages::for_sync(root, None, None)?
            .load_format("probe")?
            .ok_or("missing probe plugin")?;
        let path = root.join("notes.probe");
        fs::write(&path, "# First\n")?;
        File::options()
            .write(true)
            .open(&path)?
            .set_modified(SystemTime::UNIX_EPOCH)?;
        let mut scan = |check| {
            sync_file(
                File::open(&path)?,
                root,
                "notes.probe",
                &mut plugin,
                &HashSet::new(),
                check,
                None,
            )
        };
        let (first, digest) = scan(SourceCheck::Stamp)?;
        assert!(matches!(first, Outcome::Scanned));
        let cache = root.join(layout::structure_path("notes.probe"));
        let mut text = fs::read(&cache)?;
        assert_eq!(digest, blake3::hash(&text));
        text.extend_from_slice(b"# a valid change to the cached YAML\n");
        fs::write(&cache, &text)?;
        for check in [SourceCheck::Stamp, SourceCheck::Content] {
            let (outcome, digest) = scan(check)?;
            assert!(matches!(outcome, Outcome::Unchanged));
            assert_eq!(digest, blake3::hash(&text));
        }

        fs::write(&path, "# Second\n")?;
        let root = root.to_owned();
        let job = ardent_execution::spawn(move || {
            ardent_execution::wait(ardent_execution::cancellation()).expect("worker can suspend");
            let error = sync_file(
                File::open(&path).expect("source"),
                &root,
                "notes.probe",
                &mut plugin,
                &HashSet::new(),
                SourceCheck::Content,
                None,
            )
            .err()
            .expect("cancelled scan");
            matches!(
                error.downcast_ref::<ardent_format::RuntimeError>(),
                Some(ardent_format::RuntimeError::Cancelled)
            )
        })?;
        job.cancel();
        assert!(job.join()?);
        assert_eq!(fs::read(cache)?, text);
        Ok(())
    }
}
