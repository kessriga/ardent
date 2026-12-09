//! A tag grants creation of a type. Its format describes the properties that initialize the new node.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::ops::Range;

use crate::project_tags::TagHost;
use crate::tags::ValueType;
use crate::view::FieldValue;
use serde::{Deserialize, Serialize};

/// Describes the extent of deletion in interactive and hosted action discovery.
pub const DELETE_NODE_DESCRIPTION: &str =
    "Deletes the node and its descendants from the source file.";

mod choices;
mod placement;
mod preview;
pub use choices::ActionChoice;
pub use placement::{MoveDirection, SiblingPlacement};
pub use preview::{
    ActionPreview, CreateSignature, DraftNode, DraftProperty, Initialization, PreviewRequest,
    PropertyBinding,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Verb {
    Create,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct CreateGrant(Verb, String);

impl CreateGrant {
    pub fn new(child_type: String) -> Self {
        Self(Verb::Create, child_type)
    }

    pub fn child_type(&self) -> &str {
        &self.1
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ActionParameter {
    pub name: String,
    pub required: bool,
    pub description: Option<String>,
    pub value_type: ValueType,
    pub allowed_values: Option<Vec<FieldValue>>,
    pub constraint: Option<String>,
}

/// One property the owning format can edit at the given revision.
#[derive(Clone, Debug)]
pub struct PropertyEdit {
    pub target_type: String,
    pub property: String,
    pub range: Range<usize>,
    pub constraint: String,
}

impl PropertyEdit {
    /// The declaration key used to resolve grants and bind the display row.
    pub fn key(&self) -> String {
        if matches!(
            self.property.as_str(),
            "system.root.name" | "system.node.content"
        ) {
            return self.property.clone();
        }
        format!("{}.{}", self.target_type, self.property)
    }

    /// The property argument the user or agent supplies to set-property.
    pub fn local_name(&self) -> &str {
        self.property
            .rsplit_once('.')
            .map_or(&self.property, |(_, local)| local)
    }
}

/// The concrete node path may designate a hidden child of the selected node.
#[derive(Clone, Debug, Serialize)]
pub struct PropertyAction {
    pub node_path: String,
    /// Qualified declaration of the granted operation.
    pub declaration: String,
    pub property: String,
    pub constraint: String,
}

/// A source operation on the node itself. Properties use the ordinary set-property action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeAction {
    #[serde(
        rename = "set-content",
        alias = "set-contents",
        alias = "edit-contents"
    )]
    SetContents,
}

impl NodeAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SetContents => "set-content",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ArgumentEditor {
    SingleLine,
    Multiline,
}

impl ArgumentEditor {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SingleLine => "single-line",
            Self::Multiline => "multiline",
        }
    }
}

/// A format's preferred action for the outline's edit key.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(tag = "verb", content = "property", rename_all = "kebab-case")]
pub enum PrimaryAction {
    #[serde(alias = "set")]
    SetProperty(String),
    #[serde(
        rename = "set-content",
        alias = "set-contents",
        alias = "edit-contents"
    )]
    SetContents,
}

impl From<NodeAction> for PrimaryAction {
    fn from(action: NodeAction) -> Self {
        match action {
            NodeAction::SetContents => Self::SetContents,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct NodeEditDeclaration {
    pub action: PrimaryAction,
    pub editor: ArgumentEditor,
}

/// Exact source span that initializes the editor for this revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeEditRange {
    pub action: NodeAction,
    pub range: Range<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct NodeActionOffer {
    pub node_path: String,
    pub action: NodeAction,
    pub editor: ArgumentEditor,
}

/// Actions offered for the same node and source revision.
#[derive(Default)]
pub struct AvailableActions {
    pub revision: String,
    pub create: Vec<CreateSignature>,
    /// Granted child types whose required initialization could not be resolved.
    pub rejected_creations: BTreeMap<String, String>,
    /// Target whose entire source subtree can be removed.
    pub delete: Option<String>,
    /// Valid direction and sibling pairs for this target and revision.
    pub moves: Vec<SiblingPlacement>,
    pub set_property: Vec<PropertyAction>,
    pub node_edits: Vec<NodeActionOffer>,
}

/// Plugin-supported grants before per-instance restrictions, from the same project snapshot.
pub struct InspectedActions {
    pub supported: AvailableActions,
    pub disabled: BTreeMap<String, BTreeSet<String>>,
}

/// A write has committed even if the following sync failed.
#[derive(Debug)]
pub struct Created {
    pub remapped: BTreeMap<String, String>,
    pub node_path: String,
    pub refresh_error: Option<String>,
}

/// Actions available for the source revision displayed by an interactive caller.
pub trait SourceActions {
    fn project_tags(&self) -> Option<Box<dyn TagHost + Send>> {
        None
    }
    fn available(
        &mut self,
        node: &str,
        revision: &str,
        _active: &dyn Fn() -> bool,
    ) -> io::Result<AvailableActions> {
        Ok(AvailableActions {
            revision: revision.to_owned(),
            delete: None,
            moves: Vec::new(),
            create: self.list(node, revision)?,
            rejected_creations: BTreeMap::new(),
            set_property: self.properties(node, revision)?,
            node_edits: Vec::new(),
        })
    }

    fn inspect_actions(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<InspectedActions> {
        Ok(InspectedActions {
            supported: self.available(node, revision, active)?,
            disabled: BTreeMap::new(),
        })
    }

    /// Inspect grouped choices and standalone actions against the same source revision.
    fn action_choices(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        let snapshot = self.inspect_actions(node, revision, active)?;
        let choices = snapshot.choices(node);
        Ok((snapshot.into_available(node), choices))
    }

    /// Resolve the request without publishing source or project metadata.
    fn preview(
        &mut self,
        _node: &str,
        _revision: &str,
        _request: &PreviewRequest,
    ) -> io::Result<ActionPreview> {
        Err(io::Error::other("action preview is unavailable"))
    }

    /// Recheck the candidate that the caller confirmed, then publish it.
    fn execute_preview(
        &mut self,
        _node: &str,
        _revision: &str,
        _request: &PreviewRequest,
        _digest: &str,
    ) -> io::Result<Created> {
        Err(io::Error::other("action execution is unavailable"))
    }

    fn properties(&mut self, _node: &str, _revision: &str) -> io::Result<Vec<PropertyAction>> {
        Ok(Vec::new())
    }

    fn set_property(
        &mut self,
        _node: &str,
        _revision: &str,
        _property: &str,
        _value: &str,
    ) -> io::Result<Created> {
        Err(io::Error::other("no property edit is available"))
    }

    fn edit_node(
        &mut self,
        _node: &str,
        _revision: &str,
        _action: NodeAction,
        _value: &str,
    ) -> io::Result<Created> {
        Err(io::Error::other("no node edit is available"))
    }

    fn delete(&mut self, _node: &str, _revision: &str) -> io::Result<Created> {
        Err(io::Error::other("no deletion is available"))
    }

    fn list(&mut self, parent: &str, revision: &str) -> io::Result<Vec<CreateSignature>>;

    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        child_type: &str,
        arguments: &[String],
    ) -> io::Result<Created>;

    /// Retry sync for an already committed child without issuing another edit.
    fn refresh(&mut self, node_path: &str) -> io::Result<()>;
}
