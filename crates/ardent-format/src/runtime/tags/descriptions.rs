use std::collections::{BTreeMap, BTreeSet};

use ardent_core::tags::{MemberDefinition, PropertyDefinition, ValueType as CoreType};

use super::{
    CALL_FUEL, Declaration, MAX_SOURCE_BYTES, Member, Registry, Runtime, RuntimeError,
    TagNamespace, ValueType, spend,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-tag-descriptions" });
use exports::ardent::format::tag_descriptions::Description;

#[derive(Default)]
pub(super) struct Descriptions {
    required: BTreeSet<(String, String)>,
    tags: BTreeMap<String, String>,
    members: BTreeMap<String, BTreeMap<String, String>>,
}

impl Descriptions {
    pub(super) fn tag(&self, tag: &str) -> Option<String> {
        self.tags.get(tag).cloned()
    }

    pub(super) fn member_definition(&self, tag: &str, member: &Member) -> MemberDefinition {
        let kind = match member.kind {
            ValueType::Text => CoreType::String,
            ValueType::Boolean => CoreType::Boolean,
            ValueType::Integer => CoreType::Integer,
            ValueType::Number => CoreType::Number,
        };
        let description = self
            .members
            .get(tag)
            .and_then(|members| members.get(&member.name))
            .cloned();
        MemberDefinition::Detailed {
            default: None,
            formula: Default::default(),
            kind: kind.into(),
            inline: member.inline,
            required: self
                .required
                .contains(&(tag.to_owned(), member.name.clone())),
            allowed_values: None,
            show_when_empty: None,
            description,
        }
    }

    pub(super) fn properties(
        &self,
        format: &str,
        declarations: &[Declaration],
    ) -> Result<BTreeMap<String, PropertyDefinition>, RuntimeError> {
        let mut definitions = BTreeMap::new();
        let mut budget = MAX_SOURCE_BYTES;
        for decl in declarations {
            for member in &decl.members {
                spend(
                    &mut budget,
                    format.len()
                        + decl.name.len()
                        + member.name.len()
                        + 2
                        + size_of::<PropertyDefinition>(),
                )?;
                let key = format!("{format}.{}.{}", decl.name, member.name);
                let definition = self
                    .member_definition(&decl.name, member)
                    .property_definition();
                definitions.insert(key, definition);
            }
        }
        Ok(definitions)
    }

    fn from_guest(
        entries: Vec<Description>,
        registry: &Registry<'_>,
    ) -> Result<Self, RuntimeError> {
        let mut descriptions = Self::default();
        let mut budget = MAX_SOURCE_BYTES;
        for entry in entries {
            spend(
                &mut budget,
                entry.tag.len()
                    + entry.member.as_ref().map_or(0, String::len)
                    + entry.text.len()
                    + size_of::<Description>(),
            )?;
            let Some(members) = registry.members.get(entry.tag.as_str()) else {
                return Err(RuntimeError::Invalid(
                    "description of an unknown format tag",
                ));
            };
            let old = match entry.member {
                Some(name) if members.contains_key(name.as_str()) => descriptions
                    .members
                    .entry(entry.tag)
                    .or_default()
                    .insert(name, entry.text),
                Some(_) => {
                    return Err(RuntimeError::Invalid(
                        "description of an unknown format member",
                    ));
                }
                None => descriptions.tags.insert(entry.tag, entry.text),
            };
            if old.is_some() {
                return Err(RuntimeError::Invalid("duplicate format description"));
            }
        }
        Ok(descriptions)
    }
}

impl Runtime {
    pub(super) fn descriptions(
        &mut self,
        names: TagNamespace<'_>,
        registry: &Registry<'_>,
    ) -> Result<Descriptions, RuntimeError> {
        let entries = self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/tag-descriptions@0.1.0")
                .is_none()
            {
                return Ok(Vec::new());
            }
            let bindings = SourceTagDescriptions::new(&mut i.store, &i.component)?;
            i.store.set_fuel(CALL_FUEL)?;
            bindings
                .ardent_format_tag_descriptions()
                .call_descriptions(&mut i.store)
        })?;
        let mut descriptions = Descriptions::from_guest(entries, registry)?;
        let required = self.call(|i| match i.creation_drafts()? {
            Some(bindings) => bindings
                .ardent_format_creation_drafts()
                .call_required_properties(&mut i.store),
            None => Ok(Vec::new()),
        })?;
        for key in required {
            let key = names.property(&key)?;
            let Some((tag, member)) = key
                .strip_prefix(names.name)
                .and_then(|s| s.strip_prefix('.'))
                .and_then(|s| s.split_once('.'))
            else {
                return Err(RuntimeError::Invalid("invalid required format property"));
            };
            if !registry
                .members
                .get(tag)
                .is_some_and(|members| members.contains_key(member))
                || !descriptions.required.insert((tag.into(), member.into()))
            {
                return Err(RuntimeError::Invalid(
                    "unknown or duplicate required format property",
                ));
            }
        }
        Ok(descriptions)
    }
}
