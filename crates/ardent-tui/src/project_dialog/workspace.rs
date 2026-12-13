use std::io;

use ardent_core::actions::{ActionPreview, PreviewRequest, WorkspaceActionOffer};
use ardent_core::commands::{NodeCommands, Target};

use super::{Actions, AgentPlan, Arguments, CommittedAgentEdit, Dialog, PlanStep, Stage};

#[derive(Clone)]
pub(super) enum WorkspaceCommand {
    Rename(NodeCommands),
    Offered(WorkspaceActionOffer),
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
            let (offer, request) = match command {
                WorkspaceCommand::Rename(commands) => {
                    let rename = commands.semantic_rename(&mut *actions, &active)?;
                    let request = rename.request(&values)?;
                    let Target::Workspace(offer) = rename.into_target() else {
                        return Err(io::Error::other("Expected a workspace command"));
                    };
                    (offer, request)
                }
                WorkspaceCommand::Offered(offer) => {
                    let count = offer
                        .arguments
                        .iter()
                        .zip(&values)
                        .rposition(|(parameter, value)| parameter.required || !value.is_empty())
                        .map_or(0, |i| i + 1);
                    let arguments = values[..count].to_vec();
                    WorkspaceActionOffer::authorize(
                        std::slice::from_ref(&offer),
                        offer.id.as_str(),
                        &target,
                        &arguments,
                    )?;
                    let request = PreviewRequest {
                        verb: offer.id.clone(),
                        arguments,
                        initialization: vec![],
                        scope: None,
                    };
                    (offer, request)
                }
            };
            let preview = actions.preview(&target, &revision, &request, &active)?;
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
                let result = host.execute_preview(&target, &revision, &request, &digest)?;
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
