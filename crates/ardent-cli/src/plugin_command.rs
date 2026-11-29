use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use clap::Subcommand;

use crate::picker::{self, Mode, Row};
use crate::plugin::{self, Action, Scope, Selection};
use crate::release;

#[derive(Subcommand)]
pub(crate) enum Command {
    /// List installed copies with their versions and scopes
    Ls,
    /// Install or refresh a plugin supplied with this release
    Install {
        name: String,
        /// Install in the current project
        #[arg(long)]
        project: bool,
    },
    /// Refresh all user packages shipped by the installer
    #[command(hide = true)]
    RefreshBundled,
    /// Remove an installed copy
    Remove {
        name: String,
        /// Remove from the current project
        #[arg(long)]
        project: bool,
    },
}

pub(crate) fn run(cwd: &Path, command: Option<Command>) -> Result<(), String> {
    match command {
        Some(Command::Ls) => plugin::list(cwd),
        Some(Command::RefreshBundled) => plugin::refresh_bundled(cwd),
        Some(Command::Install { name, project }) => plugin::run(
            cwd,
            Scope::from_project_flag(project),
            Action::Install(&name),
        ),
        Some(Command::Remove { name, project }) => plugin::run(
            cwd,
            Scope::from_project_flag(project),
            Action::Remove(&name),
        ),
        None => manage(cwd),
    }
}

fn manage(cwd: &Path) -> Result<(), String> {
    let scope = picker::scope()?;
    let selection = Selection::capture(cwd, scope)?;
    let installed = &selection.installed;
    let release: BTreeMap<_, _> = release::RELEASE
        .iter()
        .map(|plugin| (plugin.name, plugin.kind))
        .collect();
    let names: BTreeSet<_> = installed
        .keys()
        .map(String::as_str)
        .chain(release.keys().copied())
        .collect();
    let mut rows: Vec<_> = names
        .into_iter()
        .map(|name| Row {
            name: name.to_owned(),
            checked: installed.contains_key(name),
            missing: false,
        })
        .collect();
    let title = match scope {
        Scope::Project => "Project plugins",
        Scope::User => "User plugins",
    };
    picker::checklist(title, &mut rows, Mode::Packages)?;
    let mut actions = Vec::new();
    let mut removals = Vec::new();
    for row in &rows {
        if row.checked
            && let Some(kind) = release.get(row.name.as_str())
            && installed
                .get(&row.name)
                .is_none_or(|package| package.kind == kind.as_str())
        {
            actions.push(Action::Install(&row.name));
        } else if !row.checked && installed.contains_key(&row.name) {
            removals.push(Action::Remove(&row.name));
        }
    }
    // A failed install must leave every package marked for removal available.
    actions.extend(removals);
    selection.apply(&actions)
}
