//! Declarations authored on a tag or on one anchored node.
use super::{MemberDefinition, Members, PropertyDefinition, TagDefinitions, ValueType};
use crate::config::valid_property_name;
use crate::view::ViewEntry;

impl TagDefinitions {
    pub fn matches_tag(&self, type_tag: &str, tags: &[String], required: &str) -> bool {
        let type_tag = Some(type_tag).filter(|id| self.contains_tag(id));
        let mut found = false;
        self.visit_prototypes(
            type_tag.into_iter().chain(tags.iter().map(String::as_str)),
            |id| {
                found |= id == required;
            },
        )
        .is_ok()
            && found
    }

    pub fn validate_new_member(&self, name: &str, member: &MemberDefinition) -> Result<(), String> {
        self.validate_member(name, member)?;
        let definition = member.property_definition();
        if let Some(choices) = definition.allowed_values {
            let kind = member.settings().0.choice_kind();
            if kind.distinct_choices(&choices)?.len() != choices.len() {
                return Err(format!("{name}: duplicate allowed value"));
            }
        }
        Ok(())
    }

    /// Check existing declarations without preventing repair of previously saved duplicate choices.
    pub fn validate_member(&self, name: &str, member: &MemberDefinition) -> Result<(), String> {
        if !valid_property_name(name) {
            return Err(format!("invalid property name {name:?}"));
        }
        let definition = member.property_definition();
        if let Some(tag) = &definition.target_tag {
            if member.settings().0.choice_kind() != ValueType::Reference {
                return Err(format!("{name}: target-tag requires a reference property"));
            }
            if !self.contains_tag(tag) {
                return Err(format!("{name}: unknown target tag {tag:?}"));
            }
        }
        let kind = member.settings().0.choice_kind();
        if let Some(values) = &definition.allowed_values {
            for value in values {
                let text = kind.display(value).ok_or_else(|| {
                    format!(
                        "{name}: allowed value {value:?} is outside its {} declaration",
                        kind.type_name()
                    )
                })?;
                if kind == ValueType::Tag && !self.contains_tag(&text) {
                    return Err(format!("{name}: unknown tag {text:?}"));
                }
            }
        }
        Ok(())
    }

    pub fn add_property(
        &mut self,
        owner: &str,
        name: &str,
        member: MemberDefinition,
    ) -> Result<&'static str, String> {
        if !self.contains_tag(owner) {
            return Err(format!("unknown property owner {owner:?}"));
        }
        if self.is_final(owner) {
            return Err(format!(
                "{owner} is final and cannot declare another property"
            ));
        }
        self.validate_new_member(name, &member)?;
        if self
            .declared_property_definition(&format!("{owner}.{name}"))
            .is_some()
        {
            return Err(format!("{owner}: property {name:?} is already declared"));
        }
        // The viewer lists a tag's extension members after its definition members.
        let has_extension_members = self
            .extensions
            .get(owner)
            .is_some_and(|ext| !ext.properties.is_empty());
        let (section, properties) = if let Some(tag) = self.custom.get_mut(owner)
            && !has_extension_members
        {
            ("tag-definitions", &mut tag.properties)
        } else {
            (
                "tag-extensions",
                &mut self
                    .extensions
                    .entry(owner.to_owned())
                    .or_default()
                    .properties,
            )
        };
        properties.insert(name.to_owned(), member);
        Ok(section)
    }

    pub fn entry_property_definition(
        &self,
        entry: &ViewEntry,
        key: &str,
    ) -> Option<PropertyDefinition> {
        self.member_definition(&entry.properties, key)
    }

    pub(super) fn member_definition(
        &self,
        members: &Members,
        key: &str,
    ) -> Option<PropertyDefinition> {
        if let Some(name) = key.strip_prefix("@self.") {
            return Some(self.resolve_member_choices(members.get(name)?.property_definition()));
        }
        self.property_definition(key)
    }
}
