use std::collections::BTreeMap;
use std::io;

use super::ActionId;

use serde::{Deserialize, Serialize};

use crate::structure;
use crate::tags::{PropertyDefinition, ValueType};
use crate::view::FieldValue;

/// Relative owners live only within one creation preview. The proposed child uses ".".
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftNode {
    pub owner: String,
    pub node_type: String,
    pub supplied: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftProperty {
    /// Stored properties are published in the authored tag view, separate from component inputs.
    pub stored: bool,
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
    pub required: bool,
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
    pub fn required_stored(key: &str, definition: PropertyDefinition) -> Result<Self, String> {
        let mut field = Self {
            owner: ".".into(),
            declaration: key.into(),
            value_type: definition
                .kind()
                .ok_or_else(|| format!("Unknown value type for {key}"))?,
            description: definition.description,
            allowed_values: definition.choices.into_allowed(),
            required: true,
            default_value: None,
            suggestion: None,
            constraint: None,
            stored: true,
        };
        field.retain_required_choices();
        Ok(field)
    }

    /// Choices for a list describe its items. Only scalar choices must work as complete answers.
    pub(crate) fn retain_required_choices(&mut self) {
        if self.required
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

    /// Only check a pending question after inheritance and formulas have had a chance to answer it.
    pub fn check_choices(&self) -> Result<(), String> {
        if self.required && self.allowed_values.as_ref().is_some_and(Vec::is_empty) {
            return Err(format!("{} has no permitted value", self.declaration));
        }
        Ok(())
    }

    pub fn parse_value(&self, draft: &str) -> Option<FieldValue> {
        let value = self
            .value_type
            .parse_allowed(draft, self.allowed_values.as_deref())?;
        if self.required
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

    pub fn label(&self) -> String {
        let name = self
            .declaration
            .rsplit('.')
            .next()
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
    /// Resolved requirements that may change without adding an input to the draft.
    #[serde(skip)]
    pub requirements_revision: String,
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
pub enum Initialization {
    Outstanding(Vec<DraftProperty>),
    Complete(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreviewRequest {
    pub verb: ActionId,
    pub arguments: Vec<String>,
    pub initialization: Vec<PropertyBinding>,
    pub scope: Option<String>,
}

impl PreviewRequest {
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
        let encoded = serde_json::to_vec(&(parent, revision, self, &self.requirements_revision))?;
        Ok(structure::content_hash(&encoded))
    }

    /// Translate the selector-first command shorthand before validating the request.
    pub fn bind_positional(&self, values: &[String]) -> Result<Vec<PropertyBinding>, String> {
        if values.len() > self.properties.len() {
            return Err(format!(
                "too many initialization values for {}",
                self.child_type
            ));
        }
        Ok(self
            .properties
            .iter()
            .zip(values)
            .map(|(property, value)| PropertyBinding {
                owner: property.owner.clone(),
                declaration: property.declaration.clone(),
                value: value.clone(),
            })
            .collect())
    }

    pub fn resolve_values(&self, bindings: &[PropertyBinding]) -> Result<Initialization, String> {
        let mut supplied = BTreeMap::new();
        for binding in bindings {
            if supplied
                .insert(
                    (binding.owner.as_str(), binding.declaration.as_str()),
                    binding.value.as_str(),
                )
                .is_some()
            {
                return Err(format!(
                    "duplicate value for {} on {}",
                    binding.declaration, binding.owner
                ));
            }
        }
        let mut outstanding = Vec::new();
        let mut ordered = Vec::new();
        let mut supplied_slots = 0;
        for property in &self.properties {
            let value = supplied
                .remove(&(property.owner.as_str(), property.declaration.as_str()))
                .or(property.default_value.as_deref());
            if let Some(value) = value {
                if property.required && value.is_empty() {
                    return Err(format!("{} is required", property.label()));
                }
                if property.parse_value(value).is_none() {
                    return Err(format!(
                        "{} expects a permitted {} value",
                        property.label(),
                        property.value_type
                    ));
                }
                if !property.stored {
                    supplied_slots = ordered.len() + 1;
                }
            } else if property.required {
                outstanding.push(property.clone());
            }
            if !property.stored {
                ordered.push(value.unwrap_or_default().to_owned());
            }
        }
        if let Some(((owner, declaration), _)) = supplied.first_key_value() {
            return Err(format!("unexpected value for {declaration} on {owner}"));
        }
        if outstanding.is_empty() {
            ordered.truncate(supplied_slots);
            Ok(Initialization::Complete(ordered))
        } else {
            Ok(Initialization::Outstanding(outstanding))
        }
    }

    pub fn validate_arguments(&self, values: &[String]) -> Result<(), String> {
        match self.resolve_values(&self.bind_positional(values)?)? {
            Initialization::Complete(_) => Ok(()),
            Initialization::Outstanding(properties) => {
                Err(format!("{} is required", properties[0].label()))
            }
        }
    }

    pub fn accepts(&self, values: &[String]) -> bool {
        self.validate_arguments(values).is_ok()
    }
}
