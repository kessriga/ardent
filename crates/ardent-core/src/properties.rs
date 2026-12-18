//! Properties supplied for the current revision of an outline.

use std::collections::BTreeMap;
use std::io;

use crate::layout::{DirectorySync, PublishedDirectory, RecoveryRequired};

use crate::actions::ArgumentEditor;
use crate::commands::CommandId;
use crate::tags::{DeclarationValue, MemberDefinition, ReferenceType, TypeSetting, ValueType};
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

/// An editable field on an inspected property declaration or tag definition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationField {
    ValueTypeSetting {
        owner: ValueType,
        setting: TypeSetting,
    },
    PropertyInline,
    PropertyFormula,
    PropertyDefault,
    PropertyShowWhenEmpty,
    PropertyDescription,
    TagDescription,
    TagRequires,
    TagRules,
    TagColor,
    TagShowWhenEmpty,
}

impl DeclarationField {
    pub fn type_setting(kind: ValueType, setting: TypeSetting) -> Self {
        Self::ValueTypeSetting {
            owner: kind.unconfigured(),
            setting,
        }
    }

    /// Changes that can invalidate an explicit property default.
    pub fn affects_default(self) -> bool {
        matches!(self, Self::PropertyDefault | Self::ValueTypeSetting { .. })
    }

    pub fn is_reference_target(self) -> bool {
        matches!(
            self,
            Self::ValueTypeSetting {
                setting: ReferenceType::TARGET_TAG,
                ..
            }
        )
    }

    /// Settings whose empty edit has a different meaning from an explicit unset.
    pub fn unset_key(self) -> Option<&'static str> {
        match self {
            Self::PropertyFormula => Some("system.property.formula"),
            Self::PropertyDefault => Some("system.property.default"),
            Self::PropertyDescription | Self::TagDescription => Some("system.root.description"),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::ValueTypeSetting { setting, .. } => setting.name,
            Self::PropertyInline => "inline",
            Self::PropertyFormula => "formula",
            Self::PropertyDefault => "default",
            Self::PropertyDescription | Self::TagDescription => "description",
            Self::TagRules => "rules",
            Self::TagRequires => "requires",
            Self::TagColor => "color",
            Self::PropertyShowWhenEmpty | Self::TagShowWhenEmpty => "show-when-empty",
        }
    }

    pub(crate) fn parse_boolean(self, draft: &str) -> Result<bool, String> {
        draft
            .parse()
            .map_err(|_| format!("{}: expected true or false", self.name()))
    }

    pub fn is_property(self) -> bool {
        matches!(
            self,
            Self::ValueTypeSetting { .. }
                | Self::PropertyInline
                | Self::PropertyFormula
                | Self::PropertyDefault
                | Self::PropertyShowWhenEmpty
                | Self::PropertyDescription
        )
    }
}

/// The entity receiving a declaration in its property viewer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyOwner {
    Node {
        type_tag: String,
        fingerprint: String,
    },
    Tag(String),
}

/// Saved uses and their revisions at the time the list editor opens.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceUses {
    pub revisions: BTreeMap<String, String>,
    pub values: Vec<FieldValue>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChoiceChanges {
    pub uses: ChoiceUses,
    pub baseline: Vec<FieldValue>,
    pub items: Vec<(Option<usize>, FieldValue)>,
    pub replacements: BTreeMap<usize, usize>,
}

/// A missing input discovered under the edit lock. Resume only against the same snapshot.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("Enter {key} for {count} affected node(s)", key=.field.declaration)]
pub struct RequiredInput {
    pub revision: String,
    pub field: crate::actions::DraftProperty,
    pub count: usize,
    pub original: String,
}

/// Which definition receives the edited text.
#[derive(Clone, Debug, PartialEq)]
pub enum EditKind {
    Initialize {
        writer: Box<EditKind>,
        question: Box<RequiredInput>,
        answers: BTreeMap<String, String>,
    },
    /// Verify a provider command against the live declaration inside the ordinary edit lock.
    Command {
        id: CommandId,
        revision: String,
        provider: String,
        declaration: String,
        kind: ValueType,
        writer: Box<EditKind>,
    },
    DeleteProperty {
        member: MemberDefinition,
    },
    RenameProperty {
        member: MemberDefinition,
    },
    FixedChoices {
        member: MemberDefinition,
        changes: Option<Box<ChoiceChanges>>,
    },
    /// Clear the selected property through the writer that owns its edit target.
    UnsetValue {
        declaration: String,
        writer: Box<EditKind>,
    },
    RestoreValue {
        formula: Option<String>,
        writer: Box<EditKind>,
    },
    AppendDeclaredTag {
        owner: String,
        original: Vec<String>,
    },
    AssignedTags {
        type_tag: String,
        fingerprint: String,
        original: Vec<String>,
        tags: Vec<String>,
    },
    TagField {
        owner: String,
        declaration: ValueType,
        local: Option<DeclarationValue>,
    },
    AddProperty {
        owner: PropertyOwner,
        member: MemberDefinition,
    },
    Stored,
    UnsetStored {
        declaration: String,
        fingerprint: String,
    },
    Source {
        revision: String,
        editor: ArgumentEditor,
    },
    ReviewedSource {
        revision: String,
        digest: String,
    },
    ActionEnabled {
        revision: String,
    },
    /// A source edit reached disk. Retrying this target only refreshes the outline.
    RefreshSource,
    /// Retry the flush of an already published edit before refreshing its document.
    SyncDirectory(PublishedDirectory),
    /// The entry names the project config section. Keep its local value to distinguish an override from inheritance.
    Declaration {
        field: DeclarationField,
        local: Option<String>,
        member: Option<Box<MemberDefinition>>,
    },
    LocalDeclaration {
        field: DeclarationField,
        member: MemberDefinition,
    },
    ChildDefault {
        owner: String,
        child: String,
        declaration: ValueType,
        local: Option<String>,
    },
    UnsetTag {
        /// CEL source or template condition to recheck when saving an inherited label override.
        label_formula: Option<String>,
        type_tag: String,
        declaration: ValueType,
        fingerprint: String,
    },
    Tag {
        declaration: ValueType,
        original: FieldValue,
    },
}

impl EditKind {
    /// The receiver's contribution. An unset writer has no items of its own.
    pub fn local_input(&self) -> Option<FieldValue> {
        match self {
            Self::Tag { original, .. } => Some(original.clone()),
            Self::TagField { local, .. } => local.clone().map(Into::into),
            _ => None,
        }
    }

    pub fn is_ordinary_list_writer(&self) -> bool {
        matches!(
            self,
            Self::TagField { .. }
                | Self::Tag { .. }
                | Self::UnsetTag { .. }
                | Self::ChildDefault { .. }
                | Self::Declaration {
                    field: DeclarationField::PropertyDefault | DeclarationField::TagRules,
                    ..
                }
                | Self::LocalDeclaration {
                    field: DeclarationField::PropertyDefault,
                    ..
                }
        )
    }

    pub fn prompt(&mut self, input: RequiredInput) {
        if let Self::Initialize { question, .. } = self {
            **question = input;
        } else {
            *self = Self::Initialize {
                writer: Box::new(self.clone()),
                question: Box::new(input),
                answers: BTreeMap::new(),
            };
        }
    }

    pub fn writer(&self) -> &Self {
        match self {
            Self::Initialize { writer, .. }
            | Self::Command { writer, .. }
            | Self::UnsetValue { writer, .. }
            | Self::RestoreValue { writer, .. } => writer,
            kind => kind,
        }
    }

    pub fn restoring(&self) -> bool {
        matches!(self, Self::RestoreValue { .. })
    }

    pub fn unset_declaration(&self) -> Option<&str> {
        match self {
            Self::UnsetValue { declaration, .. } => Some(declaration),
            _ => None,
        }
    }
}

/// A successful edit can select a new node path.
pub type SaveResult = Result<Option<String>, SaveError>;

/// Only a rejected edit may be submitted again. After publication retry the refresh alone.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error(transparent)]
    Rejected(io::Error),
    #[error("Check the files before editing again. {0}")]
    RecoveryRequired(#[source] RecoveryRequired),
    #[error("The file changed on disk. {error}")]
    DirectorySync {
        node_path: Option<String>,
        #[source]
        error: DirectorySync,
    },
    #[error("Saved {node_path}. Sync failed. {error}")]
    Sync { node_path: String, error: String },
    #[error("Saved {node_path}. Reload failed. {error}")]
    Reload { node_path: String, error: String },
}

impl From<io::Error> for SaveError {
    fn from(error: io::Error) -> Self {
        let error = match error.downcast::<DirectorySync>() {
            Ok(error) => {
                return Self::DirectorySync {
                    node_path: None,
                    error,
                };
            }
            Err(error) => error,
        };
        match error.downcast::<RecoveryRequired>() {
            Ok(error) => Self::RecoveryRequired(error),
            Err(error) => Self::Rejected(error),
        }
    }
}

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
