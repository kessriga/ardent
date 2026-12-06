//! Inspect the current tracked source without publishing structures or reconciling stored views.
use std::collections::HashSet;
use std::io;

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::tags::TagDefinitions;
use ardent_format::{FormatPlugin, InstalledPackages};

use crate::sync::{self, Project, Report, settings, tag_definitions};
use crate::{tracked, update, xdg};

pub(super) fn format(
    project: &Project,
    file: &str,
    hosted: Option<&dyn Fn() -> bool>,
) -> io::Result<(FormatPlugin, TagDefinitions)> {
    let root = project.root.as_path();
    let dir = root.join(ARDENT_DIR);
    let user = xdg::config_dir();
    let config = settings::load(root, user.as_deref(), settings::Read::Browse)
        .map_err(|error| io::Error::other(error.to_string()))?;
    let cache = settings::compilation_dir(root, config.compilation_cache.unwrap_or_default());
    let packages = InstalledPackages::for_sync(&dir, user.as_deref(), cache.as_deref())
        .map_err(io::Error::other)?;
    let (mut patterns, overrides) =
        sync::project_patterns(root, &config).map_err(io::Error::other)?;
    let mut report = Report::default();
    let mut invalid = HashSet::new();
    let (mut formats, unavailable) = sync::load_plugins(
        project,
        cache.as_deref(),
        overrides,
        &mut patterns,
        &mut report,
        HashSet::new(),
        |name| {
            if hosted.is_some_and(|active| !active()) {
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
    let walk = if let Some(active) = hosted {
        let schema = &config.tag_definitions;
        let scope = (view_declarations.is_empty()
            && !schema.needs_tag_catalog()
            && schema.referenced_format_tags().is_empty())
        .then_some(file);
        patterns.readable_walk(root, scope, active)?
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
        sync::check_cached_owner(&text, &unavailable)?;
    }
    let mut definitions = config.tag_definitions;
    tag_definitions::resolve(
        &mut definitions,
        None,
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
    Ok((formats.swap_remove(selected.format), definitions))
}
