//! An instance can turn off an action granted by its type without changing the type.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::outline::{Node, Outline};
use ardent_core::tags::{self, DISABLED_ACTIONS, TAG_VIEW, TagDefinitions};
use ardent_core::view::{self, Anchor, AnchorIndex, FieldValue, Fields, Status, ViewEntry};

use super::{action_tags, blocked, files, view_path};
use crate::sync::CacheNames;

/// Resolve persisted verb and property names before checking or changing an instance restriction.
fn current_action_key(key: &str, type_tag: &str, definitions: &TagDefinitions) -> String {
    const VISIBILITY: &str = "rust.vis-item.visibility";
    if matches!(key, "set-content" | "set-contents" | "edit-contents") {
        return "set-property system.node.content".into();
    }
    if key == "delete" {
        return "delete-node".into();
    }
    if let Some(child) = key.strip_prefix("create ") {
        return format!("create-node {child}");
    }
    let Some(property) = key
        .strip_prefix("set-property ")
        .or_else(|| key.strip_prefix("set "))
    else {
        return key.to_owned();
    };
    if let Some(owner) = property.strip_suffix(".visibility")
        && owner.starts_with("rust.")
        && !definitions.is_format_member(owner, property)
        && definitions.is_format_member(owner, VISIBILITY)
        && definitions.is_format_type(type_tag, owner)
    {
        return format!("set-property {VISIBILITY}");
    }
    format!("set-property {property}")
}

/// Capture the original matches while sync still has their shared fingerprint and every source outline.
pub(super) fn record_candidates(
    index: &AnchorIndex<'_>,
    original: &ViewEntry,
    entry: &mut ViewEntry,
    complete: bool,
) {
    if !entry.fields.contains_key(DISABLED_ACTIONS) {
        entry.disabled_action_candidates.clear();
        return;
    }
    if original.anchor.link.status == Status::Confirmed {
        entry.disabled_action_candidates.clear();
    }
    let link = &entry.anchor.link;
    if complete
        && entry.disabled_action_candidates.is_empty()
        && link.status == Status::Unconfirmed
        && link.was.as_deref().is_some_and(|was| was != link.path)
    {
        entry.disabled_action_candidates = index
            .matching_paths(&original.anchor.link.fingerprint)
            .map(str::to_owned)
            .collect();
        entry.disabled_action_candidates.insert(link.path.clone());
    }
}

pub(crate) fn disabled_actions(
    dir: &Path,
    file: &str,
    outline: &Outline,
    definitions: &TagDefinitions,
    conflicts: &BTreeSet<String>,
) -> io::Result<BTreeMap<String, BTreeSet<String>>> {
    action_tags::ActionTags::load(dir, file, conflicts.clone())?.disabled_actions(
        file,
        outline,
        definitions,
    )
}

impl action_tags::ActionTags {
    pub(in crate::sync) fn disabled_actions(
        &self,
        file: &str,
        outline: &Outline,
        definitions: &TagDefinitions,
    ) -> io::Result<BTreeMap<String, BTreeSet<String>>> {
        let mut result = BTreeMap::<String, BTreeSet<String>>::new();
        let mut index = None;
        for (path, file_tags) in &self.files {
            for entry in &file_tags.view.entries {
                if entry.anchor.link.status == Status::Deleted
                    || !entry.fields.contains_key(DISABLED_ACTIONS)
                {
                    continue;
                }
                let index = index.get_or_insert_with(|| AnchorIndex::new([(file, outline)]));
                if !entry.disabled_action_candidates.is_empty() {
                    let paths = std::iter::once(&entry.anchor.link.path).chain(
                        entry
                            .disabled_action_candidates
                            .iter()
                            .filter(|_| entry.anchor.link.status != Status::Confirmed),
                    );
                    let keys = tags::disabled_actions(&entry.fields).map_err(io::Error::other)?;
                    for path in paths.filter(|path| index.node_type(path).is_some()) {
                        result
                            .entry(path.clone())
                            .or_default()
                            .extend(keys.iter().cloned());
                    }
                    continue;
                }
                let mut link = entry.anchor.link.clone();
                if index.resolve(&mut link).is_none() {
                    continue;
                }
                let stored = &entry.anchor.link;
                let pending_move = stored.status == Status::Unconfirmed
                    && stored.was.as_deref().is_some_and(|was| was != stored.path);
                if *path != self.local
                    && stored.path != link.path
                    && !pending_move
                    && file_tags
                        .current_outline(&self.dir, path, definitions, &self.conflicts)
                        .is_some_and(|old| old.nodes.iter().any(|n| n.path == stored.path))
                {
                    continue;
                }
                let keys = tags::disabled_actions(&entry.fields).map_err(io::Error::other)?;
                // Until an ambiguous move is confirmed, only its possible targets inherit the restriction.
                if link.status == Status::Unconfirmed && (pending_move || stored.path != link.path)
                {
                    for candidate in outline
                        .nodes
                        .iter()
                        .filter(|n| n.fingerprint == stored.fingerprint)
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
        if !result.is_empty() {
            for node in &outline.nodes {
                if let Some(keys) = result.get_mut(&node.path) {
                    *keys = keys
                        .iter()
                        .map(|key| current_action_key(key, &node.type_tag, definitions))
                        .collect();
                }
            }
        }
        Ok(result)
    }
}

/// Re-read the sidecar before publishing, preserving unrelated fields and concurrent editor changes.
pub(in crate::sync) fn save_action_enabled(
    dir: &Path,
    file: &str,
    source: (&Outline, &TagDefinitions),
    node: &Node,
    key: &str,
    enabled: bool,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let (outline, definitions) = source;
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
        properties: Default::default(),
        owned_empty: Default::default(),
        requires: Vec::new(),
        disabled_action_candidates: Default::default(),
        refs: Vec::new(),
    };
    let entry = existing.map_or(&mut new_entry, |i| &mut view.entries[i]);
    let mut keys: BTreeSet<_> = tags::disabled_actions(&entry.fields)
        .map_err(io::Error::other)?
        .iter()
        .map(|key| current_action_key(key, &node.type_tag, definitions))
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
    fn visibility_restrictions_follow_only_an_inherited_replacement() {
        use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};

        let visibility = FormatTag {
            properties: [(
                "visibility".into(),
                MemberDefinition::Type(ValueType::String),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let mut definitions = TagDefinitions::default();
        definitions.extend_format_metadata(
            [
                ("rust.vis-item".into(), visibility.clone()),
                (
                    "rust.fn".into(),
                    FormatTag {
                        tags: vec!["rust.vis-item".into()],
                        ..Default::default()
                    },
                ),
                (
                    "rust.static".into(),
                    FormatTag {
                        tags: vec!["rust.vis-item".into()],
                        ..Default::default()
                    },
                ),
            ]
            .into(),
        );
        for key in [
            "set rust.static.visibility",
            "set-property rust.static.visibility",
        ] {
            assert_eq!(
                current_action_key(key, "rust.static", &definitions),
                "set-property rust.vis-item.visibility"
            );
            assert_eq!(
                current_action_key(key, "rust.fn", &definitions),
                "set-property rust.static.visibility"
            );
        }
        definitions.extend_format_metadata([("rust.static".into(), visibility)].into());
        assert_eq!(
            current_action_key("set rust.static.visibility", "rust.static", &definitions),
            "set-property rust.static.visibility"
        );
    }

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
            properties: Default::default(),
            owned_empty: Default::default(),
            requires: Vec::new(),
            disabled_action_candidates: Default::default(),
            refs: vec![],
            fields: Fields::from([(
                DISABLED_ACTIONS.into(),
                FieldValue::Texts(vec!["set-contents".into()]),
            )]),
        });
        let path = project.path().join(view_path(file, TAG_VIEW));
        fs::create_dir_all(path.parent().ok_or("missing directory")?)?;
        fs::write(path, ardent_core::yaml::to_string(&view)?)?;
        let keys = disabled_actions(
            project.path(),
            file,
            &outline,
            &TagDefinitions::default(),
            &BTreeSet::new(),
        )?;
        assert_eq!(keys.len(), 2);
        for i in [1, 2] {
            assert!(keys[&outline.nodes[i].path].contains("set-property system.node.content"));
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
            fields: Fields::from([(
                "system.root.description".into(),
                FieldValue::Text("keep".into()),
            )]),
            properties: Default::default(),
            owned_empty: Default::default(),
            requires: Vec::new(),
            disabled_action_candidates: Default::default(),
            refs: vec![],
        };
        let mut view = view::ViewFile::default();
        view.entries.push(entry);
        fs::write(&path, ardent_core::yaml::to_string(&view)?)?;
        let schema = TagDefinitions::default();
        let set = |key, enabled, active: bool| {
            save_action_enabled(root, file, (&outline, &schema), node, key, enabled, &|| {
                active
            })
        };
        set("set-property system.root.name", false, true)?;
        let stored = fs::read_to_string(&path)?;
        assert!(stored.contains("set-property system.root.name"));
        fs::write(
            &path,
            stored.replace("set-property system.root.name", "set system.root.name"),
        )?;
        let restrictions = || disabled_actions(root, file, &outline, &schema, &BTreeSet::new());
        let keys = restrictions()?;
        assert!(keys[&node.path].contains("set-property system.root.name"));
        set("create-node rust.fn", false, true)?;
        let stored = fs::read_to_string(&path)?;
        assert!(
            stored.contains("set-property system.root.name")
                && !stored.contains("set system.root.name")
        );
        assert!(set("set-property system.root.name", false, true).is_err());
        assert!(set("set-property system.root.name", true, false).is_err());
        let keys = restrictions()?;
        assert_eq!(
            keys[&node.path],
            [
                "create-node rust.fn".to_owned(),
                "set-property system.root.name".into()
            ]
            .into()
        );
        set("delete-node", false, true)?;
        assert!(restrictions()?[&node.path].contains("delete-node"));
        set("delete-node", true, true)?;
        assert_eq!(restrictions()?, keys);
        set("set-property system.root.name", true, true)?;
        set("create-node rust.fn", true, true)?;
        assert_eq!(view::ViewFile::from_yaml(&fs::read_to_string(path)?)?, view);
        Ok(())
    }
}
