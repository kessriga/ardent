//! Project-owned property values supplied by the parent tag to a named child.
mod resolved;
pub use resolved::Defaults;

use std::collections::BTreeMap;

use ardent_model::Child;
use serde::{Deserialize, Serialize};

use super::{AssignmentError, DefaultError, NODE, PrototypeEdges, TagDefinitions, ValueType};
use crate::view::{FieldValue, Fields};

/// The parent declaration responsible for a named child's inherited contribution.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChildDefault {
    pub owner: String,
    /// An empty Tag or Reference selection masks the prototype.
    pub value: Option<FieldValue>,
}

/// Winning defaults for each name, before the child type is known.
#[derive(Default)]
pub(super) struct NamedDefaults(BTreeMap<String, BTreeMap<String, (String, FieldValue)>>);

/// Only applicable contributions, including explicit clears, with their original owners.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(super) struct ChildContributions(BTreeMap<String, ResolvedDefault>);

#[derive(Clone, Debug, PartialEq, Serialize)]
struct ResolvedDefault {
    #[serde(skip)]
    text: String,
    contribution: ChildDefault,
}

impl ChildContributions {
    pub fn get(&self, key: &str) -> Option<&ChildDefault> {
        Some(&self.0.get(key)?.contribution)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        Some(&self.0.get(key)?.text)
    }
}

impl NamedDefaults {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn for_child(
        &self,
        schema: &TagDefinitions,
        name: &str,
        child_type: &str,
        tags: &[String],
    ) -> Option<ChildContributions> {
        let mut values = BTreeMap::new();
        for (key, (owner, value)) in self.0.get(name)? {
            let Ok(Some((kind, _))) = schema.writable_child_property(child_type, tags, key) else {
                continue;
            };
            let Some(text) = kind.display_child_default(value) else {
                continue;
            };
            let cleared = text.is_empty() && matches!(kind, ValueType::Tag | ValueType::Reference);
            let contribution = ChildDefault {
                owner: owner.clone(),
                value: (!cleared).then(|| value.clone()),
            };
            values.insert(key.clone(), ResolvedDefault { text, contribution });
        }
        (!values.is_empty()).then_some(ChildContributions(values))
    }
}

pub(super) type ChildDefaults = BTreeMap<String, BTreeMap<String, DeclarationValue>>;

// Use float bits so a finite numeric setting participates in the tag configuration's cache signature.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(try_from = "FieldValue", into = "FieldValue")]
pub enum DeclarationValue {
    Text(String),
    Integer(i64),
    Unsigned(u64),
    Number(u64),
    Flag(bool),
    List(Vec<DeclarationValue>),
}

impl TryFrom<FieldValue> for DeclarationValue {
    type Error = &'static str;

    fn try_from(value: FieldValue) -> Result<Self, Self::Error> {
        match value {
            FieldValue::Text(v) => Ok(Self::Text(v)),
            FieldValue::Integer(v) => Ok(Self::Integer(v)),
            FieldValue::Unsigned(v) => Ok(Self::Unsigned(v)),
            FieldValue::Number(v) if v.is_finite() => Ok(Self::Number(v.to_bits())),
            FieldValue::Flag(v) => Ok(Self::Flag(v)),
            FieldValue::Texts(v) => Ok(Self::List(v.into_iter().map(Self::Text).collect())),
            FieldValue::Values(v)
                if !v
                    .iter()
                    .any(|item| matches!(item, FieldValue::Texts(_) | FieldValue::Values(_))) =>
            {
                v.into_iter()
                    .map(Self::try_from)
                    .collect::<Result<_, _>>()
                    .map(Self::List)
            }
            _ => Err("expected a scalar or a flat list of finite scalar values"),
        }
    }
}

impl From<DeclarationValue> for FieldValue {
    fn from(value: DeclarationValue) -> Self {
        value.value()
    }
}

impl DeclarationValue {
    pub(crate) fn items(&self) -> &[Self] {
        match self {
            Self::List(items) => items,
            scalar => std::slice::from_ref(scalar),
        }
    }

    pub(crate) fn items_mut(&mut self) -> &mut [Self] {
        match self {
            Self::List(items) => items,
            scalar => std::slice::from_mut(scalar),
        }
    }

    pub(super) fn value(&self) -> FieldValue {
        match self {
            Self::Text(v) => FieldValue::Text(v.clone()),
            Self::Integer(v) => FieldValue::Integer(*v),
            Self::Unsigned(v) => FieldValue::Unsigned(*v),
            Self::Number(v) => FieldValue::Number(f64::from_bits(*v)),
            Self::Flag(v) => FieldValue::Flag(*v),
            Self::List(items) => {
                let texts: Option<Vec<_>> = items
                    .iter()
                    .map(|item| match item {
                        Self::Text(text) => Some(text.clone()),
                        _ => None,
                    })
                    .collect();
                match texts {
                    Some(texts) => FieldValue::Texts(texts),
                    None => FieldValue::Values(items.iter().map(Self::value).collect()),
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChildDefaultField {
    pub key: String,
    pub kind: ValueType,
    /// Effective default, including inherited parent settings and the child type's empty-node visibility.
    pub value: Option<String>,
    /// Value in the selected project's destination, for stale draft detection.
    pub local: Option<String>,
    pub section: &'static str,
}

impl ValueType {
    pub fn display_child_default(self, value: &FieldValue) -> Option<String> {
        if matches!(self, Self::Reference | Self::Tag)
            && matches!(value, FieldValue::Text(s) if s.is_empty())
        {
            return Some(String::new());
        }
        self.display(value)
    }
}

impl TagDefinitions {
    pub fn has_child_defaults(&self) -> bool {
        self.custom
            .values()
            .any(|tag| !tag.child_defaults.is_empty())
            || self
                .extensions
                .values()
                .any(|tag| !tag.child_defaults.is_empty())
    }

    fn child_default_kind(&self, key: &str) -> Option<ValueType> {
        match key {
            "system.root.description" => Some(ValueType::String),
            "system.root.show-when-empty" | "system.tag.final" => Some(ValueType::Boolean),
            _ => self
                .project_property_source(key)
                .map(|(_, m)| m.settings().0),
        }
    }

    pub(super) fn validate_child_defaults(&self) -> Result<(), String> {
        let sections = self
            .custom
            .iter()
            .map(|(id, tag)| (id, &tag.child_defaults))
            .chain(
                self.extensions
                    .iter()
                    .map(|(id, tag)| (id, &tag.child_defaults)),
            );
        for (owner, defaults) in sections.filter(|(_, defaults)| !defaults.is_empty()) {
            // Format child names become available when resolve_formats attaches package metadata.
            let children = self.inspect_tag(owner).map(|meta| meta.children);
            for (child, fields) in defaults {
                if child.trim().is_empty()
                    || children
                        .as_ref()
                        .is_some_and(|names| !names.contains(child))
                {
                    return Err(format!(
                        "{owner}: child-defaults names undeclared child {child:?}"
                    ));
                }
                for (key, value) in fields {
                    let kind = self.child_default_kind(key).ok_or_else(||
                        format!("{owner}: child-defaults for {child:?} names unknown or read-only property {key:?}"))?;
                    let definition = self
                        .declared_property_definition(key)
                        .ok_or("missing child property")?;
                    let no_selection = matches!(kind, ValueType::Tag | ValueType::Reference)
                        && matches!(value, DeclarationValue::Text(s) if s.is_empty());
                    if !no_selection
                        && kind
                            .display(&value.value())
                            .and_then(|text| definition.parse(&text))
                            .is_none()
                    {
                        return Err(format!(
                            "{owner}: {child:?} default {key:?} must be a permitted {}",
                            kind.type_name()
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// All explicitly configured tag values and child defaults that use this declaration.
    pub fn configured_property_values<'a>(
        &'a self,
        key: &'a str,
    ) -> impl Iterator<Item = (&'a str, FieldValue)> {
        let fields = self
            .all_tag_fields()
            .filter_map(move |(id, tag)| Some((id.as_str(), tag.fields.get(key)?.value())));
        let selection = self
            .declared_property_definition(key)
            .and_then(|def| def.kind())
            .is_some_and(|kind| matches!(kind, ValueType::Tag | ValueType::Reference));
        let defaults = self
            .custom
            .iter()
            .map(|(id, tag)| (id, &tag.child_defaults))
            .chain(
                self.extensions
                    .iter()
                    .map(|(id, tag)| (id, &tag.child_defaults)),
            )
            .flat_map(move |(owner, children)| {
                children.values().filter_map(move |values| {
                    let value = values.get(key)?;
                    if selection && matches!(value, DeclarationValue::Text(s) if s.is_empty()) {
                        return None;
                    }
                    Some((owner.as_str(), value.value()))
                })
            });
        fields.chain(defaults)
    }

    fn declared_child_defaults(&self, owner: &str) -> impl Iterator<Item = &ChildDefaults> {
        self.custom
            .get(owner)
            .map(|t| &t.child_defaults)
            .into_iter()
            .chain(self.extensions.get(owner).map(|t| &t.child_defaults))
    }

    fn collect_child_defaults<'a>(
        &'a self,
        owners: impl DoubleEndedIterator<Item = &'a str>,
    ) -> Result<NamedDefaults, AssignmentError> {
        let mut defaults = BTreeMap::<&str, Child<'_, String, DeclarationValue>>::new();
        for route in self.prototype_routes(owners, PrototypeEdges::Required)? {
            for section in self.declared_child_defaults(route.owner) {
                for (child, fields) in section {
                    defaults.entry(child).or_default().contribute(route, fields);
                }
            }
        }
        Ok(NamedDefaults(
            defaults
                .into_iter()
                .map(|(name, child)| {
                    let fields = child
                        .defaults
                        .into_iter()
                        .map(|(key, (owner, value))| {
                            (key.clone(), (owner.to_owned(), value.value()))
                        })
                        .collect();
                    (name.to_owned(), fields)
                })
                .collect(),
        ))
    }

    /// The property defaults for a concrete parent's children, resolved from inherited to local and then in tag assignment order.
    pub fn effective_child_defaults(
        &self,
        parent_type: &str,
        tags: &[String],
    ) -> Result<BTreeMap<String, Fields>, AssignmentError> {
        Ok(self
            .named_defaults(parent_type, tags)?
            .0
            .into_iter()
            .map(|(name, values)| {
                let fields = values
                    .into_iter()
                    .map(|(key, (_, value))| (key, value))
                    .collect();
                (name, fields)
            })
            .collect())
    }

    pub(super) fn named_defaults(
        &self,
        parent_type: &str,
        tags: &[String],
    ) -> Result<NamedDefaults, AssignmentError> {
        let parent = Some(parent_type).filter(|id| self.contains_tag(id));
        self.collect_child_defaults(parent.into_iter().chain(tags.iter().map(String::as_str)))
    }

    /// Check a concrete child's own declarations before applying a parent default to it.
    pub fn writable_child_property(
        &self,
        child_type: &str,
        tags: &[String],
        key: &str,
    ) -> Result<Option<(ValueType, bool)>, AssignmentError> {
        if self.child_default_kind(key).is_none() || self.is_format_member(child_type, key) {
            return Ok(None);
        }
        Ok(self
            .node_members(Some(child_type), tags)?
            .get(key)
            .map(|m| m.settings()))
    }

    /// Type declared for this named child by its parent or contributing tags.
    pub fn declared_child_type<'a>(&'a self, owner: &'a str, child: &str) -> Option<&'a str> {
        let mut type_tag = None;
        self.visit_prototypes(std::iter::once(owner), |id| {
            if self.declared_children(id).any(|name| name == child) {
                let declared = self
                    .formats
                    .get(id)
                    .and_then(|tag| tag.child_types.get(child));
                type_tag = declared.map(String::as_str).or(type_tag).or(Some(NODE));
            }
        })
        .ok()?;
        type_tag
    }

    /// Properties the reader can supply on the named child of a tag. Qualified project members take effect on
    /// matching children that declare them through their type or assigned tags.
    pub fn child_default_fields(&self, owner: &str, child: &str) -> Option<Vec<ChildDefaultField>> {
        let child_type = self.declared_child_type(owner, child)?;
        let custom = self.custom.get(owner);
        let extension = self.extensions.get(owner);
        let values = self
            .effective_child_defaults(owner, &[])
            .ok()?
            .remove(child)
            .unwrap_or_default();
        let mut members = self.node_members(Some(child_type), &[]).ok()?;
        for key in values.keys() {
            if let Some((_, declaration)) = self.project_property_source(key) {
                members.insert(key.clone(), declaration);
            }
        }
        Some(
            members
                .into_iter()
                .map(|(key, member)| {
                    let kind = member.settings().0;
                    let extended = extension
                        .and_then(|t| t.child_defaults.get(child))
                        .and_then(|f| f.get(&key));
                    let (section, local) = if custom.is_none()
                        || extended.is_some()
                        || extension.is_some_and(|t| t.children.iter().any(|n| n == child))
                    {
                        ("tag-extensions", extended)
                    } else {
                        (
                            "tag-definitions",
                            custom
                                .and_then(|t| t.child_defaults.get(child))
                                .and_then(|f| f.get(&key)),
                        )
                    };
                    ChildDefaultField {
                        value: values
                            .get(&key)
                            .and_then(|v| kind.display_child_default(v))
                            .or_else(|| {
                                (key == "system.root.show-when-empty")
                                    .then(|| self.show_when_empty(child_type).to_string())
                            }),
                        local: local.and_then(|v| kind.display_child_default(&v.value())),
                        key,
                        kind,
                        section,
                    }
                })
                .collect(),
        )
    }

    /// Set a typed project default. An empty draft removes a local setting and reveals its inherited value.
    pub fn set_child_default(
        &mut self,
        owner: &str,
        child: &str,
        key: &str,
        draft: &str,
    ) -> Result<Option<FieldValue>, String> {
        let value = if draft.is_empty() {
            None
        } else {
            let value = self
                .property_definition(key)
                .and_then(|definition| definition.parse(draft))
                .ok_or_else(|| format!("{key}: invalid child default"))?;
            Some(DeclarationValue::try_from(value)?)
        };
        let stored = value.as_ref().map(DeclarationValue::value);
        self.write_child_default(owner, child, key, value)?;
        Ok(stored)
    }

    /// Keep a local empty selection or permitted empty String. Otherwise remove the override.
    pub fn unset_child_default(
        &mut self,
        owner: &str,
        child: &str,
        key: &str,
    ) -> Result<Option<FieldValue>, DefaultError> {
        let definition = self
            .property_definition(key)
            .ok_or_else(|| DefaultError::UnknownProperty(key.into()))?;
        let empty = match definition.kind() {
            Some(ValueType::Tag | ValueType::Reference) => true,
            Some(ValueType::String) => definition.parse("").is_some(),
            _ => false,
        };
        let value = empty.then(|| DeclarationValue::Text(String::new()));
        self.write_child_default(owner, child, key, value.clone())
            .map_err(DefaultError::Child)?;
        Ok(value.map(Into::into))
    }

    fn write_child_default(
        &mut self,
        owner: &str,
        child: &str,
        key: &str,
        value: Option<DeclarationValue>,
    ) -> Result<(), String> {
        let field = self
            .child_default_fields(owner, child)
            .and_then(|fields| fields.into_iter().find(|f| f.key == key))
            .ok_or_else(|| {
                format!("{owner}: no writable child default for {child:?} and {key:?}")
            })?;
        if value.is_none() && field.local.is_none() {
            return Ok(());
        }
        let defaults = if field.section == "tag-extensions" {
            &mut self
                .extensions
                .entry(owner.to_owned())
                .or_default()
                .child_defaults
        } else {
            &mut self
                .custom
                .get_mut(owner)
                .ok_or("missing custom tag")?
                .child_defaults
        };
        let fields = defaults.entry(child.to_owned()).or_default();
        if let Some(value) = value {
            fields.insert(key.to_owned(), value);
        } else {
            fields.remove(key);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
