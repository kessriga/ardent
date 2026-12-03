//! Properties supplied for the current revision of an outline.

use std::collections::BTreeMap;
use std::{error::Error, fmt};

use crate::tags::ValueType;
use crate::view::FieldValue;

/// A named display value. Its provider chooses whether it may appear beneath a node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Property {
    pub name: String,
    pub value: String,
    pub inline: bool,
}

/// Properties in display order, keyed by node index in the outline (including the file root).
pub type NodeProperties = BTreeMap<usize, Vec<Property>>;

/// A presentation field on an inspected property declaration or tag definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationField {
    PropertyInline,
    PropertyShowWhenEmpty,
    PropertyDescription,
    TagDescription,
    TagColor,
    TagShowWhenEmpty,
}

impl DeclarationField {
    pub fn name(self) -> &'static str {
        match self {
            Self::PropertyInline => "inline",
            Self::PropertyDescription | Self::TagDescription => "description",
            Self::TagColor => "color",
            Self::PropertyShowWhenEmpty | Self::TagShowWhenEmpty => "show-when-empty",
        }
    }

    pub fn is_property(self) -> bool {
        matches!(
            self,
            Self::PropertyInline | Self::PropertyShowWhenEmpty | Self::PropertyDescription
        )
    }
}

/// Which definition receives the edited text.
#[derive(Clone, Debug, PartialEq)]
pub enum EditKind {
    Stored,
    Source {
        revision: String,
    },
    /// A source edit reached disk. Retrying this target only refreshes the outline.
    RefreshSource,
    /// The entry names the project config section. Keep its local value to distinguish an override from inheritance.
    Declaration {
        field: DeclarationField,
        local: Option<String>,
    },
    ChildDefault {
        owner: String,
        child: String,
        declaration: ValueType,
        local: Option<String>,
    },
    Tag {
        declaration: ValueType,
        original: FieldValue,
    },
    String,
    Formula,
}

#[derive(Debug)]
pub struct SourceSyncFailure(pub String);

impl fmt::Display for SourceSyncFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Source saved. Press Enter to retry sync. {}", self.0)
    }
}

impl Error for SourceSyncFailure {}

/// Identifies a writable field and the value the reader saw before starting an edit.
#[derive(Clone, Debug, PartialEq)]
pub struct EditTarget {
    pub kind: EditKind,
    pub file: String,
    pub node: String,
    pub plugin: String,
    pub entry: String,
    pub field: String,
    /// Unique display name within the contributing entry. Several rows may bind the same field.
    pub row_name: String,
    pub original: String,
}

/// Writable rows in one document revision, keyed by node index and unfiltered property index.
pub type EditTargets = BTreeMap<(usize, usize), EditTarget>;
