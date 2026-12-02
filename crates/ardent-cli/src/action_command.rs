use std::io::{self, Write};
use std::path::Path;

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
    /// Set a granted source property on this node.
    Set { property: String, value: String },
    /// Create a child of this type using the format plugin's arguments.
    Create {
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
                let mut line = format!("create {}", signature.child_type);
                for arg in signature.arguments {
                    if arg.required {
                        line.push_str(&format!(" <{}>", arg.name));
                    } else {
                        line.push_str(&format!(" [{}]", arg.name));
                    }
                }
                writeln!(output, "{line}").map_err(|e| e.to_string())?;
            }
            for action in actions.set {
                writeln!(
                    output,
                    "set {} <value> on {} ({})",
                    action.property, action.node_path, action.constraint
                )
                .map_err(|e| e.to_string())?;
            }
        }
        Command::Run {
            node_path,
            revision,
            action: Action::Set { property, value },
        } => {
            let (changed, _) = project
                .set_at(&node_path, revision.as_deref(), &property, &value)
                .map_err(|e| e.to_string())?;
            if let Some(error) = changed.refresh_error {
                return Err(format!(
                    "Updated {}. Sync failed: {error}",
                    changed.node_path
                ));
            }
            writeln!(output, "{}", changed.node_path).map_err(|e| e.to_string())?;
        }
        Command::Run {
            node_path,
            revision,
            action:
                Action::Create {
                    child_type,
                    arguments,
                },
        } => {
            let created = project
                .execute(&node_path, revision.as_deref(), &child_type, &arguments)
                .map_err(|e| e.to_string())?;
            if let Some(error) = created.refresh_error {
                return Err(format!(
                    "Created {}. Sync failed: {error}",
                    created.node_path
                ));
            }
            writeln!(output, "{}", created.node_path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
