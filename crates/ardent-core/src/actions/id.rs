use serde::{Deserialize, Serialize};

/// Stable identifier used by discovery, preview and execution.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq)]
#[serde(try_from = "String")]
pub enum ActionId {
    CreateNode,
    SetProperty,
    DeleteNode,
    MoveNode,
    Workspace(String),
}

impl TryFrom<String> for ActionId {
    type Error = String;
    fn try_from(id: String) -> Result<Self, String> {
        match id.as_str() {
            "create" | "create-node" => Ok(Self::CreateNode),
            "set-property" => Ok(Self::SetProperty),
            "delete" | "delete-node" => Ok(Self::DeleteNode),
            "move-node" => Ok(Self::MoveNode),
            _ if Self::is_workspace_id(&id) => Ok(Self::Workspace(id)),
            _ => Err(format!("Unknown action {id}")),
        }
    }
}

impl ActionId {
    pub fn is_workspace_id(id: &str) -> bool {
        id.contains('.')
            && id.split('.').all(|segment| {
                !segment.is_empty()
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            })
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::CreateNode => "create-node",
            Self::SetProperty => "set-property",
            Self::DeleteNode => "delete-node",
            Self::MoveNode => "move-node",
            Self::Workspace(id) => id,
        }
    }
}

impl std::fmt::Display for ActionId {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.as_str())
    }
}

impl Serialize for ActionId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_ids_round_trip_and_aliases_serialize_canonically() -> serde_json::Result<()> {
        for (alias, canonical) in [
            ("create", "create-node"),
            ("set-property", "set-property"),
            ("delete", "delete-node"),
            ("move-node", "move-node"),
            ("rust.rename", "rust.rename"),
        ] {
            let id: ActionId = serde_json::from_value(serde_json::json!(alias))?;
            assert_eq!(id.as_str(), canonical);
            assert_eq!(serde_json::to_value(&id)?, canonical);
        }
        for invalid in [
            "",
            "set",
            "rename",
            "rust.",
            ".rename",
            "rust..rename",
            "rust rename",
            "rust/rename",
        ] {
            assert!(ActionId::try_from(invalid.to_owned()).is_err());
        }
        Ok(())
    }
}
