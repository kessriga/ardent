//! Authored values for project member declarations on a tag definition.
use std::collections::BTreeSet;

use crate::view::{FieldValue, Reference};

use super::{DeclarationValue, MemberDefinition, TagDefinitions, ValueType};

impl TagDefinitions {
    pub(crate) fn has_owned_empty(&self) -> bool {
        self.custom.values().any(|tag| !tag.owned_empty.is_empty())
    }

    /// Authored reference values that sync must check against current nodes and their tags.
    pub fn tag_field_references(&self) -> impl Iterator<Item = (&str, &str, &str, Option<&str>)> {
        self.custom.iter().flat_map(move |(owner, tag)| {
            tag.fields.iter().flat_map(move |(key, value)| {
                let items = match value {
                    DeclarationValue::List(items) => items.as_slice(),
                    scalar => std::slice::from_ref(scalar),
                };
                items.iter().filter_map(move |item| {
                    let DeclarationValue::Text(marker) = item else {
                        return None;
                    };
                    let member = self.project_property_source(key)?.1;
                    if member.settings().0.choice_kind() != ValueType::Reference {
                        return None;
                    }
                    let target = match member {
                        MemberDefinition::Detailed { target_tag, .. } => target_tag.as_deref(),
                        _ => None,
                    };
                    Some((
                        owner.as_str(),
                        key.as_str(),
                        Reference::path_in_text(marker)?,
                        target,
                    ))
                })
            })
        })
    }

    pub fn tag_field_kind(&self, owner: &str, key: &str) -> Option<ValueType> {
        self.custom.get(owner)?;
        let (declaring_tag, _) = key.rsplit_once('.')?;
        let (_, member) = self.project_property_source(key)?;
        self.matches_tag(owner, &[], declaring_tag)
            .then(|| member.settings().0)
    }

    pub fn owned_empty_tag_fields(&self, owner: &str) -> Option<&BTreeSet<String>> {
        Some(&self.custom.get(owner)?.owned_empty)
    }

    pub fn unset_tag_field(&mut self, owner: &str, key: &str) -> Result<(), String> {
        if self.tag_field_kind(owner, key).is_none()
            || self
                .declared_property_definition(key)
                .is_none_or(|definition| definition.required)
        {
            return Err(format!("{owner}: cannot unset {key}"));
        }
        let tag = self.custom.get_mut(owner).ok_or("expected a project tag")?;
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
            .property_definition(key)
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
            .property_definition(key)
            .ok_or_else(|| format!("unknown property {key}"))?;
        if kind
            .display(&value)
            .and_then(|text| definition.parse(&text))
            .is_none()
        {
            return Err(format!("{owner}: invalid value for {key}"));
        }
        let tag = self.custom.get_mut(owner).ok_or("expected a project tag")?;
        tag.fields
            .insert(key.into(), DeclarationValue::try_from(value)?);
        tag.owned_empty.remove(key);
        Ok(())
    }

    pub(super) fn validate_tag_fields(&self) -> Result<(), String> {
        for (id, tag) in self
            .custom
            .iter()
            .filter(|(_, tag)| !tag.fields.is_empty() || !tag.owned_empty.is_empty())
        {
            let mut owners = BTreeSet::new();
            // The hierarchy is checked first. Missing plugin metadata can defer reachability,
            // but the project already supplies the declaration and its value constraints.
            let complete = self
                .visit_prototypes(std::iter::once(id.as_str()), |owner| {
                    owners.insert(owner);
                })
                .is_ok();
            for key in &tag.owned_empty {
                let Some((owner, _)) = key.rsplit_once('.') else {
                    return Err(format!("{id}: invalid owned-empty key {key:?}"));
                };
                if tag.fields.contains_key(key)
                    || (complete && !owners.contains(owner))
                    || self
                        .project_property_source(key)
                        .is_none_or(|(_, member)| member.property_definition().required)
                {
                    return Err(format!("{id}: cannot mark {key:?} owned-empty"));
                }
            }
            for (key, value) in &tag.fields {
                let Some(((owner, _), (_, member))) =
                    key.rsplit_once('.').zip(self.project_property_source(key))
                else {
                    return Err(format!(
                        "{id}: fields requires a qualified project member, found {key:?}"
                    ));
                };
                if complete && !owners.contains(owner) {
                    return Err(format!(
                        "{id}: property {key:?} is unavailable through this tag's prototypes"
                    ));
                }
                let kind = member.settings().0;
                if kind
                    .display(&value.value())
                    .and_then(|text| member.property_definition().parse(&text))
                    .is_none()
                {
                    return Err(format!(
                        "{id}: field {key:?} must have a permitted {kind:?} value"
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
      score: {value-type: integer, allowed-values: [1, 2]}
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
            defs.custom["ready"].fields["review.score"].value(),
            FieldValue::Integer(2)
        );
        assert_eq!(
            defs.custom["review"].fields["review.score"].value(),
            FieldValue::Integer(1)
        );

        for field in [
            "review.score: '2'",
            "review.score: 3",
            "review.score: [1, 2]",
            "review.unknown: 1",
            "score: 2",
            "unrelated.score: 1",
            "root.name: Read",
            "root.description: text",
            "tag.final: false",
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
