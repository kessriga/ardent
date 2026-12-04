use super::{ActionParameter, AvailableActions, InspectedActions};
use crate::tags::{ActionDeclaration, ActionVerb};

/// One property or child type on a concrete target at the discovery revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionChoice {
    pub node_path: String,
    pub declaration: ActionDeclaration,
    pub enabled: bool,
    pub arguments: Vec<ActionParameter>,
}

impl ActionParameter {
    pub fn required(name: &str, constraint: Option<String>) -> Self {
        Self {
            name: name.to_owned(),
            required: true,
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
                .disabled
                .get(path)
                .is_none_or(|keys| !keys.contains(&key)),
            arguments,
        };
        let creates = self.supported.create.iter().map(|offer| {
            let mut arguments = vec![ActionParameter::required(
                "child-type",
                Some(offer.child_type.clone()),
            )];
            arguments.extend_from_slice(&offer.arguments);
            choice(
                node,
                ActionVerb::CreateNode,
                &offer.child_type,
                format!("create-node {}", offer.child_type),
                arguments,
            )
        });
        let properties = self.supported.set_property.iter().map(|offer| {
            let arguments = vec![
                ActionParameter::required("property", Some(offer.property.clone())),
                ActionParameter::required(
                    "value",
                    (!offer.constraint.is_empty()).then(|| offer.constraint.clone()),
                ),
            ];
            choice(
                &offer.node_path,
                ActionVerb::SetProperty,
                &offer.declaration,
                format!("set-property {}", offer.declaration),
                arguments,
            )
        });
        creates.chain(properties).collect()
    }

    /// Keep only the invocations permitted by this snapshot's per-node settings.
    pub fn into_available(self, node: &str) -> AvailableActions {
        let mut available = self.supported;
        let enabled = |path: &str, key: &str| {
            self.disabled
                .get(path)
                .is_none_or(|keys| !keys.contains(key))
        };
        available
            .create
            .retain(|s| enabled(node, &format!("create-node {}", s.child_type)));
        available
            .set_property
            .retain(|p| enabled(&p.node_path, &format!("set-property {}", p.declaration)));
        available
            .node_edits
            .retain(|e| enabled(&e.node_path, e.action.as_str()));
        available.delete = available.delete.filter(|p| enabled(p, "delete-node"));
        available
    }
}
