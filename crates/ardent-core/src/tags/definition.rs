use std::hash::{Hash, Hasher};
use std::ops::{Deref, Index};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

use super::ValueType;

/// Metadata displayed when inspecting a property declaration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyDefinition {
    pub value_type: String,
    pub visible: bool,
    pub description: Option<String>,
}

impl PropertyDefinition {
    pub fn new(value_type: impl Into<String>, visible: bool) -> Self {
        Self {
            value_type: value_type.into(),
            visible,
            description: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum MemberDefinition {
    Type(ValueType),
    Detailed {
        #[serde(rename = "value-type", alias = "type")]
        kind: ValueType,
        #[serde(default, rename = "visible", alias = "inline")]
        inline: bool,
        #[serde(default)]
        description: Option<String>,
    },
}

impl MemberDefinition {
    pub(super) fn settings(&self) -> (ValueType, bool) {
        match self {
            Self::Type(kind) => (*kind, false),
            Self::Detailed { kind, inline, .. } => (*kind, *inline),
        }
    }

    pub fn property_definition(&self) -> PropertyDefinition {
        let (kind, visible) = self.settings();
        let mut definition = PropertyDefinition::new(format!("{kind:?}"), visible);
        if let Self::Detailed { description, .. } = self {
            definition.description.clone_from(description);
        }
        definition
    }
}

/// Member order is part of the schema, including its sync verification signature.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Members(IndexMap<String, MemberDefinition>);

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
