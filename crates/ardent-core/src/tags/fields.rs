//! Authored values for project member declarations on a tag definition.
use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::view::{FieldValue, Reference};

use super::{DeclarationValue, MemberDefinition, TagDefinitions, ValueType};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
pub(super) struct TagFields {
    #[serde(default)]
    pub(super) requires: Vec<String>,
    #[serde(default)]
    pub(super) fields: BTreeMap<String, DeclarationValue>,
    #[serde(
        default,
        rename = "owned-empty",
        deserialize_with = "crate::view::read_owned_empty"
    )]
    pub(super) owned_empty: BTreeSet<String>,
}

impl TagFields {
    pub(super) fn migrate_formula(&mut self) -> Result<(), String> {
        let key = "system.property.formula";
        if let Some(old) = self.fields.remove("system.property.inherit-value") {
            if self.fields.contains_key(key) || self.owned_empty.contains(key) {
                return Err("conflicting formula and inherit-value settings".into());
            }
            match old {
                DeclarationValue::Flag(false) => {
                    self.owned_empty.insert(key.into());
                }
                DeclarationValue::Flag(true) => {}
                _ => return Err("inherit-value must be a Boolean".into()),
            }
        }
        Ok(())
    }
}

impl TagDefinitions {
    /// Configuration section that stores values authored by this tag.
    pub fn tag_field_section(&self, owner: &str) -> Option<&'static str> {
        if self.custom.contains_key(owner) {
            Some("tag-definitions")
        } else {
            (self.extensions.contains_key(owner) || self.contains_tag(owner))
                .then_some("tag-extensions")
        }
    }

    pub(super) fn tag_fields(&self, owner: &str) -> Option<&TagFields> {
        self.custom
            .get(owner)
            .map(|tag| &tag.values)
            .or_else(|| self.extensions.get(owner).map(|tag| &tag.values))
    }

    pub(super) fn tag_fields_mut(&mut self, owner: &str) -> Option<&mut TagFields> {
        self.tag_field_section(owner)?;
        if let Some(tag) = self.custom.get_mut(owner) {
            Some(&mut tag.values)
        } else {
            Some(&mut self.extensions.entry(owner.into()).or_default().values)
        }
    }

    pub(super) fn all_tag_fields(&self) -> impl Iterator<Item = (&String, &TagFields)> {
        self.custom
            .iter()
            .map(|(owner, tag)| (owner, &tag.values))
            .chain(
                self.extensions
                    .iter()
                    .map(|(owner, tag)| (owner, &tag.values)),
            )
    }

    /// Authored reference values that sync must check against current nodes and their tags.
    pub fn tag_field_references(&self) -> impl Iterator<Item = (&str, &str, &str, Option<&str>)> {
        self.all_tag_fields().flat_map(move |(owner, tag)| {
            tag.fields.iter().flat_map(move |(key, value)| {
                let items = match value {
                    DeclarationValue::List(items) => items.as_slice(),
                    scalar => std::slice::from_ref(scalar),
                };
                items.iter().filter_map(move |item| {
                    let DeclarationValue::Text(marker) = item else {
                        return None;
                    };
                    let member = self.tag_value_member(owner, key)?;
                    if member.settings().0.choice_kind() != ValueType::Reference {
                        return None;
                    }
                    Some((
                        owner.as_str(),
                        key.as_str(),
                        Reference::path_in_text(marker)?,
                        member.target_tag(),
                    ))
                })
            })
        })
    }

    pub fn tag_field_kind(&self, owner: &str, key: &str) -> Option<ValueType> {
        self.tag_field_section(owner)?;
        if self
            .computed_instance_members(Some(owner), &[])
            .ok()?
            .contains(key)
        {
            return None;
        }
        let (declaring_tag, _) = key.rsplit_once('.')?;
        let member = self.tag_value_member(owner, key)?;
        (key == "system.node.label" || self.matches_tag(owner, &[], declaring_tag))
            .then(|| member.settings().0)
    }

    fn tag_value_member(&self, owner: &str, key: &str) -> Option<&MemberDefinition> {
        if key == "system.node.receives" {
            return Some(&MemberDefinition::Type(ValueType::TagList));
        }
        if self.computed_member(key) {
            return None;
        }
        if let Some((_, member)) = self.project_property_source(key) {
            return Some(member);
        }
        if key != "system.node.label" {
            self.custom.get(owner)?;
        }
        let (declaring_tag, name) = key.rsplit_once('.')?;
        self.supplied_instance_member(declaring_tag, name, key)
    }

    pub fn owned_empty_tag_fields(&self, owner: &str) -> Option<&BTreeSet<String>> {
        Some(&self.tag_fields(owner)?.owned_empty)
    }

    pub fn restore_tag_field(&mut self, owner: &str, key: &str) -> Result<(), String> {
        if self.tag_field_kind(owner, key).is_none() {
            return Err(format!("{owner}: cannot restore {key}"));
        }
        let tag = self.tag_fields_mut(owner).ok_or("Missing tag")?;
        let old = tag.fields.remove(key);
        if old.is_none() && !tag.owned_empty.remove(key) {
            return Err(format!("{owner}: no local {key}"));
        }
        if self
            .property_for(owner, &[], key)
            .is_some_and(|d| d.required && self.custom_formula(&d).is_none())
            && self.tag_property_value(owner, key).is_none()
        {
            let tag = self.tag_fields_mut(owner).ok_or("Missing tag")?;
            if let Some(value) = old {
                tag.fields.insert(key.into(), value);
            } else {
                tag.owned_empty.insert(key.into());
            }
            return Err(format!("{key} is required"));
        }
        Ok(())
    }

    pub fn unset_tag_field(&mut self, owner: &str, key: &str) -> Result<(), String> {
        if self.tag_field_kind(owner, key).is_none()
            || self
                .property_for(owner, &[], key)
                .is_none_or(|definition| definition.required)
        {
            return Err(format!("{owner}: cannot unset {key}"));
        }
        let tag = self
            .tag_fields_mut(owner)
            .ok_or("expected a project tag or extension")?;
        tag.fields.remove(key);
        tag.owned_empty.insert(key.into());
        Ok(())
    }

    /// Edit the value supplied by a project tag for an existing project property.
    pub fn set_tag_field(
        &mut self,
        owner: &str,
        key: &str,
        draft: &str,
    ) -> Result<Option<FieldValue>, String> {
        if self.tag_field_kind(owner, key).is_none() {
            return Err(format!("{owner} has no writable property {key:?}"));
        }
        let value = self
            .property_for(owner, &[], key)
            .and_then(|definition| definition.parse(draft))
            .ok_or_else(|| format!("{owner}: invalid value for {key}"))?;
        self.set_typed_tag_field(owner, key, value.clone())?;
        Ok(Some(value))
    }

    pub fn set_typed_tag_field(
        &mut self,
        owner: &str,
        key: &str,
        value: FieldValue,
    ) -> Result<(), String> {
        let kind = self
            .tag_field_kind(owner, key)
            .ok_or_else(|| format!("{owner} has no writable property {key:?}"))?;
        let definition = self
            .property_for(owner, &[], key)
            .ok_or_else(|| format!("unknown property {key}"))?;
        if kind
            .display(&value)
            .and_then(|text| definition.parse(&text))
            .is_none()
        {
            return Err(format!("{owner}: invalid value for {key}"));
        }
        let tag = self
            .tag_fields_mut(owner)
            .ok_or("expected a project tag or extension")?;
        tag.fields
            .insert(key.into(), DeclarationValue::try_from(value)?);
        tag.owned_empty.remove(key);
        Ok(())
    }

    pub(super) fn validate_tag_fields(&self) -> Result<(), String> {
        for (id, tag) in self
            .all_tag_fields()
            .filter(|(_, tag)| !tag.fields.is_empty() || !tag.owned_empty.is_empty())
        {
            let mut owners = BTreeSet::new();
            let mut computed = BTreeSet::new();
            let complete = self
                .visit_prototypes(std::iter::once(id.as_str()), |owner| {
                    owners.insert(owner);
                    computed.extend(self.read_only_computations(owner));
                })
                .is_ok();
            if let Some(key) = tag
                .fields
                .keys()
                .chain(&tag.owned_empty)
                .find(|key| computed.contains(key.as_str()))
            {
                return Err(format!("{id}: {key} is computed and cannot be set"));
            }
            // A project tag's base may reference a plugin whose declarations load after config parsing.
            let deferred = |key: &str| {
                !complete
                    && self.custom.contains_key(id)
                    && key
                        .rsplit_once('.')
                        .is_some_and(|(owner, _)| owner.contains('.') && !self.contains_tag(owner))
            };
            for key in &tag.owned_empty {
                let Some((owner, _)) = key.rsplit_once('.') else {
                    return Err(format!("{id}: invalid owned-empty key {key:?}"));
                };
                if tag.fields.contains_key(key)
                    || (complete && key != "system.node.label" && !owners.contains(owner))
                    || (!deferred(key)
                        && (self.tag_value_member(id, key).is_none()
                            || self
                                .property_for(id, &[], key)
                                .is_none_or(|definition| definition.required)))
                {
                    return Err(format!("{id}: cannot mark {key:?} owned-empty"));
                }
            }
            for (key, value) in &tag.fields {
                let Some(((owner, _), member)) =
                    key.rsplit_once('.').zip(self.tag_value_member(id, key))
                else {
                    if deferred(key) {
                        continue;
                    }
                    return Err(format!(
                        "{id}: fields requires a writable qualified property, found {key:?}"
                    ));
                };
                if complete && key != "system.node.label" && !owners.contains(owner) {
                    return Err(format!(
                        "{id}: property {key:?} is unavailable through this tag's prototypes"
                    ));
                }
                let kind = member.settings().0;
                let mut definition = member.property_definition();
                definition.required |= self
                    .requirements(id, &[])
                    .is_ok_and(|set| set.contains_key(key));
                if kind
                    .display(&value.value())
                    .and_then(|text| definition.parse(&text))
                    .is_none()
                {
                    return Err(format!(
                        "{id}: field {key:?} must have a permitted {} value",
                        kind.type_name()
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::error::Error;

    use crate::config::Config;
    use crate::tags::FormatTag;
    use crate::view::FieldValue;

    const PROJECT: &str = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: "#4477aa"
    properties:
      score: {type: integer, allowed-values: [1, 2]}
      category: tag
      source: reference
    fields: {review.score: 1}
  ready:
    tags: [review]
    color: "#4477aa"
    fields: {review.score: 2, review.category: demo.item, review.source: '@[main.rs#fn parse]'}
  unrelated: {color: "#4477aa", properties: {score: integer}}
"##;

    #[test]
    fn tag_fields_bind_to_reachable_project_declarations() -> Result<(), Box<dyn Error>> {
        let mut defs = Config::from_yaml(PROJECT)?.tag_definitions;
        assert_eq!(defs.referenced_format_tags(), BTreeSet::from(["demo.item"]));
        defs.resolve_formats(
            [("demo.item".into(), FormatTag::default())].into(),
            BTreeSet::new(),
        )?;
        assert_eq!(
            defs.custom["ready"].values.fields["review.score"].value(),
            FieldValue::Integer(2)
        );
        assert_eq!(
            defs.custom["review"].values.fields["review.score"].value(),
            FieldValue::Integer(1)
        );

        for field in [
            "review.score: '2'",
            "review.score: 3",
            "review.score: [1, 2]",
            "review.unknown: 1",
            "score: 2",
            "unrelated.score: 1",
            "system.root.name: Read",
            "system.root.description: text",
            "system.tag.final: false",
            "demo.item.native: text",
            "review.category: missing",
            "review.source: main.rs",
        ] {
            let config = PROJECT.replace(
                "review.score: 2, review.category: demo.item, review.source: '@[main.rs#fn parse]'",
                field,
            );
            assert!(Config::from_yaml(&config).is_err(), "{field}");
        }
        let optional = PROJECT.replace("tags: [review]", "tags: [{tag: review, required: false}]");
        assert!(Config::from_yaml(&optional).is_err());
        Ok(())
    }

    #[test]
    fn format_extension_values_are_checked_and_inherited() -> Result<(), Box<dyn Error>> {
        let source = "schema: 1\nformats: {demo: {}}\ntag-extensions:\n  demo.item:\n    properties: {scores: {type: list<integer>, allowed-values: [1, 2]}}\n    fields: {demo.item.scores: [2, 1]}\n";
        let mut defs = Config::from_yaml(source)?.tag_definitions;
        defs.resolve_formats(
            [
                (
                    "demo.item".into(),
                    FormatTag {
                        is_final: false,
                        ..Default::default()
                    },
                ),
                (
                    "demo.child".into(),
                    FormatTag {
                        tags: vec!["demo.item".into()],
                        ..Default::default()
                    },
                ),
            ]
            .into(),
            BTreeSet::new(),
        )?;
        let key = "demo.item.scores";
        let saved = defs
            .prototype_field_value("demo.item", &[], key)
            .ok_or("missing list")?;
        assert_eq!(
            defs.configured_property_values(key).collect::<Vec<_>>(),
            [("demo.item", saved)]
        );
        assert_eq!(defs.tag_field_section("demo.item"), Some("tag-extensions"));
        assert_eq!(
            defs.tag_property_value("demo.child", key).as_deref(),
            Some("[2,1]")
        );
        defs.set_tag_field("demo.child", key, "[2]")?;
        assert_eq!(
            defs.local_tag_field("demo.child", key).as_deref(),
            Some("[2]")
        );
        defs.set_tag_field("demo.item", key, "[1]")?;
        assert_eq!(
            defs.local_tag_field("demo.item", key).as_deref(),
            Some("[1]")
        );
        defs.unset_tag_field("demo.item", key)?;
        assert!(defs.prototype_field_value("demo.item", &[], key).is_none());
        assert!(Config::from_yaml(&source.replace("[2, 1]", "[3]")).is_err());
        Ok(())
    }

    #[test]
    fn format_extension_supplies_and_clears_its_presentation_template() -> Result<(), Box<dyn Error>>
    {
        let text = "schema: 1
formats: {yaml: {}}
tag-extensions:
  yaml.item: {fields: {system.node.label: 'Row $name'}}";
        let key = "system.node.label";
        let mut defs = Config::from_yaml(text)?.tag_definitions;
        assert!(
            defs.resolve_formats(BTreeMap::new(), BTreeSet::new())
                .is_err()
        );
        defs.resolve_formats(BTreeMap::new(), ["yaml.item".into()].into())?;
        defs.resolve_formats(
            [("yaml.item".into(), FormatTag::default())].into(),
            BTreeSet::new(),
        )?;
        assert_eq!(
            defs.prototype_value("yaml.item", &[], key).as_deref(),
            Some("Row $name")
        );
        defs.set_tag_field("yaml.item", key, "$label")?;
        assert_eq!(
            defs.prototype_value("yaml.item", &[], key).as_deref(),
            Some("$label")
        );
        defs.unset_tag_field("yaml.item", key)?;
        assert_eq!(
            defs.prototype_value("yaml.item", &[], key).as_deref(),
            Some("")
        );
        assert!(Config::from_yaml(&text.replace("'Row $name'", "42")).is_err());
        Ok(())
    }

    #[test]
    fn deferred_plugin_metadata_rechecks_reachability_of_a_known_field()
    -> Result<(), Box<dyn Error>> {
        let source = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  base: {color: "#4488aa", properties: {score: integer}}
  review:
    color: "#4488aa"
    tags: [demo.child]
    fields: {base.score: 2, demo.parent.caption: text}
tag-extensions:
  demo.parent: {tags: [base], properties: {caption: string}}
"##;
        let mut defs = Config::from_yaml(source)?.tag_definitions;
        let deferred: BTreeSet<String> = ["demo.parent".into(), "demo.child".into()].into();
        defs.resolve_formats(BTreeMap::new(), deferred)?;
        let mut formats = BTreeMap::from([
            (
                "demo.parent".into(),
                FormatTag {
                    is_final: false,
                    ..Default::default()
                },
            ),
            ("demo.child".into(), FormatTag::default()),
        ]);
        assert!(
            defs.resolve_formats(formats.clone(), BTreeSet::new())
                .is_err()
        );
        formats
            .get_mut("demo.child")
            .ok_or("missing child")?
            .tags
            .push("demo.parent".into());
        defs.resolve_formats(formats, BTreeSet::new())?;
        assert!(Config::from_yaml(&source.replace("base.score: 2", "base.score: false")).is_err());
        Ok(())
    }
}
