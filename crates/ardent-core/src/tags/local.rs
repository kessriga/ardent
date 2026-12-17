//! Declarations authored on a tag or on one anchored node.
use super::{
    DeclarationError, MemberDefinition, Members, PropertyDefinition, TagDefinitions, ValueType,
};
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

    pub fn validate_new_member(
        &self,
        name: &str,
        member: &MemberDefinition,
    ) -> Result<(), DeclarationError> {
        self.validate_member(name, member)?;
        let definition = member.property_definition();
        if let Some(choices) = definition.choices.allowed() {
            let kind = member.settings().0.choice_kind();
            if kind.distinct_choices(choices)?.len() != choices.len() {
                return Err(format!("{name}: duplicate allowed value").into());
            }
        }
        Ok(())
    }

    /// Check existing declarations without preventing repair of previously saved duplicate choices.
    pub fn validate_member(
        &self,
        name: &str,
        member: &MemberDefinition,
    ) -> Result<(), DeclarationError> {
        if !valid_property_name(name) {
            return Err(format!("invalid property name {name:?}").into());
        }
        self.validate_member_settings(name, member)
    }

    pub(super) fn validate_member_settings(
        &self,
        key: &str,
        member: &MemberDefinition,
    ) -> Result<(), DeclarationError> {
        let definition = member.property_definition();
        definition.validate_formula(key, self.formula(&definition))?;
        if let Some(tag) = definition.value_type.target_tag()
            && !self.contains_tag(tag)
        {
            return Err(format!("{key}: unknown target tag {tag:?}").into());
        }
        if definition.default.is_some() {
            self.resolve_member_choices(definition.clone())
                .validate_declared_default(key)?;
        }
        let kind = member.settings().0.choice_kind();
        if let Some(values) = definition.choices.allowed() {
            for value in values {
                let text = kind.display(value).ok_or_else(|| {
                    format!(
                        "{key}: allowed value {value:?} is outside its {} declaration",
                        kind.type_name()
                    )
                })?;
                if kind == ValueType::Tag && !self.contains_tag(&text) {
                    return Err(format!("{key}: unknown tag {text:?}").into());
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
    ) -> Result<&'static str, DeclarationError> {
        if !self.contains_tag(owner) {
            return Err(format!("unknown property owner {owner:?}").into());
        }
        if self.is_final(owner) {
            return Err(format!("{owner} is final and cannot declare another property").into());
        }
        self.validate_new_member(name, &member)?;
        if self
            .declared_property_definition(&format!("{owner}.{name}"))
            .is_some()
        {
            return Err(format!("{owner}: property {name:?} is already declared").into());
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
        let mut definition = self.member_definition(&entry.properties, key)?;
        definition.required |= entry.requires.iter().any(|k| k == key);
        Some(definition)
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
