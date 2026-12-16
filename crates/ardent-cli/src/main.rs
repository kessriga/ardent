mod action_command;
mod agent;
mod browse;
mod config_edit;
mod execution;
mod init;
mod picker;
mod plugin;
mod plugin_command;
mod project_root;
mod property_formulas;
mod release;
mod staging;
mod sync;
mod tracked;
mod update;
#[cfg(windows)]
mod windows_access;
mod xdg;

use std::env;
use std::fmt;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

/// A terminal outliner for structured text. Run without a command to browse the project.
#[derive(Parser)]
#[command(name = "ardent", version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Discover and run a permitted source action on a node.
    Action {
        #[command(subcommand)]
        command: action_command::Command,
    },
    /// Choose the plugins enabled in a new or existing project
    Init,
    /// Manage installed user and project plugins
    Plugin {
        #[command(subcommand)]
        command: Option<plugin_command::Command>,
    },
    /// Migrate built-in tag references in an existing project to the system namespace
    MigrateSystemTags,
    /// Bring the structure of each tracked source file in `.ardent/cache/` up to date
    Sync,
    /// Replace installed release plugins with the copies bundled with this executable
    Update,
    /// Browse the project, or open a single source file directly
    Browse { file: Option<PathBuf> },
}

fn main() -> ExitCode {
    if env::args_os().nth(1).as_deref() == Some(sync::actions::move_worker::ARG.as_ref()) {
        return sync::actions::move_worker::serve().map_or_else(fail, |()| ExitCode::SUCCESS);
    }
    let command = Cli::parse()
        .command
        .unwrap_or(Command::Browse { file: None });
    let working_dir = match env::current_dir() {
        Ok(dir) => dir,
        Err(err) => return fail(format_args!("cannot read the working directory: {err}")),
    };
    let session = match ardent_execution::session() {
        Ok(session) => session,
        Err(error) => return fail(error),
    };
    let status = if matches!(command, Command::Browse { .. }) {
        dispatch(command, working_dir)
    } else {
        ardent_execution::spawn(move || dispatch(command, working_dir))
            .and_then(ardent_execution::Job::join)
            .unwrap_or_else(fail)
    };
    session.shutdown().map_or_else(fail, |()| status)
}

fn dispatch(command: Command, working_dir: PathBuf) -> ExitCode {
    match command {
        Command::Action { command } => status(action_command::run(&working_dir, command)),
        Command::Init => status(init::run(&working_dir)),
        Command::Plugin { command } => status(plugin_command::run(&working_dir, command)),
        Command::Update => match update::run(&working_dir) {
            Ok(report) => {
                let mut out = io::stdout().lock();
                if let Some(names) = report.names() {
                    let _ = writeln!(out, "Updated {names}");
                } else if report.errors.is_empty() {
                    let _ = writeln!(out, "Installed release plugins are up to date.");
                }
                for warning in &report.warnings {
                    let _ = writeln!(io::stderr(), "ardent: warning: {warning}");
                }
                for error in &report.errors {
                    let _ = writeln!(io::stderr(), "ardent: {error}");
                }
                if report.errors.is_empty() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(err) => fail(err),
        },
        Command::MigrateSystemTags => status(
            sync::views::tag_lifecycle::migration::run(&working_dir)
                .map(|count| println!("Project files migrated: {count}"))
                .map_err(|error| error.to_string()),
        ),
        Command::Sync => sync(working_dir),
        Command::Browse { file: Some(file) } => {
            match browse::single::run(&working_dir.join(file)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => fail(err),
            }
        }
        Command::Browse { file: None } => match browse::run(&working_dir) {
            Ok(status) => status,
            Err(err) => fail(err),
        },
    }
}

fn status(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => fail(err),
    }
}

fn sync(working_dir: PathBuf) -> ExitCode {
    let report = match sync::run(&working_dir) {
        Ok(report) => report,
        Err(err) => return fail(err),
    };
    let mut stderr = io::stderr();
    for warning in &report.warnings {
        let _ = writeln!(stderr, "ardent: warning: {warning}");
    }
    for error in &report.errors {
        let _ = writeln!(stderr, "ardent: {error}");
    }
    for (path, error) in &report.files {
        if let Some(error) = error {
            let _ = writeln!(stderr, "ardent: {path}: {error}");
        }
    }
    let _ = writeln!(
        io::stdout(),
        "Synced {} tracked files: {} scanned, {} removed",
        report.files.len(),
        report.scanned,
        report.removed
    );
    if report.errors.is_empty() && report.files.iter().all(|(_, err)| err.is_none()) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn fail(message: impl fmt::Display) -> ExitCode {
    let _ = writeln!(io::stderr(), "ardent: {message}");
    ExitCode::FAILURE
}
