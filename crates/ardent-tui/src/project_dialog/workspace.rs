use std::io;

use crate::value_choices::ValueChoices;
use ardent_core::actions::{
    ActionPreview, Created, PreviewRequest, SourceActions, WorkspaceActionOffer,
};
use ardent_core::commands::{Command, CommandError, NodeCommands, Target};
use ardent_core::{tags::ValueType, view::FieldValue};

use super::{
    Actions, AgentPlan, Arguments, CommittedAgentEdit, Dialog, DialogKind, PlanStep, Stage,
};
use crate::{Browser, command_menu};

#[derive(Clone)]
pub(super) enum WorkspaceCommand {
    Rename(NodeCommands),
    Offered(WorkspaceActionOffer),
    Selected(Box<Command>),
}

impl WorkspaceCommand {
    pub(super) fn offer(&self) -> Option<&WorkspaceActionOffer> {
        match self {
            Self::Rename(_) => None,
            Self::Offered(offer) => Some(offer),
            Self::Selected(command) => match command.target() {
                Target::Workspace(offer) => Some(offer),
                _ => None,
            },
        }
    }
}

impl Browser {
    pub(crate) fn workspace_from_menu(
        &mut self,
        command: Command,
        values: &[String],
    ) -> Result<(), CommandError> {
        let unavailable = CommandError::Unavailable("Workspace command unavailable");
        let Some(actions) = self.actions.clone() else {
            return Err(unavailable);
        };
        let Some(request) = self.dialog_request() else {
            return Err(unavailable);
        };
        if self.background_dialog.is_some() && self.dialog.is_some() {
            return Err(CommandError::Unavailable(
                "Finish the pending action before starting another command",
            ));
        }
        let Target::Workspace(offer) = command.target() else {
            return Err(unavailable);
        };
        if offer.node_path != request.node_path {
            return Err(unavailable);
        }
        command_menu::validate_arguments(&offer.arguments, values)?;
        let mut dialog = Dialog::new(DialogKind::Actions, request);
        dialog.start_workspace(
            WorkspaceCommand::Selected(Box::new(command)),
            actions,
            values,
        );
        dialog.retry = self.bar.take();
        self.background_dialog = self.dialog.replace(dialog);
        Ok(())
    }
}

impl Dialog {
    pub(super) fn start_workspace(
        &mut self,
        command: WorkspaceCommand,
        host: Actions,
        supplied: &[String],
    ) {
        let Some(offer) = command.offer() else { return };
        self.input = Arguments::text_field();
        self.input.values = supplied.to_vec();
        self.reset_scroll();
        if offer.arguments.is_empty()
            || (!supplied.is_empty()
                && offer.arguments[supplied.len()..]
                    .iter()
                    .all(|arg| !arg.required))
        {
            self.preview_workspace(command, host);
        } else {
            self.input.focus = supplied.len();
            self.input
                .values
                .resize(offer.arguments.len(), String::new());
            if let Some(destination) = offer
                .arguments
                .last()
                .filter(|p| p.name == "destination" && p.value_type == ValueType::NodePath)
                && let Some(values) = &destination.allowed_values
            {
                let paths = values
                    .iter()
                    .filter_map(|value| match value {
                        FieldValue::Text(path) => Some(path.clone()),
                        _ => None,
                    })
                    .collect();
                if offer.id == ardent_core::actions::ActionId::MoveNode && supplied.is_empty() {
                    self.input.values[0] = "into".into();
                }
                self.input.focus = offer.arguments.len() - 1;
                self.input.choices.resize_with(self.input.focus, || None);
                self.input.choices.push(Some(ValueChoices::from_values(
                    ValueType::NodePath,
                    paths,
                    "",
                )));
                self.input.choose();
            }
            self.stage = Stage::WorkspaceInputs(command);
        }
    }

    pub(super) fn preview_workspace(&mut self, command: WorkspaceCommand, host: Actions) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        // Only the argument editor pads unused optional fields. A quoted empty token is explicit.
        let values = match (&self.stage, command.offer()) {
            (Stage::WorkspaceInputs(_), Some(offer)) => {
                let values = arguments(offer, &self.input.values);
                if let Some(bar) = &mut self.retry {
                    bar.replace_arguments(values);
                }
                values.to_vec()
            }
            _ => self.input.values.clone(),
        };
        self.work(false, "Preparing workspace edit…", move |feedback| {
            let active = || feedback.active();
            let mut actions = super::read_actions(&host, feedback)?;
            let command = match command {
                WorkspaceCommand::Rename(commands) => {
                    commands.semantic_rename(&mut *actions, &active)?
                }
                WorkspaceCommand::Selected(command) => *command,
                WorkspaceCommand::Offered(offer) => {
                    let request = action_request(&offer, &target, &values)?;
                    let preview = actions.preview(&target, &revision, &request, &active)?;
                    drop(actions);
                    return review_workspace(
                        host,
                        offer,
                        request,
                        preview,
                        move |service, request, digest| {
                            service.execute_preview(&target, &revision, request, digest)
                        },
                    );
                }
            };
            let Target::Workspace(offer) = command.target() else {
                return Err(io::Error::other("Expected a workspace command"));
            };
            let request = command.request(&values)?;
            let preview = command
                .node_command()?
                .preview(&mut *actions, &request, &active)?;
            drop(actions);
            review_workspace(
                host,
                offer.clone(),
                request,
                preview,
                move |service, request, digest| {
                    Ok(command.node_command()?.approve(service, request, digest)?)
                },
            )
        });
    }
}

fn arguments<'a>(offer: &WorkspaceActionOffer, values: &'a [String]) -> &'a [String] {
    let count = offer
        .arguments
        .iter()
        .zip(values)
        .rposition(|(parameter, value)| parameter.required || !value.is_empty())
        .map_or(0, |i| i + 1);
    &values[..count]
}

fn action_request(
    offer: &WorkspaceActionOffer,
    target: &str,
    values: &[String],
) -> io::Result<PreviewRequest> {
    let arguments = arguments(offer, values);
    WorkspaceActionOffer::authorize(
        std::slice::from_ref(offer),
        offer.id.as_str(),
        target,
        arguments,
    )?;
    Ok(PreviewRequest {
        verb: offer.id.clone(),
        arguments: arguments.to_vec(),
        initialization: vec![],
        scope: None,
    })
}

fn review_workspace(
    host: Actions,
    offer: WorkspaceActionOffer,
    request: PreviewRequest,
    preview: ActionPreview,
    approve: impl FnOnce(&mut dyn SourceActions, &PreviewRequest, &str) -> io::Result<Created>
    + Send
    + 'static,
) -> io::Result<Stage> {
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
        details: std::iter::once(format!("result: {node_path}"))
            .chain(replacements.iter().flat_map(|r| r.notes.iter().cloned()))
            .collect(),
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
        let mut host = ardent_execution::acquire(&*host)?;
        let result = approve(&mut *host, &request, &digest)?;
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
}
