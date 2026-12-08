use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, Index};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::{TagDefinitions, ValueType};
use crate::properties::DeclarationField;

impl std::fmt::Display for ValueType {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.type_name())?;
        let mut settings = self.setting_fields().iter().filter_map(|&setting| {
            self.setting_value(setting)
                .map(|value| (setting.name, value))
        });
        if let Some((name, value)) = settings.next() {
            write!(out, " ({name} {value}")?;
            for (name, value) in settings {
                write!(out, ", {name} {value}")?;
            }
            out.write_str(")")?;
        }
        Ok(())
    }
}

/// A property's configured value type, or a display name supplied by a read-only provider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyType {
    Typed(ValueType),
    Named(String),
}

impl PropertyType {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Typed(kind) => kind.type_name(),
            Self::Named(name) => name,
        }
    }
}

impl From<ValueType> for PropertyType {
    fn from(kind: ValueType) -> Self {
        Self::Typed(kind)
    }
}

impl From<&str> for PropertyType {
    fn from(name: &str) -> Self {
        let kind = match name {
            "List<String>" => Some(ValueType::StringList),
            "List<Boolean>" => Some(ValueType::BooleanList),
            "List<Integer>" => Some(ValueType::IntegerList),
            "List<Number>" => Some(ValueType::NumberList),
            "List<Tag>" => Some(ValueType::TagList),
            "List<Reference>" => Some(ValueType::ReferenceList),
            "String" => Some(ValueType::String),
            "Boolean" => Some(ValueType::Boolean),
            "Number" => Some(ValueType::Number),
            "Integer" => Some(ValueType::Integer),
            "Tag" => Some(ValueType::Tag),
            "Reference" => Some(ValueType::Reference),
            "Property" => Some(ValueType::Property),
            "NodePath" => Some(ValueType::NodePath),
            "TypeReference" => Some(ValueType::TypeReference),
            _ => None,
        };
        kind.map(Self::Typed)
            .unwrap_or_else(|| Self::Named(name.into()))
    }
}

impl From<String> for PropertyType {
    fn from(name: String) -> Self {
        Self::from(name.as_str())
    }
}

impl From<&String> for PropertyType {
    fn from(name: &String) -> Self {
        Self::from(name.as_str())
    }
}

impl std::fmt::Display for PropertyType {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

impl PartialEq<&str> for PropertyType {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

/// Metadata displayed when inspecting a property declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyDefinition {
    pub value_type: PropertyType,
    pub allowed_values: Option<Vec<crate::view::FieldValue>>,
    pub inherit_value: bool,
    pub target_tag: Option<String>,
    pub inline: bool,
    pub required: bool,
    pub show_when_empty: Option<bool>,
    pub description: Option<String>,
}

impl PropertyDefinition {
    /// Read an editor value using the same type and membership checks as an action argument.
    pub fn parse(&self, draft: &str) -> Option<crate::view::FieldValue> {
        if self.required && draft.is_empty() {
            return None;
        }
        let kind = self.kind()?;
        let value = kind.parse_allowed(draft, self.allowed_values.as_deref())?;
        if self.required
            && kind
                .list_items(&value)
                .is_some_and(|items| items.is_empty())
        {
            return None;
        }
        Some(value)
    }

    /// The local value written by the inspector's reset action. Tag and Reference have no selection.
    pub fn reset_value(&self, key: &str) -> Result<Option<&'static str>, String> {
        if self.required {
            return Err(format!("{key} is required"));
        }
        let value = match self.kind().map(ValueType::unconfigured) {
            Some(ValueType::String) => "",
            Some(ValueType::Boolean) if key == "root.show-when-empty" => "true",
            Some(ValueType::Boolean) => "false",
            Some(ValueType::Integer | ValueType::Number) => "0",
            Some(ValueType::Tag | ValueType::Reference) => return Ok(None),
            Some(kind) if kind.item_type().is_some() => "[]",
            _ => return Err(format!("{key} has no editable default")),
        };
        if self.parse(value).is_none() {
            return Err(format!("{key} does not permit its default value {value:?}"));
        }
        Ok(Some(value))
    }

    pub fn kind(&self) -> Option<ValueType> {
        match &self.value_type {
            PropertyType::Typed(kind) => Some(*kind),
            PropertyType::Named(name) if name == "ValueType" => Some(ValueType::TypeReference),
            PropertyType::Named(_) => None,
        }
    }

    pub fn new(value_type: impl Into<PropertyType>, inline: bool) -> Self {
        Self {
            value_type: value_type.into(),
            inline,
            inherit_value: true,
            target_tag: None,
            required: false,
            allowed_values: None,
            show_when_empty: None,
            description: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum MemberDefinition {
    Type(#[serde(with = "member_shorthand")] ValueType),
    Detailed {
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        required: bool,
        #[serde(
            default,
            rename = "allowed-values",
            skip_serializing_if = "Option::is_none"
        )]
        allowed_values: Option<Vec<super::DeclarationValue>>,
        #[serde(
            default = "super::default_true",
            rename = "inherit-value",
            deserialize_with = "super::read_boolean",
            skip_serializing_if = "super::is_true"
        )]
        inherit_value: bool,
        #[serde(
            default,
            rename = "target-tag",
            skip_serializing_if = "Option::is_none"
        )]
        target_tag: Option<String>,
        #[serde(rename = "value-type", alias = "type")]
        kind: ValueType,
        #[serde(default, alias = "visible")]
        inline: bool,
        #[serde(
            default,
            rename = "show-when-empty",
            deserialize_with = "super::visibility_default",
            skip_serializing_if = "Option::is_none"
        )]
        show_when_empty: Option<bool>,
        #[serde(default)]
        description: Option<String>,
    },
}

// A bare member declaration is a type name. Configured types belong under `value-type`.
mod member_shorthand {
    use serde::de::IntoDeserializer;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use super::ValueType;

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<ValueType, D::Error> {
        let name = String::deserialize(input)?;
        ValueType::deserialize(name.into_deserializer())
    }

    pub(super) fn serialize<S: Serializer>(kind: &ValueType, out: S) -> Result<S::Ok, S::Error> {
        if *kind == kind.unconfigured() {
            kind.serialize(out)
        } else {
            std::collections::BTreeMap::from([("value-type", kind)]).serialize(out)
        }
    }
}

impl MemberDefinition {
    /// An empty authored list leaves membership unrestricted. Computed selectors can still have no candidates.
    fn fixed_choices(&self) -> Option<&[super::DeclarationValue]> {
        match self {
            Self::Detailed { allowed_values, .. } => allowed_values
                .as_deref()
                .filter(|values| !values.is_empty()),
            Self::Type(_) => None,
        }
    }

    pub(crate) fn is_fixed_string(&self) -> bool {
        self.settings().0 == ValueType::StringList
            || matches!(
                self,
                Self::Detailed {
                    kind: ValueType::String,
                    allowed_values: Some(_),
                    ..
                }
            )
    }

    pub fn draft(
        kind: ValueType,
        allowed_values: Option<Vec<super::DeclarationValue>>,
        target_tag: Option<String>,
    ) -> Self {
        if kind == kind.unconfigured() && allowed_values.is_none() && target_tag.is_none() {
            return Self::Type(kind);
        }
        Self::detailed(kind, allowed_values, target_tag)
    }

    pub(super) fn detailed(
        kind: ValueType,
        allowed_values: Option<Vec<super::DeclarationValue>>,
        target_tag: Option<String>,
    ) -> Self {
        Self::Detailed {
            kind,
            allowed_values,
            target_tag,
            inherit_value: true,
            required: false,
            inline: false,
            show_when_empty: None,
            description: None,
        }
    }

    pub(super) fn settings(&self) -> (ValueType, bool) {
        match self {
            Self::Type(kind) => (*kind, false),
            Self::Detailed { kind, inline, .. } => (*kind, *inline),
        }
    }

    /// Initial contents of a newly declared list, in authored choice order.
    pub fn initial_list_value(&self) -> Option<crate::view::FieldValue> {
        self.settings().0.item_type()?;
        let items = self.fixed_choices().unwrap_or_default().to_vec();
        if items.is_empty() && matches!(self, Self::Detailed { required: true, .. }) {
            return None;
        }
        Some(super::DeclarationValue::List(items).value())
    }

    pub fn property_definition(&self) -> PropertyDefinition {
        let (kind, inline) = self.settings();
        let mut definition = PropertyDefinition::new(kind, inline);
        if let Self::Detailed {
            description,
            required,
            inherit_value,
            target_tag,
            show_when_empty,
            ..
        } = self
        {
            definition.required = *required;
            definition.inherit_value = *inherit_value;
            definition.target_tag.clone_from(target_tag);
            definition.allowed_values = self
                .fixed_choices()
                .map(|values| values.iter().map(super::DeclarationValue::value).collect());
            definition.description.clone_from(description);
            definition.show_when_empty = *show_when_empty;
        }
        definition
    }
}

impl TagDefinitions {
    fn project_members(&self) -> impl Iterator<Item = (&str, &Members)> {
        self.custom
            .iter()
            .map(|(owner, tag)| (owner.as_str(), &tag.properties))
            .chain(
                self.extensions
                    .iter()
                    .map(|(owner, tag)| (owner.as_str(), &tag.properties)),
            )
    }

    /// Qualified project fields whose fixed String choices keep marker-shaped text literal.
    pub fn fixed_string_fields(&self) -> BTreeSet<String> {
        self.project_members()
            .flat_map(|(owner, members)| {
                members
                    .iter()
                    .filter(|(_, member)| member.is_fixed_string())
                    .map(move |(name, _)| format!("{owner}.{name}"))
            })
            .collect()
    }

    /// Includes declarations shown when inspecting another tag's named child defaults.
    pub fn reference_properties(&self) -> impl Iterator<Item = (String, PropertyDefinition)> {
        self.project_members().flat_map(|(owner, members)| {
            members
                .iter()
                .filter(|(_, member)| member.settings().0.choice_kind() == ValueType::Reference)
                .map(move |(name, member)| {
                    (format!("{owner}.{name}"), member.property_definition())
                })
        })
    }

    /// Whether project declarations, tag fields or child defaults contain authored node references.
    pub fn has_project_references(&self) -> bool {
        self.reference_properties().any(|(_, property)| {
            property
                .allowed_values
                .is_some_and(|values| !values.is_empty())
        }) || self.tag_field_references().next().is_some()
            || self
                .custom
                .values()
                .map(|tag| &tag.child_defaults)
                .chain(self.extensions.values().map(|ext| &ext.child_defaults))
                .flat_map(|defaults| defaults.values())
                .flat_map(|fields| fields.keys())
                .any(|key| {
                    self.project_property_source(key)
                        .is_some_and(|(_, member)| {
                            member.settings().0.choice_kind() == ValueType::Reference
                        })
                })
    }

    /// Tag pickers, filtered references and inheritance through `#node` can reach every enabled format.
    pub fn needs_tag_catalog(&self) -> bool {
        if self
            .extensions
            .get(super::NODE)
            .is_some_and(|node| node.tags.iter().any(super::TagReference::contributes))
        {
            return true;
        }
        self.project_members().any(|(_, members)| {
            members.values().any(|member| {
                matches!(
                    member,
                    MemberDefinition::Detailed {
                        kind: ValueType::Reference | ValueType::ReferenceList,
                        target_tag: Some(_),
                        ..
                    }
                ) || (member.settings().0.choice_kind() == ValueType::Tag
                    && member.fixed_choices().is_none())
            })
        })
    }

    pub(super) fn configured_tag_values(&self) -> impl Iterator<Item = &str> {
        let choices = self.project_members().flat_map(|(_, members)| {
            members.iter().flat_map(|(_, member)| match member {
                MemberDefinition::Detailed {
                    kind: ValueType::Tag | ValueType::TagList,
                    allowed_values: Some(values),
                    ..
                } => values.as_slice(),
                _ => &[],
            })
        });
        let fields = self
            .custom
            .values()
            .map(|tag| &tag.child_defaults)
            .chain(self.extensions.values().map(|tag| &tag.child_defaults))
            .flat_map(|defaults| defaults.values())
            .flat_map(|fields| fields.iter())
            .chain(self.all_tag_fields().flat_map(|(_, tag)| &tag.fields))
            .filter_map(|(key, value)| {
                let kind = self.declared_property_definition(key)?.kind()?;
                if kind == ValueType::Tag
                    && matches!(value, super::DeclarationValue::Text(tag) if tag.is_empty())
                {
                    return None;
                }
                (kind.choice_kind() == ValueType::Tag).then_some(value)
            });
        let literals = choices
            .chain(fields)
            .flat_map(|value| match value {
                super::DeclarationValue::List(items) => items.as_slice(),
                scalar => std::slice::from_ref(scalar),
            })
            .filter_map(|value| match value {
                super::DeclarationValue::Text(tag) => Some(tag.as_str()),
                _ => None,
            });
        literals.chain(self.project_members().flat_map(|(_, members)| {
            members.values().filter_map(|member| match member {
                MemberDefinition::Detailed { target_tag, .. } => target_tag.as_deref(),
                _ => None,
            })
        }))
    }

    /// Locate a qualified declaration in the project configuration. Inherited members keep the declaring tag's key.
    pub fn project_property_source(&self, key: &str) -> Option<(&'static str, &MemberDefinition)> {
        let (owner, name) = key.rsplit_once('.')?;
        if let Some(member) = self
            .custom
            .get(owner)
            .and_then(|tag| tag.properties.get(name))
        {
            return Some(("tag-definitions", member));
        }
        let member = self.extensions.get(owner)?.properties.get(name)?;
        Some(("tag-extensions", member))
    }

    pub(super) fn project_member_mut(&mut self, key: &str) -> Option<&mut MemberDefinition> {
        let (owner, name) = key.rsplit_once('.')?;
        self.custom
            .get_mut(owner)
            .and_then(|tag| tag.properties.0.get_mut(name))
            .or_else(|| self.extensions.get_mut(owner)?.properties.0.get_mut(name))
    }

    /// Update the project declaration in place. Returns false if the key has no project-owned member.
    pub fn set_project_property_inline(&mut self, key: &str, inline: bool) -> bool {
        let Some(member) = self.project_member_mut(key) else {
            return false;
        };
        member
            .set_declaration_field(
                DeclarationField::PropertyInline,
                if inline { "true" } else { "false" },
            )
            .is_ok()
    }
}

/// Member order is part of the schema, including its sync verification signature.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Members(IndexMap<String, MemberDefinition>);

impl Members {
    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut MemberDefinition> {
        self.0.values_mut()
    }

    pub fn insert(&mut self, name: String, member: MemberDefinition) -> Option<MemberDefinition> {
        self.0.insert(name, member)
    }

    pub fn remove(&mut self, name: &str) -> Option<MemberDefinition> {
        self.0.shift_remove(name)
    }

    /// Move an authored key in place while preserving declaration order.
    pub fn rename(&mut self, old: &str, new: &str) -> bool {
        let Some(index) = self.0.get_index_of(old) else {
            return false;
        };
        self.0.replace_index(index, new.into()).is_ok()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Deref for Members {
    type Target = IndexMap<String, MemberDefinition>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Index<&str> for Members {
    type Output = MemberDefinition;
    fn index(&self, name: &str) -> &Self::Output {
        &self.0[name]
    }
}

impl FromIterator<(String, MemberDefinition)> for Members {
    fn from_iter<I: IntoIterator<Item = (String, MemberDefinition)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl PartialEq for Members {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}
impl Eq for Members {}

impl Hash for Members {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.len().hash(state);
        for member in self.iter() {
            member.hash(state);
        }
    }
}
