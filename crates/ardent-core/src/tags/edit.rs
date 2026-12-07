//! Project-owned tag and property presentation settings.

use super::{MemberDefinition, TagDefinitions, builtins, extensions::PropertyOverride};
use crate::properties::DeclarationField;
use crate::theme::Rgb;

/// Where a declaration edit is written and which values the reader saw before editing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclarationEdit {
    pub section: &'static str,
    pub value: String,
    pub local: Option<String>,
}

impl TagDefinitions {
    /// Resolve a qualified property key or tag ID to the project section that owns this setting.
    pub fn declaration_edit(&self, key: &str, field: DeclarationField) -> Option<DeclarationEdit> {
        use DeclarationField::*;
        let (section, local) = match field {
            PropertyDescription | PropertyInline => {
                let (section, member) = self.project_property_source(key)?;
                let definition = member.property_definition();
                let local = if field == PropertyDescription {
                    definition.description
                } else {
                    Some(definition.inline.to_string())
                };
                (section, local)
            }
            PropertyShowWhenEmpty => {
                let (section, local) =
                    if let Some((section, member)) = self.project_property_source(key) {
                        (section, member.property_definition().show_when_empty)
                    } else {
                        let (owner, name) = key.rsplit_once('.')?;
                        if key != "node.content" {
                            self.formats.get(owner)?.properties.get(name)?;
                        }
                        let setting = self
                            .extensions
                            .get(owner)
                            .and_then(|e| e.property_overrides.get(name));
                        ("property-overrides", setting.map(|v| v.show_when_empty))
                    };
                return Some(DeclarationEdit {
                    section,
                    value: self
                        .property_definition(key)?
                        .show_when_empty
                        .unwrap_or_else(|| self.show_when_empty("property"))
                        .to_string(),
                    local: local.map(|v| v.to_string()),
                });
            }
            TagDescription => ("tag-definitions", self.custom.get(key)?.description.clone()),
            TagColor => (
                "tag-definitions",
                Some(self.custom.get(key)?.color.to_string()),
            ),
            TagShowWhenEmpty => {
                let (section, local) = self.visibility_destination(key)?;
                return Some(DeclarationEdit {
                    section,
                    value: self.show_when_empty(key).to_string(),
                    local: local.map(|v| v.to_string()),
                });
            }
        };
        Some(DeclarationEdit {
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
        let boolean = || {
            value
                .parse::<bool>()
                .map_err(|_| format!("{}: expected true or false", field.name()))
        };
        let description = || (!value.is_empty()).then(|| value.to_owned());
        match field {
            PropertyInline => {
                self.set_project_property_inline(key, boolean()?);
            }
            PropertyShowWhenEmpty => {
                let value = boolean()?;
                if section == "property-overrides" {
                    let (owner, name) = key.rsplit_once('.').ok_or("missing property owner")?;
                    self.extensions
                        .entry(owner.to_owned())
                        .or_default()
                        .property_overrides
                        .insert(
                            name.to_owned(),
                            PropertyOverride {
                                show_when_empty: value,
                            },
                        );
                    return Ok(());
                }
                let value = Some(value);
                let member = self
                    .project_member_mut(key)
                    .ok_or("missing property declaration")?;
                match member {
                    MemberDefinition::Detailed {
                        show_when_empty, ..
                    } => *show_when_empty = value,
                    MemberDefinition::Type(kind) => {
                        *member = MemberDefinition::Detailed {
                            inherit_value: true,
                            target_tag: None,
                            kind: *kind,
                            inline: false,
                            required: false,
                            allowed_values: None,
                            show_when_empty: value,
                            description: None,
                        }
                    }
                }
            }
            PropertyDescription => {
                let member = self
                    .project_member_mut(key)
                    .ok_or("missing property declaration")?;
                match member {
                    MemberDefinition::Detailed {
                        description: old, ..
                    } => *old = description(),
                    MemberDefinition::Type(kind) if !value.is_empty() => {
                        *member = MemberDefinition::Detailed {
                            inherit_value: true,
                            target_tag: None,
                            kind: *kind,
                            inline: false,
                            required: false,
                            allowed_values: None,
                            show_when_empty: None,
                            description: description(),
                        };
                    }
                    MemberDefinition::Type(_) => {}
                }
            }
            TagDescription => {
                self.custom
                    .get_mut(key)
                    .ok_or("missing custom tag")?
                    .description = description();
            }
            TagColor => {
                let color = Rgb::try_from(value.to_owned()).map_err(|error| error.to_string())?;
                self.custom.get_mut(key).ok_or("missing custom tag")?.color = color;
            }
            TagShowWhenEmpty => {
                let value = Some(boolean()?);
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
