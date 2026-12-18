use super::{ActionId, ActionParameter, AvailableActions, InspectedActions, WorkspaceActionOffer};
use crate::tags::{ActionDeclaration, ActionVerb, TagDefinitions, ValueType};

/// One property or child type on a concrete target at the discovery revision.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionChoice {
    pub node_path: String,
    pub declaration: ActionDeclaration,
    pub enabled: bool,
    pub arguments: Vec<ActionParameter>,
}

impl ActionChoice {
    /// The same invocable signature used by project-level providers.
    pub fn offer(&self) -> Option<WorkspaceActionOffer> {
        let (id, result) = match self.declaration.verb {
            ActionVerb::CreateNode => (ActionId::CreateNode, "Created child"),
            ActionVerb::SetProperty => (ActionId::SetProperty, "Edited node"),
            _ => return None,
        };
        Some(WorkspaceActionOffer {
            destination_effects: Default::default(),
            id,
            result: result.into(),
            node_path: self.node_path.clone(),
            granted_by: self.declaration.granted_by.clone(),
            enabled: self.enabled,
            arguments: self.arguments.clone(),
        })
    }
}

impl ActionParameter {
    pub fn selector(verb: ActionVerb, targets: impl IntoIterator<Item = String>) -> Option<Self> {
        let (name, value_type, description) = match verb {
            ActionVerb::CreateNode => ("child-type", ValueType::Tag, "The type of child to create"),
            ActionVerb::SetProperty => ("property", ValueType::Property, "The property to set"),
            _ => return None,
        };
        let mut seen = std::collections::BTreeSet::new();
        Some(Self {
            value_type,
            description: Some(description.to_owned()),
            allowed_values: Some(
                targets
                    .into_iter()
                    .filter(|target| seen.insert(target.clone()))
                    .map(crate::view::FieldValue::Text)
                    .collect(),
            ),
            ..Self::required(name, None)
        })
    }

    /// The second argument of set-property before the caller chooses a declaration.
    pub fn property_value(constraint: Option<String>) -> Self {
        Self {
            description: Some("The new value of the selected property.".into()),
            ..Self::required("value", constraint)
        }
    }

    pub fn resolve_property(&mut self, key: &str, definitions: &TagDefinitions) {
        if let Some(definition) = definitions.property_definition(key) {
            self.value_type = definition.kind().unwrap_or(ValueType::String);
            self.allowed_values = definition.choices.into_allowed();
            if let Some(description) = definition
                .description
                .filter(|text| !text.trim().is_empty())
            {
                self.description = Some(description);
            }
        }
    }

    pub fn required(name: &str, constraint: Option<String>) -> Self {
        Self {
            name: name.to_owned(),
            required: true,
            value_type: ValueType::String,
            description: None,
            allowed_values: None,
            constraint,
        }
    }
}

impl InspectedActions {
    /// Plugin-supported choices before attaching the tags that grant them.
    pub fn choices(&self, node: &str) -> Vec<ActionChoice> {
        let choice = |path: &str, verb, target: &str, key, arguments| ActionChoice {
            node_path: path.to_owned(),
            declaration: ActionDeclaration {
                verb,
                target: target.to_owned(),
                granted_by: Vec::new(),
            },
            enabled: self
                .supported
                .blocked
                .get(path)
                .is_none_or(|keys| !keys.contains_key(&key))
                && self
                    .disabled
                    .get(path)
                    .is_none_or(|keys| !keys.contains(&key)),
            arguments,
        };
        let creates = self.supported.create.iter().filter_map(|offer| {
            let arguments = vec![ActionParameter::selector(
                ActionVerb::CreateNode,
                [offer.child_type.clone()],
            )?];
            Some(choice(
                node,
                ActionVerb::CreateNode,
                &offer.child_type,
                format!("create-node {}", offer.child_type),
                arguments,
            ))
        });
        let properties = self.supported.set_property.iter().filter_map(|offer| {
            let arguments = vec![
                ActionParameter::selector(ActionVerb::SetProperty, [offer.declaration.clone()])?,
                ActionParameter::property_value(
                    (!offer.constraint.is_empty()).then(|| offer.constraint.clone()),
                ),
            ];
            Some(choice(
                &offer.node_path,
                ActionVerb::SetProperty,
                &offer.declaration,
                format!("set-property {}", offer.declaration),
                arguments,
            ))
        });
        creates.chain(properties).collect()
    }

    /// Keep only the invocations permitted by this snapshot's per-node settings.
    pub fn into_available(self, node: &str) -> AvailableActions {
        let mut available = self.supported;
        let enabled = |path: &str, key: &str| {
            available
                .blocked
                .get(path)
                .is_none_or(|keys| !keys.contains_key(key))
                && self
                    .disabled
                    .get(path)
                    .is_none_or(|keys| !keys.contains(key))
        };
        available
            .create
            .retain(|s| enabled(node, &format!("create-node {}", s.child_type)));
        available
            .set_property
            .retain(|p| enabled(&p.node_path, &format!("set-property {}", p.declaration)));
        for offer in &mut available.workspace {
            offer.enabled &= enabled(&offer.node_path, offer.id.as_str());
        }
        if !enabled(node, "move-node") {
            available.moves.clear();
        }
        available.delete = available.delete.filter(|p| enabled(p, "delete-node"));
        available
    }
}
