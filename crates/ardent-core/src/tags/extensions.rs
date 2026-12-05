//! Project additions are checked against the declaration they extend.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::{
    ChildDefaults, Members, TagDefinitions, builtins, format_segment, is_format_reference,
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
    #[serde(default, rename = "tag-applications")]
    pub(super) tag_applications: Vec<super::TagApplication>,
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
        allow_children: bool,
        allow_properties: bool,
    ) -> Result<(), String> {
        validate_children(id, &self.children)?;
        let owned: BTreeSet<_> = children.iter().collect();
        for name in &self.children {
            if !allow_children {
                return Err(format!("{id}: custom child {name:?} is forbidden"));
            }
            if owned.contains(name) {
                return Err(format!("{id}: child {name:?} is already declared"));
            }
        }
        for name in self.properties.keys() {
            if !allow_properties {
                return Err(format!("{id}: custom property {name:?} is forbidden"));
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
            if !extension.property_overrides.is_empty() {
                if !is_format_reference(id, formats) {
                    return Err(format!("{id}: property-overrides requires a format tag"));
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
                extension.validate(
                    id,
                    &tag.children,
                    &tag.properties,
                    tag.allow_custom_children,
                    tag.allow_custom_properties,
                )?;
            } else if builtins::tag(id).is_some() {
                extension.validate(id, &[], &Members::default(), false, false)?;
            } else if !is_format_reference(id, formats) {
                return Err(format!("tag-extensions: unknown tag {id:?}"));
            }
        }
        Ok(())
    }
}
