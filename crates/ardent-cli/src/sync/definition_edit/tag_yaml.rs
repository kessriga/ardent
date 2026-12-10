//! Apply a tag identity change to the authored configuration while retaining unrelated YAML.
use std::io;

use ardent_core::yaml;
use serde_json::{Map, Value};
use yaml_edit::{Document, Mapping, ScalarValue, YamlFile, YamlNode, YamlValue};

use super::{mapping_at, member_order};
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
                original
                    .as_mapping()
                    .and_then(|fields| fields.get(key))
                    .cloned()
                    .ok_or_else(|| invalid().to_string())
            })
            .map_err(io::Error::other)?;
            mapping.remove(key.as_str());
            continue;
        };
        let source = original
            .as_mapping()
            .and_then(|values| values.get(key))
            .ok_or_else(invalid)?;
        patch_value(doc, mapping.get(key), source, previous, next, &|value| {
            mapping.set(key, value);
            mapping.get(key)
        })?;
    }
    for (key, value) in after.iter().filter(|(k, _)| !before.contains_key(*k)) {
        mapping.set(key.as_str(), yaml_value(value)?);
    }
    Ok(())
}

// Only materialize an alias or merged value when the edited use needs its own contents.
fn patch_value(
    doc: &Document,
    node: Option<YamlNode>,
    source: &YamlValue,
    before: &Value,
    after: &Value,
    replace: &dyn Fn(&YamlValue) -> Option<YamlNode>,
) -> io::Result<()> {
    config_edit::detach_value_aliases(doc, node.clone(), || Ok(source.clone()))
        .map_err(io::Error::other)?;
    match (before, after) {
        (Value::Object(old), Value::Object(new)) => {
            let map = node
                .and_then(|n| n.as_mapping().cloned())
                .or_else(|| replace(source).and_then(|n| n.as_mapping().cloned()))
                .ok_or_else(invalid)?;
            patch_map(doc, &map, source, old, new)
        }
        (Value::Array(old), Value::Array(new)) if old.len() == new.len() => {
            let seq = node
                .and_then(|n| n.as_sequence().cloned())
                .or_else(|| replace(source).and_then(|n| n.as_sequence().cloned()))
                .ok_or_else(invalid)?;
            let originals = source.as_sequence().ok_or_else(invalid)?;
            for (index, (a, b)) in old.iter().zip(new).enumerate() {
                if a != b {
                    patch_value(
                        doc,
                        seq.get(index),
                        originals.get(index).ok_or_else(invalid)?,
                        a,
                        b,
                        &|value| {
                            seq.set(index, value);
                            seq.get(index)
                        },
                    )?;
                }
            }
            Ok(())
        }
        (_, Value::String(text)) if let Some(YamlNode::Scalar(scalar)) = &node => {
            let value = ScalarValue::with_style(text, ScalarValue::from_scalar(scalar).style());
            if scalar.is_block() {
                replace(&value.into()).ok_or_else(invalid)?;
            } else {
                scalar.set_value(&value.to_yaml_string());
            }
            Ok(())
        }
        _ => replace(&yaml_value(after)?).map(|_| ()).ok_or_else(invalid),
    }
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
                let source = original
                    .as_mapping()
                    .and_then(|m| m.get(old))
                    .ok_or_else(invalid)?;
                map.set(old, source);
            }
            if !map.rename_key(old, new) {
                return Err(invalid());
            }
            before.insert(new.into(), tag);
        }
        if let Some(new_owner) = new {
            // Rename computed keys in the syntax tree to keep their expression tags and comments.
            for (id, tag) in before.iter_mut() {
                let Some(computed) = tag.get_mut("computed") else {
                    continue;
                };
                let keys: Vec<_> = computed
                    .as_object()
                    .ok_or_else(invalid)?
                    .keys()
                    .filter_map(|key| {
                        let (owner, member) = key.rsplit_once('.')?;
                        (owner == old).then(|| (key.clone(), format!("{new_owner}.{member}")))
                    })
                    .collect();
                for (from, to) in keys {
                    super::rename_yaml::edit_key(
                        &doc,
                        section,
                        &[id, "computed"],
                        computed,
                        &from,
                        Some(&to),
                    )?;
                }
            }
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
