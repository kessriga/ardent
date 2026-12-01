use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    structure::Structure,
    tags::{FormatTag, TagDefinitions},
};
use ardent_format::FormatPlugin;

mod cache;

use super::source;
use crate::tracked::Walk;

/// Resolve format bases from enabled components. A scanner-only component declares its kinds by emitting nodes.
pub(super) fn resolve(
    definitions: &mut TagDefinitions,
    edited_format_tag: Option<&str>,
    plugins: &mut [FormatPlugin],
    dir: &Path,
    walk: &Walk,
    files: &[(String, Option<String>)],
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
        let declarations = match cache::declarations(dir, plugin, errors) {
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
        for (file, (_, error)) in walk.files.iter().zip(files) {
            if missing.is_empty() {
                break;
            }
            if file.format != index {
                continue;
            }
            if error.is_some() {
                incomplete = true;
                continue;
            }
            let path = dir.join(layout::structure_path(&file.path));
            let structure = source::open_regular(&path)
                .and_then(io::read_to_string)
                .and_then(|yaml| Structure::from_yaml(&yaml).map_err(io::Error::other));
            let structure = match structure {
                Ok(structure) => structure,
                Err(error) => {
                    errors.push(format!("{}: {error}", path.display()));
                    incomplete = true;
                    continue;
                }
            };
            for node in structure.outline.nodes {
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
