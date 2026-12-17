//! Edit a project declaration's name and qualified config uses before staging the transaction.
use std::io;

use ardent_core::config::Config;
use ardent_core::yaml;
use serde_json::Value;
use yaml_edit::{Document, Sequence, YamlFile, YamlValue};

use super::{declaration, mapping_at, member_order};
use crate::config_edit;

fn invalid() -> io::Error {
    io::Error::other("Editing the property declaration would change unrelated project settings")
}

fn collision(key: &str) -> io::Error {
    io::Error::other(format!("{key} is already in use"))
}

fn read(text: &str) -> io::Result<Value> {
    yaml::read_project_record(text).map_err(io::Error::other)
}

pub(super) fn edit_key(
    doc: &Document,
    section: &str,
    path: &[&str],
    values: &mut Value,
    old: &str,
    new: Option<&str>,
) -> io::Result<()> {
    let Some(fields) = values.as_object_mut() else {
        return Ok(());
    };
    if let Some(new) = new
        && fields.contains_key(new)
    {
        return Err(collision(new));
    }
    let Some(value) = fields.remove(old) else {
        return Ok(());
    };
    if let Some(new) = new {
        fields.insert(new.into(), value);
    }
    let (mapping, original) = mapping_at(doc, section, path.iter().copied())?;
    if mapping.contains_key("<<") {
        // Removing the local spelling alone could reveal the same key underneath a YAML merge.
        for (key, value) in original.as_mapping().ok_or_else(invalid)? {
            if !mapping.contains_key(key.as_str()) {
                mapping.set(key.as_str(), value);
            }
        }
        mapping.remove("<<");
    }
    if let Some(new) = new {
        if !mapping.rename_key(old, new) {
            return Err(invalid());
        }
    } else {
        config_edit::detach_aliases(doc, &mapping, old, || {
            original
                .as_mapping()
                .and_then(|v| v.get(old))
                .cloned()
                .ok_or_else(|| invalid().to_string())
        })
        .map_err(io::Error::other)?;
        mapping.remove(old);
    }
    Ok(())
}

fn edit_list(
    doc: &Document,
    section: &str,
    owner: &str,
    key: &str,
    data: &mut Value,
    old: &str,
    new: Option<&str>,
) -> io::Result<()> {
    let Some(items) = data.get_mut(key).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let mut changes = Vec::new();
    for (index, item) in items.iter_mut().enumerate() {
        let target = if key == "actions" {
            let Some(pair) = item.as_array_mut() else {
                continue;
            };
            if !matches!(
                pair.first().and_then(Value::as_str),
                Some("set" | "set-property")
            ) {
                continue;
            }
            pair.get_mut(1).ok_or_else(invalid)?
        } else {
            &mut *item
        };
        if let Some(new) = new
            && target.as_str() == Some(new)
        {
            return Err(collision(new));
        }
        if target.as_str() == Some(old) {
            if let Some(new) = new {
                *target = Value::String(new.into());
            } else {
                *item = Value::Null;
            }
            changes.push(index);
        }
    }
    if changes.is_empty() {
        return Ok(());
    }
    items.retain(|item| !item.is_null());
    let remove_key = items.is_empty() && key == "owned-empty";
    let (mapping, original) = mapping_at(doc, section, [owner])?;
    let previous = original
        .as_mapping()
        .and_then(|map| map.get(key))
        .ok_or_else(invalid)?;
    config_edit::detach_aliases(doc, &mapping, key, || Ok(previous.clone()))
        .map_err(io::Error::other)?;
    if mapping.get_sequence(key).is_none() {
        mapping.set(key, previous);
    }
    let sequence = mapping.get_sequence(key).ok_or_else(invalid)?;
    let originals = previous.as_sequence().ok_or_else(invalid)?;
    for index in changes.into_iter().rev() {
        let original = originals.get(index).ok_or_else(invalid)?;
        edit_sequence_item(doc, &sequence, index, original, new)?;
    }
    if remove_key {
        edit_key(doc, section, &[owner], data, key, None)?;
    }
    Ok(())
}

fn edit_sequence_item(
    doc: &Document,
    sequence: &Sequence,
    index: usize,
    original: &YamlValue,
    new: Option<&str>,
) -> io::Result<()> {
    config_edit::detach_value_aliases(doc, sequence.get(index), || Ok(original.clone()))
        .map_err(io::Error::other)?;
    if let Some(fields) = original.as_sequence() {
        if sequence
            .get(index)
            .and_then(|item| item.as_sequence().cloned())
            .is_none()
        {
            sequence.set(index, original);
        }
        let pair = sequence
            .get(index)
            .and_then(|item| item.as_sequence().cloned())
            .ok_or_else(invalid)?;
        for (i, field) in fields
            .iter()
            .enumerate()
            .filter(|(i, _)| new.is_none() || *i == 1)
        {
            config_edit::detach_value_aliases(doc, pair.get(i), || Ok(field.clone()))
                .map_err(io::Error::other)?;
        }
        if let Some(new) = new {
            pair.set(1, new);
            return Ok(());
        }
    }
    if let Some(new) = new {
        sequence.set(index, new);
    } else {
        sequence.remove(index);
    }
    Ok(())
}

fn preserve_member_order(
    doc: &Document,
    text: &str,
    section: &str,
    owner: &str,
    old: &str,
    new: Option<&str>,
) -> io::Result<()> {
    let mut expected = member_order::read(text)?;
    let identity = (section.into(), owner.into());
    let names = expected.get_mut(&identity).ok_or_else(invalid)?;
    let position = names
        .iter()
        .position(|name| name == old)
        .ok_or_else(invalid)?;
    if let Some(new) = new {
        names[position] = new.into();
    } else {
        names.remove(position);
        if names.is_empty() {
            expected.remove(&identity);
        }
    }
    member_order::restore(doc, &expected)
}

pub(in crate::sync) fn edit(
    text: &str,
    section: &str,
    old: &str,
    new: Option<&str>,
) -> io::Result<String> {
    let (owner, old_name) = old.rsplit_once('.').ok_or_else(invalid)?;
    let new_name = new
        .map(|new| {
            let (new_owner, name) = new.rsplit_once('.').ok_or_else(invalid)?;
            (new_owner == owner).then_some(name).ok_or_else(invalid)
        })
        .transpose()?;
    let mut expected = read(text)?;
    let file = text.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(invalid)?;
    crate::config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    expected["schema"] = ardent_core::config::SCHEMA.into();
    let decl = expected
        .get_mut(section)
        .and_then(|s| s.get_mut(owner))
        .and_then(|s| s.get_mut("properties"))
        .ok_or_else(invalid)?;
    if decl.get(old_name).is_none() {
        return Err(invalid());
    }
    edit_key(
        &doc,
        section,
        &[owner, "properties"],
        decl,
        old_name,
        new_name,
    )?;
    for group in ["tag-definitions", "tag-extensions"] {
        let Some(tags) = expected.get_mut(group).and_then(Value::as_object_mut) else {
            continue;
        };
        for (id, tag) in tags {
            for key in ["fields", "computed"] {
                if let Some(values) = tag.get_mut(key) {
                    edit_key(&doc, group, &[id, key], values, old, new)?;
                }
            }
            if let Some(children) = tag.get_mut("child-defaults").and_then(Value::as_object_mut) {
                for (child, fields) in children {
                    edit_key(
                        &doc,
                        group,
                        &[id, "child-defaults", child],
                        fields,
                        old,
                        new,
                    )?;
                }
            }
            if group == "tag-extensions"
                && id == owner
                && let Some(overrides) = tag.get_mut("property-overrides")
            {
                edit_key(
                    &doc,
                    group,
                    &[id, "property-overrides"],
                    overrides,
                    old_name,
                    new_name,
                )?;
            }
            edit_list(&doc, group, id, "requires", tag, old, new)?;
            edit_list(&doc, group, id, "owned-empty", tag, old, new)?;
            edit_list(&doc, group, id, "actions", tag, old, new)?;
        }
    }
    if text.contains(['&', '*']) || text.contains("<<") {
        preserve_member_order(&doc, text, section, owner, old_name, new_name)?;
    }
    let rendered = file.to_string();
    if read(&rendered)? != expected {
        return Err(invalid());
    }
    if new.is_some()
        && expected[section][owner]["properties"]
            .as_object()
            .is_some_and(|members| {
                members
                    .values()
                    .any(|member| member.get("required").is_some())
            })
    {
        let config = Config::browse_settings(&rendered).map_err(io::Error::other)?;
        declaration::migrate_requirements(&doc, section, owner, &config.tag_definitions)?;
        return Ok(file.to_string());
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn renaming_a_legacy_property_migrates_the_owners_requirements() -> io::Result<()> {
        let config = "schema: 1\ntag-definitions:\n  issue: {properties: {priority: {type: integer, required: true}}}\n";
        let result = edit(
            config,
            "tag-definitions",
            "issue.priority",
            Some("issue.rank"),
        )?;
        let tag = &read(&result)?["tag-definitions"]["issue"];
        assert_eq!(tag["requires"], json!(["issue.rank"]));
        assert!(tag["properties"]["rank"].get("required").is_none());
        Ok(())
    }

    #[test]
    fn extension_property_rename_updates_qualified_actions_and_keeps_other_bindings()
    -> io::Result<()> {
        let config = r##"schema: 1
formats: {demo: {}}
tag-extensions:
  demo.item:
    properties: {reviewer: string}
    property-overrides: {title: {show-when-empty: true}}
tag-definitions:
  review:
    color: '#334455'
    tags: [demo.item]
    requires: [demo.item.reviewer]
    fields: {demo.item.reviewer: 'demo.item.reviewer'}
    computed: {demo.item.reviewer: {template: 'demo.item.reviewer'}}
    actions: [[set, demo.item.reviewer], [set-property, demo.item.title], [create, demo.item.reviewer]]
"##;
        let result = edit(
            config,
            "tag-extensions",
            "demo.item.reviewer",
            Some("demo.item.author"),
        )?;
        let data = read(&result)?;
        let tag = &data["tag-definitions"]["review"];
        assert_eq!(tag["requires"], json!(["demo.item.author"]));
        assert_eq!(
            tag["fields"],
            json!({"demo.item.author":"demo.item.reviewer"})
        );
        assert_eq!(
            tag["computed"],
            json!({"demo.item.author": {"template": "demo.item.reviewer"}})
        );
        assert_eq!(
            tag["actions"],
            json!([
                ["set", "demo.item.author"],
                ["set-property", "demo.item.title"],
                ["create", "demo.item.reviewer"]
            ])
        );
        assert_eq!(
            data["tag-extensions"]["demo.item"]["property-overrides"],
            json!({"title":{"show-when-empty":true}})
        );
        Ok(())
    }

    #[test]
    fn editing_a_property_keeps_comments_on_independent_sequence_entries() -> io::Result<()> {
        let config = "schema: 1\ntag-definitions:\n  review:\n    properties: {note: string, count: integer}\n    actions:\n      - [set, review.note]\n      - [set, review.count] # count action\n    owned-empty:\n      - review.note\n      - review.count # count default\n";
        for replacement in [Some("review.title"), None] {
            let saved = edit(config, "tag-definitions", "review.note", replacement)?;
            assert!(
                saved.contains("      - [set, review.count] # count action"),
                "{saved}"
            );
            assert!(
                saved.contains("      - review.count # count default"),
                "{saved}"
            );
            assert!(!saved.contains("review.note"));
        }
        Ok(())
    }

    #[test]
    fn renaming_one_aliased_declaration_preserves_the_other_owner() -> io::Result<()> {
        let config = "schema: 1\ntag-definitions:\n  first: {properties: &p {z: integer, state: string, a: boolean}}\n  second: {properties: *p}\n";
        let result = edit(
            config,
            "tag-definitions",
            "first.state",
            Some("first.status"),
        )?;
        let orders = member_order::read(&result)?;
        assert_eq!(
            orders[&("tag-definitions".into(), "first".into())],
            ["z", "status", "a"]
        );
        assert_eq!(
            orders[&("tag-definitions".into(), "second".into())],
            ["z", "state", "a"]
        );
        Ok(())
    }
}
