//! Commands bind a selection to the existing action and property writers.
use std::io;
mod interaction;
pub use interaction::{Interaction, Question};

use crate::actions::{
    ActionId, ActionPreview, AvailableActions, CreateSignature, Created, PreviewRequest,
    SourceActions, WorkspaceActionOffer,
};
use crate::properties::EditTarget;
use crate::tags::{ActionVerb, ValueType};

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
pub struct Operation(ActionVerb);

impl Operation {
    pub fn new(verb: ActionVerb) -> Self {
        Self(verb)
    }

    pub fn call(self) -> &'static str {
        match self.0 {
            ActionVerb::Workspace => "applyWorkspace(arguments)",
            ActionVerb::CreateNode => "createNode(arguments)",
            ActionVerb::SetProperty => "setProperty(arguments)",
            ActionVerb::AddProperty => "addProperty(arguments)",
            ActionVerb::AppendListItem => "appendListItem(arguments)",
            ActionVerb::UnsetValue => "unsetValue(arguments)",
            ActionVerb::DeleteProperty => "deleteProperty(arguments)",
            ActionVerb::DeleteNode => "deleteNode(arguments)",
            ActionVerb::MoveNode => "moveNode(arguments)",
        }
    }

    fn registered() -> impl Iterator<Item = Self> {
        use ActionVerb::*;
        [
            Workspace,
            CreateNode,
            SetProperty,
            AddProperty,
            AppendListItem,
            UnsetValue,
            DeleteProperty,
            DeleteNode,
            MoveNode,
        ]
        .into_iter()
        .map(Self)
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
        if self.0 != expected {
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

impl Command {
    pub fn discover(
        node: &str,
        available: AvailableActions,
        members: &std::collections::BTreeMap<CommandId, String>,
    ) -> Vec<Self> {
        let mut commands = Vec::new();
        for (id, title) in members {
            let target = if id.as_str() == CREATE && !available.create.is_empty() {
                Target::Create {
                    node: node.into(),
                    choices: available.create.clone(),
                }
            } else if let Some(offer) = available.workspace.iter().find(|offer| {
                offer.id.as_str() == id.as_str()
                    && offer.node_path == node
                    && offer.enabled
                    && !offer.granted_by.is_empty()
            }) {
                Target::Workspace(offer.clone())
            } else {
                continue;
            };
            commands.push(Self {
                id: id.clone(),
                title: title.clone(),
                revision: available.revision.clone(),
                target,
            });
        }
        commands
    }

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
            Target::Create { node, .. } if self.id.as_str() == CREATE => {
                Ok(NodeCommand::create(node, &self.revision))
            }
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

impl<'a> NodeCommand<'a> {
    pub fn create(node: &'a str, revision: &'a str) -> Self {
        Self {
            node,
            revision,
            action: &ActionId::CreateNode,
        }
    }

    fn verb(self, request: &PreviewRequest) -> io::Result<ActionVerb> {
        if self.action != &request.verb {
            return Err(io::Error::other("Wrong action for command"));
        }
        match request.verb {
            ActionId::CreateNode => Ok(ActionVerb::CreateNode),
            ActionId::Workspace(_) => {
                request.workspace_id()?;
                Ok(ActionVerb::Workspace)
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
        self.verb(request)?;
        host.preview(self.node, self.revision, request, active)
    }

    pub fn approve(
        self,
        host: &mut dyn SourceActions,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        let call = match self.action {
            ActionId::CreateNode => Operation::new(ActionVerb::CreateNode),
            ActionId::Workspace(_) => Operation::new(ActionVerb::Workspace),
            _ => return Err(io::Error::other("Unexpected command action")),
        };
        call.execute(self.verb(request)?, || {
            host.execute_preview(self.node, self.revision, request, digest)
        })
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
        let discover = |offer| {
            Command::discover(
                node,
                AvailableActions {
                    workspace: vec![offer],
                    ..Default::default()
                },
                &members,
            )
        };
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
        assert!(Command::discover(node, AvailableActions::default(), &members).is_empty());
        Ok(())
    }

    #[test]
    fn creation_binds_only_permitted_children_and_properties() -> io::Result<()> {
        let members = TagDefinitions::default().commands("system.node", &[]);
        let available = AvailableActions {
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
        let command = Command::discover("lib.rs#impl State", available, &members).remove(0);
        assert!(command.request(&[]).is_err());
        assert!(command.request(&["rust.struct".into()]).is_err());
        let request = command.request(&["rust.fn".into(), "reset".into()])?;
        assert_eq!(request.verb, ActionId::CreateNode);
        assert_eq!(request.initialization[0].value, "reset");
        Ok(())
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
