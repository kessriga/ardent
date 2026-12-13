//! Commands bind a selection to the existing action and property writers.
use std::collections::BTreeMap;
use std::io;

mod interaction;
pub use interaction::{Interaction, Question};

use crate::actions::{
    ActionId, ActionPreview, AvailableActions, CreateSignature, Created, PreviewRequest,
    SourceActions, WorkspaceActionOffer,
};
use crate::properties::EditTarget;
use crate::tags::{ActionVerb, TagDefinitions, ValueType};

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
            return Err(io::Error::other("Action call does not match its grant"));
        }
        run()
    }
}

/// A resolved command for one revision. The host rechecks permissions at publication.
#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub id: CommandId,
    pub title: String,
    pub revision: String,
    pub target: Target,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Create {
        node: String,
        choices: Vec<CreateSignature>,
    },
    Workspace(WorkspaceActionOffer),
    Property {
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
    pub fn new(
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

    pub fn create(&self, host: &mut dyn SourceActions) -> io::Result<Option<Command>> {
        if !self.members.keys().any(|id| id.as_str() == CREATE) {
            return Err(io::Error::other("Create command unavailable on this node"));
        }
        Ok(self.creation(host.list(&self.node, &self.revision)?))
    }

    pub fn semantic_rename(
        &self,
        host: &mut dyn SourceActions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Command> {
        let offer = host.semantic_rename(&self.node, &self.revision, active)?;
        if !matches!(offer.arguments.as_slice(), [name] if name.name == "new-name") {
            return Err(io::Error::other(
                "Semantic rename requires one new-name argument.",
            ));
        }
        self.workspace(offer)
            .ok_or_else(|| io::Error::other("Semantic rename is unavailable on this node."))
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
    /// Bind typed arguments, preserving outstanding creation properties for the existing draft editor.
    pub fn request(&self, values: &[String]) -> io::Result<PreviewRequest> {
        let (verb, arguments, initialization) = match &self.target {
            Target::Create { choices, .. } if self.id.as_str() == CREATE => {
                let (child, values) = values
                    .split_first()
                    .ok_or_else(|| io::Error::other("Missing child type"))?;
                let signature = choices
                    .iter()
                    .find(|s| s.child_type == *child)
                    .ok_or_else(|| io::Error::other("Child type is unavailable"))?;
                let bindings = signature
                    .bind_positional(values)
                    .map_err(io::Error::other)?;
                signature
                    .resolve_values(&bindings)
                    .map_err(io::Error::other)?;
                (ActionId::CreateNode, vec![child.clone()], bindings)
            }
            Target::Workspace(offer) => {
                WorkspaceActionOffer::authorize(
                    std::slice::from_ref(offer),
                    self.id.as_str(),
                    &offer.node_path,
                    values,
                )?;
                (offer.id.clone(), values.to_vec(), vec![])
            }
            _ => return Err(io::Error::other("Command needs a different target")),
        };
        Ok(PreviewRequest {
            verb,
            arguments,
            initialization,
            scope: None,
        })
    }
}

/// Keep the action, node and source revision together across preview and approval.
#[derive(Clone, Copy)]
pub struct NodeCommand<'a> {
    node: &'a str,
    revision: &'a str,
    action: &'a ActionId,
}

impl Command {
    pub fn node_command(&self) -> io::Result<NodeCommand<'_>> {
        match &self.target {
            Target::Create { node, .. } if self.id.as_str() == CREATE => Ok(NodeCommand {
                node,
                revision: &self.revision,
                action: &ActionId::CreateNode,
            }),
            Target::Workspace(offer)
                if offer.id.as_str() == self.id.as_str()
                    && offer.enabled
                    && !offer.granted_by.is_empty() =>
            {
                Ok(NodeCommand {
                    node: &offer.node_path,
                    revision: &self.revision,
                    action: &offer.id,
                })
            }
            _ => Err(io::Error::other("Node command unavailable")),
        }
    }
}

impl NodeCommand<'_> {
    fn validate(self, request: &PreviewRequest) -> io::Result<()> {
        if self.action != &request.verb {
            return Err(io::Error::other("Wrong action for command"));
        }
        match request.verb {
            ActionId::CreateNode => Ok(()),
            ActionId::Workspace(_) => {
                request.workspace_id()?;
                Ok(())
            }
            _ => Err(io::Error::other("Unexpected command action")),
        }
    }

    pub fn preview(
        self,
        host: &mut dyn SourceActions,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        self.validate(request)?;
        host.preview(self.node, self.revision, request, active)
    }

    pub fn approve(
        self,
        host: &mut dyn SourceActions,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        self.validate(request)?;
        host.execute_preview(self.node, self.revision, request, digest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::DraftProperty;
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
