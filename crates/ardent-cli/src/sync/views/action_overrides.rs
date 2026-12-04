//! An instance can turn off an action granted by its type without changing the type.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::outline::{Node, Outline};
use ardent_core::tags::{self, DISABLED_ACTIONS, TAG_VIEW};
use ardent_core::view::{self, Anchor, AnchorIndex, FieldValue, Fields, Status, ViewEntry};

use super::{action_tags, blocked, files, view_path};
use crate::sync::CacheNames;

pub(crate) fn disabled_actions(
    dir: &Path,
    file: &str,
    outline: &Outline,
) -> io::Result<BTreeMap<String, BTreeSet<String>>> {
    let local = view_path(file, TAG_VIEW);
    let (files, mut unreadable) = files::discover_matching(
        dir,
        CacheNames::default(),
        &mut Vec::new(),
        super::tags::is_tag_file,
    )?;
    unreadable.extend(files::pending_endpoints(dir)?);
    if blocked(dir, &local, &unreadable) {
        return Err(io::Error::other(
            "The action settings for this file are unavailable.",
        ));
    }
    let mut result = BTreeMap::<String, BTreeSet<String>>::new();
    let mut index = None;
    for (path, stored) in files {
        let mut other_source = None;
        for entry in &stored.view.entries {
            if !entry.fields.contains_key(DISABLED_ACTIONS) {
                continue;
            }
            let index = index.get_or_insert_with(|| AnchorIndex::new([(file, outline)]));
            let mut link = entry.anchor.link.clone();
            if index.resolve(&mut link).is_none() {
                continue;
            }
            if path != local
                && other_source
                    .get_or_insert_with(|| action_tags::current_tag_source(dir, &path))
                    .as_ref()
                    .is_some_and(|old| old.nodes.iter().any(|n| n.path == entry.anchor.link.path))
                && entry.anchor.link.path != link.path
            {
                continue;
            }
            let keys = tags::disabled_actions(&entry.fields).map_err(io::Error::other)?;
            // Until an ambiguous move is confirmed, only its possible targets inherit the restriction.
            if link.status == Status::Unconfirmed && entry.anchor.link.path != link.path {
                for candidate in outline
                    .nodes
                    .iter()
                    .filter(|n| n.fingerprint == link.fingerprint)
                {
                    result
                        .entry(candidate.path.clone())
                        .or_default()
                        .extend(keys.iter().cloned());
                }
            }
            result
                .entry(link.path)
                .or_default()
                .extend(keys.iter().cloned());
        }
    }
    Ok(result)
}

/// Re-read the sidecar before publishing, preserving unrelated fields and concurrent editor changes.
pub(in crate::sync) fn save_action_enabled(
    dir: &Path,
    file: &str,
    outline: &Outline,
    node: &Node,
    key: &str,
    enabled: bool,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let path = view_path(file, TAG_VIEW);
    let (mut files, mut unreadable) = files::discover(dir, CacheNames::default(), &mut Vec::new())?;
    unreadable.extend(files::pending_endpoints(dir)?);
    if blocked(dir, &path, &unreadable) {
        return Err(io::Error::other("The tag assignment cannot be edited."));
    }
    let index = AnchorIndex::new([(file, outline)]);
    let mut existing = None;
    for (place, stored) in files.iter().filter(|(p, _)| super::tags::is_tag_file(p)) {
        for (i, entry) in stored.view.entries.iter().enumerate() {
            let mut link = entry.anchor.link.clone();
            if place != &path && link.path != node.path {
                continue;
            }
            if index.resolve(&mut link).is_none() || link.path != node.path {
                continue;
            }
            if entry.anchor.has_quote() {
                let parent = dir
                    .parent()
                    .ok_or_else(|| io::Error::other("Missing project root"))?;
                let source = super::read_regular(parent, Path::new(file))?;
                let bytes = source
                    .get(node.range.clone())
                    .ok_or_else(|| io::Error::other("Action target changed"))?;
                let mut anchor = entry.anchor.clone();
                anchor.resolve_quote(bytes, &node.path);
                if anchor.link.status != Status::Confirmed {
                    return Err(io::Error::other(
                        "The action settings have an unconfirmed source quote.",
                    ));
                }
            }
            if place != &path
                || entry.anchor.link.path != node.path
                || link.status != Status::Confirmed
                || existing.replace(i).is_some()
            {
                return Err(io::Error::other(
                    "The action's tag assignment moved or is ambiguous. Sync before editing.",
                ));
            }
        }
    }
    let fresh = if existing.is_none() {
        let mut used = files
            .values()
            .flat_map(|f| f.view.entries.iter().filter_map(|e| e.id.clone()))
            .collect();
        Some(view::fresh_id(&mut used))
    } else {
        None
    };
    let stored = files.entry(path.clone()).or_default();
    let mut view = std::mem::take(&mut stored.view);
    let mut new_entry = ViewEntry {
        anchor: Anchor::for_node(node),
        id: fresh,
        created: Some(view::creation_time()),
        fields: Fields::default(),
        refs: Vec::new(),
    };
    let entry = existing.map_or(&mut new_entry, |i| &mut view.entries[i]);
    let mut keys: BTreeSet<_> = tags::disabled_actions(&entry.fields)
        .map_err(io::Error::other)?
        .iter()
        .cloned()
        .collect();
    let changed = if enabled {
        keys.remove(key)
    } else {
        keys.insert(key.to_owned())
    };
    if !changed {
        return Err(io::Error::other(
            "Action settings changed. Inspect the action again.",
        ));
    }
    if keys.is_empty() {
        entry.fields.shift_remove(DISABLED_ACTIONS);
    } else {
        entry.fields.insert(
            DISABLED_ACTIONS.into(),
            FieldValue::Texts(keys.into_iter().collect()),
        );
    }
    if existing.is_none() {
        view.insert_by_id(new_entry);
    }
    if !active() {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "The edit closed.",
        ));
    }
    stored.save(dir, &path, view)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn ambiguous_settings_restrict_only_candidates_until_sync()
    -> Result<(), Box<dyn std::error::Error>> {
        let project = tempfile::tempdir()?;
        let file = "lib.rs";
        let bytes = b"xxy";
        let item = |name: &str, start| ardent_core::outline::ScannedNode {
            kind: "item".into(),
            label: name.into(),
            declared_name: true,
            range: start..start + 1,
            label_ranges: vec![],
            children: vec![],
        };
        let outline = Outline::build(
            "demo",
            file,
            bytes,
            &[item("first", 0), item("second", 1), item("other", 2)],
        );
        let mut anchor = Anchor::for_node(&outline.nodes[1]);
        anchor.link.path = "lib.rs#old".into();
        let mut view = view::ViewFile::default();
        view.entries.push(ViewEntry {
            anchor,
            id: None,
            created: None,
            refs: vec![],
            fields: Fields::from([(
                DISABLED_ACTIONS.into(),
                FieldValue::Texts(vec!["edit-contents".into()]),
            )]),
        });
        let path = project.path().join(view_path(file, TAG_VIEW));
        fs::create_dir_all(path.parent().ok_or("missing directory")?)?;
        fs::write(path, ardent_core::yaml::to_string(&view)?)?;
        let keys = disabled_actions(project.path(), file, &outline)?;
        assert_eq!(keys.len(), 2);
        for i in [1, 2] {
            assert!(keys[&outline.nodes[i].path].contains("edit-contents"));
        }
        Ok(())
    }

    #[test]
    fn changes_one_key_and_preserves_the_assignment() -> Result<(), Box<dyn std::error::Error>> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let file = "lib.rs";
        let bytes = b"";
        let outline = Outline::build("rust", file, bytes, &[]);
        let node = &outline.nodes[0];
        let path = root.join(view_path(file, TAG_VIEW));
        fs::create_dir_all(path.parent().ok_or("missing directory")?)?;
        let entry = ViewEntry {
            id: Some("0123456789".into()),
            created: None,
            anchor: Anchor::for_node(node),
            fields: Fields::from([("root.description".into(), FieldValue::Text("keep".into()))]),
            refs: vec![],
        };
        let mut view = view::ViewFile::default();
        view.entries.push(entry);
        fs::write(&path, ardent_core::yaml::to_string(&view)?)?;
        let set = |key, enabled, active: bool| {
            save_action_enabled(root, file, &outline, node, key, enabled, &|| active)
        };
        set("create rust.fn", false, true)?;
        set("set root.name", false, true)?;
        assert!(set("set root.name", false, true).is_err());
        assert!(set("set root.name", true, false).is_err());
        let keys = disabled_actions(root, file, &outline)?;
        assert_eq!(
            keys[&node.path],
            ["create rust.fn".to_owned(), "set root.name".into()].into()
        );
        set("set root.name", true, true)?;
        set("create rust.fn", true, true)?;
        assert_eq!(view::ViewFile::from_yaml(&fs::read_to_string(path)?)?, view);
        Ok(())
    }
}
