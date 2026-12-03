//! A tag grants creation of a type. Its format plugin describes the arguments for each invocation.

use std::io;
use std::ops::Range;

use serde::{Deserialize, Serialize};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateSignature {
    pub child_type: String,
    pub arguments: Vec<CreateArgument>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateArgument {
    pub name: String,
    pub required: bool,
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

/// The concrete node path may designate a hidden child of the selected node.
#[derive(Clone, Debug, Serialize)]
pub struct PropertyAction {
    pub node_path: String,
    pub property: String,
    pub constraint: String,
}

/// A format's primary edit on a concrete source node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeAction {
    SetName,
    EditContents,
}

impl NodeAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SetName => "set-name",
            Self::EditContents => "edit-contents",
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct NodeEditDeclaration {
    pub action: NodeAction,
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
pub struct AvailableActions {
    pub revision: String,
    pub create: Vec<CreateSignature>,
    pub set: Vec<PropertyAction>,
    pub node_edits: Vec<NodeActionOffer>,
}

/// A write has committed even if the following sync failed.
#[derive(Debug)]
pub struct Created {
    pub node_path: String,
    pub refresh_error: Option<String>,
}

/// Actions available for the source revision displayed by an interactive caller.
pub trait SourceActions {
    fn available(&mut self, node: &str, revision: &str) -> io::Result<AvailableActions> {
        Ok(AvailableActions {
            revision: revision.to_owned(),
            create: self.list(node, revision)?,
            set: self.properties(node, revision)?,
            node_edits: Vec::new(),
        })
    }

    fn properties(&mut self, _node: &str, _revision: &str) -> io::Result<Vec<PropertyAction>> {
        Ok(Vec::new())
    }

    fn set(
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
