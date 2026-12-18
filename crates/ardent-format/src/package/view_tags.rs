//! Stored views bind their emitted row names to properties on mixin declarations.
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::config;
use ardent_core::tags::{FormatTag, Members, RuleLists};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ViewTag {
    #[serde(flatten)]
    rules: RuleLists,
    description: Option<String>,
    #[serde(default, rename = "applies-to")]
    applies_to: Vec<String>,
    #[serde(default)]
    properties: Members,
}

/// Mixins published by one view package and the structural types that inherit them.
#[derive(Clone)]
pub struct ViewTags {
    pub definitions: BTreeMap<String, FormatTag>,
    pub applications: BTreeMap<String, Vec<String>>,
    pub(super) rows: BTreeMap<String, String>,
}

pub(super) fn validate(tags: &BTreeMap<String, ViewTag>) -> Result<(), String> {
    let mut rows = BTreeSet::new();
    for (tag, declaration) in tags {
        if !crate::runtime::tag_segment(tag) {
            return Err(format!("invalid local tag name {tag:?}"));
        }
        declaration.rules.validate(tag)?;
        let mut targets = BTreeSet::new();
        for target in &declaration.applies_to {
            if !target.split_once('.').is_some_and(|(namespace, local)| {
                config::check_plugin_name(namespace).is_ok() && crate::runtime::tag_segment(local)
            }) {
                return Err(format!("invalid applies-to target {target:?} on {tag}"));
            }
            if !targets.insert(target) {
                return Err(format!("duplicate applies-to target {target:?} on {tag}"));
            }
        }
        for (property, member) in declaration.properties.iter() {
            if member
                .property_definition()
                .kind()
                .is_some_and(|kind| kind.item_type().is_some())
            {
                return Err(format!(
                    "{tag}.{property}: the stored view interface requires a scalar property declaration"
                ));
            }
            if !crate::runtime::tag_segment(property) {
                return Err(format!("invalid local property name {property:?} on {tag}"));
            }
            if !rows.insert(property) {
                return Err(format!("multiple tags bind the view row {property:?}"));
            }
        }
    }
    Ok(())
}

impl ViewTags {
    pub(super) fn new(namespace: &str, tags: BTreeMap<String, ViewTag>) -> Self {
        let mut rows = BTreeMap::new();
        let mut definitions = BTreeMap::new();
        let mut applications = BTreeMap::<String, Vec<String>>::new();
        for (local, tag) in tags {
            let id = format!("{namespace}.{local}");
            for target in tag.applies_to {
                applications.entry(target).or_default().push(id.clone());
            }
            for property in tag.properties.keys() {
                rows.insert(property.clone(), format!("{id}.{property}"));
            }
            definitions.insert(
                id,
                FormatTag {
                    is_node: false,
                    description: tag.description,
                    properties: tag.properties,
                    rules: tag.rules,
                    ..FormatTag::default()
                },
            );
        }
        Self {
            definitions,
            applications,
            rows,
        }
    }
}
