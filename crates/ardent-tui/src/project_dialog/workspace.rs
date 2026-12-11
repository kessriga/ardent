use std::io;

use ardent_core::actions::{ActionPreview, PreviewRequest, WorkspaceActionOffer};

use super::{Actions, AgentPlan, Arguments, CommittedAgentEdit, Dialog, PlanStep, Stage};

impl Dialog {
    pub(super) fn start_workspace(&mut self, offer: WorkspaceActionOffer, host: Actions) {
        self.input = Arguments::text_field();
        self.input
            .values
            .resize(offer.arguments.len(), String::new());
        self.reset_scroll();
        if offer.arguments.is_empty() {
            self.preview_workspace(offer, host);
        } else {
            self.stage = Stage::WorkspaceInputs(offer);
        }
    }

    pub(super) fn preview_workspace(&mut self, offer: WorkspaceActionOffer, host: Actions) {
        let revision = self.request.revision.clone();
        let count = offer
            .arguments
            .iter()
            .zip(&self.input.values)
            .rposition(|(parameter, value)| parameter.required || !value.is_empty())
            .map_or(0, |i| i + 1);
        let request = PreviewRequest {
            verb: offer.id.clone(),
            arguments: self.input.values[..count].to_vec(),
            initialization: Vec::new(),
            scope: None,
        };
        self.work(false, "Preparing workspace edit…", move |feedback| {
            let preview = super::read_actions(&host, feedback)?.preview(
                &offer.node_path,
                &revision,
                &request,
                &|| feedback.active(),
            )?;
            let ActionPreview::Complete {
                node_path,
                digest,
                replacements,
            } = preview
            else {
                return Err(io::Error::other("Workspace action requires more input."));
            };
            let locations: Vec<_> = replacements
                .iter()
                .map(|edit| format!("Applied {}:{}:{}", edit.file, edit.line, edit.column))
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
            };
            AgentPlan::reviewed(vec![step], move |feedback| {
                let result = host
                    .lock()
                    .map_err(|_| io::Error::other("Source actions unavailable"))?
                    .execute_preview(&offer.node_path, &revision, &request, &digest)?;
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
