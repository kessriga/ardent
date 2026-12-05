use std::io::{self, Write};
use std::path::Path;

use ardent_core::actions::NodeAction;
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
    /// Execute a complete action without interactive input.
    Run {
        node_path: String,
        /// Require the source and owning format seen by action list.
        #[arg(long)]
        revision: Option<String>,
        #[command(subcommand)]
        action: Action,
    },
}

#[derive(Subcommand)]
pub(crate) enum Action {
    /// Remove the selected node and all its descendants.
    #[command(alias = "delete")]
    DeleteNode,
    /// Replace the selected node's editable contents.
    #[command(alias = "edit-contents")]
    SetContents {
        #[arg(allow_hyphen_values = true)]
        value: String,
    },
    /// Set a granted source property on this node.
    SetProperty { property: String, value: String },
    /// Create a child of this type using the format plugin's arguments.
    #[command(alias = "create")]
    CreateNode {
        #[arg(value_name = "child-type")]
        child_type: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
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
                let mut line = format!("create-node {}", signature.child_type);
                for arg in signature.arguments {
                    if arg.required {
                        line.push_str(&format!(" <{}>", arg.name));
                    } else {
                        line.push_str(&format!(" [{}]", arg.name));
                    }
                }
                writeln!(output, "{line}").map_err(|e| e.to_string())?;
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
        Command::Run {
            node_path,
            revision,
            action,
        } => {
            let revision = revision.as_deref();
            let (changed, operation) = match action {
                Action::DeleteNode => (
                    project
                        .delete_at(&node_path, revision, None)
                        .map(|result| result.0),
                    "Deleted subtree. Surviving parent:",
                ),
                Action::CreateNode {
                    child_type,
                    arguments,
                } => (
                    project.execute(&node_path, revision, &child_type, &arguments),
                    "Created",
                ),
                Action::SetProperty { property, value } => (
                    project
                        .set_property_at(&node_path, revision, &property, &value)
                        .map(|r| r.0),
                    "Updated",
                ),
                Action::SetContents { value } => (
                    project
                        .edit_node_at(&node_path, revision, NodeAction::SetContents, &value, None)
                        .map(|r| r.0),
                    "Updated",
                ),
            };
            let changed = changed.map_err(|e| e.to_string())?;
            if let Some(error) = changed.refresh_error {
                return Err(format!(
                    "{operation} {}. Sync failed: {error}",
                    changed.node_path
                ));
            }
            writeln!(output, "{}", changed.node_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
