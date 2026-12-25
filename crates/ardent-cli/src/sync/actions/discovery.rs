//! Inspect the current tracked source without publishing structures or reconciling stored views.
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::Path;
use std::rc::Rc;

use ardent_core::actions::DraftProperty;
use ardent_core::config::{self, Config};
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::outline::Outline;
use ardent_core::structure;
use ardent_core::tags::{PropertyChoice, TagDefinitions, TagSource, ValueType};
use ardent_core::view::FieldValue;
use ardent_format::{FormatPlugin, InstalledPackages, ValuePlugins};

use crate::sync::views::identity::ReviewedReferences;
use crate::sync::views::reference_choices::{self, CreationChoices, SourceRevision, Targets};
use crate::sync::{self, Project, Report, settings, source, tag_definitions};
use crate::tracked::{Patterns, TrackedFile};
use crate::{tracked, update, xdg};

enum ReferenceFiles {
    Listed(Vec<TrackedFile>, Patterns),
    Scoped(Patterns),
}

/// All consumers of a single selection see the same projected targets.
pub(super) struct ReferenceSources {
    pub(super) catalog: Rc<SourceCatalog>,
    pub(super) config: ProjectRevision,
    choices: OnceCell<io::Result<CreationChoices>>,
}

#[derive(Clone, Debug)]
pub(in crate::sync) struct ProjectRevision(String);

impl ProjectRevision {
    pub(in crate::sync) fn verify(&self, dir: &Path) -> io::Result<()> {
        let path = dir.join(config::FILE_NAME);
        let text = sync::definition_edit::read_config(&path)?;
        if structure::content_hash(text.as_bytes()) != self.0 {
            return Err(io::Error::other(format!(
                "{} changed during preparation. Review the action again.",
                path.display()
            )));
        }
        Ok(())
    }
}

pub(in crate::sync) struct SourceCatalog {
    pub(super) project: Project,
    files: ReferenceFiles,
    formats: Vec<FormatPlugin>,
}

impl SourceCatalog {
    fn tracked(
        &self,
        scope: Option<&str>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Cow<'_, [TrackedFile]>> {
        match &self.files {
            ReferenceFiles::Listed(files, _) => Ok(Cow::Borrowed(files)),
            ReferenceFiles::Scoped(patterns) => Ok(Cow::Owned(
                patterns
                    .readable_walk(&self.project.root, scope, active)?
                    .files,
            )),
        }
    }

    pub(in crate::sync) fn scan_others(
        &self,
        local: &str,
        staged: Option<&BTreeMap<String, super::StagedSource>>,
        active: &dyn Fn() -> bool,
        mut add: impl FnMut(String, Outline, String),
    ) -> io::Result<()> {
        let patterns = match &self.files {
            ReferenceFiles::Listed(_, patterns) | ReferenceFiles::Scoped(patterns) => patterns,
        };
        let root = &self.project.root;
        let walk = patterns.readable_walk(root, None, active)?;
        if !walk.errors.is_empty() {
            return Err(io::Error::other(walk.errors.join("\n")));
        }
        let mut formats = self.formats.clone();
        for entry in walk.files.into_iter().filter(|entry| entry.path != local) {
            if !active() {
                return Err(io::Error::other("Planning cancelled"));
            }
            let bytes = match staged.and_then(|files| files.get(&entry.path)) {
                Some(stage) => Cow::Borrowed(stage.bytes.as_slice()),
                None => Cow::Owned(source::read_relative(root, Path::new(&entry.path))?),
            };
            let outline = formats[entry.format]
                .outline(&entry.path, &bytes)
                .map_err(io::Error::other)?;
            add(entry.path, outline, structure::content_hash(&bytes));
        }
        Ok(())
    }

    pub(in crate::sync) fn owner(&self, file: &str) -> Option<&FormatPlugin> {
        let files = self.tracked(Some(file), &|| true).ok()?;
        let entry = files.iter().find(|f| f.path == file)?;
        self.formats.get(entry.format)
    }
}

impl ReferenceSources {
    pub(super) fn choices(
        &self,
        definitions: &TagDefinitions,
        staged: Option<&BTreeMap<String, super::StagedSource>>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<CreationChoices> {
        let catalog = &self.catalog;
        let files = catalog.tracked(None, active)?;
        live_choices(
            &catalog.project.root,
            &files,
            &mut catalog.formats.clone(),
            staged,
            definitions,
            active,
        )
    }

    /// Select evidence from the very catalog the evaluator read, without discovering owners again.
    pub(super) fn observe_reads<'a>(
        &self,
        reads: impl Iterator<Item = &'a str>,
        observed: &mut ReviewedReferences,
    ) -> io::Result<()> {
        for path in reads {
            let Some(Ok(choices)) = self.choices.get() else {
                return Err(io::Error::other(format!(
                    "Missing catalog observation for {path}"
                )));
            };
            choices.observe_rule_read(path, observed)?;
        }
        Ok(())
    }

    pub(super) fn load(
        &self,
        definitions: &TagDefinitions,
        staged: Option<&BTreeMap<String, super::StagedSource>>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<&CreationChoices> {
        self.choices
            .get_or_init(|| self.choices(definitions, staged, active))
            .as_ref()
            .map_err(|error| io::Error::new(error.kind(), error.to_string()))
    }
}

pub(in crate::sync) fn live_choices(
    root: &Path,
    files: &[TrackedFile],
    formats: &mut [FormatPlugin],
    staged: Option<&BTreeMap<String, super::StagedSource>>,
    definitions: &TagDefinitions,
    active: &dyn Fn() -> bool,
) -> io::Result<CreationChoices> {
    #[cfg(test)]
    super::REFERENCE_SCANS.set(super::REFERENCE_SCANS.get() + 1);
    let mut outlines = BTreeMap::new();
    for entry in files {
        if !active() {
            return Err(io::Error::other("Planning cancelled"));
        }
        let bytes = match staged.and_then(|sources| sources.get(&entry.path)) {
            Some(stage) => Ok(Cow::Borrowed(stage.bytes.as_slice())),
            None => source::read_relative(root, entry.path.as_ref()).map(Cow::Owned),
        };
        if let Ok(bytes) = bytes
            && let Ok(outline) = formats[entry.format].outline(&entry.path, &bytes)
        {
            let provider = &formats[entry.format];
            let revision = SourceRevision {
                action: super::action_revision(provider, &structure::content_hash(&bytes)),
                provider: provider.revision_hash.clone(),
            };
            outlines.insert(entry.path.clone(), (outline, revision));
        }
    }
    CreationChoices::from_outlines(
        &root.join(ARDENT_DIR),
        outlines,
        definitions,
        staged
            .into_iter()
            .flatten()
            .map(|(file, stage)| (file.as_str(), stage.tags.as_ref())),
    )
}

pub(in crate::sync) fn validate_value(
    root: &Path,
    field: &DraftProperty,
    value: &FieldValue,
    references: Option<&Targets>,
    definitions: &TagDefinitions,
    mut selected: impl FnMut(&str),
) -> io::Result<()> {
    if field.requires_target_check(value) {
        let choices = references.ok_or_else(|| io::Error::other("Missing reference targets"))?;
        let def = definitions
            .declared_property_definition(&field.declaration)
            .ok_or_else(|| io::Error::other(format!("Unknown property {}", field.declaration)))?;
        if let Some(items) = field.value_type.list_items(value) {
            for item in &items {
                selected(choices.require_current(item, &def, definitions)?);
            }
            return Ok(());
        }
        selected(choices.require_current(value, &def, definitions)?);
        return Ok(());
    }
    let ValueType::Plugin(kind) = field.value_type else {
        return Ok(());
    };
    let FieldValue::Text(text) = value else {
        return Err(io::Error::other(format!(
            "Expected text for {}",
            field.declaration
        )));
    };
    let dir = root.join(ARDENT_DIR);
    let user = xdg::config_dir();
    let config = settings::load(root, user.as_deref(), settings::Read::Browse)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let (name, _) = kind
        .split_once('.')
        .filter(|(name, _)| config.value_plugins.contains_key(*name))
        .ok_or_else(|| io::Error::other(format!("No enabled provider for {kind}")))?;
    if update::pending(&dir, name).map_err(io::Error::other)? {
        return Err(io::Error::other(format!(
            "{name} has a pending update; run sync first"
        )));
    }
    let cache = settings::compilation_dir(root, config.compilation_cache.unwrap_or_default());
    let packages = InstalledPackages::for_sync(&dir, user.as_deref(), cache.as_deref())
        .map_err(io::Error::other)?;
    let provider = sync::read_package(root, user.as_deref(), name, &mut HashSet::new(), || {
        packages.load_value(name)
    })
    .map_err(io::Error::other)?
    .ok_or_else(|| io::Error::other(format!("Missing value plugin {name}")))?;
    let mut values = ValuePlugins::default();
    values.insert(provider);
    values
        .parse(&kind, text)
        .map_err(|e| io::Error::other(format!("{}: {e}", field.declaration)))?;
    Ok(())
}

struct CatalogInputs {
    schema: TagDefinitions,
    formats: Vec<FormatPlugin>,
    views: tag_definitions::ViewDeclarations,
    patterns: Patterns,
    unavailable: HashSet<String>,
    report: Report,
}

fn catalog_snapshot(
    project: &Project,
    active: &dyn Fn() -> bool,
) -> io::Result<(CatalogInputs, String)> {
    let (config, text) = settings::load_snapshot(
        &project.root,
        xdg::config_dir().as_deref(),
        settings::Read::Browse,
    )
    .map_err(|error| io::Error::other(error.to_string()))?;
    Ok((inputs_with_config(project, active, config)?, text))
}

fn inputs_with_config(
    project: &Project,
    active: &dyn Fn() -> bool,
    config: Config,
) -> io::Result<CatalogInputs> {
    let root = project.root.as_path();
    let dir = root.join(ARDENT_DIR);
    let user = xdg::config_dir();
    let cache = settings::compilation_dir(root, config.compilation_cache.unwrap_or_default());
    let packages = InstalledPackages::for_sync(&dir, user.as_deref(), cache.as_deref())
        .map_err(io::Error::other)?;
    let (mut patterns, overrides) =
        sync::project_patterns(root, &config).map_err(io::Error::other)?;
    let mut report = Report::default();
    let mut invalid = HashSet::new();
    let (formats, unavailable) = sync::load_plugins(
        project,
        cache.as_deref(),
        overrides,
        &mut patterns,
        &mut report,
        HashSet::new(),
        |name| {
            if !active() {
                return Err("Planning cancelled".into());
            }
            if update::pending(&dir, name)? {
                return Err(format!(
                    "format {name} has a pending update; run sync first"
                ));
            }
            sync::read_package(root, user.as_deref(), name, &mut invalid, || {
                packages.load_format(name)
            })
        },
    );
    report.compilation_dir = cache;
    let mut view_declarations = tag_definitions::ViewDeclarations::default();
    for name in config.views.keys() {
        if let Some(catalog) = sync::read_package(root, user.as_deref(), name, &mut invalid, || {
            packages.view_tag_catalog(name)
        })
        .map_err(io::Error::other)?
        {
            view_declarations
                .add(name, catalog.definitions, &catalog.applications)
                .map_err(io::Error::other)?;
        }
    }
    for name in config.value_plugins.keys() {
        match sync::read_package(root, user.as_deref(), name, &mut invalid, || {
            packages.load_value(name)
        }) {
            Ok(Some(provider)) => report.values.insert(provider),
            Ok(None) => {}
            Err(error) => report.errors.push(format!("{name}: {error}")),
        }
    }
    view_declarations
        .include_values(&report.values)
        .map_err(io::Error::other)?;
    let unavailable = unavailable.into_iter().map(str::to_owned).collect();
    Ok(CatalogInputs {
        schema: config.tag_definitions,
        formats,
        views: view_declarations,
        patterns,
        unavailable,
        report,
    })
}

/// Read all enabled declarations, including packages unused by the selected source.
pub(in crate::sync) fn full_catalog(
    project: &Project,
    active: &dyn Fn() -> bool,
) -> io::Result<Report> {
    let (inputs, _) = catalog_snapshot(project, active)?;
    resolve_catalog(project, active, inputs)
}

/// Pair the editable text with the declarations resolved from those exact bytes.
pub(in crate::sync) fn editable_catalog(
    project: &Project,
    active: &dyn Fn() -> bool,
) -> io::Result<(Report, String)> {
    let path = project.root.join(ARDENT_DIR).join(config::FILE_NAME);
    let text = sync::definition_edit::read_config(&path)?;
    let (config, _) = settings::resolve_text(
        &project.root,
        xdg::config_dir().as_deref(),
        &text,
        settings::Read::Browse,
    )
    .map_err(|error| io::Error::other(error.to_string()))?;
    let inputs = inputs_with_config(project, active, config)?;
    Ok((resolve_catalog(project, active, inputs)?, text))
}

/// Resolve plugin declarations while migrating the on-disk project configuration.
pub(in crate::sync) fn migration_catalog(
    project: &Project,
    config: Config,
) -> io::Result<TagDefinitions> {
    let inputs = inputs_with_config(project, &|| true, config)?;
    Ok(resolve_catalog(project, &|| true, inputs)?.tag_definitions)
}

pub(super) fn precondition_views(defs: &TagDefinitions) -> BTreeSet<&str> {
    if !defs.has_preconditions() {
        return BTreeSet::new();
    }
    receiver_views(defs)
}

fn receiver_views(defs: &TagDefinitions) -> BTreeSet<&str> {
    defs.tag_names()
        .filter_map(|id| match defs.tag_source(id) {
            Some(TagSource::View(name)) => Some(name),
            _ => None,
        })
        .collect()
}

pub(in crate::sync) fn load_precondition_views(dir: &Path, report: &mut Report) -> io::Result<()> {
    if !report.tag_definitions.has_preconditions() {
        return Ok(());
    }
    load_receiver_views(dir, report)
}

pub(super) fn load_receiver_views(dir: &Path, report: &mut Report) -> io::Result<()> {
    let names = receiver_views(&report.tag_definitions);
    if names.is_empty() {
        return Ok(());
    }
    let user = xdg::config_dir();
    let packages =
        InstalledPackages::for_sync(dir, user.as_deref(), report.compilation_dir.as_deref())
            .map_err(io::Error::other)?;
    for name in names {
        let view = packages
            .load_view(name)
            .map_err(io::Error::other)?
            .ok_or_else(|| io::Error::other(format!("Missing view {name}")))?;
        report.views.push(view);
    }
    Ok(())
}

pub(in crate::sync) fn full_property_catalog(
    project: &Project,
    active: &dyn Fn() -> bool,
) -> io::Result<BTreeMap<String, PropertyChoice>> {
    let (inputs, _) = catalog_snapshot(project, active)?;
    Ok(resolve_catalog(project, active, inputs)?
        .tag_definitions
        .property_catalog())
}

fn resolve_catalog(
    project: &Project,
    active: &dyn Fn() -> bool,
    inputs: CatalogInputs,
) -> io::Result<Report> {
    let CatalogInputs {
        mut schema,
        mut formats,
        views,
        patterns,
        mut report,
        ..
    } = inputs;
    let root = &project.root;
    let walk = patterns.readable_walk(root, None, active)?;
    tag_definitions::resolve(
        &mut schema,
        tag_definitions::Catalog::All,
        tag_definitions::Packages {
            formats: &mut formats,
            views,
        },
        &root.join(ARDENT_DIR),
        &walk,
        tag_definitions::Sources::Live(root, active),
        &mut report.errors,
    )
    .map_err(io::Error::other)?;
    report.browse_formats = formats;
    if !report.errors.is_empty() {
        return Err(io::Error::other(report.errors.join("\n")));
    }
    report.files = walk
        .files
        .iter()
        .map(|file| (file.path.clone(), None))
        .collect();
    report.tracked_files = walk.files;
    report.outlines_complete = walk.errors.is_empty();
    report.tag_definitions = schema;
    Ok(report)
}

pub(in crate::sync) fn tag_references(
    project: &Project,
    report: &mut Report,
    active: &dyn Fn() -> bool,
) -> io::Result<CreationChoices> {
    let choices = live_choices(
        &project.root,
        &report.tracked_files,
        &mut report.browse_formats,
        None,
        &report.tag_definitions,
        active,
    )?;
    report.reference_targets = choices.targets.clone();
    Ok(choices)
}

pub(in crate::sync) fn verify_providers(
    project: &Project,
    mut expected: BTreeMap<String, String>,
) -> io::Result<()> {
    let (inputs, _) = catalog_snapshot(project, &|| true)?;
    let scope = if expected.len() == 1 {
        expected.keys().next().map(String::as_str)
    } else {
        None
    };
    let walk = inputs
        .patterns
        .readable_walk(&project.root, scope, &|| true)?;
    for file in walk.files {
        if let Some(revision) = expected.remove(&file.path)
            && inputs.formats[file.format].revision_hash != revision
        {
            return Err(io::Error::other(format!(
                "{}: format provider changed. Review the action again.",
                file.path
            )));
        }
    }
    if let Some(file) = expected.keys().next() {
        return Err(io::Error::other(format!("{file}: source is not tracked")));
    }
    Ok(())
}

pub(super) fn format(
    project: &Project,
    file: &str,
    hosted: Option<&dyn Fn() -> bool>,
) -> io::Result<(FormatPlugin, TagDefinitions, ReferenceSources)> {
    let root = project.root.as_path();
    let dir = root.join(ARDENT_DIR);
    let (inputs, text) = catalog_snapshot(project, hosted.unwrap_or(&|| true))?;
    let CatalogInputs {
        schema,
        mut formats,
        views: view_declarations,
        patterns,
        unavailable,
        mut report,
        ..
    } = inputs;
    let schema = &schema;
    let scoped = hosted.is_some()
        && !schema.has_invariants()
        && !schema.has_preconditions()
        && !schema.has_property_formulas()
        && !formats.iter().any(FormatPlugin::declares_formulas)
        && tag_definitions::shared_scanner_namespaces(&formats).is_empty()
        && view_declarations.is_empty()
        && !schema.needs_tag_catalog()
        && !reference_choices::needs_catalog(&dir, schema)?
        && schema.referenced_format_tags().is_empty();
    let walk = if let Some(active) = hosted {
        patterns.readable_walk(root, scoped.then_some(file), active)?
    } else {
        tracked::walk(root, &patterns)
    };
    let selected = walk
        .files
        .iter()
        .find(|f| f.path == file)
        .ok_or_else(|| io::Error::other(format!("{file}: source is not tracked")))?;
    if !unavailable.is_empty()
        && let Some((text, _)) = sync::read_structure_text(&dir.join(layout::structure_path(file)))
    {
        sync::check_cached_owner(&text, &unavailable.iter().map(String::as_str).collect())?;
    }
    let mut definitions = schema.clone();
    tag_definitions::resolve(
        &mut definitions,
        tag_definitions::Catalog::Referenced(None),
        tag_definitions::Packages {
            formats: &mut formats,
            views: view_declarations,
        },
        &dir,
        &walk,
        tag_definitions::Sources::Live(root, hosted.unwrap_or(&|| true)),
        &mut report.errors,
    )
    .map_err(io::Error::other)?;
    let plugin = formats[selected.format].clone();
    let references = ReferenceSources {
        choices: OnceCell::new(),
        config: ProjectRevision(structure::content_hash(text.as_bytes())),
        catalog: Rc::new(SourceCatalog {
            project: project.clone(),
            files: if scoped {
                ReferenceFiles::Scoped(patterns)
            } else {
                ReferenceFiles::Listed(walk.files, patterns)
            },
            formats,
        }),
    };
    Ok((plugin, definitions, references))
}
