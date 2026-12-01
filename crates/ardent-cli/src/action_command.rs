use std::io::{self, Write};
use std::path::Path;

use clap::Subcommand;

use crate::sync::{self, actions::Project};

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List permitted actions and their ordered arguments for a node path.
    List { node_path: String },
    /// Execute a complete action without interactive input.
    Run {
        node_path: String,
        #[command(subcommand)]
        action: Action,
    },
}

#[derive(Subcommand)]
pub(crate) enum Action {
    /// Create a child of this type using the format plugin's arguments.
    Create {
        child_type: String,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        arguments: Vec<String>,
    },
}

pub(crate) fn run(dir: &Path, command: Command) -> Result<(), String> {
    let project = Project(sync::find_root(dir).map_err(|error| error.to_string())?);
    let mut output = io::stdout().lock();
    match command {
        Command::List { node_path } => {
            for signature in project
                .discover(&node_path, None)
                .map_err(|e| e.to_string())?
            {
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
        }
        Command::Run {
            node_path,
            action:
                Action::Create {
                    child_type,
                    arguments,
                },
        } => {
            let created = project
                .execute(&node_path, None, &child_type, &arguments)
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
