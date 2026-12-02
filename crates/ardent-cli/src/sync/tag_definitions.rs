use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    outline::Outline,
    structure::Structure,
    tags::{FormatTag, TagDefinitions},
};
use ardent_format::FormatPlugin;

mod cache;

use super::source;
use crate::tracked::Walk;

pub(super) enum Sources<'a> {
    Synced(&'a [(String, Option<String>)]),
    Live(&'a Path, &'a dyn Fn() -> bool),
}

/// Resolve format bases from enabled components. A scanner-only component declares its kinds by emitting nodes.
pub(super) fn resolve(
    definitions: &mut TagDefinitions,
    edited_format_tag: Option<&str>,
    plugins: &mut [FormatPlugin],
    dir: &Path,
    walk: &Walk,
    sources: Sources,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    let mut required = definitions.format_bases();
    required.extend(edited_format_tag);
    if required.is_empty() {
        return Ok(());
    }
    let mut deferred = required.clone();
    let mut schemas = BTreeMap::new();
    for (index, plugin) in plugins.iter_mut().enumerate() {
        let mut missing: BTreeSet<_> = required
            .iter()
            .copied()
            .filter(|id| id.split_once('.').is_some_and(|(ns, _)| ns == plugin.name))
            .collect();
        if missing.is_empty() {
            continue;
        }
        let declarations = match sources {
            Sources::Synced(_) => cache::declarations(dir, plugin, errors),
            Sources::Live(..) => plugin.tag_definitions(),
        };
        let declarations = match declarations {
            Ok(declarations) => declarations,
            Err(error) => {
                errors.push(format!("format plugin {}: {error}", plugin.name));
                continue;
            }
        };
        deferred.retain(|id| !missing.contains(id));
        schemas.extend(declarations);
        missing.retain(|id| !schemas.contains_key(*id));
        let mut incomplete = !walk.errors.is_empty();
        for (i, file) in walk.files.iter().enumerate() {
            if missing.is_empty() {
                break;
            }
            if file.format != index {
                continue;
            }
            let outline = match sources {
                Sources::Synced(files) if files[i].1.is_some() => {
                    incomplete = true;
                    continue;
                }
                Sources::Synced(_) => {
                    let path = dir.join(layout::structure_path(&file.path));
                    source::open_regular(&path)
                        .and_then(io::read_to_string)
                        .and_then(|yaml| Structure::from_yaml(&yaml).map_err(io::Error::other))
                        .map(|structure| structure.outline)
                }
                Sources::Live(_, active) if !active() => return Err("Planning cancelled".into()),
                Sources::Live(root, _) => source::read_relative(root, Path::new(&file.path))
                    .and_then(|bytes| plugin.outline(&file.path, &bytes).map_err(io::Error::other)),
            };
            let Outline { nodes } = match outline {
                Ok(outline) => outline,
                Err(error) => {
                    errors.push(format!("{}: {error}", file.path));
                    incomplete = true;
                    continue;
                }
            };
            for node in nodes {
                if missing.remove(node.type_tag.as_str()) {
                    schemas.insert(
                        node.type_tag,
                        FormatTag {
                            base: vec!["root".into()],
                            ..FormatTag::default()
                        },
                    );
                }
            }
        }
        // An undiscovered or unreadable file may be the only source of an implicit kind.
        if incomplete {
            deferred.extend(missing);
        }
    }
    definitions.resolve_formats(schemas, deferred.into_iter().map(str::to_owned).collect())
}

pub(crate) fn extend_document(
    definitions: &mut TagDefinitions,
    mut formats: BTreeMap<String, FormatTag>,
    outline: &Outline,
) {
    for node in &outline.nodes {
        formats
            .entry(node.type_tag.clone())
            .or_insert_with(|| FormatTag {
                base: vec!["root".into()],
                ..FormatTag::default()
            });
    }
    definitions.extend_format_metadata(formats);
}
