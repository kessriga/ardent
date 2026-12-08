//! Copy a project tag of type `#property` into an owner's ordinary member declaration.

use super::{MemberDefinition, PROPERTY, TagDefinitions, ValueType};

impl TagDefinitions {
    /// Project tag IDs whose type is `#property`, directly or through another project tag.
    pub fn project_property_names(&self) -> impl Iterator<Item = &str> {
        self.custom
            .keys()
            .map(String::as_str)
            .filter(|id| self.is_project_property(id))
    }

    fn is_project_property(&self, id: &str) -> bool {
        std::iter::successors(self.custom.get(id), |tag| self.custom.get(&tag.type_tag))
            .any(|tag| tag.type_tag == PROPERTY)
    }

    /// Take an independent declaration snapshot for a tag or node's Add Property operation.
    pub fn project_property_member(&self, id: &str) -> Result<MemberDefinition, String> {
        if !self.is_project_property(id) {
            return Err(format!("#{id} is not a project property"));
        }
        let value = |key| self.tag_property_value(id, key);
        let value_type = value("property.value-type")
            .ok_or_else(|| format!("#{id} has no property.value-type"))?;
        let kind = ValueType::from_member_type_name(&value_type).ok_or_else(|| {
            format!("The value type {value_type} of #{id} cannot be stored on a project property")
        })?;
        Ok(MemberDefinition::Detailed {
            kind,
            required: value("property.required").as_deref() == Some("true"),
            inline: value("property.inline").as_deref() == Some("true"),
            inherit_value: value("property.inherit-value").as_deref() != Some("false"),
            description: self.tag_description(id).map(str::to_owned),
            show_when_empty: Some(self.show_when_empty(id)),
            allowed_values: None,
            target_tag: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn copied_property_uses_resolved_settings_and_survives_without_its_template()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = Config::from_yaml(
            "schema: 1
tag-definitions:
  template:
    type: property
    show-when-empty: false
    fields:
      property.value-type: 'List<Tag>'
      property.inline: true
      property.required: true
      property.inherit-value: false
  team.routes:
    type: template
    description: Routes for the support team
  other: {tags: [property]}
  incomplete: {type: property}
  unsupported: {type: property, fields: {property.value-type: Color}}
",
        )?;
        let defs = config.tag_definitions;
        assert_eq!(
            defs.project_property_names().collect::<Vec<_>>(),
            ["incomplete", "team.routes", "template", "unsupported"]
        );
        for name in ["other", "property", "incomplete", "unsupported", "missing"] {
            assert!(defs.project_property_member(name).is_err(), "{name}");
        }
        let member = defs.project_property_member("team.routes")?;
        assert!(member.initial_list_value().is_none());
        let metadata = member.property_definition();
        assert_eq!(metadata.kind(), Some(ValueType::TagList));
        assert!(metadata.required && metadata.inline && !metadata.inherit_value);
        assert_eq!(metadata.show_when_empty, Some(false));
        assert_eq!(
            metadata.description.as_deref(),
            Some("Routes for the support team")
        );

        let saved = serde_json::to_string(&member)?;
        let reopened = Config::from_yaml(&format!(
            "schema: 1\ntag-definitions:\n  ticket:\n    properties:\n      routes: {saved}\n"
        ))?;
        let (_, copied) = reopened
            .tag_definitions
            .project_property_source("ticket.routes")
            .ok_or("missing copied property")?;
        assert_eq!(copied, &member);
        let view = crate::view::ViewFile::from_yaml(&format!(
            "schema: 1\nentries:\n  - anchor: {{path: notes.md, fingerprint: '0000000000000000', status: confirmed}}\n    properties: {{routes: {saved}}}\n    fields: {{}}\n"
        ))?;
        let local = reopened
            .tag_definitions
            .entry_property_definition(&view.entries[0], "@self.routes")
            .ok_or("missing local copy")?;
        assert_eq!(local.kind(), metadata.kind());
        assert!(local.required && local.inline && !local.inherit_value);
        Ok(())
    }
}
