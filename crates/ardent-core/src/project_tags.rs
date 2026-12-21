//! Project tag drafts shared by outline and hosted-agent clients.
use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};

use crate::actions::DraftProperty;
use crate::properties::{DeclarationField, EditTarget};
use crate::tags::{ResolvedProperty, Rule, TAG, TagDefinitions, ValueType};
use crate::view::FieldValue;

/// Successful absence stays distinct from a property with no calculation.
pub type TagResults = BTreeMap<String, BTreeMap<String, ResolvedProperty>>;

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

fn declaration_key(property: &str) -> Option<&'static str> {
    match property {
        "system.root.description" => Some(DeclarationField::TagDescription.name()),
        "system.tag.color" => Some(DeclarationField::TagColor.name()),
        "system.root.tags" => Some("tags"),
        "system.tag.children" => Some("children"),
        "system.tag.invariants" => Some("invariants"),
        _ => None,
    }
}

impl TagDraft {
    pub fn new(name: String) -> Self {
        Self {
            name,
            type_tag: default_type(),
            fields: BTreeMap::new(),
        }
    }

    /// Include answered inputs for validation even if a later tag choice supplies a default.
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
        let tags = match self.fields.get("system.root.tags") {
            Some(text) => {
                let Some(FieldValue::Texts(tags)) = ValueType::TagList.parse(text) else {
                    return Err(io::Error::other("Invalid value for system.root.tags"));
                };
                tags
            }
            None => Vec::new(),
        };
        let proposed = defs.with_draft_tag(&self.name, &self.type_tag, tags);
        let mut fields = Vec::new();
        for key in proposed
            .requirements(&self.name, &[])
            .map_err(io::Error::other)?
            .into_keys()
        {
            let def = defs
                .property_definition(&key)
                .ok_or_else(|| io::Error::other(format!("Unknown property {key}")))?;
            if proposed.derived_property(&self.name, &[], &key)
                || declaration_key(&key).is_none()
                    && proposed.tag_field_kind(&self.name, &key).is_none()
                || !self.fields.contains_key(&key)
                    && proposed.custom_formula(&def).is_none()
                    && proposed
                        .resolve_tag_property(&TagResults::new(), &self.name, &key)
                        .required()
                        .is_ok()
            {
                continue;
            }
            let suggestion = defs.suggestion(&key, &def);
            let mut field = DraftProperty::required_stored(&key, def).map_err(io::Error::other)?;
            field.suggestion = suggestion.filter(|value| field.parse_value(value).is_some());
            fields.push(field);
        }
        Ok(fields)
    }

    pub fn values(&self, defs: &TagDefinitions) -> io::Result<BTreeMap<String, FieldValue>> {
        let fields = self.required_fields(defs)?;
        for field in &fields {
            let key = field.declaration.as_str();
            if !self.fields.contains_key(key)
                && defs
                    .property_definition(key)
                    .is_none_or(|def| defs.custom_formula(&def).is_none())
            {
                return Err(io::Error::other(format!("{key} is required")));
            }
        }
        self.supplied_values(defs, fields)
    }

    fn supplied_values(
        &self,
        defs: &TagDefinitions,
        fields: Vec<DraftProperty>,
    ) -> io::Result<BTreeMap<String, FieldValue>> {
        let mut values = BTreeMap::new();
        for field in fields {
            let key = field.declaration.as_str();
            let Some(input) = self.fields.get(key) else {
                continue;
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

    /// Encode supplied fields for evaluation. The caller must check outstanding requirements before saving.
    pub fn proposed_declaration(&self, defs: &TagDefinitions) -> io::Result<serde_json::Value> {
        let mut entry = serde_json::json!({"base": self.type_tag});
        for (key, value) in self.supplied_values(defs, self.required_fields(defs)?)? {
            match declaration_key(&key) {
                Some("invariants") => {
                    let FieldValue::Texts(items) = value else {
                        return Err(io::Error::other("Expected a list of invariants"));
                    };
                    let rules = items
                        .iter()
                        .map(|item| serde_json::from_str::<Rule>(item))
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| io::Error::other(format!("{key}: {e}")))?;
                    entry["invariants"] = serde_json::to_value(rules)?;
                }
                Some(name) => entry[name] = serde_json::to_value(value)?,
                None => entry["fields"][key] = serde_json::to_value(value)?,
            }
        }
        Ok(entry)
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
