//! Locate typed node references in project configuration and edit their original YAML scalars.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::tags::{DeclaredType, ValueType};
use ardent_core::view::Reference;
use ardent_core::yaml;
use serde::Deserialize;
use serde_json::Value;
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, ScalarValue, YamlFile, YamlNode, YamlValue};

use crate::config_edit;

const SECTIONS: [&str; 2] = ["tag-definitions", "tag-extensions"];

struct Occurrence {
    keys: Vec<String>,
    index: Option<usize>,
    path: String,
}

fn entries(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

fn reference_kind(declaration: &Value) -> Option<ValueType> {
    let kind = declaration.get("type").unwrap_or(declaration);
    let kind = DeclaredType::deserialize(kind).ok()?.kind();
    (kind.choice_kind() == ValueType::Reference).then_some(kind)
}

fn record(result: &mut Vec<Occurrence>, keys: &[&str], kind: ValueType, value: &Value) {
    let mut visit = |index, item: &Value| {
        if let Some(path) = item.as_str().and_then(Reference::path_in_text) {
            result.push(Occurrence {
                keys: keys.iter().map(|s| (*s).into()).collect(),
                index,
                path: path.into(),
            });
        }
    };
    if kind == ValueType::ReferenceList {
        for (i, item) in value.as_array().into_iter().flatten().enumerate() {
            visit(Some(i), item);
        }
    } else {
        visit(None, value);
    }
}

fn locations(config: &Value) -> Vec<Occurrence> {
    let mut keys = BTreeMap::new();
    let mut result = Vec::new();
    for section in SECTIONS {
        for (owner, tag) in entries(&config[section]) {
            for (name, declaration) in entries(&tag["properties"]) {
                if let Some(kind) = reference_kind(declaration) {
                    keys.insert(format!("{owner}.{name}"), kind);
                }
            }
        }
    }
    for section in SECTIONS {
        for (owner, tag) in entries(&config[section]) {
            for (name, declaration) in entries(&tag["properties"]) {
                if let Some(kind) = reference_kind(declaration) {
                    record(
                        &mut result,
                        &[section, owner, "properties", name, "default"],
                        kind,
                        &declaration["default"],
                    );
                    record(
                        &mut result,
                        &[section, owner, "properties", name, "allowed-values"],
                        ValueType::ReferenceList,
                        &declaration["allowed-values"],
                    );
                }
            }
            for (name, value) in entries(&tag["fields"]) {
                if let Some(&kind) = keys.get(name) {
                    record(&mut result, &[section, owner, "fields", name], kind, value);
                }
            }
            for (child, defaults) in entries(&tag["child-defaults"]) {
                for (name, value) in entries(defaults) {
                    if let Some(&kind) = keys.get(name) {
                        record(
                            &mut result,
                            &[section, owner, "child-defaults", child, name],
                            kind,
                            value,
                        );
                    }
                }
            }
        }
    }
    result
}

fn read(text: &str) -> io::Result<Value> {
    yaml::read_project_record(text).map_err(io::Error::other)
}

pub(in crate::sync) fn affected_tags(
    text: &str,
    paths: &BTreeMap<String, String>,
) -> io::Result<BTreeSet<String>> {
    Ok(locations(&read(text)?)
        .into_iter()
        .filter(|item| ardent_core::outline::remap_path(paths, &item.path).is_some())
        .filter_map(|item| item.keys.into_iter().nth(1))
        .collect())
}

pub(in crate::sync) fn occurrences(text: &str) -> io::Result<Vec<String>> {
    // A reference marker is literal unless YAML escapes or tags can produce it.
    if !text.contains(['@', '\\', '!']) {
        return Ok(Vec::new());
    }
    Ok(locations(&read(text)?)
        .into_iter()
        .map(|site| site.path)
        .collect())
}

pub(in crate::sync) fn paths(text: &str) -> io::Result<BTreeSet<String>> {
    Ok(occurrences(text)?.into_iter().collect())
}

fn invalid() -> io::Error {
    io::Error::other("could not update a project reference without changing other settings")
}

fn resolved_node(doc: &Document, keys: &[String]) -> io::Result<YamlNode> {
    let anchors = doc.build_anchor_registry();
    let mut node = YamlNode::Mapping(doc.as_mapping().ok_or_else(invalid)?);
    for key in keys {
        node = node
            .as_mapping()
            .ok_or_else(invalid)?
            .merged(&anchors)
            .map_err(io::Error::other)?
            .get(key.as_str())
            .ok_or_else(invalid)?;
    }
    Ok(node)
}

impl Occurrence {
    fn set_expected(&self, root: &mut Value, replacement: &str) -> io::Result<()> {
        let mut value = root;
        for key in &self.keys {
            value = value.get_mut(key).ok_or_else(invalid)?;
        }
        if let Some(index) = self.index {
            value = value.get_mut(index).ok_or_else(invalid)?;
        }
        *value = Value::String(replacement.to_owned());
        Ok(())
    }

    fn set_shared(&self, doc: &Document, replacement: &str) -> io::Result<()> {
        let anchors = doc.build_anchor_registry();
        let mut node = resolved_node(doc, &self.keys)?;
        if let Some(index) = self.index {
            node = node
                .as_sequence()
                .and_then(|seq| seq.get(index))
                .ok_or_else(invalid)?;
            if let Some(alias) = node.as_alias() {
                node = anchors.resolve_alias(alias).map_err(io::Error::other)?;
            }
        }
        node.as_scalar()
            .ok_or_else(invalid)?
            .set_value(&serde_json::to_string(replacement)?);
        Ok(())
    }

    fn set_independent(&self, doc: &Document, replacement: &str) -> io::Result<()> {
        let (key, parents) = self.keys.split_last().ok_or_else(invalid)?;
        // Ancestor mappings may be shared or inherited. Break aliases only at the edited leaf.
        let parent = resolved_node(doc, parents)?;
        let mapping = parent.as_mapping().ok_or_else(invalid)?;
        let root = YamlValue::from_document(doc).map_err(io::Error::other)?;
        let original = self
            .keys
            .iter()
            .try_fold(&root, |node, key| {
                node.as_mapping().and_then(|mapping| mapping.get(key))
            })
            .ok_or_else(invalid)?;
        config_edit::detach_aliases(doc, mapping, key, || Ok(original.clone()))
            .map_err(io::Error::other)?;
        let scalar = ScalarValue::double_quoted(replacement);
        if let Some(index) = self.index {
            if mapping.get_sequence(key.as_str()).is_none() {
                mapping.set(key.as_str(), original);
            }
            let seq = mapping.get_sequence(key.as_str()).ok_or_else(invalid)?;
            let previous = original
                .as_sequence()
                .and_then(|items| items.get(index))
                .ok_or_else(invalid)?;
            config_edit::detach_value_aliases(doc, seq.get(index), || Ok(previous.clone()))
                .map_err(io::Error::other)?;
            if !seq.set(index, scalar) {
                return Err(invalid());
            }
        } else {
            mapping.set(key.as_str(), scalar);
        }
        Ok(())
    }
}

// YAML merges can share a default or fixed choices across Reference and String declarations.
// Keep the original literals on the String declaration when a reference moves.
fn preserve_literal_declarations(
    doc: &Document,
    actual: &Value,
    expected: &Value,
) -> io::Result<()> {
    for section in SECTIONS {
        for (owner, tag) in entries(&expected[section]) {
            for (name, declaration) in entries(&tag["properties"]) {
                if reference_kind(declaration).is_none()
                    && let Some(value) = declaration.get("default")
                    && Some(value) != actual[section][owner]["properties"][name].get("default")
                {
                    let keys = [section, owner, "properties", name].map(str::to_owned);
                    let node = resolved_node(doc, &keys)?;
                    let mapping = node.as_mapping().ok_or_else(invalid)?;
                    mapping.set(
                        "default",
                        YamlValue::parse_raw(&serde_json::to_string(value)?)
                            .map_err(io::Error::other)?,
                    );
                }
                let choices = &declaration["allowed-values"];
                if reference_kind(declaration).is_some()
                    || choices == &actual[section][owner]["properties"][name]["allowed-values"]
                {
                    continue;
                }
                let keys = [section, owner, "properties", name].map(str::to_owned);
                let node = resolved_node(doc, &keys)?;
                let mapping = node.as_mapping().ok_or_else(invalid)?;
                let original = serde_json::from_value::<Vec<String>>(choices.clone())?;
                mapping.set(
                    "allowed-values",
                    YamlValue::Sequence(
                        original
                            .into_iter()
                            .map(|value| YamlValue::from(ScalarValue::double_quoted(&value)))
                            .collect(),
                    ),
                );
            }
        }
    }
    Ok(())
}

pub(in crate::sync) fn rewrite(
    text: &str,
    replacements: &BTreeMap<String, String>,
    refs: &[Reference],
) -> io::Result<String> {
    let mut expected = read(text)?;
    let mut changes = Vec::new();
    for site in locations(&expected) {
        if let Some(path) = replacements
            .get(&site.path)
            .filter(|path| **path != site.path)
        {
            let marker = format!("@[{path}]");
            site.set_expected(&mut expected, &marker)?;
            changes.push((site, marker));
        }
    }
    let metadata = serde_json::to_value(refs)?;
    let set_metadata = !refs.is_empty() || expected.get("refs").is_some();
    let update_metadata = set_metadata && expected.get("refs") != Some(&metadata);
    if update_metadata {
        if refs.is_empty() {
            expected.as_object_mut().ok_or_else(invalid)?.remove("refs");
        } else {
            expected["refs"] = metadata;
        }
    }
    if changes.is_empty() && !update_metadata {
        return Ok(text.to_owned());
    }
    expected["schema"] = ardent_core::config::SCHEMA.into();
    // Editing an anchor once preserves shared aliases. Detach when an unrelated use needs its original value.
    for independent in [false, true] {
        let set = if independent {
            Occurrence::set_independent
        } else {
            Occurrence::set_shared
        };
        let file = text.parse::<YamlFile>().map_err(io::Error::other)?;
        let doc = file.document().ok_or_else(invalid)?;
        config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
        if changes
            .iter()
            .try_for_each(|(site, marker)| set(site, &doc, marker))
            .is_err()
        {
            continue;
        }
        if update_metadata {
            let root = doc.as_mapping().ok_or_else(invalid)?;
            if let Some(original) = doc.get_resolved("refs").map_err(io::Error::other)? {
                config_edit::detach_aliases(&doc, &root, "refs", || Ok(original))
                    .map_err(io::Error::other)?;
            }
            if refs.is_empty() {
                root.remove("refs");
                if root
                    .merged(&doc.build_anchor_registry())
                    .map_err(io::Error::other)?
                    .get("refs")
                    .is_some()
                {
                    root.set("refs", YamlValue::sequence());
                    expected["refs"] = Value::Array(Vec::new());
                }
            } else {
                let serialized = yaml::to_string(&refs)?;
                let values = serialized
                    .parse::<YamlFile>()
                    .map_err(io::Error::other)?
                    .document()
                    .and_then(|d| d.as_sequence())
                    .ok_or_else(invalid)?;
                root.set("refs", values);
            }
        }
        let rendered = file.to_string();
        if let Ok(current) = read(&rendered) {
            if current == expected {
                return Ok(rendered);
            }
            if independent && preserve_literal_declarations(&doc, &current, &expected).is_ok() {
                let rendered = file.to_string();
                if read(&rendered).is_ok_and(|config| config == expected) {
                    return Ok(rendered);
                }
            }
        }
    }
    Err(invalid())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::view::Status;

    const CONFIG: &str = r##"schema: 1
tag-definitions:
  review:
    color: '#334455'
    children: [note]
    properties:
      reviewer: {type: reference, allowed-values: [&peer '@[a.md#Old]', '@[keep]']}
      text: string
    fields:
      review.reviewer: *peer
      review.text: '@[a.md#Old]' # literal
    child-defaults:
      note: {review.reviewer: *peer}
tag-extensions:
  review:
    properties:
      other: {type: reference, allowed-values: [*peer]}
    child-defaults: {note: {review.other: *peer}}
"##;

    fn metadata(path: &str) -> Vec<Reference> {
        vec![Reference {
            path: path.into(),
            fingerprint: "0123456789abcdef".into(),
            status: Status::Confirmed,
            was: None,
        }]
    }

    #[test]
    fn updates_tag_and_extension_choices_fields_and_defaults_and_keeps_shared_yaml()
    -> io::Result<()> {
        let old = "a.md#Old";
        let new = r"b.md#New\[2\]";
        assert_eq!(occurrences(CONFIG)?.iter().filter(|p| *p == old).count(), 5);
        let rewritten = rewrite(CONFIG, &[(old.into(), new.into())].into(), &metadata(new))?;
        assert_eq!(rewritten.matches("*peer").count(), 4);
        assert!(rewritten.contains("&peer "));
        assert!(rewritten.contains("review.text: '@[a.md#Old]' # literal"));
        assert_eq!(
            paths(&rewritten)?,
            BTreeSet::from(["keep".into(), new.into()])
        );
        assert_eq!(
            rewrite(&rewritten, &BTreeMap::new(), &metadata(new))?,
            rewritten
        );
        Ok(())
    }

    #[test]
    fn list_reference_occurrences_keep_order_duplicates_and_literal_string_lists() -> io::Result<()>
    {
        let config = r##"schema: 1
tag-definitions:
  review:
    color: '#334455'
    children: [note]
    properties:
      peers: {type: {list: {reference: {target-tag: review}}}, allowed-values: ['@[old]', '@[keep]']}
      words: 'list<string>'
      preferred: {type: reference, default: '@[old]'}
      targets: {type: 'list<reference>', default: ['@[old]', '@[keep]']}
      literal: {type: string, default: '@[old]', allowed-values: ['@[old]']}
    fields:
      review.peers: ['@[old]', '@[keep]', '@[old]']
      review.words: ['@[old]'] # literal list
    child-defaults:
      note: {review.peers: ['@[old]', '@[keep]'], review.words: ['@[old]']}
tag-extensions:
  review:
    properties: {extra: 'list<reference>'}
    child-defaults: {note: {review.extra: ['@[old]']}}
  demo.item:
    fields: {review.peers: ['@[old]', '@[keep]'], review.words: ['@[old]']}
"##;
        assert_eq!(
            occurrences(config)?.iter().filter(|p| *p == "old").count(),
            8
        );
        let rewritten = rewrite(
            config,
            &[("old".into(), "new".into())].into(),
            &metadata("new"),
        )?;
        let document = read(&rewritten)?;
        let review = &document["tag-definitions"]["review"];
        let properties = &review["properties"];
        assert_eq!(properties["preferred"]["default"], "@[new]");
        assert_eq!(
            properties["targets"]["default"],
            serde_json::json!(["@[new]", "@[keep]"])
        );
        assert_eq!(properties["literal"]["default"], "@[old]");
        assert_eq!(
            review["fields"]["review.peers"],
            serde_json::json!(["@[new]", "@[keep]", "@[new]"])
        );
        assert_eq!(
            review["fields"]["review.words"],
            serde_json::json!(["@[old]"])
        );
        assert_eq!(
            review["child-defaults"]["note"]["review.peers"],
            serde_json::json!(["@[new]", "@[keep]"])
        );
        assert_eq!(
            review["child-defaults"]["note"]["review.words"],
            serde_json::json!(["@[old]"])
        );
        assert_eq!(
            document["tag-extensions"]["demo.item"]["fields"],
            serde_json::json!({"review.peers": ["@[new]", "@[keep]"], "review.words": ["@[old]"]})
        );
        assert_eq!(
            document["tag-extensions"]["review"]["child-defaults"]["note"]["review.extra"],
            serde_json::json!(["@[new]"])
        );
        assert_eq!(
            paths(&rewritten)?,
            BTreeSet::from(["new".into(), "keep".into()])
        );
        assert!(rewritten.contains("# literal list"));
        assert_eq!(
            rewrite(&rewritten, &BTreeMap::new(), &metadata("new"))?,
            rewritten
        );
        Ok(())
    }

    #[test]
    fn a_reference_list_shared_with_a_literal_field_detaches_before_rewriting() -> io::Result<()> {
        let config = r##"schema: 1
tag-definitions:
  review:
    color: '#334455'
    properties: {peers: 'list<reference>', words: 'list<string>'}
    fields:
      review.peers: &links ['@[old]', '@[keep]']
      review.words: *links
"##;
        let rewritten = rewrite(config, &[("old".into(), "new".into())].into(), &[])?;
        let fields = &read(&rewritten)?["tag-definitions"]["review"]["fields"];
        assert_eq!(
            fields["review.peers"],
            serde_json::json!(["@[new]", "@[keep]"])
        );
        assert_eq!(
            fields["review.words"],
            serde_json::json!(["@[old]", "@[keep]"])
        );
        Ok(())
    }

    #[test]
    fn inherited_allowed_values_are_rewritten_without_changing_string_choices() -> io::Result<()> {
        let config = r##"schema: 1
tag-definitions:
  review:
    color: '#334455'
    properties:
      literal: &base {type: string, allowed-values: ['@[old]', '@[keep]']}
      peer: {<<: *base, type: reference, allowed-values: ['@[old]']}
      merged-peer: {<<: *base, type: reference}
"##;
        let rewritten = rewrite(config, &[("old".into(), "new".into())].into(), &[])?;
        let properties = &read(&rewritten)?["tag-definitions"]["review"]["properties"];
        assert_eq!(properties["literal"]["allowed-values"][0], "@[old]");
        assert_eq!(properties["merged-peer"]["allowed-values"][0], "@[new]");
        assert_eq!(properties["peer"]["allowed-values"][0], "@[new]");
        assert!(rewritten.contains("&base {type: string, allowed-values: ['@[old]', '@[keep]']}"));
        Ok(())
    }

    #[test]
    fn splitting_a_scalar_alias_preserves_shared_and_inherited_property_order() -> io::Result<()> {
        use ardent_core::config::Config;

        let config = r##"schema: 1
tag-definitions:
  review: &base
    color: '#334455'
    properties: &defs
      zlast: string # first in the viewer
      reviewer: {type: reference, allowed-values: [&peer '@[old]']}
      afirst: string
  copy:
    color: '#667788'
    properties: *defs
    description: *peer
  inherited: {<<: *base}
"##;
        let rewritten = rewrite(config, &[("old".into(), "new".into())].into(), &[])?;
        assert!(rewritten.contains("properties: *defs"));
        assert!(rewritten.contains("inherited: {<<: *base}"));
        assert!(rewritten.contains("zlast: string # first in the viewer"));
        assert_eq!(
            read(&rewritten)?["tag-definitions"]["copy"]["description"],
            "@[old]"
        );
        assert_eq!(occurrences(&rewritten)?, ["new", "new", "new"]);
        let schema = Config::browse_settings(&rewritten)
            .map_err(io::Error::other)?
            .tag_definitions;
        for owner in ["review", "copy", "inherited"] {
            let keys = schema.property_keys(owner, &[]).map_err(io::Error::other)?;
            assert!(
                keys.ends_with(
                    &["zlast", "reviewer", "afirst"].map(|name| format!("{owner}.{name}"))
                )
            );
        }
        Ok(())
    }

    #[test]
    fn string_declaration_merging_a_reference_keeps_its_literal_choices() -> io::Result<()> {
        let config = r##"schema: 1
tag-definitions:
  review:
    color: '#334455'
    properties:
      reviewer: &base {type: reference, allowed-values: ['@[old]']}
      literal: {<<: *base, type: string}
"##;
        let rewritten = rewrite(config, &[("old".into(), "new".into())].into(), &[])?;
        let properties = &read(&rewritten)?["tag-definitions"]["review"]["properties"];
        assert_eq!(properties["literal"]["allowed-values"][0], "@[old]");
        assert_eq!(properties["reviewer"]["allowed-values"][0], "@[new]");
        assert!(rewritten.contains("<<: *base"));
        Ok(())
    }

    #[test]
    fn unrelated_alias_users_keep_the_original_marker() -> io::Result<()> {
        let config = CONFIG.replace("review.text: '@[a.md#Old]'", "review.text: *peer");
        let rewritten = rewrite(
            &config,
            &[("a.md#Old".into(), "renamed".into())].into(),
            &[],
        )?;
        assert_eq!(
            read(&rewritten)?["tag-definitions"]["review"]["fields"]["review.text"],
            "@[a.md#Old]"
        );
        assert!(rewritten.contains("# literal"));
        assert_eq!(
            paths(&rewritten)?,
            BTreeSet::from(["keep".into(), "renamed".into()])
        );
        Ok(())
    }
}
