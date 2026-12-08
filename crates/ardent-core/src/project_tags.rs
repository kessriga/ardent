//! Project tag drafts shared by outline and hosted-agent clients.
use std::collections::BTreeMap;
use std::io;

use serde::{Deserialize, Serialize};

use crate::actions::DraftProperty;
use crate::config::valid_property_name;
use crate::properties::EditTarget;
use crate::tags::{TagDefinitions, ValueType};
use crate::view::FieldValue;

pub struct TagCatalog {
    pub definitions: TagDefinitions,
    pub revision: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TagDraft {
    pub name: String,
    #[serde(default = "default_type", rename = "type")]
    pub type_tag: String,
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
}

fn default_type() -> String {
    "tag".into()
}

impl TagDraft {
    pub fn new(name: String) -> Self {
        Self {
            name,
            type_tag: default_type(),
            fields: BTreeMap::new(),
        }
    }

    pub fn valid_name(name: &str) -> bool {
        name.split('.').all(valid_property_name)
    }

    pub fn required_fields(&self, defs: &TagDefinitions) -> io::Result<Vec<DraftProperty>> {
        if !Self::valid_name(&self.name) || defs.contains_tag(&self.name) {
            return Err(io::Error::other(format!(
                "Invalid or already used tag name: {}",
                self.name
            )));
        }
        if !defs.contains_tag(&self.type_tag) {
            return Err(io::Error::other(format!(
                "Unknown tag type: {}",
                self.type_tag
            )));
        }
        let mut fields = Vec::new();
        for key in defs
            .creation_property_keys(&self.type_tag)
            .map_err(io::Error::other)?
        {
            if key == "root.name" || key == "root.type" {
                continue;
            }
            let Some(def) = defs.property_definition(&key) else {
                continue;
            };
            if !def.required
                || defs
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
                declaration: key,
                value_type: kind,
                description: def.description,
                allowed_values: def.allowed_values,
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
            let input = self
                .fields
                .get(key)
                .ok_or_else(|| io::Error::other(format!("{key} is required")))?;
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
    fn create_tag(
        &self,
        draft: &TagDraft,
        revision: &str,
        assign: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()>;
    fn assign_tag(&self, name: &str, target: &EditTarget) -> io::Result<()>;
    fn tag_uses(&self, name: &str) -> io::Result<(usize, String)>;
    fn change_tag(&self, name: &str, replacement: Option<&str>, revision: &str) -> io::Result<()>;
}
