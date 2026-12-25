//! Project tag drafts shared by outline and hosted-agent clients.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use serde::{Deserialize, Serialize};

use crate::actions::DraftProperty;
use crate::properties::{DeclarationField, EditTarget};
use crate::tags::{ResolvedProperty, Rule, TAG, TagDefinitions};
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

    pub fn check_identity(&self, defs: &TagDefinitions) -> io::Result<()> {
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
        Ok(())
    }

    /// Parse each explicit contribution once, then check its owner against the proposed tags.
    pub fn resolve(&self, defs: &TagDefinitions) -> io::Result<TagInputs<'_>> {
        self.check_identity(defs)?;
        let mut fields = Vec::with_capacity(self.fields.len());
        let mut tags = Vec::new();
        for (key, text) in &self.fields {
            let def = defs
                .property_definition(key)
                .ok_or_else(|| io::Error::other(format!("Unknown property {key}")))?;
            let field = DraftProperty::stored_binding(key, def).map_err(io::Error::other)?;
            let value = field
                .parse_value(text)
                .ok_or_else(|| io::Error::other(format!("Invalid value for {key}")))?;
            if key == "system.root.tags" {
                let FieldValue::Texts(ids) = &value else {
                    return Err(io::Error::other("Invalid value for system.root.tags"));
                };
                tags.clone_from(ids);
            }
            fields.push((field, value));
        }
        if !fields.is_empty() {
            let proposed = defs.with_draft_tag(&self.name, &self.type_tag, tags);
            let keys = proposed
                .creation_property_keys(&self.name)
                .map_err(io::Error::other)?
                .into_iter()
                .collect::<BTreeSet<_>>();
            for (field, _) in &fields {
                let key = &field.declaration;
                if !keys.contains(key)
                    || proposed.derived_property(&self.name, &[], key)
                    || declaration_key(key).is_none()
                        && proposed.tag_field_kind(&self.name, key).is_none()
                {
                    return Err(io::Error::other(format!(
                        "Unexpected tag creation field {key}"
                    )));
                }
            }
        }
        Ok(TagInputs {
            name: &self.name,
            base: &self.type_tag,
            fields,
        })
    }
}

pub struct TagInputs<'a> {
    name: &'a str,
    base: &'a str,
    fields: Vec<(DraftProperty, FieldValue)>,
}

impl<'a> TagInputs<'a> {
    pub fn name(&self) -> &'a str {
        self.name
    }

    pub fn fields(&self) -> &[(DraftProperty, FieldValue)] {
        &self.fields
    }

    /// Encode the same contributions that the host checked.
    pub fn into_declaration(self) -> io::Result<serde_json::Value> {
        let mut entry = serde_json::json!({"base": self.base});
        for (field, value) in self.fields {
            let key = field.declaration;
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

/// A draft and the host's approval of its exact proposed write travel together.
#[derive(Debug)]
pub struct TagReview {
    draft: TagDraft,
    catalog_revision: String,
    digest: String,
}

impl TagReview {
    pub fn new(draft: TagDraft, catalog_revision: String, digest: String) -> Self {
        Self {
            draft,
            catalog_revision,
            digest,
        }
    }

    pub fn draft(&self) -> &TagDraft {
        &self.draft
    }

    pub fn catalog_revision(&self) -> &str {
        &self.catalog_revision
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
}

/// All mutations recheck the reviewed state while holding the project lock.
pub trait TagHost {
    fn catalog(&self, active: &dyn Fn() -> bool) -> io::Result<TagCatalog>;
    fn preview_tag(&self, draft: &TagDraft, active: &dyn Fn() -> bool) -> io::Result<TagReview>;
    fn create_tag(
        &self,
        review: &TagReview,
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
            "self",
            "system.root",
            "system.mine.nested",
            "markdown.new",
            "markdown.nested.new",
            "missing.new",
            "tasks.new",
            "bad..name",
        ] {
            assert!(!defs.can_create_tag(id), "{id}");
            assert!(TagDraft::new(id.into()).resolve(&defs).is_err(), "{id}");
            let candidate = format!("{text}tag-definitions: {{{id}: {{}}}}\n");
            assert!(
                ConfigScope::Project
                    .parse_with_namespaces(&candidate, &namespace)
                    .is_err(),
                "{id}"
            );
        }
        for id in [
            "self.review",
            "selfish",
            "markdown",
            "parser.new",
            "mine.deep.new",
        ] {
            let draft = TagDraft::new(id.into());
            assert!(draft.resolve(&defs)?.fields().is_empty(), "{id}");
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
