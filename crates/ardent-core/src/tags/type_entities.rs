//! Value type declarations share the tag catalog. A property inherits from the prototype its type names.
use std::collections::BTreeMap;
use std::sync::LazyLock;

use super::{CustomTag, DeclarationValue, FormatTag, PROPERTY, TagDefinitions, ValueType};

pub const TYPE: &str = "system.type";
pub const PROPERTY_BASE: &str = "system.type.property-base";

fn builtin_id(name: &str) -> String {
    format!("system.{}", name.replace('<', "Of").replace('>', ""))
}

pub(super) static BUILTINS: LazyLock<BTreeMap<String, FormatTag>> = LazyLock::new(|| {
    ValueType::TYPE_NAMES
        .iter()
        .map(|name| {
            let id = builtin_id(name);
            let fields = ValueType::from_member_type_name(name)
                .into_iter()
                .flat_map(|kind| kind.value_fields())
                .map(|field| field.name.to_owned())
                .collect();
            (id, FormatTag::value_type(None, fields, &[]))
        })
        .collect()
});

impl FormatTag {
    pub(super) fn is_provider_type(&self) -> bool {
        self.value_plugin.is_some() && self.type_tag.as_deref() == Some(TYPE)
    }

    /// Describe a value provider's type using the same fields as a built-in type.
    pub fn value_type(base: Option<String>, fields: Vec<String>, functions: &[String]) -> Self {
        let texts = |items: Vec<String>| {
            DeclarationValue::List(items.into_iter().map(DeclarationValue::Text).collect())
        };
        let mut tag = Self {
            type_tag: Some(TYPE.into()),
            is_node: false,
            ..Self::default()
        };
        tag.fields.insert(
            "system.type.composite".into(),
            DeclarationValue::Flag(!fields.is_empty()),
        );
        tag.fields
            .insert("system.type.fields".into(), texts(fields));
        tag.fields
            .insert("system.type.functions".into(), texts(functions.to_vec()));
        if let Some(base) = base {
            tag.fields
                .insert(PROPERTY_BASE.into(), DeclarationValue::Text(base));
        }
        tag
    }
}

impl TagDefinitions {
    /// A selector uses the data type's spelling while the catalog uses a qualified tag ID.
    pub fn type_entity(&self, kind: ValueType) -> Option<&str> {
        let name = kind.type_name();
        if matches!(kind, ValueType::Plugin(_)) {
            let (id, tag) = self.formats.get_key_value(name)?;
            return tag.is_provider_type().then_some(id.as_str());
        }
        let id = builtin_id(name);
        BUILTINS.get_key_value(&id).map(|(key, _)| key.as_str())
    }

    pub fn plugin_types(&self) -> impl Iterator<Item = &str> {
        self.formats
            .iter()
            .filter_map(|(id, tag)| tag.is_provider_type().then_some(id.as_str()))
    }

    pub(super) fn custom_base<'a>(&'a self, tag: &'a CustomTag) -> &'a str {
        let base = tag.type_tag.as_str();
        let property_prototype = base == PROPERTY
            || self.formats.get(base).is_some_and(|tag| {
                tag.value_plugin.is_some() && tag.type_tag.as_deref() == Some(PROPERTY)
            });
        // Read the local selector directly. Inherited field lookup traverses this same edge.
        if property_prototype
            && let Some(DeclarationValue::Text(name)) =
                tag.values.fields.get("system.property.type")
        {
            return self.property_base(ValueType::from_member_type_name(name));
        }
        base
    }

    pub fn property_base(&self, kind: Option<ValueType>) -> &str {
        let Some(ValueType::Plugin(id)) = kind else {
            return PROPERTY;
        };
        match self
            .formats
            .get(id.as_str())
            .filter(|tag| tag.is_provider_type())
            .and_then(|tag| tag.fields.get(PROPERTY_BASE))
        {
            Some(DeclarationValue::Text(base)) => base,
            _ => PROPERTY,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

    #[test]
    fn every_builtin_has_a_type_entity() -> Result<(), String> {
        let catalog = TagDefinitions::default();
        for name in ValueType::TYPE_NAMES {
            let kind = ValueType::from_member_type_name(name).ok_or("missing type")?;
            let id = catalog.type_entity(kind).ok_or("missing entity")?;
            assert!(catalog.tag_names().any(|tag| tag == id));
            assert_eq!(catalog.prototype_type(id), Some(TYPE));
            assert_eq!(catalog.property_base(Some(kind)), PROPERTY);
            assert_eq!(
                catalog.tag_property_value(id, PROPERTY_BASE).as_deref(),
                Some(PROPERTY)
            );
            assert_eq!(
                catalog
                    .tag_property_value(id, "system.type.composite")
                    .as_deref(),
                Some(if *name == "Range" { "true" } else { "false" })
            );
        }
        Ok(())
    }

    #[test]
    fn changing_a_member_type_recomputes_its_base_and_keeps_independent_tags()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut ty = FormatTag::value_type(
            Some("calendar.day-property".into()),
            vec!["date".into()],
            &[],
        );
        ty.value_plugin = Some("calendar".into());
        let prototype = FormatTag {
            type_tag: Some(PROPERTY.into()),
            value_plugin: Some("calendar".into()),
            is_node: false,
            show_when_empty: Some(false),
            fields: [(
                "system.property.formula".into(),
                DeclarationValue::Text("this.value".into()),
            )]
            .into(),
            ..Default::default()
        };
        let formats = [
            ("calendar.Day".into(), ty),
            ("calendar.day-property".into(), prototype),
        ];
        for (name, expected) in [
            ("calendar.Day", "calendar.day-property"),
            ("string", PROPERTY),
        ] {
            let yaml = format!(
                "schema: 1
value_plugins: {{calendar: {{}}}}
tag-definitions:
  marked: {{}}
  issue: {{tags: [marked], properties: {{due: {{type: {name}, inline: true}}}}}}
"
            );
            let mut catalog = Config::from_yaml(&yaml)?.tag_definitions;
            catalog.resolve_formats(formats.clone().into(), Default::default())?;
            let member = catalog
                .property_definition("issue.due")
                .ok_or("missing member")?;
            let base = catalog.property_base(member.kind());
            assert_eq!(base, expected);
            assert_eq!(
                catalog.formula(&member),
                Some(if base == PROPERTY {
                    "replace(this)"
                } else {
                    "this.value"
                })
            );
            assert_eq!(catalog.show_when_empty(base), base == PROPERTY);
            assert!(member.inline && catalog.matches_tag("issue", &[], "marked"));
            if name == "calendar.Day" {
                let mut invalid = formats.clone();
                invalid[1].1.fields.insert(
                    "system.property.formula".into(),
                    DeclarationValue::Text("union(this)".into()),
                );
                let error = Config::from_yaml(&yaml)?
                    .tag_definitions
                    .resolve_formats(invalid.into(), Default::default())
                    .expect_err("union inherited by a scalar")
                    .to_string();
                assert!(
                    error.contains("issue.due") && error.contains("union"),
                    "{error}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn reject_obsolete_declaration_keys() {
        for tag in [
            "{type: system.tag}",
            "{properties: {due: {value-type: string}}}",
        ] {
            assert!(
                Config::from_yaml(&format!("schema: 1\ntag-definitions: {{issue: {tag}}}"))
                    .is_err()
            );
        }
    }
}
