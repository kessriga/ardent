//! Apply a tag identity change to the authored configuration while retaining unrelated YAML.
use std::io;

use ardent_core::yaml;
use serde_json::{Map, Value};
use yaml_edit::{Document, Mapping, YamlFile, YamlValue};

use super::{local_mapping, mapping_at, member_order};
use crate::config_edit;

fn invalid() -> io::Error {
    io::Error::other("The tag edit would change unrelated configuration")
}

fn yaml_value(value: &Value) -> io::Result<YamlValue> {
    YamlValue::parse_raw(&serde_json::to_string(value)?).map_err(io::Error::other)
}

// A removed or renamed key must not reappear through a YAML merge.
fn materialize_merge(mapping: &Mapping, original: &YamlValue) -> io::Result<()> {
    if mapping.contains_key("<<") {
        for (field, value) in original.as_mapping().ok_or_else(invalid)? {
            if !mapping.contains_key(field.as_str()) {
                mapping.set(field.as_str(), value);
            }
        }
        mapping.remove("<<");
    }
    Ok(())
}

pub(in crate::sync) fn patch_map(
    doc: &Document,
    mapping: &Mapping,
    original: &YamlValue,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> io::Result<()> {
    for (key, previous) in before {
        if after.get(key) == Some(previous) {
            continue;
        }
        let Some(next) = after.get(key) else {
            materialize_merge(mapping, original)?;
            config_edit::detach_aliases(doc, mapping, key, || {
                yaml_value(previous).map_err(|e| e.to_string())
            })
            .map_err(io::Error::other)?;
            mapping.remove(key.as_str());
            continue;
        };
        if let (Some(a), Some(b)) = (previous.as_object(), next.as_object()) {
            let child = original
                .as_mapping()
                .and_then(|values| values.get(key))
                .ok_or_else(invalid)?;
            let local = local_mapping(doc, mapping, key, child)?;
            patch_map(doc, &local, child, a, b)?;
        } else {
            config_edit::detach_aliases(doc, mapping, key, || {
                yaml_value(previous).map_err(|e| e.to_string())
            })
            .map_err(io::Error::other)?;
            mapping.set(key.as_str(), yaml_value(next)?);
        }
    }
    for (key, value) in after.iter().filter(|(k, _)| !before.contains_key(*k)) {
        mapping.set(key.as_str(), yaml_value(value)?);
    }
    Ok(())
}

pub(in crate::sync) fn render(
    text: &str,
    old: &str,
    new: Option<&str>,
    expected: &Value,
) -> io::Result<String> {
    let mut before: Value = yaml::read_project_record(text).map_err(io::Error::other)?;
    let mut order = member_order::read(text)?;
    let file = text.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(invalid)?;
    config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    for section in ["tag-definitions", "tag-extensions"] {
        let Some(before) = before.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        let after = expected[section].as_object().ok_or_else(invalid)?;
        if let Some(keys) = order.remove(&(section.into(), old.into()))
            && let Some(new) = new
        {
            order.insert((section.into(), new.into()), keys);
        }
        if let Some(new) = new
            && let Some(tag) = before.remove(old)
        {
            let (map, original) = mapping_at(&doc, section, [])?;
            materialize_merge(&map, &original)?;
            if !map.contains_key(old) {
                map.set(old, yaml_value(&tag)?);
            }
            if !map.rename_key(old, new) {
                return Err(invalid());
            }
            before.insert(new.into(), tag);
        }
        if *before != *after {
            let (mapping, original) = mapping_at(&doc, section, [])?;
            patch_map(&doc, &mapping, &original, before, after)?;
        }
    }
    member_order::restore(&doc, &order)?;
    let rendered = file.to_string();
    if yaml::read_project_record::<Value>(&rendered).map_err(io::Error::other)? != *expected {
        return Err(invalid());
    }
    Ok(rendered)
}
