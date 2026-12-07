//! Bind source actions to the authored identities occupying numbered sibling positions.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::sync::{Arc, RwLock};

use ardent_core::{config, outline, tags::TagDefinitions, view};

use super::{files::Files, read_regular};

mod sources;
use crate::sync::{actions, config_references, settings};
pub(super) use sources::remember;

#[derive(Clone, Default)]
pub(crate) struct Snapshot(Arc<RwLock<BTreeMap<String, String>>>);

impl Snapshot {
    pub(crate) fn revision(&self, file: &str, base: String) -> String {
        let revisions = self.0.read().unwrap_or_else(|e| e.into_inner());
        with_suffix(base, revisions.get(file).cloned())
    }

    pub(in crate::sync) fn replace(&self, revisions: BTreeMap<String, String>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = revisions;
    }
}

pub(crate) fn suffix(root: &Path, file: &str) -> io::Result<Option<String>> {
    let views = sources::for_source(root, file)?;
    let bytes = read_regular(root, Path::new(config::FILE_NAME))?;
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let config = settings::project(root, text, settings::Read::Browse).map_err(io::Error::other)?;
    let references = config_references::yaml::occurrences(text)?;
    Ok(position_hashes(&views, &references, &config.tag_definitions).remove(file))
}

pub(crate) fn with_suffix(mut revision: String, suffix: Option<String>) -> String {
    if let Some(suffix) = suffix {
        revision.push(':');
        revision.push_str(&suffix);
    }
    revision
}

pub(super) fn positions(
    root: &Path,
    views: &Files,
    definitions: &TagDefinitions,
) -> io::Result<BTreeMap<String, String>> {
    let bytes = read_regular(root, Path::new(config::FILE_NAME))?;
    let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
    let references = config_references::yaml::occurrences(text)?;
    Ok(position_hashes(views, &references, definitions))
}

fn position_hashes(
    views: &Files,
    references: &[String],
    definitions: &TagDefinitions,
) -> BTreeMap<String, String> {
    let mut hashes = BTreeMap::new();
    let fixed_strings = definitions.fixed_string_fields();
    for (view_path, stored) in views {
        let project = super::tags::is_tag_file(view_path).then_some(&fixed_strings);
        for (index, entry) in stored.view.entries.iter().enumerate() {
            entry.visit_node_paths(project, |path| {
                if !numbered(path) {
                    return;
                }
                let digest = hashes
                    .entry(actions::source_file(path))
                    .or_insert_with(blake3::Hasher::new);
                for part in [
                    view_path.as_os_str().as_encoded_bytes(),
                    &(index as u64).to_le_bytes(),
                    entry.id.as_deref().unwrap_or_default().as_bytes(),
                    path.as_bytes(),
                ] {
                    digest.update(&(part.len() as u64).to_le_bytes());
                    digest.update(part);
                }
            });
        }
    }
    for path in references.iter().filter(|path| numbered(path)) {
        let digest = hashes
            .entry(actions::source_file(path))
            .or_insert_with(blake3::Hasher::new);
        for part in [config::FILE_NAME.as_bytes(), path.as_bytes()] {
            digest.update(&(part.len() as u64).to_le_bytes());
            digest.update(part);
        }
    }
    hashes
        .into_iter()
        .map(|(file, digest)| (file, digest.finalize().to_hex().to_string()))
        .collect()
}

fn numbered(path: &str) -> bool {
    if view::deleted_original_path(path).is_some() {
        return false;
    }
    let mut current = path;
    while let Some(parent) = outline::parent_path(current) {
        if current.rsplit_once('.').is_some_and(|(_, digits)| {
            !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit())
        }) {
            return true;
        }
        current = parent;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::super::files;
    use super::*;
    use ardent_core::view::ViewFile;

    #[test]
    fn swapping_configured_references_to_identical_siblings_changes_their_source_revision() {
        let before: [String; 3] = [
            "a.md#list.1/item.1".into(),
            "b.md#item.1".into(),
            "a.md#list.1/item.2".into(),
        ];
        let after = [before[2].clone(), before[1].clone(), before[0].clone()];
        let original = position_hashes(&Files::new(), &before, &Default::default());
        let moved = position_hashes(&Files::new(), &after, &Default::default());
        assert_ne!(original["a.md"], moved["a.md"]);
        assert_eq!(original["b.md"], moved["b.md"]);
    }

    #[test]
    fn sorting_entries_by_path_after_a_swap_still_changes_the_revision() -> io::Result<()> {
        let hashes = |first, second| -> io::Result<_> {
            let text = format!(
                "schema: 1\nentries:\n- id: {first}\n  anchor: {{path: 'a.md#item.1', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{}}\n- id: {second}\n  anchor: {{path: 'a.md#item.2', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{}}\n"
            );
            let view = ViewFile::from_yaml(&text).map_err(io::Error::other)?;
            Ok(position_hashes(
                &Files::from([(
                    "views/a.md/test.yaml".into(),
                    files::Stored { view, digest: None },
                )]),
                &[],
                &Default::default(),
            ))
        };
        let original = hashes("4k2m9qx7tb", "m3tz8e5kdp")?;
        assert!(original.contains_key("a.md"));
        assert_ne!(original, hashes("m3tz8e5kdp", "4k2m9qx7tb")?);
        Ok(())
    }
}
