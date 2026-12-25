//! Reuse sync's list of source files referenced by each distinct sidecar revision.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{layout, structure, view::ViewFile};
use ardent_format::MAX_SOURCE_BYTES;

use super::super::{
    files::{self, Files},
    parse_view, read_regular,
};
use super::numbered;
use crate::sync::actions;

const INDEX: &str = "cache/verified/views/position-sources-v1.json";
type Sources = BTreeMap<String, BTreeSet<String>>;

fn load(root: &Path) -> Sources {
    read_regular(root, Path::new(INDEX))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn referenced_sources(view: &ViewFile) -> BTreeSet<String> {
    let mut sources = BTreeSet::new();
    for entry in &view.entries {
        // This index depends only on sidecar bytes. Include potential markers and filter by declaration in positions.
        entry.visit_node_paths(None, |path| {
            if numbered(path) {
                sources.insert(actions::source_file(path));
            }
        });
    }
    sources
}

pub(in crate::sync::views) fn remember(root: &Path, views: &Files) {
    let mut previous = load(root);
    let mut next = Sources::new();
    let mut changed = false;
    for stored in views.values() {
        if let Some(digest) = &stored.digest {
            next.entry(digest.clone()).or_insert_with(|| {
                previous.remove(digest).unwrap_or_else(|| {
                    changed = true;
                    referenced_sources(&stored.view)
                })
            });
        }
    }
    if (changed || !previous.is_empty())
        && let Ok(bytes) = serde_json::to_vec(&next)
        && bytes.len() <= MAX_SOURCE_BYTES
    {
        // A missing index costs another parse. It never blocks sync or an action.
        let _ = layout::write_atomic(root, INDEX, &bytes);
    }
}

pub(super) fn for_sources(root: &Path, targets: &BTreeSet<&str>) -> io::Result<Files> {
    let sources = load(root);
    let literal = targets.iter().all(|target| {
        target
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"./-_".contains(&b))
    });
    let mut views = Files::new();
    files::visit(root, Default::default(), &mut Vec::new(), |path| {
        let bytes = read_regular(root, path)?;
        if let Some(files) = sources.get(&structure::content_hash(&bytes)) {
            if !files.iter().any(|file| targets.contains(file.as_str())) {
                return Ok(());
            }
        } else if literal
            && let Ok(text) = std::str::from_utf8(&bytes)
            && !text.contains(['\\', '!'])
            && !targets.iter().any(|target| text.contains(*target))
        {
            // Without escapes or explicit YAML tags, a path containing this filename spells it literally.
            return Ok(());
        }
        let view = parse_view(path, &bytes)?;
        views.insert(path.to_owned(), files::Stored { view, digest: None });
        Ok(())
    })?;
    Ok(views)
}
