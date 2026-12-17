use std::io;
use std::path::Path;

use ardent_core::config;
use ardent_core::tags::TagDefinitions;
use ardent_core::yaml;
use serde_json::{Map, Value};

use super::references::Edit;
use crate::sync::{config_references, definition_edit, settings};

const SECTIONS: [&str; 2] = ["tag-definitions", "tag-extensions"];

fn mapping(value: &mut Value) -> io::Result<&mut Map<String, Value>> {
    value
        .as_object_mut()
        .ok_or_else(|| io::Error::other("Expected a mapping in the tag configuration"))
}

fn definitions(dir: &Path, text: &str, resolved: &TagDefinitions) -> io::Result<TagDefinitions> {
    let mut defs = settings::project(dir, text, settings::Read::Browse)
        .map_err(io::Error::other)?
        .tag_definitions;
    defs.resolve_with_metadata(resolved)
        .map_err(io::Error::other)?;
    Ok(defs)
}

pub(super) fn change_tag(
    edit: &Edit<'_>,
    defs: &TagDefinitions,
    tag: &mut Value,
) -> io::Result<()> {
    let tag = mapping(tag)?;
    if tag.get("base").and_then(Value::as_str) == Some(edit.old) {
        tag.insert("base".into(), edit.new.unwrap_or("system.tag").into());
    }
    for key in ["tags", "tag-applications"] {
        if let Some(tags) = tag.get_mut(key) {
            edit.tags(tags);
        }
    }
    if let Some(actions) = tag.get_mut("actions") {
        edit.actions(actions);
    }
    if let Some(members) = tag.get_mut("properties") {
        for member in mapping(members)?.values_mut() {
            edit.member(member)?;
        }
    }
    if let Some(computed) = tag.get_mut("computed") {
        edit.declaration_keys(mapping(computed)?)?;
    }
    let definition = |key: &str| defs.declared_property_definition(key);
    if let Some(fields) = tag.get_mut("fields") {
        edit.fields(mapping(fields)?, definition)?;
    }
    for field in ["owned-empty", "requires"] {
        if let Some(keys) = tag.get_mut(field) {
            edit.declaration_list(keys);
        }
    }
    if let Some(defaults) = tag.get_mut("child-defaults") {
        for fields in mapping(defaults)?.values_mut() {
            edit.fields(mapping(fields)?, definition)?;
        }
    }
    Ok(())
}

// Resolve the new hierarchy before validating stored values, which may have lost their only provider.
fn remove_unreachable_defaults(
    dir: &Path,
    data: &mut Value,
    original: &TagDefinitions,
) -> io::Result<()> {
    let mut schema = data.clone();
    for section in SECTIONS {
        if let Some(tags) = schema.get_mut(section).and_then(Value::as_object_mut) {
            for tag in tags.values_mut() {
                let tag = mapping(tag)?;
                for key in ["fields", "owned-empty", "child-defaults", "computed"] {
                    tag.remove(key);
                }
            }
        }
    }
    let defs = definitions(dir, &yaml::to_string(&schema)?, original)?;
    for section in SECTIONS {
        let Some(tags) = data.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        for (owner, tag) in tags {
            let reaches = |key: &str| {
                key.rsplit_once('.').is_none_or(|(provider, _)| {
                    !original.matches_tag(owner, &[], provider)
                        || defs.matches_tag(owner, &[], provider)
                })
            };
            if let Some(fields) = tag.get_mut("fields").and_then(Value::as_object_mut) {
                fields.retain(|key, _| reaches(key));
            }
            if let Some(rules) = tag.get_mut("computed").and_then(Value::as_object_mut) {
                rules.retain(|key, _| key == "system.node.label" || reaches(key));
            }
            if let Some(empty) = tag.get_mut("owned-empty").and_then(Value::as_array_mut) {
                empty.retain(|key| key.as_str().is_none_or(reaches));
                if empty.is_empty() {
                    mapping(tag)?.remove("owned-empty");
                }
            }
            if let Some(defaults) = tag.get_mut("child-defaults").and_then(Value::as_object_mut)
                && let (Some(before), Some(after)) =
                    (original.inspect_tag(owner), defs.inspect_tag(owner))
            {
                defaults.retain(|name, _| {
                    !before.children.contains(name) || after.children.contains(name)
                });
            }
        }
    }
    Ok(())
}

pub(super) fn change(
    dir: &Path,
    text: &str,
    defs: &TagDefinitions,
    edit: &Edit<'_>,
) -> io::Result<(String, TagDefinitions, usize)> {
    let original: Value = yaml::read_project_record(text).map_err(io::Error::other)?;
    if original["tag-definitions"].get(edit.old).is_none() {
        return Err(io::Error::other(format!(
            "{} is not a project tag",
            edit.old
        )));
    }
    if let Some(new) = edit.new
        && new != edit.old
        && defs.contains_tag(new)
    {
        return Err(io::Error::other(format!("Tag {new} already exists")));
    }
    if edit.new == Some(edit.old) {
        return Ok((text.into(), defs.clone(), 0));
    }
    let mut data = original.clone();
    data["schema"] = config::SCHEMA.into();
    for section in SECTIONS {
        let Some(tags) = data.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        if let Some(tag) = tags.remove(edit.old)
            && let Some(new) = edit.new
            && tags.insert(new.into(), tag).is_some()
        {
            return Err(io::Error::other(format!("Tag {new} is in use")));
        }
        for tag in tags.values_mut() {
            change_tag(edit, defs, tag)?;
        }
    }
    if edit.new.is_none() {
        remove_unreachable_defaults(dir, &mut data, defs)?;
    }
    let uses = SECTIONS
        .iter()
        .map(|section| {
            original[*section]
                .as_object()
                .into_iter()
                .flatten()
                .filter(|(name, _)| name.as_str() != edit.old)
                .map(|(name, before)| changed_places(before, &data[*section][name]))
                .sum::<usize>()
        })
        .sum();
    let mut updated = definition_edit::tag_yaml::render(text, edit.old, edit.new, &data)?;
    let config =
        settings::project(dir, &updated, settings::Read::Browse).map_err(io::Error::other)?;
    if edit.new.is_none() && !config.refs.is_empty() {
        let before = config_references::yaml::paths(text)?;
        let after = config_references::yaml::paths(&updated)?;
        let kept: Vec<_> = config
            .refs
            .into_iter()
            .filter(|r| !before.contains(&r.path) || after.contains(&r.path))
            .collect();
        updated = config_references::yaml::rewrite(&updated, &Default::default(), &kept)?;
    }
    let next = definitions(dir, &updated, defs)?;
    Ok((updated, next, uses))
}

fn changed_places(before: &Value, after: &Value) -> usize {
    let members = before["properties"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(name, member)| after["properties"].get(*name) != Some(*member))
        .count();
    let entity = before
        .as_object()
        .into_iter()
        .flatten()
        .any(|(key, value)| key != "properties" && after.get(key) != Some(value));
    members + usize::from(entity)
}
