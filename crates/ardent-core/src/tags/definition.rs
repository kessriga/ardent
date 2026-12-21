use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::ops::{Deref, Index};

use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize};

use crate::actions::ActionParameter;

use super::FormulaSetting;
use super::{
    DeclarationError, DeclarationValue, DeclaredType, DefaultError, PropertyType, TagDefinitions,
    ValueType,
};
use crate::properties::DeclarationField;
use crate::view::{FieldValue, Reference};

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

/// Keep the authored restriction intact when an editor resolves the choices available now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PropertyChoices {
    declared: Option<Vec<FieldValue>>,
    resolved: Option<Vec<FieldValue>>,
}

impl PropertyChoices {
    pub fn fixed(values: Vec<FieldValue>) -> Self {
        Self {
            declared: Some(values),
            resolved: None,
        }
    }

    pub fn resolve(&mut self, available: Vec<FieldValue>) {
        self.resolved = Some(available);
    }

    pub(super) fn declared(&self) -> Option<&[FieldValue]> {
        self.declared.as_deref()
    }

    /// An empty declaration leaves the type unrestricted. An empty picker permits no values.
    pub fn allowed(&self) -> Option<&[FieldValue]> {
        self.resolved
            .as_deref()
            .or_else(|| self.declared().filter(|values| !values.is_empty()))
    }

    pub fn into_allowed(self) -> Option<Vec<FieldValue>> {
        self.resolved
            .or_else(|| self.declared.filter(|values| !values.is_empty()))
    }
}

/// Metadata displayed when inspecting a property declaration.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyDefinition {
    pub value_type: PropertyType,
    pub choices: PropertyChoices,
    pub default: Option<DeclarationValue>,
    pub formula: FormulaSetting,
    pub inline: bool,
    pub required: bool,
    pub show_when_empty: Option<bool>,
    pub description: Option<String>,
}

impl PropertyDefinition {
    /// Check typed values against the catalog without building the editor's list of available tags.
    pub fn permits(&self, catalog: &TagDefinitions, value: &FieldValue) -> bool {
        let Some(kind) = self.kind() else {
            return false;
        };
        if kind.choice_kind() != ValueType::Tag {
            return kind.permits(value, self.choices.allowed());
        }
        let permitted = |item: &FieldValue| {
            matches!(item, FieldValue::Text(tag) if catalog.contains_tag(tag))
                && self
                    .choices
                    .declared()
                    .is_none_or(|fixed| fixed.is_empty() || fixed.contains(item))
        };
        if kind == ValueType::Tag {
            return permitted(value);
        }
        kind.list_items(value)
            .is_some_and(|items| items.iter().all(permitted))
    }

    /// Resolve available tags once for a declaration bound to this catalog revision.
    pub fn bind_tag_choices(&mut self, catalog: &TagDefinitions) {
        if self.choices.resolved.is_none()
            && self.kind().map(ValueType::choice_kind) == Some(ValueType::Tag)
        {
            *self = catalog.resolve_member_choices(self.clone());
        }
    }

    /// Read an editor value using the same type and membership checks as an action argument.
    pub fn parse(&self, draft: &str) -> Option<crate::view::FieldValue> {
        let kind = self.kind()?;
        if self.required && draft.is_empty() && !matches!(kind, ValueType::Plugin(_)) {
            return None;
        }
        let value = kind.parse_allowed(draft, self.choices.allowed())?;
        if self.required
            && kind
                .list_items(&value)
                .is_some_and(|items| items.is_empty())
        {
            return None;
        }
        Some(value)
    }

    pub fn kind(&self) -> Option<ValueType> {
        self.value_type.declared().map(DeclaredType::kind)
    }

    /// Whether marker-shaped text in this property's value is literal data.
    pub fn keeps_reference_markers_literal(&self) -> bool {
        self.kind()
            .is_some_and(|kind| literal_reference_markers(kind, self.choices.declared().is_some()))
    }

    pub fn new(value_type: impl Into<PropertyType>, inline: bool) -> Self {
        Self {
            value_type: value_type.into(),
            inline,
            formula: Default::default(),
            required: false,
            choices: PropertyChoices::default(),
            default: None,
            show_when_empty: None,
            description: None,
        }
    }
}

fn literal_reference_markers(kind: ValueType, has_fixed_options: bool) -> bool {
    kind == ValueType::StringList
        || matches!(
            kind.choice_kind(),
            ValueType::Dyn
                | ValueType::Value
                | ValueType::Command
                | ValueType::Operation
                | ValueType::Formula
                | ValueType::Action
                | ValueType::Rule
                | ValueType::Argument
                | ValueType::Node
                | ValueType::NodePath
                | ValueType::Property
                | ValueType::Color
                | ValueType::Range
                | ValueType::Plugin(_)
                | ValueType::TypeReference
        )
        || (kind == ValueType::String && has_fixed_options)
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
            default,
            deserialize_with = "read_default",
            skip_serializing_if = "Option::is_none"
        )]
        default: Option<DeclarationValue>,
        #[serde(flatten)]
        formula: FormulaSetting,
        #[serde(flatten, with = "super::property_type::member_fields")]
        kind: DeclaredType,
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

fn read_default<'de, D: Deserializer<'de>>(input: D) -> Result<Option<DeclarationValue>, D::Error> {
    DeclarationValue::deserialize(input).map(Some)
}

// A bare member declaration is a type name. Configured types belong under `type`.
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
            std::collections::BTreeMap::from([("type", kind)]).serialize(out)
        }
    }
}

impl MemberDefinition {
    pub fn explicit_default(&self) -> Option<&DeclarationValue> {
        match self {
            Self::Detailed { default, .. } => default.as_ref(),
            Self::Type(_) => None,
        }
    }

    pub fn default_references(&self) -> impl Iterator<Item = &str> {
        self.explicit_default()
            .filter(|_| self.settings().0.choice_kind() == ValueType::Reference)
            .into_iter()
            .flat_map(DeclarationValue::items)
            .filter_map(|item| match item {
                DeclarationValue::Text(marker) => Reference::path_in_text(marker),
                _ => None,
            })
    }

    /// An empty authored list leaves membership unrestricted. Computed selectors can still have no candidates.
    fn fixed_choices(&self) -> Option<&[super::DeclarationValue]> {
        match self {
            Self::Detailed { allowed_values, .. } => allowed_values
                .as_deref()
                .filter(|values| !values.is_empty()),
            Self::Type(_) => None,
        }
    }

    pub(crate) fn keeps_reference_markers_literal(&self) -> bool {
        literal_reference_markers(
            self.settings().0,
            matches!(
                self,
                Self::Detailed {
                    allowed_values: Some(_),
                    ..
                }
            ),
        )
    }

    pub fn required_argument(kind: ValueType) -> Self {
        let mut member = Self::detailed(kind.into(), None);
        if let Self::Detailed { required, .. } = &mut member {
            *required = true;
        }
        member
    }

    pub fn draft(
        kind: impl Into<DeclaredType>,
        allowed_values: Option<Vec<super::DeclarationValue>>,
    ) -> Self {
        let kind = kind.into();
        if let DeclaredType::Plain(plain) = kind
            && plain == plain.unconfigured()
            && allowed_values.is_none()
        {
            return Self::Type(plain);
        }
        Self::detailed(kind, allowed_values)
    }

    pub(super) fn detailed(
        kind: DeclaredType,
        allowed_values: Option<Vec<super::DeclarationValue>>,
    ) -> Self {
        Self::Detailed {
            kind,
            default: None,
            allowed_values,
            formula: Default::default(),
            required: false,
            inline: false,
            show_when_empty: None,
            description: None,
        }
    }

    pub(super) fn settings(&self) -> (ValueType, bool) {
        match self {
            Self::Type(kind) => (*kind, false),
            Self::Detailed { kind, inline, .. } => (kind.kind(), *inline),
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

    pub fn declared_type(&self) -> DeclaredType {
        match self {
            Self::Type(kind) => (*kind).into(),
            Self::Detailed { kind, .. } => kind.clone(),
        }
    }

    pub fn target_tag(&self) -> Option<&str> {
        match self {
            Self::Detailed { kind, .. } => kind.target_tag(),
            Self::Type(_) => None,
        }
    }

    pub fn property_definition(&self) -> PropertyDefinition {
        let mut definition = PropertyDefinition::new(self.declared_type(), self.settings().1);
        if let Self::Detailed {
            description,
            required,
            formula,
            show_when_empty,
            default,
            allowed_values,
            ..
        } = self
        {
            definition.default.clone_from(default);
            definition.required = *required;
            definition.formula.clone_from(formula);
            if let Some(values) = allowed_values {
                definition.choices = PropertyChoices::fixed(
                    values.iter().map(super::DeclarationValue::value).collect(),
                );
            }
            definition.description.clone_from(description);
            definition.show_when_empty = *show_when_empty;
        }
        definition
    }
}

impl TagDefinitions {
    pub(super) fn project_members(&self) -> impl Iterator<Item = (&str, &Members)> {
        self.custom
            .iter()
            .map(|(owner, tag)| (owner.as_str(), &tag.properties))
            .chain(
                self.extensions
                    .iter()
                    .map(|(owner, tag)| (owner.as_str(), &tag.properties)),
            )
    }

    /// Include unused declarations so sync can diagnose an unknown type before its first edit.
    pub fn plugin_properties(&self) -> impl Iterator<Item = (String, String)> {
        self.project_members()
            .chain(
                self.formats
                    .iter()
                    .map(|(owner, tag)| (owner.as_str(), &tag.properties)),
            )
            .flat_map(|(owner, members)| {
                members.iter().filter_map(move |(name, member)| {
                    let ValueType::Plugin(kind) = member.settings().0 else {
                        return None;
                    };
                    Some((format!("{owner}.{name}"), kind.to_string()))
                })
            })
    }

    /// Qualified project fields whose typed contents keep embedded reference markers literal.
    pub fn fixed_string_fields(&self) -> BTreeSet<String> {
        self.project_members()
            .flat_map(|(owner, members)| {
                members
                    .iter()
                    .filter(|(_, member)| member.keeps_reference_markers_literal())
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

    pub fn default_references(&self) -> impl Iterator<Item = (&str, &str, &str, Option<&str>)> {
        self.project_members().flat_map(|(owner, members)| {
            members.iter().flat_map(move |(name, member)| {
                member
                    .default_references()
                    .map(move |path| (owner, name.as_str(), path, member.target_tag()))
            })
        })
    }

    /// Whether project declarations, tag fields or child defaults contain authored node references.
    pub fn has_project_references(&self) -> bool {
        self.reference_properties().any(|(_, property)| {
            property.default.is_some()
                || property
                    .choices
                    .allowed()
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

    /// Tag pickers, filtered references and inheritance through `#system.node` can reach every enabled format.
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
                member.target_tag().is_some()
                    || (member.settings().0.choice_kind() == ValueType::Tag
                        && member.fixed_choices().is_none())
            })
        })
    }

    fn tag_defaults(&self) -> impl Iterator<Item = (&str, &str, &DeclarationValue)> {
        self.project_members().flat_map(|(owner, members)| {
            members
                .iter()
                .filter(|(_, member)| member.settings().0.choice_kind() == ValueType::Tag)
                .filter_map(move |(name, member)| {
                    Some((owner, name.as_str(), member.explicit_default()?))
                })
        })
    }

    pub(super) fn tag_reference_error(&self, tag: &str, reason: String) -> DeclarationError {
        let Some((owner, name, _)) = self.tag_defaults().find(|(_, _, value)| {
            value
                .items()
                .iter()
                .any(|item| matches!(item, DeclarationValue::Text(id) if id == tag))
        }) else {
            return reason.into();
        };
        DefaultError::Validation {
            key: format!("{owner}.{name}.default"),
            reason,
        }
        .into()
    }

    pub(super) fn configured_tag_values(&self) -> impl Iterator<Item = &str> {
        let choices = self.project_members().flat_map(|(_, members)| {
            members.iter().flat_map(|(_, member)| match member {
                MemberDefinition::Detailed {
                    kind: DeclaredType::Plain(ValueType::Tag | ValueType::TagList),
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
        let defaults = self.tag_defaults().map(|(_, _, value)| value);
        let literals = choices
            .chain(defaults)
            .chain(fields)
            .flat_map(DeclarationValue::items)
            .filter_map(|value| match value {
                super::DeclarationValue::Text(tag) => Some(tag.as_str()),
                _ => None,
            });
        literals.chain(
            self.project_members()
                .flat_map(|(_, members)| members.values().filter_map(MemberDefinition::target_tag)),
        )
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
                key,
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
    pub(crate) fn migrate_requirements(&mut self, owner: &str, requires: &mut Vec<String>) {
        for (name, member) in &mut self.0 {
            if let MemberDefinition::Detailed { required, .. } = member
                && std::mem::take(required)
            {
                let key = format!("{owner}.{name}");
                if !requires.contains(&key) {
                    requires.push(key);
                }
            }
        }
        let mut seen = BTreeSet::new();
        requires.retain(|key| seen.insert(key.clone()));
    }

    pub(crate) fn migrate_formulas(&mut self, computed: impl Fn(&str) -> bool) {
        for (name, member) in &mut self.0 {
            if let MemberDefinition::Detailed { formula, .. } = member
                && *formula == FormulaSetting::LegacyCleared
            {
                *formula = if computed(name) {
                    FormulaSetting::Inherit
                } else {
                    FormulaSetting::Cleared
                };
            }
        }
    }

    /// Parameters in invocation order, with the type and constraints declared by the action.
    pub fn action_parameters(&self) -> Vec<ActionParameter> {
        self.iter()
            .map(|(name, member)| {
                let definition = member.property_definition();
                ActionParameter {
                    name: name.clone(),
                    required: definition.required,
                    description: definition.description,
                    value_type: member.settings().0,
                    allowed_values: definition.choices.into_allowed(),
                    constraint: None,
                }
            })
            .collect()
    }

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
