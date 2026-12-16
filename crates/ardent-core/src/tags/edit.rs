//! Project-owned tag and property settings.

use super::{
    DefaultError, MemberDefinition, TagDefinitions, builtins, extensions::PropertyOverride,
};
use crate::properties::DeclarationField;
use crate::theme::Rgb;

/// Where a declaration edit is written and which values the reader saw before editing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclarationEdit {
    pub section: &'static str,
    pub value: String,
    pub local: Option<String>,
    pub member: Option<Box<MemberDefinition>>,
}

impl TagDefinitions {
    pub fn declared_tags_section(&self, owner: &str) -> Option<&'static str> {
        if self
            .extensions
            .get(owner)
            .is_some_and(|ext| !ext.tags.is_empty())
        {
            Some("tag-extensions")
        } else {
            self.tag_field_section(owner)
        }
    }

    /// Append a prototype in project configuration, preserving structured tag applications.
    pub fn append_declared_tag(&mut self, owner: &str, tag: &str) -> Result<(), String> {
        if !self.contains_tag(owner) || !self.contains_tag(tag) {
            return Err(format!("Unknown tag in #{owner} → #{tag}"));
        }
        if self
            .declared_tag_refs(owner)
            .any(|existing| existing.id() == tag)
        {
            return Err(format!("#{owner} already declares #{tag}"));
        }
        let refs = if self.declared_tags_section(owner) == Some("tag-definitions") {
            &mut self
                .custom
                .get_mut(owner)
                .ok_or("Missing project tag")?
                .tags
        } else {
            &mut self.extensions.entry(owner.to_owned()).or_default().tags
        };
        refs.push(tag.into());
        Ok(())
    }

    /// Resolve a qualified property key or tag ID to the project section that owns this setting.
    pub fn declaration_edit(&self, key: &str, field: DeclarationField) -> Option<DeclarationEdit> {
        use DeclarationField::*;
        let mut snapshot = None;
        let (section, local) = match field {
            PropertyDescription
            | PropertyInline
            | PropertyDefault
            | PropertyRequired
            | PropertyInheritValue
            | ValueTypeSetting { .. } => {
                let (section, member) = self.project_property_source(key)?;
                if let ValueTypeSetting { owner, setting } = field
                    && (owner != member.settings().0.unconfigured()
                        || !member.declared_type().setting_fields().contains(&setting))
                {
                    return None;
                }
                if field == PropertyDefault {
                    snapshot = Some(Box::new(member.clone()));
                }
                (section, member.local_declaration_value(field))
            }
            PropertyShowWhenEmpty => {
                let (section, local) =
                    if let Some((section, member)) = self.project_property_source(key) {
                        (section, member.local_declaration_value(field))
                    } else {
                        let (owner, name) = key.rsplit_once('.')?;
                        if key != "system.node.content" {
                            self.formats.get(owner)?.properties.get(name)?;
                        }
                        let setting = self
                            .extensions
                            .get(owner)
                            .and_then(|e| e.property_overrides.get(name));
                        (
                            "property-overrides",
                            setting.map(|v| v.show_when_empty.to_string()),
                        )
                    };
                let definition = self.property_definition(key)?;
                return Some(DeclarationEdit {
                    member: None,
                    section,
                    value: definition
                        .show_when_empty
                        .unwrap_or_else(|| {
                            self.show_when_empty(self.property_base(definition.kind()))
                        })
                        .to_string(),
                    local,
                });
            }
            TagDescription => ("tag-definitions", self.custom.get(key)?.description.clone()),
            TagColor => (
                "tag-definitions",
                self.custom.get(key)?.color.map(|color| color.to_string()),
            ),
            TagShowWhenEmpty => {
                let (section, local) = self.visibility_destination(key)?;
                return Some(DeclarationEdit {
                    member: None,
                    section,
                    value: self.show_when_empty(key).to_string(),
                    local: local.map(|v| v.to_string()),
                });
            }
        };
        Some(DeclarationEdit {
            member: snapshot,
            section,
            value: local.clone().unwrap_or_default(),
            local,
        })
    }

    fn visibility_destination(&self, key: &str) -> Option<(&'static str, Option<bool>)> {
        let custom = self.custom.get(key);
        if custom.is_none()
            && !self.formats.contains_key(key)
            && builtins::description(key).is_none()
        {
            return None;
        }
        if let Some(value) = self.extensions.get(key).and_then(|tag| tag.show_when_empty) {
            return Some(("tag-extensions", Some(value)));
        }
        if let Some(tag) = custom {
            return Some(("tag-definitions", tag.show_when_empty));
        }
        Some(("tag-extensions", None))
    }

    pub fn clear_property_default(&mut self, key: &str) -> Result<(), DefaultError> {
        self.project_member_mut(key)
            .ok_or_else(|| DefaultError::UnknownProperty(key.into()))?
            .clear_default();
        Ok(())
    }

    pub fn own_empty_description(
        &mut self,
        key: &str,
        field: DeclarationField,
    ) -> Result<(), String> {
        match field {
            DeclarationField::TagDescription => {
                self.custom
                    .get_mut(key)
                    .ok_or("missing custom tag")?
                    .description = Some(String::new());
            }
            DeclarationField::PropertyDescription => {
                self.project_member_mut(key)
                    .ok_or("missing property declaration")?
                    .own_empty_description();
            }
            _ => return Err(format!("{key} has no editable description")),
        }
        Ok(())
    }

    /// Apply one edit to the typed config so the writer can verify its YAML changes.
    pub fn set_declaration_field(
        &mut self,
        section: &str,
        key: &str,
        field: DeclarationField,
        value: &str,
    ) -> Result<(), String> {
        use DeclarationField::*;
        if self
            .declaration_edit(key, field)
            .is_none_or(|edit| edit.section != section)
        {
            return Err(format!(
                "{key}.{} has no project declaration in {section}",
                field.name()
            ));
        }
        match field {
            PropertyShowWhenEmpty if section == "property-overrides" => {
                let (owner, name) = key.rsplit_once('.').ok_or("missing property owner")?;
                if value.is_empty() {
                    if let Some(extension) = self.extensions.get_mut(owner) {
                        extension.property_overrides.remove(name);
                    }
                    return Ok(());
                }
                let show_when_empty = field.parse_boolean(value)?;
                self.extensions
                    .entry(owner.to_owned())
                    .or_default()
                    .property_overrides
                    .insert(name.to_owned(), PropertyOverride { show_when_empty });
            }
            PropertyInline
            | PropertyShowWhenEmpty
            | PropertyDescription
            | PropertyDefault
            | PropertyRequired
            | PropertyInheritValue
            | ValueTypeSetting { .. } => {
                let (_, member) = self
                    .project_property_source(key)
                    .ok_or("missing property declaration")?;
                let mut updated = member.clone();
                updated.set_declaration_field(field, value)?;
                if matches!(
                    field,
                    PropertyDefault | PropertyRequired | ValueTypeSetting { .. }
                ) {
                    let (_, name) = key.rsplit_once('.').ok_or("missing property owner")?;
                    self.validate_member(name, &updated)?;
                }
                *self
                    .project_member_mut(key)
                    .ok_or("missing property declaration")? = updated;
            }
            TagDescription => {
                self.custom
                    .get_mut(key)
                    .ok_or("missing custom tag")?
                    .description = (!value.is_empty()).then(|| value.to_owned());
            }
            TagColor => {
                let color = (!value.is_empty())
                    .then(|| Rgb::try_from(value.to_owned()))
                    .transpose()
                    .map_err(|error| error.to_string())?;
                self.custom.get_mut(key).ok_or("missing custom tag")?.color = color;
            }
            TagShowWhenEmpty => {
                let value = (!value.is_empty())
                    .then(|| field.parse_boolean(value))
                    .transpose()?;
                if section == "tag-definitions" {
                    self.custom
                        .get_mut(key)
                        .ok_or("missing custom tag")?
                        .show_when_empty = value;
                } else {
                    self.extensions
                        .entry(key.to_owned())
                        .or_default()
                        .show_when_empty = value;
                }
            }
        }
        Ok(())
    }
}
