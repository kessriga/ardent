use std::io;

use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::FieldValue;
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, Mapping, ScalarValue, YamlValue};

use super::{mapping_at, stale};
use crate::config_edit;

pub(super) fn edit(
    definitions: &mut TagDefinitions,
    doc: &Document,
    target: &EditTarget,
    draft: &str,
) -> io::Result<()> {
    let EditKind::ChildDefault {
        owner,
        child,
        declaration,
        local,
    } = target.kind.writer()
    else {
        return Err(stale());
    };
    let key = target.field.as_str();
    let current = definitions
        .child_default_fields(owner, child)
        .and_then(|fields| fields.into_iter().find(|field| field.key == key))
        .ok_or_else(stale)?;
    if current.section != target.entry
        || current.kind != *declaration
        || current.value.as_deref().unwrap_or_default() != target.original
        || &current.local != local
    {
        return Err(stale());
    }
    let value = if let Some(declaration) = target.kind.unset_declaration() {
        if declaration != key || !draft.is_empty() {
            return Err(stale());
        }
        definitions
            .unset_child_default(owner, child, key)
            .map_err(io::Error::other)?
    } else {
        if draft.is_empty() && local.is_none() {
            return Ok(());
        }
        definitions
            .set_child_default(owner, child, key, draft)
            .map_err(io::Error::other)?
    };
    let (mapping, resolved) = mapping_at(
        doc,
        current.section,
        [owner.as_str(), "child-defaults", child],
    )?;
    set_value(doc, &mapping, &resolved, key, value)
}

pub(super) fn set_value(
    doc: &Document,
    mapping: &Mapping,
    resolved: &YamlValue,
    key: &str,
    value: Option<FieldValue>,
) -> io::Result<()> {
    let fields = resolved.as_mapping().ok_or_else(stale)?;
    if let Some(previous) = fields.get(key) {
        config_edit::detach_aliases(doc, mapping, key, || Ok(previous.clone()))
            .map_err(io::Error::other)?;
    }
    if let Some(value) = value {
        if matches!(value, FieldValue::Texts(_) | FieldValue::Values(_)) {
            let sequence = serde_json::to_string(&value)?
                .parse::<yaml_edit::YamlFile>()
                .map_err(io::Error::other)?
                .document()
                .and_then(|doc| doc.as_sequence())
                .ok_or_else(stale)?;
            mapping.set(key, sequence);
            return Ok(());
        }
        let scalar = match value {
            FieldValue::Flag(v) => ScalarValue::from(v),
            FieldValue::Text(v) => ScalarValue::double_quoted(v),
            FieldValue::Integer(v) => ScalarValue::from(v),
            FieldValue::Unsigned(v) => ScalarValue::parse(v.to_string()),
            FieldValue::Number(v) => ScalarValue::from(v),
            FieldValue::Texts(_) | FieldValue::Values(_) => return Err(stale()),
        };
        mapping.set(key, scalar);
    } else {
        mapping.remove(key);
        // Keep sibling values when removing a default supplied by a YAML merge.
        if mapping.contains_key("<<")
            && mapping
                .merged(&doc.build_anchor_registry())
                .map_err(io::Error::other)?
                .get(key)
                .is_some()
        {
            for (name, value) in fields {
                if name != key && !mapping.contains_key(name) {
                    mapping.set(name.as_str(), value);
                }
            }
            mapping.remove("<<");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::definition_edit;
    use crate::sync::{self, views};
    use ardent_core::{
        config::{self, Config},
        layout::ARDENT_DIR,
    };
    use std::fs;

    const CONFIG: &str = r##"schema: 1
tag-definitions:
  review:
    color: "#4477aa"
    children: [note, reminder]
    properties: {priority: number}
    child-defaults:
      note: &base {system.root.description: "initial", system.root.show-when-empty: false}
      reminder: {<<: *base, review.priority: 3}
"##;

    fn target(source: &str, child: &str, key: &str) -> io::Result<EditTarget> {
        let field = Config::browse_settings(source)
            .map_err(io::Error::other)?
            .tag_definitions
            .child_default_fields("review", child)
            .and_then(|fields| fields.into_iter().find(|f| f.key == key))
            .ok_or_else(stale)?;
        Ok(EditTarget {
            kind: EditKind::ChildDefault {
                owner: "review".into(),
                child: child.into(),
                declaration: field.kind,
                local: field.local,
            },
            file: String::new(),
            node: String::new(),
            plugin: String::new(),
            entry: field.section.into(),
            field: field.key,
            row_name: key.into(),
            original: field.value.unwrap_or_default(),
        })
    }

    fn assert_override_removed(saved: &str, key: &str) -> io::Result<()> {
        let fields = Config::browse_settings(saved)
            .map_err(io::Error::other)?
            .tag_definitions
            .child_default_fields("review", "reminder")
            .ok_or_else(stale)?;
        assert!(!fields.iter().any(|field| field.key == key), "{saved}");
        Ok(())
    }

    #[test]
    fn resetting_a_named_default_saves_a_local_empty_and_preserves_a_restriction() -> io::Result<()>
    {
        let config = CONFIG.replace("priority: number", "priority: {type: number, allowed-values: [3]}, choice: tag, other: reference, status: {type: string, allowed-values: [open, closed]}")
            .replace("review.priority: 3", "review.priority: 3, review.status: open")
            .replace("system.root.description: \"initial\"", "review.choice: review, review.other: '@[a.md]', system.root.description: \"initial\"");
        let defs = Config::browse_settings(&config)
            .map_err(io::Error::other)?
            .tag_definitions;
        for key in ["system.root.description", "review.choice", "review.other"] {
            let mut field = target(&config, "reminder", key)?;
            field.kind = EditKind::UnsetValue {
                declaration: key.into(),
                writer: Box::new(field.kind),
            };
            let saved = definition_edit::edit(&config, &field, "", &defs)?;
            let refreshed = target(&saved, "reminder", key)?;
            assert_eq!(refreshed.original, "");
            assert!(
                matches!(refreshed.kind, EditKind::ChildDefault {local: Some(text), ..} if text.is_empty())
            );
            assert!(!target(&saved, "note", key)?.original.is_empty());
            assert!(definition_edit::edit(&saved, &field, "", &defs).is_err());
        }
        for key in ["review.priority", "review.status"] {
            let mut restricted = target(&config, "reminder", key)?;
            restricted.kind = EditKind::UnsetValue {
                declaration: restricted.field.clone(),
                writer: Box::new(restricted.kind),
            };
            let saved = definition_edit::edit(&config, &restricted, "", &defs)?;
            assert_override_removed(&saved, key)?;
        }
        Ok(())
    }

    #[test]
    fn an_explicit_zero_is_preserved_until_cleared() -> io::Result<()> {
        let config = CONFIG.replace(
            "priority: number",
            "priority: {type: number, allowed-values: [0.0, 3]}",
        );
        let defs = Config::browse_settings(&config)
            .map_err(io::Error::other)?
            .tag_definitions;
        let field = target(&config, "reminder", "review.priority")?;
        let saved = definition_edit::edit(&config, &field, "0", &defs)?;
        let mut field = target(&saved, "reminder", "review.priority")?;
        assert_eq!(field.original, "0");
        field.kind = EditKind::UnsetValue {
            declaration: field.field.clone(),
            writer: Box::new(field.kind),
        };
        let cleared = definition_edit::edit(&saved, &field, "", &defs)?;
        assert_override_removed(&cleared, "review.priority")
    }

    #[test]
    fn saves_project_tag_defaults_without_loading_a_format_tag() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let dir = root.join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        let config = dir.join(config::FILE_NAME);
        fs::write(&config, CONFIG)?;
        let edit = target(CONFIG, "note", "system.root.description")?;
        let session = sync::Project::new(root);
        views::save_edit(&session, &edit, "current", &|| true)?;
        let saved = fs::read_to_string(config)?;
        assert_eq!(
            target(&saved, "note", "system.root.description")?.original,
            "current"
        );
        assert_eq!(
            target(&saved, "reminder", "system.root.description")?.original,
            "initial"
        );
        Ok(())
    }

    #[test]
    fn typed_child_edits_preserve_sibling_settings_and_reject_stale_drafts() -> io::Result<()> {
        let definitions = TagDefinitions::default();
        let change = target(CONFIG, "reminder", "review.priority")?;
        let updated = definition_edit::edit(CONFIG, &change, "1.25", &definitions)?;
        assert_eq!(
            target(&updated, "reminder", "review.priority")?.original,
            "1.25"
        );
        assert!(definition_edit::edit(&updated, &change, "2", &definitions).is_err());
        let large = u64::MAX.to_string();
        let numeric = target(&updated, "reminder", "review.priority")?;
        let largest = definition_edit::edit(&updated, &numeric, &large, &definitions)?;
        assert_eq!(
            target(&largest, "reminder", "review.priority")?.original,
            large
        );
        let local_clear = definition_edit::edit(&updated, &numeric, "", &definitions)?;
        assert!(local_clear.contains("<<: *base"));
        assert!(target(&local_clear, "reminder", "review.priority").is_err());
        assert!(definition_edit::edit(&local_clear, &numeric, "2", &definitions).is_err());
        let clear = target(&updated, "reminder", "system.root.show-when-empty")?;
        let cleared = definition_edit::edit(&updated, &clear, "", &definitions)?;
        let inherited = target(&cleared, "reminder", "system.root.show-when-empty")?;
        assert_eq!(inherited.original, "true");
        let changed_root =
            format!("{cleared}\ntag-extensions: {{system.root: {{show-when-empty: false}}}}");
        assert_eq!(
            target(&changed_root, "reminder", "system.root.show-when-empty")?.original,
            "false"
        );
        assert!(definition_edit::edit(&changed_root, &inherited, "true", &definitions).is_err());
        assert_eq!(
            target(&cleared, "note", "system.root.show-when-empty")?.original,
            "false"
        );
        assert_eq!(
            target(&cleared, "reminder", "system.root.description")?.original,
            "initial"
        );
        assert_eq!(
            target(&cleared, "reminder", "review.priority")?.original,
            "1.25"
        );
        let text = target(&cleared, "reminder", "system.root.description")?;
        let edited = definition_edit::edit(&cleared, &text, "true", &definitions)?;
        assert_eq!(
            target(&edited, "reminder", "system.root.description")?.original,
            "true"
        );
        Ok(())
    }
}
