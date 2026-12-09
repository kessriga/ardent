use std::io::{self, Write};
use std::path::Path;

use ardent_core::actions::{PreviewRequest, PropertyBinding};
use ardent_core::tags::ActionVerb;
use clap::Subcommand;

use crate::sync::{self, Project};

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List permitted actions and their ordered arguments for a node path.
    List {
        node_path: String,
        /// Print a revision that action run can require.
        #[arg(long)]
        with_revision: bool,
    },
    /// Preview an action without writing, reporting any missing properties or the verified result.
    Preview {
        node_path: String,
        #[arg(long)]
        revision: Option<String>,
        #[command(flatten)]
        bindings: Bindings,
        #[command(subcommand)]
        action: Action,
    },
    /// Execute a complete action without interactive input.
    Run {
        node_path: String,
        /// Require the source and owning format seen by action list.
        #[arg(long)]
        revision: Option<String>,
        #[command(flatten)]
        bindings: Bindings,
        /// Publish only the exact result returned by the completed preview.
        #[arg(long)]
        digest: Option<String>,
        #[command(subcommand)]
        action: Action,
    },
}

#[derive(clap::Args)]
pub(crate) struct Bindings {
    /// Scope returned by preview for this target and revision.
    #[arg(long)]
    scope: Option<String>,
    /// JSON object containing a draft owner, qualified declaration and value. Repeat for each binding.
    #[arg(long = "initialize", value_parser = parse_binding)]
    initialization: Vec<PropertyBinding>,
}

#[derive(Subcommand)]
pub(crate) enum Action {
    /// Remove the selected node and all its descendants.
    #[command(alias = "delete")]
    DeleteNode,
    /// Place the selected subtree immediately before or after a sibling node path.
    MoveNode { direction: String, sibling: String },
    /// Replace the selected node's editable contents.
    #[command(name = "set-content", aliases = ["set-contents", "edit-contents"])]
    SetContents {
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Set a granted source property on this node.
    SetProperty { property: String, value: String },
    /// Create a child of this type with initialization values in preview order.
    #[command(alias = "create")]
    CreateNode {
        #[arg(value_name = "child-type")]
        child_type: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
}

fn parse_binding(text: &str) -> Result<PropertyBinding, String> {
    serde_json::from_str(text).map_err(|error| error.to_string())
}

impl Action {
    fn request(
        self,
        selection: &mut sync::actions::Selection,
        target: &str,
        scope: Option<String>,
        initialization: Vec<PropertyBinding>,
    ) -> io::Result<PreviewRequest> {
        let (verb, arguments) = match self {
            Self::CreateNode {
                child_type,
                arguments,
            } => {
                if !arguments.is_empty() {
                    if scope.is_some() || !initialization.is_empty() {
                        return Err(io::Error::other(
                            "Use positional values or scoped property bindings, not both",
                        ));
                    }
                    return selection.positional_create(target, &child_type, &arguments);
                }
                (ActionVerb::CreateNode, vec![child_type])
            }
            Self::MoveNode { direction, sibling } => {
                (ActionVerb::MoveNode, vec![direction, sibling])
            }
            Self::DeleteNode => (ActionVerb::DeleteNode, vec![]),
            Self::SetContents { value } => (ActionVerb::SetContents, vec![value]),
            Self::SetProperty { property, value } => {
                (ActionVerb::SetProperty, vec![property, value])
            }
        };
        Ok(PreviewRequest {
            verb,
            arguments,
            initialization,
            scope,
        })
    }
}

pub(crate) fn run(dir: &Path, command: Command) -> Result<(), String> {
    let project = Project::new(sync::find_root(dir).map_err(|error| error.to_string())?);
    let mut output = io::stdout().lock();
    match command {
        Command::List {
            node_path,
            with_revision,
        } => {
            let actions = project
                .available_actions(&node_path, None, None)
                .map_err(|e| e.to_string())?;
            if with_revision {
                writeln!(output, "revision {}", actions.revision).map_err(|e| e.to_string())?;
            }
            for signature in actions.create {
                writeln!(output, "create-node {}", signature.child_type)
                    .map_err(|e| e.to_string())?;
            }
            for (child, reason) in actions.rejected_creations {
                writeln!(output, "unavailable create-node {child}: {reason}")
                    .map_err(|e| e.to_string())?;
            }
            let mut names = std::collections::BTreeMap::new();
            for action in &actions.set_property {
                *names
                    .entry((&action.node_path, &action.property))
                    .or_insert(0usize) += 1;
            }
            for action in &actions.set_property {
                let key = if names[&(&action.node_path, &action.property)] > 1 {
                    &action.declaration
                } else {
                    &action.property
                };
                writeln!(
                    output,
                    "set-property {} <value> on {} ({})",
                    key, action.node_path, action.constraint
                )
                .map_err(|e| e.to_string())?;
            }
            for placement in actions.moves {
                writeln!(
                    output,
                    "move-node {} {:?} on {node_path} (this node and all its descendants)",
                    placement.direction.as_str(),
                    placement.sibling
                )
                .map_err(|e| e.to_string())?;
            }
            if let Some(target) = actions.delete {
                writeln!(
                    output,
                    "delete-node on {target} (this node and all its descendants)"
                )
                .map_err(|e| e.to_string())?;
            }
            for edit in actions.node_edits {
                writeln!(
                    output,
                    "{} <value> on {} ({})",
                    edit.action.as_str(),
                    edit.node_path,
                    edit.editor.as_str()
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Command::Preview {
            node_path,
            revision,
            bindings,
            action,
        } => {
            let mut selection = project
                .select(&node_path, revision.as_deref(), None)
                .map_err(|e| e.to_string())?;
            let request = action
                .request(
                    &mut selection,
                    &node_path,
                    bindings.scope,
                    bindings.initialization,
                )
                .map_err(|e| e.to_string())?;
            let preview = selection
                .public_preview(&node_path, &request, &|| true)
                .map_err(|e| e.to_string())?;
            serde_json::to_writer_pretty(&mut output, &preview).map_err(|e| e.to_string())?;
            writeln!(output).map_err(|e| e.to_string())?;
        }
        Command::Run {
            node_path,
            revision,
            digest,
            bindings,
            action,
        } => {
            let mut selection = project
                .select(&node_path, revision.as_deref(), None)
                .map_err(|e| e.to_string())?;
            let request = action
                .request(
                    &mut selection,
                    &node_path,
                    bindings.scope,
                    bindings.initialization,
                )
                .map_err(|e| e.to_string())?;
            let operation = match request.verb {
                ActionVerb::MoveNode => "Moved subtree:",
                ActionVerb::DeleteNode => "Deleted subtree. Surviving parent:",
                ActionVerb::CreateNode => "Created",
                _ => "Updated",
            };
            let (changed, revision, _) = selection
                .commit(&project, |selected| {
                    if let Some(digest) = &digest {
                        return selected.confirmed_action(&node_path, &request, digest, &|| true);
                    }
                    selected
                        .preview_action(&node_path, &request, &|| true)?
                        .require_complete()
                })
                .map_err(|e| e.to_string())?;
            if let Some(error) = changed.refresh_error {
                let retry = if request.verb == ActionVerb::MoveNode {
                    ". Run ardent sync to finish this move."
                } else {
                    ""
                };
                return Err(format!(
                    "{operation} {}. Sync failed: {error}{retry}",
                    changed.node_path
                ));
            }
            writeln!(output, "{}", changed.node_path).map_err(|e| e.to_string())?;
            if request.verb == ActionVerb::MoveNode {
                writeln!(output, "revision {revision}").map_err(|e| e.to_string())?;
            }
        }
    }
    Ok(())
}
