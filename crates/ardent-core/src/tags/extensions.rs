//! Project additions are checked against the declaration they extend.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::{
    ChildDefaults, Members, NODE, TagDefinitions, builtins, format_segment, is_format_reference,
    visibility_default,
};
use crate::config::valid_property_name;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PropertyOverride {
    #[serde(rename = "show-when-empty")]
    pub(super) show_when_empty: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TagExtension {
    #[serde(flatten, deserialize_with = "super::references::read_tags")]
    pub(super) tags: Vec<super::TagReference>,
    #[serde(default, rename = "child-defaults")]
    pub(super) child_defaults: ChildDefaults,
    #[serde(
        default,
        rename = "show-when-empty",
        deserialize_with = "visibility_default"
    )]
    pub(super) show_when_empty: Option<bool>,
    #[serde(default)]
    pub(super) children: Vec<String>,
    #[serde(default)]
    pub(super) properties: Members,
    #[serde(flatten)]
    pub(super) values: super::fields::TagFields,
    #[serde(flatten)]
    pub(super) rules: super::RuleLists,
    #[serde(default, rename = "property-overrides")]
    pub(super) property_overrides: BTreeMap<String, PropertyOverride>,
}

pub(super) fn validate_children(owner: &str, names: &[String]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for name in names {
        if name.trim().is_empty() {
            return Err(format!("{owner}: child name must not be blank"));
        }
        if !seen.insert(name) {
            return Err(format!("{owner}: duplicate child name {name:?}"));
        }
    }
    Ok(())
}

impl TagExtension {
    pub(super) fn validate(
        &self,
        id: &str,
        children: &[String],
        properties: &Members,
        is_final: bool,
    ) -> Result<(), String> {
        validate_children(id, &self.children)?;
        let owned: BTreeSet<_> = children.iter().collect();
        for name in &self.children {
            if is_final {
                return Err(format!(
                    "{id} is final and cannot declare another child {name:?}"
                ));
            }
            if owned.contains(name) {
                return Err(format!("{id}: child {name:?} is already declared"));
            }
        }
        for name in self.properties.keys() {
            if is_final {
                return Err(format!(
                    "{id} is final and cannot declare another property {name:?}"
                ));
            }
            if !valid_property_name(name) {
                return Err(format!("{id}: invalid property name {name:?}"));
            }
            if properties.contains_key(name) {
                return Err(format!("{id}: property {name:?} is already declared"));
            }
        }
        Ok(())
    }
}

impl TagDefinitions {
    pub(super) fn validate_extensions(&self, formats: &BTreeSet<&str>) -> Result<(), String> {
        for (id, extension) in &self.extensions {
            for reference in &extension.tags {
                let super::TagReference::Prototype(tag) = reference else {
                    continue;
                };
                let tag = tag.as_str();
                if !self.custom.contains_key(tag)
                    && builtins::description(tag).is_none()
                    && !is_format_reference(tag, formats)
                {
                    return Err(format!("{id}: unknown tag {tag:?}"));
                }
            }
            if !extension.property_overrides.is_empty() {
                if id == NODE {
                    if extension
                        .property_overrides
                        .keys()
                        .any(|name| name != "content")
                    {
                        return Err("node: only content supports property-overrides".into());
                    }
                } else if !is_format_reference(id, formats) {
                    return Err(format!(
                        "{id}: property-overrides requires a format tag or system.node.content"
                    ));
                }
                if let Some(name) = extension
                    .property_overrides
                    .keys()
                    .find(|k| !format_segment(k))
                {
                    return Err(format!("{id}: invalid property override name {name:?}"));
                }
            }
            if let Some(tag) = self.custom.get(id) {
                if !extension.values.fields.is_empty() || !extension.values.owned_empty.is_empty() {
                    return Err(format!(
                        "{id}: store this project tag's field values in tag-definitions"
                    ));
                }
                extension.validate(id, &tag.children, &tag.properties, tag.is_final)?;
            } else if builtins::description(id).is_some() {
                extension.validate(id, &[], &Members::default(), true)?;
            } else if !is_format_reference(id, formats) {
                return Err(format!("tag-extensions: unknown tag {id:?}"));
            }
        }
        Ok(())
    }
}
