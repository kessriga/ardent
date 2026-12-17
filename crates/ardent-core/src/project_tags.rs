//! Project tag drafts shared by outline and hosted-agent clients.
use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};

use crate::actions::DraftProperty;
use crate::properties::EditTarget;
use crate::tags::{RequiredValueError, TAG, TagDefinitions, ValueType};
use crate::view::FieldValue;

/// Successful absence stays distinct from a property with no calculation.
pub type TagResults =
    BTreeMap<String, BTreeMap<String, Result<Option<String>, RequiredValueError>>>;

pub struct TagCatalog {
    pub results: TagResults,
    pub definitions: TagDefinitions,
    pub revision: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TagDraft {
    pub name: String,
    #[serde(default = "default_type", rename = "base")]
    pub type_tag: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

fn default_type() -> String {
    TAG.into()
}

impl TagDraft {
    pub fn new(name: String) -> Self {
        Self {
            name,
            type_tag: default_type(),
            fields: BTreeMap::new(),
        }
    }

    pub fn required_fields(&self, defs: &TagDefinitions) -> io::Result<Vec<DraftProperty>> {
        if !defs.can_create_tag(&self.name) {
            return Err(io::Error::other(format!(
                "Invalid, reserved or already used tag name: {}",
                self.name
            )));
        }
        if !defs.contains_tag(&self.type_tag) {
            return Err(io::Error::other(format!(
                "Unknown tag base: {}",
                self.type_tag
            )));
        }
        let mut fields = Vec::new();
        for key in defs
            .creation_property_keys(&self.type_tag)
            .map_err(io::Error::other)?
        {
            if key == "system.root.name" || key == "system.root.base" {
                continue;
            }
            let Some(def) = defs.property_for(&self.type_tag, &[], &key) else {
                continue;
            };
            if !def.required
                || defs.derived_property(&self.type_tag, &[], &key)
                || defs.custom_formula(&def).is_none()
                    && defs
                        .prototype_value(&self.type_tag, &[], &key)
                        .is_some_and(|v| def.parse(&v).is_some())
            {
                continue;
            }
            let kind = def
                .kind()
                .ok_or_else(|| io::Error::other(format!("Unknown value type for {key}")))?;
            fields.push(DraftProperty {
                owner: ".".into(),
                suggestion: defs.suggestion(&key, &def),
                declaration: key,
                value_type: kind,
                description: def.description,
                allowed_values: def.choices.into_allowed(),
                required: true,
                default_value: None,
                constraint: None,
                stored: true,
            });
        }
        Ok(fields)
    }

    pub fn values(&self, defs: &TagDefinitions) -> io::Result<BTreeMap<String, FieldValue>> {
        let mut values = BTreeMap::new();
        for field in self.required_fields(defs)? {
            let key = field.declaration.as_str();
            let Some(input) = self.fields.get(key) else {
                if defs
                    .property_definition(key)
                    .is_some_and(|def| defs.custom_formula(&def).is_some())
                {
                    continue;
                }
                return Err(io::Error::other(format!("{key} is required")));
            };
            let value = field
                .parse_value(input)
                .ok_or_else(|| io::Error::other(format!("Invalid value for {key}")))?;
            if field.value_type.choice_kind() == ValueType::Tag {
                let items = field
                    .value_type
                    .list_items(&value)
                    .unwrap_or_else(|| vec![value.clone()]);
                if items
                    .iter()
                    .any(|item| !matches!(item, FieldValue::Text(id) if defs.contains_tag(id)))
                {
                    return Err(io::Error::other(format!("Unknown tag for {key}")));
                }
            }
            values.insert(field.declaration, value);
        }
        if values.len() != self.fields.len() {
            return Err(io::Error::other("Unexpected tag creation field"));
        }
        Ok(values)
    }
}

/// All mutations recheck the reviewed state while holding the project lock.
pub trait TagHost {
    fn catalog(&self, active: &dyn Fn() -> bool) -> io::Result<TagCatalog>;
    fn preview_tag(
        &self,
        draft: &TagDraft,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(String, Vec<DraftProperty>)>;
    fn create_tag(
        &self,
        draft: &TagDraft,
        revision: &str,
        assign: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()>;
    fn assign_tag(&self, name: &str, target: &EditTarget) -> io::Result<()>;
    fn tag_revision(&self, name: &str) -> io::Result<String>;
    fn tag_uses(&self, name: &str) -> io::Result<(usize, String)>;
    fn change_tag(&self, name: &str, replacement: Option<&str>, revision: &str) -> io::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ConfigScope;
    use crate::tags::TagSource;

    #[test]
    fn short_names_can_coexist_with_their_system_tags() -> Result<(), Box<dyn std::error::Error>> {
        let short = [
            "root", "node", "tag", "action", "argument", "property", "type",
        ];
        let declarations = short.map(|id| format!("  {id}: {{}}")).join("\n");
        let text = format!("schema: 1\ntag-definitions:\n{declarations}");
        let definitions = ConfigScope::Project.parse(&text)?.tag_definitions;
        for id in short {
            assert_eq!(definitions.tag_source(id), Some(TagSource::Project));
            let system = format!("system.{id}");
            assert_eq!(definitions.tag_source(&system), Some(TagSource::Builtin));
            assert_eq!(
                definitions
                    .inspect_tag(id)
                    .and_then(|tag| tag.type_tag)
                    .as_deref(),
                Some(TAG)
            );
        }
        Ok(())
    }

    #[test]
    fn first_tag_draft_respects_enabled_package_namespaces()
    -> Result<(), Box<dyn std::error::Error>> {
        let text = "schema: 1\nformats: {parser: {}, missing: {}}\nviews: {checklist: {}}\n";
        let namespace = |package: &str| match package {
            "parser" => Some("markdown".into()),
            "checklist" => Some("tasks".into()),
            _ => None,
        };
        let defs = ConfigScope::Project
            .parse_with_namespaces(text, &namespace)?
            .tag_definitions;
        for id in [
            "system.root",
            "system.mine.nested",
            "markdown.new",
            "markdown.nested.new",
            "missing.new",
            "tasks.new",
            "bad..name",
        ] {
            assert!(!defs.can_create_tag(id), "{id}");
            assert!(
                TagDraft::new(id.into()).required_fields(&defs).is_err(),
                "{id}"
            );
            let candidate = format!("{text}tag-definitions: {{{id}: {{}}}}\n");
            assert!(
                ConfigScope::Project
                    .parse_with_namespaces(&candidate, &namespace)
                    .is_err(),
                "{id}"
            );
        }
        for id in ["markdown", "parser.new", "mine.deep.new"] {
            let draft = TagDraft::new(id.into());
            assert!(draft.values(&defs)?.is_empty(), "{id}");
            let candidate = format!("{text}tag-definitions: {{{id}: {{}}}}\n");
            assert!(
                ConfigScope::Project
                    .parse_with_namespaces(&candidate, &namespace)
                    .is_ok(),
                "{id}"
            );
        }
        Ok(())
    }
}
