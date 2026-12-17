//! Declarations available to copy to a tag or node.

use std::collections::BTreeMap;

use crate::properties::DeclarationField;

use super::{
    DeclarationValue, MemberDefinition, PROPERTY, PropertyDefinition, TagDefinitions, ValueType,
    builtins,
};

/// A declaration's name on the destination and the independent snapshot its storage supports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyChoice {
    pub name: String,
    pub member: Result<MemberDefinition, String>,
}

impl PropertyChoice {
    /// Include provider declarations in the picker, retaining the reason an unsupported type cannot be copied.
    pub fn from_definition(name: &str, definition: PropertyDefinition) -> Self {
        Self {
            name: name.to_owned(),
            member: stored_definition(definition),
        }
    }
}

fn stored_definition(definition: PropertyDefinition) -> Result<MemberDefinition, String> {
    let kind = definition.value_type.declared().ok_or_else(|| {
        format!(
            "The value type {} cannot be stored on a project property",
            definition.value_type
        )
    })?;
    let allowed_values = definition
        .choices
        .declared()
        .map(|values| {
            values
                .iter()
                .cloned()
                .map(DeclarationValue::try_from)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    Ok(MemberDefinition::Detailed {
        kind: kind.clone(),
        default: definition.default,
        allowed_values,
        required: false,
        inline: definition.inline,
        formula: definition.formula,
        description: definition.description,
        show_when_empty: definition.show_when_empty,
    })
}

impl TagDefinitions {
    /// Collect standalone property tags and the members declared by each owner in the resolved catalog.
    pub fn property_catalog(&self) -> BTreeMap<String, PropertyChoice> {
        let mut choices = BTreeMap::new();
        for owner in self.tag_names() {
            for &(key, _, _) in builtins::properties(owner) {
                if let Some((_, name)) = key.rsplit_once('.')
                    && let Some(definition) = self.declared_property_definition(key)
                {
                    choices.insert(
                        format!("⁘{key}"),
                        PropertyChoice::from_definition(name, definition),
                    );
                }
            }
            for (name, member) in self.declared_members(owner) {
                choices.insert(
                    format!("⁘{owner}.{name}"),
                    PropertyChoice {
                        name: name.clone(),
                        member: self.member_snapshot(owner, name, member),
                    },
                );
            }
        }
        for id in self.project_property_names() {
            choices.insert(
                self.declaration_label(id),
                PropertyChoice {
                    name: id.rsplit('.').next().unwrap_or(id).to_owned(),
                    member: self.project_property_member(id),
                },
            );
        }
        choices
    }

    fn member_snapshot(
        &self,
        owner: &str,
        name: &str,
        source: &MemberDefinition,
    ) -> Result<MemberDefinition, String> {
        let mut member = source.clone();
        if let MemberDefinition::Detailed { required, .. } = &mut member {
            *required = false;
        }
        if let Some(setting) = self
            .extensions
            .get(owner)
            .and_then(|ext| ext.property_overrides.get(name))
        {
            member.set_declaration_field(
                name,
                DeclarationField::PropertyShowWhenEmpty,
                &setting.show_when_empty.to_string(),
            )?;
        }
        Ok(member)
    }

    /// Project tag IDs classified as properties in the tag outline.
    pub fn project_property_names(&self) -> impl Iterator<Item = &str> {
        self.custom
            .keys()
            .map(String::as_str)
            .filter(|id| self.is_project_property(id))
    }

    fn is_project_property(&self, id: &str) -> bool {
        self.custom.contains_key(id) && self.matches_tag(id, &[], PROPERTY)
    }

    /// Take an independent declaration snapshot for a tag or node's Add Property operation.
    pub fn project_property_member(&self, id: &str) -> Result<MemberDefinition, String> {
        if !self.is_project_property(id) {
            return Err(format!("#{id} is not a project property"));
        }
        let value = |key| self.tag_property_value(id, key);
        let value_type = value("system.property.type")
            .ok_or_else(|| format!("#{id} has no system.property.type"))?;
        let kind = ValueType::from_member_type_name(&value_type).ok_or_else(|| {
            format!("The value type {value_type} of #{id} cannot be stored on a project property")
        })?;
        Ok(MemberDefinition::Detailed {
            kind: kind.into(),
            default: None,
            required: false,
            inline: value("system.property.inline").as_deref() == Some("true"),
            formula: self.prototype_formula(id),
            description: self.tag_description(id).map(str::to_owned),
            show_when_empty: Some(self.show_when_empty(id)),
            allowed_values: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Config,
        tags::{FormatTag, PropertyChoices},
        view::FieldValue,
    };

    #[test]
    fn catalog_lists_distinct_owners_and_copies_their_declared_constraints()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut defs = Config::from_yaml(
            "schema: 1
formats: {demo: {}}
tag-definitions:
  issue:
    properties:
      score: {type: {integer: {min: 1, max: 5}}, allowed-values: [4, 2], default: 4, required: true, inline: true, inherit-value: false, description: Risk score}
      target: {type: reference, target-tag: issue}
      shortcode: {type: string, allowed-values: []}
  issue.score: {base: system.property, fields: {system.property.type: Boolean}}
tag-extensions:
  issue: {properties: {category: tag}}
  demo.section: {property-overrides: {title: {show-when-empty: false}}}
",
        )?.tag_definitions;
        let format = FormatTag {
            format_plugin: Some("demo".into()),
            properties: [("title".into(), MemberDefinition::Type(ValueType::String))]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let view = FormatTag {
            view_plugin: Some("review".into()),
            is_node: false,
            properties: [(
                "accepted".into(),
                MemberDefinition::Type(ValueType::Boolean),
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        defs.resolve_formats(
            [
                ("demo.section".into(), format),
                ("review.item".into(), view),
            ]
            .into(),
            Default::default(),
        )?;

        let catalog = defs.property_catalog();
        let standalone = &catalog["#issue.score"];
        assert_eq!(standalone.name, "score");
        assert_eq!(
            standalone
                .member
                .as_ref()
                .map(|member| member.property_definition().kind()),
            Ok(Some(ValueType::Boolean))
        );
        for key in [
            "system.root.name",
            "system.node.content",
            "issue.score",
            "issue.target",
            "issue.category",
            "demo.section.title",
            "review.item.accepted",
        ] {
            let item = &catalog[&format!("⁘{key}")];
            assert_eq!(item.name, key.rsplit('.').next().ok_or("missing name")?);
            let member = item.member.as_ref().map_err(String::as_str)?;
            let wire = serde_json::to_string(member)?;
            let reopened: MemberDefinition = serde_json::from_str(&wire)?;
            let mut metadata = defs
                .declared_property_definition(key)
                .ok_or("missing property")?;
            metadata.required = false;
            assert_eq!(
                Some(reopened.property_definition()),
                Some(metadata),
                "{key}"
            );
        }
        let shortcode = catalog["⁘issue.shortcode"]
            .member
            .as_ref()
            .map_err(String::as_str)?;
        assert!(shortcode.keeps_reference_markers_literal());
        assert_eq!(
            shortcode,
            defs.project_property_source("issue.shortcode")
                .ok_or("missing source")?
                .1
        );
        let score = catalog["⁘issue.score"]
            .member
            .as_ref()
            .map_err(String::as_str)?
            .property_definition();
        assert_eq!(
            defs.property_default("issue.score", &score, |_| Err("unexpected context".into()))?,
            Some(FieldValue::Integer(4))
        );
        assert!(
            !score.required
                && score.inline
                && score.formula == super::super::FormulaSetting::Cleared
        );
        assert!(matches!(score.kind(), Some(ValueType::BoundedInteger(_))));
        assert_eq!(score.description.as_deref(), Some("Risk score"));
        assert_eq!(
            catalog["⁘demo.section.title"]
                .member
                .as_ref()
                .map_err(String::as_str)?
                .property_definition()
                .show_when_empty,
            Some(false)
        );
        for owner in defs.tag_names() {
            for &(key, _, _) in builtins::properties(owner) {
                let member = catalog[&format!("⁘{key}")]
                    .member
                    .as_ref()
                    .map_err(String::as_str)?;
                let reopened: MemberDefinition =
                    serde_json::from_str(&serde_json::to_string(member)?)?;
                let mut metadata = defs
                    .declared_property_definition(key)
                    .ok_or("missing property")?;
                metadata.required = false;
                assert_eq!(
                    Some(reopened.property_definition()),
                    Some(metadata),
                    "{key}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn copied_host_types_store_native_values_without_granting_actions()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::view::FieldValue;
        use serde_json::json;

        let mut properties = serde_json::Map::new();
        let mut fields = serde_json::Map::new();
        let catalog = TagDefinitions::default().property_catalog();
        for (key, value) in [
            ("system.tag.color", json!("#12ABcd")),
            (
                "system.tag.actions",
                json!(["@delete-node", "@set-property system.root.name"]),
            ),
            ("system.node.edit-action", json!("@delete-node")),
            ("system.tag.children", json!(["a.md#Node"])),
            ("system.action.arguments", json!(["child-type"])),
            ("system.property.allowed-values", json!(["1", 1, false])),
            ("system.property.type", json!("Color")),
        ] {
            let choice = &catalog[&format!("⁘{key}")];
            properties.insert(
                choice.name.clone(),
                serde_json::to_value(choice.member.as_ref().map_err(String::as_str)?)?,
            );
            fields.insert(format!("copy.{}", choice.name), value);
        }
        let mut config = json!({"schema":1,"tag-definitions":{"copy":{"properties":properties}}});
        let read = |config: &serde_json::Value| {
            Config::from_yaml(&config.to_string()).map(|conf| conf.tag_definitions)
        };
        let before = read(&config)?;
        let literals = before.fixed_string_fields();
        assert!(literals.contains("copy.actions") && literals.contains("copy.allowed-values"));
        config["tag-definitions"]["copy"]["fields"] = fields.into();
        let reopened = read(&config)?;
        assert_eq!(
            reopened.action_declarations("copy", &[])?,
            before.action_declarations("copy", &[])?
        );
        assert_eq!(
            reopened
                .tag_property_value("copy", "copy.actions")
                .as_deref(),
            Some(r#"["@delete-node","@set-property system.root.name"]"#)
        );
        assert_eq!(
            reopened
                .tag_property_value("copy", "copy.allowed-values")
                .as_deref(),
            Some(r#"["1",1,false]"#)
        );
        assert_eq!(
            reopened.tag_property_value("copy", "copy.color").as_deref(),
            Some("#12ABcd")
        );
        config["tag-definitions"]["copy"]["fields"]["copy.color"] = json!("red");
        assert!(read(&config).is_err());
        for (spelling, draft, value) in [
            ("Dyn", r#""false""#, FieldValue::Text("false".into())),
            ("Dyn", "false", FieldValue::Flag(false)),
            (
                "Property",
                "copy.color",
                FieldValue::Text("copy.color".into()),
            ),
            (
                "NodePath",
                "a.md#Node",
                FieldValue::Text("a.md#Node".into()),
            ),
            (
                "TypeReference",
                "List<Action>",
                FieldValue::Text("List<Action>".into()),
            ),
        ] {
            let mut definition = PropertyDefinition::new(spelling, true);
            definition.choices = PropertyChoices::fixed(vec![value.clone()]);
            let member = PropertyChoice::from_definition("local", definition.clone()).member?;
            let saved = serde_json::to_string(&member)?;
            let reopened: MemberDefinition = serde_json::from_str(&saved)?;
            assert_eq!(reopened.property_definition(), definition);
            assert_eq!(reopened.property_definition().parse(draft), Some(value));
        }
        assert!(ValueType::Dyn.parse("[1]").is_none());
        assert!(
            ValueType::TypeReference
                .parse("unknown-format-type")
                .is_none()
        );
        Ok(())
    }

    #[test]
    fn copied_property_uses_resolved_settings_and_survives_without_its_template()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = Config::from_yaml(
            "schema: 1
tag-definitions:
  template:
    base: system.property
    show-when-empty: false
    fields:
      system.property.type: 'List<Tag>'
      system.property.inline: true
      system.property.inherit-value: false
  team.routes:
    base: template
    description: Routes for the support team
  other: {tags: [template]}
  incomplete: {base: system.property}
  tint: {base: system.property, fields: {system.property.type: Color}}
",
        )?;
        let defs = config.tag_definitions;
        assert_eq!(
            defs.project_property_names().collect::<Vec<_>>(),
            ["incomplete", "other", "team.routes", "template", "tint"]
        );
        assert_eq!(
            defs.property_catalog()["#other"]
                .member
                .as_ref()
                .map_err(String::as_str)?,
            &defs.project_property_member("template")?
        );
        for name in ["system.property", "incomplete", "missing"] {
            assert!(defs.project_property_member(name).is_err(), "{name}");
        }
        assert_eq!(
            defs.project_property_member("tint")?
                .property_definition()
                .kind(),
            Some(ValueType::Color)
        );
        let member = defs.project_property_member("team.routes")?;
        assert!(member.initial_list_value().is_some());
        let metadata = member.property_definition();
        assert_eq!(metadata.kind(), Some(ValueType::TagList));
        assert!(
            !metadata.required
                && metadata.inline
                && metadata.formula == super::super::FormulaSetting::Cleared
        );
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
        assert!(
            !local.required
                && local.inline
                && local.formula == super::super::FormulaSetting::Cleared
        );
        Ok(())
    }
}
