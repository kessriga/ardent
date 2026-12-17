//! Commands bind a selection to the existing action and property writers.
use std::collections::BTreeMap;
use std::io;

use thiserror::Error;

mod interaction;
pub use interaction::{Interaction, Question, Response};

use crate::actions::{
    ActionId, ActionParameter, ActionPreview, AvailableActions, CreateSignature, Created,
    DraftProperty, PreviewRequest, SourceActions, WorkspaceActionOffer,
};
use crate::outline::Node;
use crate::properties::{EditKind, EditTarget};
use crate::tags::{ActionVerb, TagDefinitions, ValueType};

#[derive(Debug, Error)]
pub enum CommandError {
    #[error("Command cancelled")]
    Cancelled,
    #[error("{0}")]
    Unavailable(&'static str),
    #[error("{0}")]
    Arguments(String),
    #[error("Invalid command interaction")]
    Interaction,
    #[error(transparent)]
    Host(#[from] io::Error),
}

impl From<CommandError> for io::Error {
    fn from(error: CommandError) -> Self {
        match error {
            CommandError::Host(error) => error,
            CommandError::Cancelled => io::Error::new(io::ErrorKind::Interrupted, error),
            _ => io::Error::other(error),
        }
    }
}

pub const CREATE: &str = "system.create";

/// The kind of reference distinguishes a command from the action with the same name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommandId(String);

impl CommandId {
    pub fn new(id: &str) -> Option<Self> {
        ActionId::is_workspace_id(id).then(|| Self(id.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for CommandId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, ">{}", self.0)
    }
}

/// Only registered functions can consume the arguments bound by an action signature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    verb: ActionVerb,
    call: &'static str,
}

impl Operation {
    pub(crate) const fn new(verb: ActionVerb, call: &'static str) -> Self {
        Self { verb, call }
    }

    pub fn call(self) -> &'static str {
        self.call
    }

    fn registered() -> impl Iterator<Item = Self> {
        crate::tags::ACTION_CALLS.iter().copied()
    }

    pub(crate) fn implements(self, verb: ActionVerb) -> bool {
        self.verb == verb
    }

    pub fn function_names() -> Vec<String> {
        Self::registered()
            .filter_map(|op| op.call().split_once('(').map(|(name, _)| name.to_owned()))
            .collect()
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::registered().find(|op| op.call() == text)
    }

    pub fn execute<T>(
        self,
        expected: ActionVerb,
        run: impl FnOnce() -> io::Result<T>,
    ) -> io::Result<T> {
        if !self.implements(expected) {
            return Err(CommandError::Unavailable("Action call does not match its grant").into());
        }
        run()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PropertyCommand {
    pub revision: String,
    pub arguments: Vec<ActionParameter>,
}

/// A resolved command for one revision. The host rechecks permissions at publication.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    id: CommandId,
    title: String,
    revision: String,
    target: Target,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Create {
        node: String,
        choices: Vec<CreateSignature>,
    },
    Workspace(WorkspaceActionOffer),
    Property {
        arguments: Vec<ActionParameter>,
        declaration: String,
        kind: ValueType,
        edit: Box<EditTarget>,
    },
}

/// Inherited membership for a selection, captured before a background lookup or prompt.
#[derive(Clone)]
pub struct NodeCommands {
    node: String,
    revision: String,
    members: BTreeMap<CommandId, String>,
}

impl NodeCommands {
    pub fn for_node(
        node: &Node,
        revision: &str,
        definitions: &TagDefinitions,
        tags: &[String],
    ) -> Self {
        Self::new(&node.path, revision, definitions, &node.type_tag, tags)
    }

    fn new(
        node: &str,
        revision: &str,
        definitions: &TagDefinitions,
        base: &str,
        tags: &[String],
    ) -> Self {
        Self {
            node: node.into(),
            revision: revision.into(),
            members: definitions.commands(base, tags),
        }
    }

    pub fn discover(&self, available: AvailableActions) -> Vec<Command> {
        if available.node_path != self.node || available.revision != self.revision {
            return Vec::new();
        }
        let mut commands: Vec<_> = self
            .creation(available.create)
            .into_iter()
            .chain(
                available
                    .workspace
                    .into_iter()
                    .filter_map(|offer| self.workspace(offer)),
            )
            .collect();
        commands.sort_by(|a, b| a.id.cmp(&b.id));
        commands.dedup_by(|a, b| a.id == b.id);
        commands
    }

    pub fn create(&self, host: &mut dyn SourceActions) -> Result<Option<Command>, CommandError> {
        if !self.members.keys().any(|id| id.as_str() == CREATE) {
            return Err(CommandError::Unavailable(
                "Create command unavailable on this node",
            ));
        }
        Ok(self.creation(host.list(&self.node, &self.revision)?))
    }

    pub fn semantic_rename(
        &self,
        host: &mut dyn SourceActions,
        active: &dyn Fn() -> bool,
    ) -> Result<Command, CommandError> {
        let offer = host.semantic_rename(&self.node, &self.revision, active)?;
        if !matches!(offer.arguments.as_slice(), [name] if name.name == "new-name") {
            return Err(CommandError::Unavailable(
                "Semantic rename requires one new-name argument.",
            ));
        }
        self.workspace(offer).ok_or(CommandError::Unavailable(
            "Semantic rename is unavailable on this node.",
        ))
    }

    fn creation(&self, choices: Vec<CreateSignature>) -> Option<Command> {
        if choices.is_empty() {
            return None;
        }
        self.resolve(
            CommandId::new(CREATE)?,
            Target::Create {
                node: self.node.clone(),
                choices,
            },
        )
    }

    fn workspace(&self, offer: WorkspaceActionOffer) -> Option<Command> {
        let ActionId::Workspace(id) = &offer.id else {
            return None;
        };
        if offer.node_path != self.node || !offer.enabled || offer.granted_by.is_empty() {
            return None;
        }
        self.resolve(CommandId::new(id)?, Target::Workspace(offer))
    }

    fn resolve(&self, id: CommandId, target: Target) -> Option<Command> {
        let title = self.members.get(&id)?.clone();
        Some(Command {
            id,
            title,
            revision: self.revision.clone(),
            target,
        })
    }
}

impl Command {
    pub fn id(&self) -> &CommandId {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn target(&self) -> &Target {
        &self.target
    }

    pub fn into_target(self) -> Target {
        self.target
    }

    pub fn property(
        id: CommandId,
        title: String,
        revision: &str,
        provider: &PropertyCommand,
        declaration: &str,
        kind: ValueType,
        mut edit: EditTarget,
    ) -> Self {
        edit.kind = EditKind::Command {
            id: id.clone(),
            revision: revision.into(),
            provider: provider.revision.clone(),
            declaration: declaration.into(),
            kind,
            writer: Box::new(edit.kind),
        };
        Self {
            id,
            title,
            revision: revision.into(),
            target: Target::Property {
                arguments: provider.arguments.clone(),
                declaration: declaration.into(),
                kind,
                edit: Box::new(edit),
            },
        }
    }

    /// Bind typed arguments, preserving outstanding creation properties for the existing draft editor.
    pub fn request(&self, values: &[String]) -> Result<PreviewRequest, CommandError> {
        let (verb, arguments, initialization, scope) = match &self.target {
            Target::Create { node, choices } if self.id.as_str() == CREATE => {
                let (child, values) = values
                    .split_first()
                    .ok_or_else(|| CommandError::Arguments("Missing child type".into()))?;
                let signature = choices
                    .iter()
                    .find(|s| s.child_type == *child)
                    .ok_or(CommandError::Unavailable("Child type is unavailable"))?;
                let bindings = signature
                    .bind_positional(values)
                    .map_err(CommandError::Arguments)?;
                let scope = (!bindings.is_empty())
                    .then(|| signature.scope(node, &self.revision))
                    .transpose()?;
                (ActionId::CreateNode, vec![child.clone()], bindings, scope)
            }
            Target::Workspace(offer) => (offer.id.clone(), values.to_vec(), vec![], None),
            _ => {
                return Err(CommandError::Unavailable(
                    "Command needs a different target",
                ));
            }
        };
        let request = PreviewRequest {
            verb,
            arguments,
            initialization,
            scope,
        };
        self.node_command()?.validate(&request)?;
        Ok(request)
    }
}

/// Keep the action, node and source revision together across preview and approval.
#[derive(Clone, Copy)]
pub struct NodeCommand<'a> {
    node: &'a str,
    command: &'a Command,
    draft_fields: Option<&'a [DraftProperty]>,
}

impl Command {
    pub fn node_command(&self) -> Result<NodeCommand<'_>, CommandError> {
        let node = match &self.target {
            Target::Create { node, .. } => node,
            Target::Workspace(offer) => &offer.node_path,
            Target::Property { .. } => {
                return Err(CommandError::Unavailable("Node command unavailable"));
            }
        };
        Ok(NodeCommand {
            node,
            command: self,
            draft_fields: None,
        })
    }
}

impl<'a> NodeCommand<'a> {
    /// Include fields returned by earlier creation previews. The host checks the candidate scope.
    pub fn with_draft_fields(mut self, fields: &'a [DraftProperty]) -> Self {
        self.draft_fields = Some(fields);
        self
    }

    fn validate(self, request: &PreviewRequest) -> Result<(), CommandError> {
        match &self.command.target {
            Target::Create { choices, .. } if request.verb == ActionId::CreateNode => {
                let [child] = request.arguments.as_slice() else {
                    return Err(CommandError::Arguments("Expected one child type".into()));
                };
                let signature = choices
                    .iter()
                    .find(|s| s.child_type == *child)
                    .ok_or(CommandError::Unavailable("Child type is unavailable"))?;
                let mut extended;
                let signature = if let Some(scope) = &request.scope {
                    let fields = match self.draft_fields {
                        Some(fields) => fields,
                        None if *scope == signature.scope(self.node, &self.command.revision)? => {
                            &[]
                        }
                        None => return Err(CommandError::Interaction),
                    };
                    extended = signature.clone();
                    for field in fields {
                        if !signature.properties.iter().any(|original| {
                            original.owner == field.owner
                                && original.declaration == field.declaration
                        }) {
                            extended.properties.push(field.clone());
                        }
                    }
                    &extended
                } else {
                    signature
                };
                signature
                    .resolve_values(&request.initialization)
                    .map_err(CommandError::Arguments)?;
            }
            Target::Workspace(offer) if request.verb == offer.id => {
                request.workspace_id()?;
                WorkspaceActionOffer::authorize(
                    std::slice::from_ref(offer),
                    self.command.id.as_str(),
                    self.node,
                    &request.arguments,
                )
                .map_err(|e| CommandError::Arguments(e.to_string()))?;
            }
            _ => return Err(CommandError::Unavailable("Wrong action for command")),
        }
        Ok(())
    }

    pub fn preview(
        self,
        host: &mut dyn SourceActions,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> Result<ActionPreview, CommandError> {
        self.validate(request)?;
        Ok(host.preview(self.node, self.command.revision.as_str(), request, active)?)
    }

    pub fn approve(
        self,
        host: &mut dyn SourceActions,
        request: &PreviewRequest,
        digest: &str,
    ) -> Result<Created, CommandError> {
        self.validate(request)?;
        Ok(host.execute_preview(self.node, self.command.revision.as_str(), request, digest)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::{FormatTag, TagDefinitions};
    use std::collections::BTreeMap;

    #[test]
    fn inherited_membership_never_grants_an_action() -> io::Result<()> {
        let mut definitions = TagDefinitions::default();
        let id = "rust.rename";
        let owner = FormatTag {
            commands: BTreeMap::from([(id.into(), "Rename".into())]),
            ..Default::default()
        };
        definitions.extend_format_metadata(BTreeMap::from([
            ("rust.fn".into(), owner.clone()),
            ("rust.item".into(), owner),
            (
                id.into(),
                FormatTag {
                    is_node: false,
                    type_tag: Some("system.action".into()),
                    ..Default::default()
                },
            ),
        ]));
        let members = definitions.commands("rust.fn", &["rust.item".into()]);
        assert_eq!(members.len(), 2);
        let node = "lib.rs#fn read";
        let offer = WorkspaceActionOffer {
            destination_effects: Default::default(),
            id: ActionId::Workspace(id.into()),
            node_path: node.into(),
            enabled: true,
            granted_by: vec!["rust.fn".into()],
            arguments: vec![],
            result: "workspace".into(),
        };
        let selection = NodeCommands::new(
            node,
            "revision",
            &definitions,
            "rust.fn",
            &["rust.item".into()],
        );
        let discover = |offer| {
            selection.discover(AvailableActions {
                node_path: node.into(),
                revision: "revision".into(),
                workspace: vec![offer],
                ..Default::default()
            })
        };
        assert!(
            NodeCommands::new(node, "revision", &definitions, "system.node", &[])
                .workspace(offer.clone())
                .is_none()
        );
        let mut offered = discover(offer.clone());
        assert_eq!(offered.len(), 1);
        let mut command = offered.remove(0);
        assert_eq!(command.id.to_string(), ">rust.rename");
        assert_eq!(definitions.declaration_label(id), "@rust.rename");
        assert_eq!(command.request(&[])?.verb, offer.id);
        assert!(command.request(&["unexpected".into()]).is_err());
        let mut forged = command.request(&[])?;
        forged.arguments.push("extra".into());
        assert!(command.node_command()?.validate(&forged).is_err());
        let denied = WorkspaceActionOffer {
            enabled: false,
            ..offer
        };
        assert!(discover(denied.clone()).is_empty());
        command.target = Target::Workspace(denied);
        assert!(command.request(&[]).is_err());
        assert!(selection.discover(AvailableActions::default()).is_empty());
        Ok(())
    }

    #[test]
    fn creation_binds_only_permitted_children_and_properties() -> io::Result<()> {
        let node = "lib.rs#impl State";
        let definitions = TagDefinitions::default();
        let selection =
            |path, revision, base| NodeCommands::new(path, revision, &definitions, base, &[]);
        let available = || AvailableActions {
            node_path: node.into(),
            revision: "same-file".into(),
            create: vec![CreateSignature {
                requirements_revision: String::new(),
                child_type: "rust.fn".into(),
                nodes: vec![],
                properties: vec![DraftProperty {
                    stored: false,
                    owner: ".".into(),
                    declaration: "rust.fn.name".into(),
                    description: None,
                    value_type: ValueType::String,
                    allowed_values: None,
                    constraint: None,
                    suggestion: None,
                    default_value: None,
                    required: true,
                }],
            }],
            ..Default::default()
        };
        for other in [
            selection("lib.rs#impl State/fn denied", "same-file", "system.node"),
            selection(node, "old", "system.node"),
            selection(node, "same-file", "system.tag"),
        ] {
            assert!(other.discover(available()).is_empty());
        }
        let command = selection(node, "same-file", "system.node")
            .discover(available())
            .remove(0);
        assert!(command.request(&[]).is_err());
        assert!(command.request(&["rust.struct".into()]).is_err());
        let request = command.request(&["rust.fn".into(), "reset".into()])?;
        assert_eq!(request.verb, ActionId::CreateNode);
        assert_eq!(request.initialization[0].value, "reset");
        let signature = &available().create[0];
        assert_eq!(request.scope, Some(signature.scope(node, "same-file")?));
        assert!(command.request(&["rust.fn".into()])?.scope.is_none());
        let run = command.node_command()?;
        run.validate(&request)?;
        let mut scoped = request.clone();
        scoped.scope = Some(signature.scope(node, "other-revision")?);
        assert!(run.validate(&scoped).is_err());
        scoped.scope = Some("candidate".into());
        let mut field = available().create[0].properties[0].clone();
        field.owner = "child".into();
        field.stored = true;
        let mut binding = scoped.initialization[0].clone();
        binding.owner = field.owner.clone();
        scoped.initialization.push(binding);
        assert!(run.validate(&scoped).is_err());
        assert!(run.with_draft_fields(&[]).validate(&scoped).is_err());
        run.with_draft_fields(&[field]).validate(&scoped)?;
        let mut altered = request;
        altered.initialization[0].value.clear();
        assert!(run.validate(&altered).is_err());
        altered.arguments[0] = "rust.struct".into();
        altered.initialization.clear();
        assert!(run.validate(&altered).is_err());
        Ok(())
    }

    #[test]
    fn formula_values_require_pure_cel_without_evaluating_it() {
        for invalid in [
            "",
            "(((",
            "deleteNode(arguments)",
            "true ? 1 : setProperty(arguments)",
        ] {
            assert!(ValueType::Formula.parse(invalid).is_none(), "{invalid}");
        }
        for pure in ["node.name", "nextDate(node.due)", "'deleteNode(arguments)'"] {
            assert!(ValueType::Formula.parse(pure).is_some(), "{pure}");
        }
    }

    #[test]
    fn only_a_single_registered_effect_can_execute() -> io::Result<()> {
        for text in [
            "setProperty(arguments);deleteNode(arguments)",
            "createNode(setProperty(arguments))",
            "unknown(arguments)",
            "nextDate(arguments)",
        ] {
            assert!(ValueType::Operation.parse(text).is_none());
        }
        let call = Operation::parse("setProperty(arguments)").expect("registered call");
        let mut writes = 0;
        assert!(
            call.execute(ActionVerb::DeleteNode, || {
                writes += 1;
                Ok(())
            })
            .is_err()
        );
        assert_eq!(writes, 0);
        call.execute(ActionVerb::SetProperty, || {
            writes += 1;
            Ok(())
        })?;
        assert_eq!(writes, 1);
        Ok(())
    }
}
