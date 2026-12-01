use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    structure::Structure,
    tags::{FormatTag, TagDefinitions},
};
use ardent_format::FormatPlugin;

use super::source;
use crate::tracked::TrackedFile;

/// Resolve format bases from enabled components. A scanner-only component declares its kinds by emitting nodes.
pub(super) fn resolve(
    definitions: &mut TagDefinitions,
    plugins: &mut [FormatPlugin],
    dir: &Path,
    tracked: &[TrackedFile],
    files: &[(String, Option<String>)],
) -> Result<(), String> {
    let required = definitions.format_bases();
    if required.is_empty() {
        return Ok(());
    }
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
        schemas.extend(
            plugin
                .tag_definitions()
                .map_err(|error| format!("{}: {error}", plugin.name))?,
        );
        missing.retain(|id| !schemas.contains_key(*id));
        for (file, (_, error)) in tracked.iter().zip(files) {
            if missing.is_empty() {
                break;
            }
            if file.format != index || error.is_some() {
                continue;
            }
            let path = dir.join(layout::structure_path(&file.path));
            let yaml = source::open_regular(&path)
                .and_then(io::read_to_string)
                .map_err(|error| format!("{}: {error}", path.display()))?;
            let structure = Structure::from_yaml(&yaml)
                .map_err(|error| format!("{}: {error}", path.display()))?;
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
    }
    definitions.resolve_formats(schemas)
}
