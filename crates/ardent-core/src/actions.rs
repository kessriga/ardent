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
mod id;
mod placement;
mod preview;
mod workspace;
pub use choices::ActionChoice;
pub use id::ActionId;
pub use placement::{MoveDirection, MoveTarget, SiblingPlacement};
pub use preview::{
    ActionPreview, CreateSignature, DraftNode, DraftProperty, Initialization, PreviewRequest,
    PropertyBinding,
};
pub use workspace::{ReplacementContent, ReviewedMove, ReviewedReplacement, WorkspaceActionOffer};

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

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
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
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct NodeEditDeclaration {
    pub action: PrimaryAction,
    pub editor: ArgumentEditor,
}

/// Actions offered for the same node and source revision.
#[derive(Default)]
pub struct AvailableActions {
    pub node_path: String,
    pub revision: String,
    pub workspace: Vec<WorkspaceActionOffer>,
    pub create: Vec<CreateSignature>,
    /// Failed preconditions by receiver and qualified action choice.
    pub blocked: BTreeMap<String, BTreeMap<String, String>>,
    /// Granted child types whose required initialization could not be resolved.
    pub rejected_creations: BTreeMap<String, String>,
    /// Target whose entire source subtree can be removed.
    pub delete: Option<String>,
    /// Valid direction and sibling pairs for this target and revision.
    pub moves: Vec<SiblingPlacement>,
    pub set_property: Vec<PropertyAction>,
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
    fn semantic_rename(
        &mut self,
        _node: &str,
        _revision: &str,
        _active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceActionOffer> {
        Err(io::Error::other(
            "Semantic rename is unavailable on this node",
        ))
    }

    /// Server refactorings for this selection, for display in the picker.
    fn refactorings(
        &mut self,
        _node: &str,
        _revision: &str,
        _active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        Ok(Vec::new())
    }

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
            node_path: node.to_owned(),
            revision: revision.to_owned(),
            workspace: Vec::new(),
            delete: None,
            moves: Vec::new(),
            create: self.list(node, revision)?,
            blocked: Default::default(),
            rejected_creations: BTreeMap::new(),
            set_property: self.properties(node, revision)?,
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
        _active: &dyn Fn() -> bool,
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
