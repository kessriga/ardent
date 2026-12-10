//! Upgrade pre-namespace host references in authored project data under the project edit lock.
use std::{io, path::Path};

use crate::config_edit;
use ardent_core::view::ViewFile;
use ardent_core::{
    config::{Config, FILE_NAME},
    layout::ARDENT_DIR,
    structure,
    tags::TagDefinitions,
    yaml,
};
use serde_json::Value;
use yaml_edit::{YamlFile, YamlValue};

use super::{Writes, change_entry, config, read_regular, references::Edit, rename, reorder, stale};
use crate::sync::{self, Project, actions::discovery, definition_edit, settings};

const LEGACY: [&str; 6] = ["root", "node", "tag", "property", "action", "argument"];
const SECTIONS: [&str; 2] = ["tag-definitions", "tag-extensions"];

fn for_each_name(mut apply: impl FnMut(&Edit<'_>) -> io::Result<()>) -> io::Result<()> {
    for old in LEGACY {
        apply(&Edit {
            old,
            new: Some(&format!("system.{old}")),
        })?;
    }
    Ok(())
}

fn read(text: &str) -> io::Result<Value> {
    yaml::read_project_record(text).map_err(io::Error::other)
}

fn change_config(data: &mut Value, defs: &TagDefinitions, edit: &Edit<'_>) -> io::Result<()> {
    for section in SECTIONS {
        let Some(tags) = data.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        if let (Some(new), Some(tag)) = (edit.new, tags.remove(edit.old))
            && tags.insert(new.to_owned(), tag).is_some()
        {
            return Err(io::Error::other(format!(
                "{section} already contains {new}"
            )));
        }
        for tag in tags.values_mut() {
            config::change_tag(edit, defs, tag)?;
        }
    }
    Ok(())
}

fn check_names(data: &Value) -> io::Result<()> {
    for name in data["tag-definitions"]
        .as_object()
        .into_iter()
        .flat_map(|defs| defs.keys())
    {
        if LEGACY.contains(&name.as_str()) {
            return Err(io::Error::other(format!(
                "Project tag #{name} already uses a free short name. Run migration only on a pre-namespace project."
            )));
        }
        if name.starts_with("system.") {
            return Err(io::Error::other(format!(
                "Rename project tag #{name} before migrating into the system namespace."
            )));
        }
    }
    Ok(())
}

// Resolve member types without validating old tag-valued fields against the new catalog.
fn declarations(dir: &Path, original: &Value) -> io::Result<Config> {
    let mut declarations = original.clone();
    for section in SECTIONS {
        for tag in declarations
            .get_mut(section)
            .and_then(Value::as_object_mut)
            .into_iter()
            .flat_map(|tags| tags.values_mut())
        {
            if let Some(tag) = tag.as_object_mut() {
                for key in ["fields", "owned-empty", "child-defaults", "computed"] {
                    tag.remove(key);
                }
            }
        }
    }
    if let Some(root) = declarations.as_object_mut() {
        root.remove("refs");
    }
    for_each_name(|edit| change_config(&mut declarations, &TagDefinitions::default(), edit))?;
    settings::project(
        dir,
        &yaml::to_string(&declarations)?,
        settings::Read::Browse,
    )
    .map_err(io::Error::other)
}

fn migrate_config(original: &str, mut data: Value, defs: &TagDefinitions) -> io::Result<String> {
    let mut rendered = original.to_owned();
    for_each_name(|edit| {
        let before = data.clone();
        change_config(&mut data, defs, edit)?;
        if data != before {
            data["schema"] = ardent_core::config::SCHEMA.into();
            rendered = definition_edit::tag_yaml::render(&rendered, edit.old, edit.new, &data)?;
        }
        Ok(())
    })?;
    // A built-in field's own key may have changed after its old value was visited.
    let before = data.clone();
    for_each_name(|edit| change_config(&mut data, defs, edit))?;
    if data != before {
        data["schema"] = ardent_core::config::SCHEMA.into();
        rendered = definition_edit::tag_yaml::render(&rendered, "", None, &data)?;
    }
    Ok(rendered)
}

/// The plugin updater must be able to verify old projects before installing the new components.
pub(crate) fn preview_update_config(dir: &Path, text: &str) -> io::Result<Config> {
    let data = read(text)?;
    check_names(&data)?;
    let schema = declarations(dir, &data)?.tag_definitions;
    let migrated = migrate_config(text, data, &schema)?;
    settings::project(dir, &migrated, settings::Read::Full).map_err(io::Error::other)
}

fn render_view(original: &str, before: &ViewFile, after: &ViewFile) -> io::Result<String> {
    let file = original.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    let root = doc.as_mapping().ok_or_else(stale)?;
    let authored = read(original)?;
    let resolved = YamlValue::from_document(&doc).map_err(io::Error::other)?;
    let entries = resolved
        .as_mapping()
        .and_then(|r| r.get("entries"))
        .ok_or_else(stale)?;
    config_edit::detach_aliases(&doc, &root, "entries", || Ok(entries.clone()))
        .map_err(io::Error::other)?;
    if root.get_sequence("entries").is_none() {
        root.set("entries", entries);
    }
    let seq = root.get_sequence("entries").ok_or_else(stale)?;
    for (index, (old, new)) in before.entries.iter().zip(&after.entries).enumerate() {
        if old == new {
            continue;
        }
        let source = entries
            .as_sequence()
            .and_then(|s| s.get(index))
            .ok_or_else(stale)?;
        config_edit::detach_value_aliases(&doc, seq.get(index), || Ok(source.clone()))
            .map_err(io::Error::other)?;
        if seq
            .get(index)
            .is_none_or(|entry| entry.as_mapping().is_none())
        {
            seq.set(index, source);
        }
        let mapping = seq
            .get(index)
            .and_then(|entry| entry.as_mapping().cloned())
            .ok_or_else(stale)?;
        let mut old_json = serde_json::to_value(old)?;
        let mut new_json = serde_json::to_value(new)?;
        if old.properties != new.properties {
            // Patch the authored type spelling so legacy target tags and YAML aliases survive the comparison.
            let members = &authored["entries"][index]["properties"];
            old_json["properties"] = members.clone();
            let mut updated = members.clone();
            for member in updated.as_object_mut().ok_or_else(stale)?.values_mut() {
                for_each_name(|edit| edit.member(member))?;
            }
            new_json["properties"] = updated;
        }
        if old.owned_empty != new.owned_empty {
            // The in-memory set is sorted; each YAML item's comment belongs to its authored position.
            let keys = source
                .as_mapping()
                .and_then(|map| map.get("owned-empty"))
                .and_then(YamlValue::as_sequence)
                .ok_or_else(stale)?
                .iter()
                .map(|value| value.as_str().ok_or_else(stale))
                .collect::<io::Result<Vec<_>>>()?;
            old_json["owned-empty"] = keys.into();
            new_json["owned-empty"] = old_json["owned-empty"].clone();
            for_each_name(|edit| {
                edit.empty(&mut new_json["owned-empty"]);
                Ok(())
            })?;
        }
        definition_edit::tag_yaml::patch_map(
            &doc,
            &mapping,
            source,
            old_json.as_object().ok_or_else(stale)?,
            new_json.as_object().ok_or_else(stale)?,
        )?;
        if old.fields != new.fields
            && let Some(fields) = mapping.get_mapping("fields")
        {
            fields.reorder_fields(new.fields.keys().map(String::as_str));
        }
    }
    let rendered = file.to_string();
    if ViewFile::from_yaml(&rendered).map_err(io::Error::other)? != *after {
        return Err(io::Error::other(
            "Migrating this view would change unrelated entries",
        ));
    }
    Ok(rendered)
}

pub(crate) fn run(working_dir: &Path) -> io::Result<usize> {
    let project = Project::new(
        sync::find_root(working_dir).map_err(|error| io::Error::other(error.to_string()))?,
    );
    let dir = project.root.join(ARDENT_DIR);
    let _lock = sync::lock(&dir).map_err(|error| io::Error::other(error.to_string()))?;
    sync::recover_interrupted_edits(&project.root)?;
    let config = definition_edit::read_config(&dir.join(FILE_NAME))?;
    let data = read(&config)?;
    check_names(&data)?;
    let defs = discovery::migration_catalog(&project, declarations(&dir, &data)?)?;
    let updated = migrate_config(&config, data, &defs)?;
    let mut candidate = settings::project(&dir, &updated, settings::Read::Browse)
        .map_err(io::Error::other)?
        .tag_definitions;
    candidate
        .resolve_with_metadata(&defs)
        .map_err(io::Error::other)?;
    let mut writes = Writes::new();
    if updated != config {
        writes.insert(FILE_NAME.into(), (Some(config.clone()), updated));
    }
    for (path, mut stored) in rename::inventory(&dir)? {
        let before = stored.view.clone();
        for entry in &mut stored.view.entries {
            for_each_name(|edit| change_entry(entry, &candidate, &candidate, None, edit))?;
            for_each_name(|edit| change_entry(entry, &candidate, &candidate, None, edit))?;
        }
        if stored.view == before {
            continue;
        }
        let bytes = read_regular(&dir, &path)?;
        if stored.digest != Some(structure::content_hash(&bytes)) {
            return Err(stale());
        }
        let original = String::from_utf8(bytes).map_err(io::Error::other)?;
        let after = render_view(&original, &before, &stored.view)?;
        writes.insert(path, (Some(original), after));
    }
    let count = writes.len();
    reorder::property::publish(&dir, writes, &|| true, || {
        if definition_edit::read_config(&dir.join(FILE_NAME))? != config {
            return Err(stale());
        }
        Ok(())
    })?;
    Ok(count)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use ardent_core::layout;
    use serde_json::json;

    use super::*;

    const VIEW: &str = "views/a.md/@tags.yaml";
    const LEGACY_CONFIG: &str = r#"schema: 1
tag-extensions:
  node: {property-overrides: {content: {show-when-empty: false}}}
tag-definitions:
  example:
    type: tag
    description: "node.content" # retain this comment
    properties:
      target: {value-type: tag, allowed-values: [root, node]}
      literal: string
      action: action
    fields:
      example.target: node
      example.action: '@set-property node.content'
      example.literal: node
"#;
    const LEGACY_VIEW: &str = r#"schema: 1
entries:
  - anchor: {path: 'a.md#Gone', fingerprint: '0000000000000000', status: orphan}
    properties:
      contact: {value-type: reference, target-tag: node}
      sample: string
    fields:
      tags: [example]
      example.target: root
      '@self.sample': node.content # keep this comment
      disabled-actions: ['set-property node.content']
    owned-empty: [root.description]
"#;

    #[test]
    fn migrates_config_and_detached_entries_once_and_preserves_literal_values() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        fs::write(dir.join(FILE_NAME), LEGACY_CONFIG)?;
        layout::write_atomic(&dir, VIEW, LEGACY_VIEW.as_bytes())?;
        sync::validate_config(project.path())
            .map_err(|error| io::Error::other(error.to_string()))?;
        assert_eq!(fs::read_to_string(dir.join(FILE_NAME))?, LEGACY_CONFIG);
        assert_eq!(run(project.path())?, 2);
        let config = fs::read_to_string(dir.join(FILE_NAME))?;
        assert!(config.contains("# retain this comment"));
        let data = read(&config)?;
        assert!(data["tag-extensions"].get("system.node").is_some());
        let tag = &data["tag-definitions"]["example"];
        assert_eq!(tag["type"], "system.tag");
        assert_eq!(
            tag["properties"]["target"]["allowed-values"],
            json!(["system.root", "system.node"])
        );
        assert_eq!(tag["fields"]["example.target"], "system.node");
        assert_eq!(
            tag["fields"]["example.action"],
            "@set-property system.node.content"
        );
        assert_eq!(tag["fields"]["example.literal"], "node");
        let view = fs::read_to_string(dir.join(VIEW))?;
        assert!(view.contains("# keep this comment"));
        let entry = &read(&view)?["entries"][0];
        assert_eq!(entry["fields"]["example.target"], "system.root");
        assert_eq!(entry["fields"]["@self.sample"], "node.content");
        assert_eq!(
            entry["fields"]["disabled-actions"],
            json!(["set-property system.node.content"])
        );
        assert_eq!(
            entry["properties"]["contact"]["value-type"]["reference"]["target-tag"],
            "system.node"
        );
        assert_eq!(entry["owned-empty"], json!(["system.root.description"]));
        assert_eq!(run(project.path())?, 0);
        assert_eq!(fs::read_to_string(dir.join(VIEW))?, view);
        Ok(())
    }

    #[test]
    fn migration_preserves_comments_styles_and_aliases_on_sequence_items() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        let config = r#"schema: 1
tag-definitions:
  status: {description: &label "status"}
  example:
    tags:
      - 'property'  # upgraded prototype
      - *label      # project prototype
"#;
        let view = r#"schema: 1
entries:
  - anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
    fields:
      tags:
        - 'node'   # migrated assignment
        - "status" # unchanged assignment
    owned-empty:
      - status.note       # project property first
      - 'root.description' # migrated property second
"#;
        fs::write(dir.join(FILE_NAME), config)?;
        layout::write_atomic(&dir, VIEW, view.as_bytes())?;
        assert_eq!(run(project.path())?, 2);
        assert_eq!(
            fs::read_to_string(dir.join(FILE_NAME))?,
            config.replace("'property'", "'system.property'")
        );
        assert_eq!(
            fs::read_to_string(dir.join(VIEW))?,
            view.replace("'node'", "'system.node'")
                .replace("'root.description'", "'system.root.description'")
        );
        Ok(())
    }

    #[test]
    fn a_collision_in_one_view_leaves_config_and_views_untouched() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(ARDENT_DIR);
        fs::create_dir(&dir)?;
        fs::write(dir.join(FILE_NAME), LEGACY_CONFIG)?;
        let view = LEGACY_VIEW
            .replace(
                "tags: [example]",
                "root.description: before\n      system.root.description: after",
            )
            .replace("    owned-empty: [root.description]\n", "");
        layout::write_atomic(&dir, VIEW, view.as_bytes())?;
        assert!(run(project.path()).is_err());
        assert_eq!(fs::read_to_string(dir.join(FILE_NAME))?, LEGACY_CONFIG);
        assert_eq!(fs::read_to_string(dir.join(VIEW))?, view);
        Ok(())
    }
}
