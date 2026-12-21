//! Inspect the current tracked source without publishing structures or reconciling stored views.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::actions::DraftProperty;
use ardent_core::config::Config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::tags::{PropertyChoice, TagDefinitions, TagSource, ValueType};
use ardent_eval::inherited;
use ardent_format::{FormatPlugin, InstalledPackages, ValuePlugins};

use crate::sync::views::reference_choices::{self, CreationChoices};
use crate::sync::{self, Project, Report, settings, source, tag_definitions};
use crate::tracked::{Patterns, TrackedFile};
use crate::{tracked, update, xdg};

pub(super) enum ReferenceFiles {
    Listed(Vec<TrackedFile>),
    Scoped(Patterns),
}

pub(super) enum ReferenceSources {
    Unneeded,
    Pending {
        root: PathBuf,
        files: ReferenceFiles,
        staged: Option<Arc<BTreeMap<String, super::StagedSource>>>,
        formats: Vec<FormatPlugin>,
    },
    Ready(CreationChoices),
}

impl ReferenceSources {
    pub(super) fn for_fields(
        &mut self,
        fields: &[DraftProperty],
        definitions: &TagDefinitions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<&CreationChoices>> {
        if !fields
            .iter()
            .any(|field| field.required && field.value_type.choice_kind() == ValueType::Reference)
        {
            return Ok(None);
        }
        if let Self::Pending {
            root,
            files,
            staged,
            formats,
        } = self
        {
            let walk;
            let files = match files {
                ReferenceFiles::Listed(files) => files.as_slice(),
                ReferenceFiles::Scoped(patterns) => {
                    walk = patterns.readable_walk(root, None, active)?;
                    &walk.files
                }
            };
            *self = Self::Ready(live_choices(
                root,
                files,
                formats,
                staged.as_deref(),
                definitions,
                active,
            )?);
        }
        match self {
            Self::Ready(choices) => Ok(Some(choices)),
            _ => Err(io::Error::other(
                "Missing project sources for a required reference",
            )),
        }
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
            outlines.insert(entry.path.clone(), outline);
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
    text: &str,
) -> io::Result<()> {
    let ValueType::Plugin(kind) = field.value_type else {
        return Ok(());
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

fn catalog_inputs(project: &Project, active: &dyn Fn() -> bool) -> io::Result<CatalogInputs> {
    let root = project.root.as_path();
    let config = settings::load(root, xdg::config_dir().as_deref(), settings::Read::Browse)
        .map_err(|error| io::Error::other(error.to_string()))?;
    inputs_with_config(project, active, config)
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
    resolve_catalog(project, active, catalog_inputs(project, active)?)
}

/// Resolve plugin declarations while migrating the on-disk project configuration.
pub(in crate::sync) fn migration_catalog(
    project: &Project,
    config: Config,
) -> io::Result<TagDefinitions> {
    let inputs = inputs_with_config(project, &|| true, config)?;
    Ok(resolve_catalog(project, &|| true, inputs)?.tag_definitions)
}

pub(super) fn required_views(defs: &TagDefinitions) -> BTreeSet<&str> {
    let mut names = defs
        .project_requirements()
        .filter_map(|key| defs.property_view(key))
        .collect::<BTreeSet<_>>();
    if defs.has_invariants() || defs.has_preconditions() {
        names.extend(defs.tag_names().filter_map(|id| match defs.tag_source(id) {
            Some(TagSource::View(name)) => Some(name),
            _ => None,
        }));
    }
    names
}

pub(in crate::sync) fn load_required_views(dir: &Path, report: &mut Report) -> io::Result<()> {
    let names = required_views(&report.tag_definitions);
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
            .ok_or_else(|| io::Error::other(format!("Missing required view {name}")))?;
        report.views.push(view);
    }
    Ok(())
}

pub(in crate::sync) fn full_property_catalog(
    project: &Project,
    active: &dyn Fn() -> bool,
) -> io::Result<BTreeMap<String, PropertyChoice>> {
    let inputs = catalog_inputs(project, active)?;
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
    inherited::validate_requirements(&schema, &report).map_err(io::Error::other)?;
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

pub(in crate::sync) fn tag_creation_references(
    project: &Project,
    report: &mut Report,
    fields: &[DraftProperty],
    active: &dyn Fn() -> bool,
) -> io::Result<Option<CreationChoices>> {
    if !fields
        .iter()
        .any(|field| field.required && field.value_type.choice_kind() == ValueType::Reference)
        && !ardent_eval::needs_reference_targets(&report.tag_definitions, std::iter::empty())
    {
        return Ok(None);
    }
    let choices = live_choices(
        &project.root,
        &report.tracked_files,
        &mut report.browse_formats,
        None,
        &report.tag_definitions,
        active,
    )?;
    report.reference_targets = choices.targets.clone();
    Ok(Some(choices))
}

pub(super) fn format(
    project: &Project,
    file: &str,
    hosted: Option<&dyn Fn() -> bool>,
) -> io::Result<(FormatPlugin, TagDefinitions, ReferenceSources)> {
    let root = project.root.as_path();
    let dir = root.join(ARDENT_DIR);
    let CatalogInputs {
        schema,
        mut formats,
        views: view_declarations,
        patterns,
        unavailable,
        mut report,
        ..
    } = catalog_inputs(project, hosted.unwrap_or(&|| true))?;
    let required_references = schema
        .reference_properties()
        .any(|(key, _)| schema.has_requirement(&key));
    let schema = &schema;
    let scoped = hosted.is_some()
        && !schema.has_invariants()
        && !schema.has_preconditions()
        && !formats.iter().any(FormatPlugin::declares_rules)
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
    report.browse_formats.clone_from(&formats);
    inherited::validate_requirements(&definitions, &report).map_err(io::Error::other)?;
    if !required_references {
        return Ok((
            formats.swap_remove(selected.format),
            definitions,
            ReferenceSources::Unneeded,
        ));
    }
    let plugin = formats[selected.format].clone();
    let references = ReferenceSources::Pending {
        staged: None,
        root: root.into(),
        files: if scoped {
            ReferenceFiles::Scoped(patterns)
        } else {
            ReferenceFiles::Listed(walk.files)
        },
        formats,
    };
    Ok((plugin, definitions, references))
}
