use ardent_core::commands::{Command, CommandId, Target};
use std::io;

use ardent_core::actions::{ActionPreview, SourceActions, WorkspaceActionOffer};

use super::{Actions, AgentPlan, Arguments, CommittedAgentEdit, Dialog, PlanStep, Stage};

#[derive(Clone)]
pub(super) enum WorkspaceCommand {
    Rename,
    Offered(WorkspaceActionOffer),
}

impl WorkspaceCommand {
    fn resolve(
        self,
        actions: &mut dyn SourceActions,
        target: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceActionOffer> {
        match self {
            Self::Offered(offer) => Ok(offer),
            Self::Rename => {
                let offer = actions.semantic_rename(target, revision, active)?;
                if !offer.enabled || offer.granted_by.is_empty() || offer.node_path != target {
                    return Err(io::Error::other(
                        "Semantic rename is unavailable on this node.",
                    ));
                }
                if !matches!(offer.arguments.as_slice(), [name] if name.name == "new-name") {
                    return Err(io::Error::other(
                        "Semantic rename requires one new-name argument.",
                    ));
                }
                Ok(offer)
            }
        }
    }
}

impl Dialog {
    pub(super) fn start_workspace(&mut self, offer: WorkspaceActionOffer, host: Actions) {
        self.input = Arguments::text_field();
        self.input
            .values
            .resize(offer.arguments.len(), String::new());
        self.reset_scroll();
        if offer.arguments.is_empty() {
            self.preview_workspace(WorkspaceCommand::Offered(offer), host);
        } else {
            self.stage = Stage::WorkspaceInputs(WorkspaceCommand::Offered(offer));
        }
    }

    pub(super) fn preview_workspace(&mut self, command: WorkspaceCommand, host: Actions) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        let values = self.input.values.clone();
        self.work(false, "Preparing workspace edit…", move |feedback| {
            let active = || feedback.active();
            let mut actions = super::read_actions(&host, feedback)?;
            let offer = command.resolve(&mut *actions, &target, &revision, &active)?;
            let count = offer
                .arguments
                .iter()
                .zip(&values)
                .rposition(|(parameter, value)| parameter.required || !value.is_empty())
                .map_or(0, |i| i + 1);
            let command = Command {
                id: CommandId::new(offer.id.as_str())
                    .ok_or_else(|| io::Error::other("Invalid workspace command"))?,
                title: offer.id.to_string(),
                revision: revision.clone(),
                target: Target::Workspace(offer.clone()),
            };
            let request = command.request(&values[..count])?;
            let preview = command
                .node_command()?
                .preview(&mut *actions, &request, &active)?;
            drop(actions);
            let ActionPreview::Complete {
                node_path,
                digest,
                replacements,
                moves,
            } = preview
            else {
                return Err(io::Error::other("Workspace action requires more input."));
            };
            let locations: Vec<_> = replacements
                .iter()
                .map(|edit| format!("Applied {}:{}:{}", edit.file, edit.line, edit.column))
                .chain(
                    moves
                        .iter()
                        .map(|m| format!("Moved {:?} → {:?}", m.from, m.to)),
                )
                .collect();
            let step = PlanStep {
                summary: format!("@{} on {}", offer.id, offer.node_path),
                reason: "Requested from the outline".into(),
                details: vec![format!("result: {node_path}")],
                initialized_type: None,
                replaces_contents: false,
                arguments: offer
                    .arguments
                    .iter()
                    .zip(&request.arguments)
                    .map(|(parameter, value)| (parameter.name.clone(), value.clone()))
                    .collect(),
                replacements,
                moves,
            };
            AgentPlan::reviewed(vec![step], move |feedback| {
                let mut host = host
                    .lock()
                    .map_err(|_| io::Error::other("Source actions unavailable"))?;
                let result = command
                    .node_command()?
                    .approve(&mut *host, &request, &digest)?;
                drop(host);
                for location in locations {
                    feedback.status(location);
                }
                if let Some(error) = result.refresh_error {
                    return Err(io::Error::other(CommittedAgentEdit {
                        step: 1,
                        node_path: result.node_path,
                        error,
                    }));
                }
                feedback.report(
                    format!("Applied {} to {}", offer.id, result.node_path),
                    Some(&result.node_path),
                );
                Ok(())
            })
            .map(Stage::Review)
        });
    }
}
