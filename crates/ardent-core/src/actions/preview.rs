use std::collections::BTreeMap;
use std::io;

use super::{ActionId, creation_flag};

use serde::{Deserialize, Serialize};

use crate::structure;
use crate::tags::{self, CreationContext, PropertyDefinition, ValueType};
use crate::view::FieldValue;

/// Relative owners live only within one creation preview. The proposed child uses ".".
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftNode {
    pub owner: String,
    pub node_type: String,
    pub supplied: Vec<String>,
}

/// Only a format input can block construction. A stored binding is always optional.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DraftRole {
    RequiredInput(String),
    OptionalInput(String),
    Stored,
}

impl Serialize for DraftRole {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut fields = serializer.serialize_map(None)?;
        if let Self::RequiredInput(name) | Self::OptionalInput(name) = self {
            fields.serialize_entry("input", name)?;
        }
        fields.serialize_entry("stored", &matches!(self, Self::Stored))?;
        fields.serialize_entry("required", &matches!(self, Self::RequiredInput(_)))?;
        fields.end()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftProperty {
    #[serde(flatten)]
    pub role: DraftRole,
    pub owner: String,
    pub declaration: String,
    pub description: Option<String>,
    #[serde(serialize_with = "draft_value_type")]
    pub value_type: ValueType,
    pub allowed_values: Option<Vec<FieldValue>>,
    pub constraint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    /// Prefill only. An explicit binding is still required for approval.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion: Option<String>,
}

fn draft_value_type<S: serde::Serializer>(
    kind: &ValueType,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match kind {
        ValueType::TypeReference => serializer.serialize_str("TypeReference"),
        ValueType::NodePath | ValueType::Property => serializer.serialize_str(kind.type_name()),
        _ => kind.serialize(serializer),
    }
}

impl DraftProperty {
    pub fn input(&self) -> Option<&str> {
        match &self.role {
            DraftRole::RequiredInput(name) | DraftRole::OptionalInput(name) => Some(name),
            DraftRole::Stored => None,
        }
    }

    pub fn required(&self) -> bool {
        matches!(self.role, DraftRole::RequiredInput(_))
    }

    pub fn stored(&self) -> bool {
        matches!(self.role, DraftRole::Stored)
    }

    fn is_reference(&self) -> bool {
        self.value_type.choice_kind() == ValueType::Reference
    }

    /// An empty reference list is an explicit contribution with no targets to check.
    pub fn requires_target_check(&self, value: &FieldValue) -> bool {
        self.is_reference()
            && match value {
                FieldValue::Texts(items) => !items.is_empty(),
                FieldValue::Values(items) => !items.is_empty(),
                _ => true,
            }
    }

    /// The caller names current nodes. Fixed choices and saved values use their proposed paths.
    pub(crate) fn parse_stored(
        &self,
        raw: &str,
        mut resolve: impl FnMut(&str) -> Result<Option<String>, String>,
    ) -> Result<FieldValue, String> {
        if !self.is_reference()
            && (self.value_type != ValueType::String
                || tags::literal_reference_markers(self.value_type, self.allowed_values.is_some()))
        {
            return self.parse_binding(raw);
        }
        let mut value = self
            .value_type
            .parse(raw)
            .ok_or_else(|| self.invalid_binding())?;
        value.resolve_markers(|path| {
            let moved = resolve(path)?;
            if self.is_reference() && moved.is_none() {
                return Err(format!(
                    "@[{path}]: reference target is unavailable or outside its declaration"
                ));
            }
            Ok(moved)
        })?;
        if !self
            .value_type
            .permits(&value, self.allowed_values.as_deref())
        {
            return Err(self.invalid_binding());
        }
        Ok(value)
    }

    pub fn stored_binding(key: &str, definition: PropertyDefinition) -> Result<Self, String> {
        Ok(Self {
            owner: ".".into(),
            declaration: key.into(),
            value_type: definition
                .kind()
                .ok_or_else(|| format!("Unknown value type for {key}"))?,
            description: definition.description,
            allowed_values: definition.choices.into_allowed(),
            default_value: None,
            suggestion: None,
            constraint: None,
            role: DraftRole::Stored,
        })
    }

    /// Choices for a list describe its items. Only scalar choices must work as complete answers.
    pub(crate) fn retain_required_choices(&mut self) {
        if self.required()
            && self.value_type.item_type().is_none()
            && let Some(mut choices) = self.allowed_values.take()
        {
            choices.retain(|choice| {
                self.value_type
                    .display(choice)
                    .and_then(|text| self.parse_value(&text))
                    .is_some()
            });
            self.allowed_values = Some(choices);
        }
    }

    /// An impossible choice can block only a required construction input.
    pub fn check_choices(&self) -> Result<(), String> {
        if self.required() && self.allowed_values.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!("{} has no permitted value", self.declaration));
        }
        Ok(())
    }

    pub fn parse_value(&self, draft: &str) -> Option<FieldValue> {
        let value = self
            .value_type
            .parse_allowed(draft, self.allowed_values.as_deref())?;
        if self.required()
            && (draft.is_empty()
                || self
                    .value_type
                    .list_items(&value)
                    .is_some_and(|items| items.is_empty()))
        {
            return None;
        }
        Some(value)
    }

    pub(crate) fn parse_binding(&self, value: &str) -> Result<FieldValue, String> {
        if self.required() && value.is_empty() {
            return Err(format!("{} is required", self.prompt()));
        }
        self.parse_value(value)
            .ok_or_else(|| self.invalid_binding())
    }

    fn invalid_binding(&self) -> String {
        format!(
            "{} expects a permitted {} value",
            self.prompt(),
            self.value_type
        )
    }

    pub fn matches_binding(&self, binding: &PropertyBinding) -> bool {
        self.owner == binding.owner && self.declaration == binding.declaration
    }

    pub fn binding(&self, value: &str) -> PropertyBinding {
        PropertyBinding {
            owner: self.owner.clone(),
            declaration: self.declaration.clone(),
            value: value.to_owned(),
        }
    }

    pub fn prompt(&self) -> String {
        match self.input() {
            Some(input) => format!("--{input} ({} on {})", self.declaration, self.owner),
            None => self.label(),
        }
    }

    pub fn label(&self) -> String {
        let name = self
            .input()
            .or_else(|| self.declaration.rsplit('.').next())
            .unwrap_or(&self.declaration);
        if self.owner == "." {
            name.to_owned()
        } else {
            format!("{} / {name}", self.owner)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CreateSignature {
    /// Effective declarations that can change without altering the format inputs.
    #[serde(skip)]
    pub context: CreationContext,
    pub child_type: String,
    pub nodes: Vec<DraftNode>,
    /// In the positional order accepted by the component's insertion interface.
    pub properties: Vec<DraftProperty>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PropertyBinding {
    pub owner: String,
    pub declaration: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Initialization<'a> {
    Outstanding(Vec<DraftProperty>),
    Complete(CreationInputs<'a>),
}

/// The plugin can construct the source. Other assignments still need an actual node.
#[derive(Clone, Debug, PartialEq)]
pub struct CreationInputs<'a> {
    signature: &'a CreateSignature,
    slots: Vec<Option<&'a str>>,
    pub(crate) pending: Vec<&'a PropertyBinding>,
}

impl<'a> CreationInputs<'a> {
    pub fn signature(&self) -> &'a CreateSignature {
        self.signature
    }

    pub fn written(&self) -> impl Iterator<Item = (&'a DraftProperty, &'a str)> {
        self.signature
            .properties
            .iter()
            .zip(self.slots.iter().copied())
            .filter_map(|(property, value)| Some((property, value?)))
    }

    /// Expose ordered values only for the same format bindings. Project declarations
    /// can narrow a value type or its choices without changing those bindings.
    pub fn slots_for(&self, offer: &CreateSignature) -> Result<&[Option<&'a str>], String> {
        let original = self.signature;
        if original.child_type != offer.child_type
            || original.nodes != offer.nodes
            || original.properties.len() != offer.properties.len()
            || original
                .properties
                .iter()
                .zip(&offer.properties)
                .any(|(bound, live)| {
                    bound.role != live.role
                        || bound.owner != live.owner
                        || bound.declaration != live.declaration
                        || bound.value_type.unconfigured() != live.value_type
                })
        {
            return Err(format!(
                "Creation inputs changed for {}",
                original.child_type
            ));
        }
        Ok(&self.slots)
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none) && self.pending.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewRequest {
    pub verb: ActionId,
    pub arguments: Vec<String>,
    pub initialization: Vec<PropertyBinding>,
    pub scope: Option<String>,
}

impl PreviewRequest {
    /// A preview can start without a scope. Every supplied binding belongs to the current offer.
    pub fn accepts_scope(&self, expected: &str) -> bool {
        match self.scope.as_deref() {
            Some(scope) => scope == expected,
            None => self.initialization.is_empty(),
        }
    }

    /// Resolve a plugin action ID and reject unexpected structural initialization.
    pub fn workspace_id(&self) -> io::Result<Option<&str>> {
        match &self.verb {
            ActionId::MoveNode if self.arguments.first().is_some_and(|arg| arg == "into") => {
                super::MoveTarget::parse(&self.arguments)?;
                if !self.initialization.is_empty() || self.scope.is_some() {
                    return Err(io::Error::other("Move does not accept creation properties"));
                }
                Ok(Some("move-node"))
            }
            ActionId::Workspace(id) if self.initialization.is_empty() && self.scope.is_none() => {
                Ok(Some(id))
            }
            ActionId::Workspace(_) => Err(io::Error::other(
                "Workspace action does not accept creation properties",
            )),
            _ => Ok(None),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum ActionPreview {
    Outstanding {
        scope: String,
        properties: Vec<DraftProperty>,
    },
    Complete {
        node_path: String,
        digest: String,
        replacements: Vec<super::ReviewedReplacement>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        notes: Vec<String>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        moves: Vec<super::ReviewedMove>,
    },
}

impl CreateSignature {
    /// Tie initial values to the parent, source revision and exact child declaration being previewed.
    pub fn scope(&self, parent: &str, revision: &str) -> io::Result<String> {
        let encoded = serde_json::to_vec(&(parent, revision, self, &self.context))?;
        Ok(structure::content_hash(&encoded))
    }

    /// Parse creation flags for the CLI and command bar. Remaining names select stored
    /// properties once the proposed outline exists.
    pub fn named_request(
        &self,
        parent: &str,
        revision: &str,
        flags: &[String],
    ) -> io::Result<PreviewRequest> {
        let mut initialization = Vec::new();
        let mut args = flags.iter();
        while let Some(flag) = args.next() {
            let option = flag
                .strip_prefix("--")
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    io::Error::other(format!(
                        "Expected --property value after {}, got {flag:?}",
                        self.child_type
                    ))
                })?;
            let (name, inline) = creation_flag::split(option);
            let value = match inline {
                Some(value) => value,
                None => {
                    let Some(value) = args.next().filter(|v| !v.starts_with("--")) else {
                        return Err(io::Error::other(format!(
                            "Missing value for {flag}. Use {flag}=VALUE for a value starting with --"
                        )));
                    };
                    value.as_str()
                }
            };
            let binding = self.named_binding(name, value)?;
            initialization.push(binding);
        }
        let scope = (!initialization.is_empty())
            .then(|| self.scope(parent, revision))
            .transpose()?;
        Ok(PreviewRequest {
            verb: ActionId::CreateNode,
            arguments: vec![self.child_type.clone()],
            initialization,
            scope,
        })
    }

    fn named_binding(&self, name: &str, value: &str) -> io::Result<PropertyBinding> {
        if let Some(field) = self
            .properties
            .iter()
            .find(|field| field.input() == Some(name))
        {
            return Ok(field.binding(value));
        }
        let (owner, key) = name.rsplit_once('/').unwrap_or((".", name));
        if key.is_empty() || owner.is_empty() {
            return Err(io::Error::other(format!("Invalid property flag --{name}")));
        }
        let binding = PropertyBinding {
            owner: owner.replace(r"\=", "="),
            declaration: key.to_owned(),
            value: value.to_owned(),
        };
        // A structured caller can name a format role directly. A path flag cannot.
        if let Some(input) = self
            .properties
            .iter()
            .find(|field| field.matches_binding(&binding))
            .and_then(DraftProperty::input)
        {
            return Err(io::Error::other(format!(
                "Use --{input} for this format input instead of --{name}"
            )));
        }
        Ok(binding)
    }

    pub fn resolve_request<'a>(
        &'a self,
        request: &'a PreviewRequest,
    ) -> Result<Initialization<'a>, String> {
        if request.verb != ActionId::CreateNode || request.arguments != [self.child_type.as_str()] {
            return Err("create-node expects only the child type as its argument".into());
        }
        self.resolve_values(&request.initialization)
    }

    pub fn resolve_values<'a>(
        &'a self,
        bindings: &'a [PropertyBinding],
    ) -> Result<Initialization<'a>, String> {
        let mut supplied = BTreeMap::new();
        for binding in bindings {
            let key = (binding.owner.as_str(), binding.declaration.as_str());
            if supplied.insert(key, binding).is_some() {
                return Err(format!(
                    "duplicate value for {} on {}",
                    binding.declaration, binding.owner
                ));
            }
        }
        let mut outstanding = Vec::new();
        let mut slots = Vec::with_capacity(self.properties.len());
        for property in &self.properties {
            let value = supplied
                .remove(&(property.owner.as_str(), property.declaration.as_str()))
                .map(|binding| binding.value.as_str())
                .or(property.default_value.as_deref());
            if let Some(value) = value {
                property.parse_binding(value)?;
            } else if property.required() {
                outstanding.push(property.clone());
            }
            slots.push(value);
        }
        if !outstanding.is_empty() {
            return Ok(Initialization::Outstanding(outstanding));
        }
        Ok(Initialization::Complete(CreationInputs {
            signature: self,
            slots,
            pending: supplied.into_values().collect(),
        }))
    }
}
