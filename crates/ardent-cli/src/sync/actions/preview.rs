//! Resolve an action on a locked source snapshot without publishing its candidate.
use std::io;

use ardent_core::actions::ActionId;
use ardent_core::actions::{
    ActionPreview, CreateSignature, Created, CreationInputs, DraftProperty, Initialization,
    PreviewRequest,
};
use ardent_core::structure;
use ardent_core::tags::ActionVerb;

use crate::sync::{
    creation_store::ProposedCreation,
    views::identity::{self, ReviewedReferences},
};

use super::{
    CreationAuthorization, CreationOffer, PreparedEdit, Project, Selection, action_revision,
    source_insertion,
};

mod initialization;

pub(crate) enum Preview {
    Outstanding {
        scope: String,
        properties: Vec<DraftProperty>,
    },
    Complete(PreparedEdit),
}

impl Preview {
    pub(crate) fn require_complete(self) -> io::Result<PreparedEdit> {
        match self {
            Self::Complete(edit) => Ok(edit),
            Self::Outstanding { properties, .. } => {
                let missing = properties
                    .iter()
                    .map(DraftProperty::prompt)
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(io::Error::other(format!(
                    "Missing required inputs: {missing}"
                )))
            }
        }
    }
}

impl PreparedEdit {
    pub(crate) fn review_notes(&self) -> io::Result<Vec<String>> {
        if let Some(heading) = &self.heading {
            return Ok(heading.publication().effects.notes.clone());
        }
        match self.stored() {
            Some(stored) => stored.review_notes(),
            None => Ok(Vec::new()),
        }
    }
}

impl Selection {
    fn offered_creation(&mut self, path: &str, child: &str) -> io::Result<&CreateSignature> {
        match self.creation_offer(child)? {
            CreationOffer::Enabled(signature) => Ok(signature),
            CreationOffer::Rejected(error) => Err(io::Error::other(format!(
                "Cannot initialize {child} on {path}: {error}"
            ))),
            CreationOffer::Unavailable => Err(io::Error::other(format!(
                "create-node {child} is not permitted on {path}"
            ))),
        }
    }

    fn revision(&self) -> String {
        action_revision(&self.plugin, &structure::content_hash(&self.bytes))
    }

    fn scope_revision(&self) -> String {
        identity::with_suffix(self.revision(), self.positions.clone())
    }

    pub(crate) fn named_create(
        &mut self,
        path: &str,
        child: &str,
        flags: &[String],
    ) -> io::Result<PreviewRequest> {
        let revision = self.scope_revision();
        self.offered_creation(path, child)?
            .named_request(path, &revision, flags)
    }

    /// Validate any supplied scope in preview. The plan tracks numbered positions separately
    /// so its own writes can advance them without relaxing the rest of the offer.
    pub(crate) fn scope_creation(
        &mut self,
        path: &str,
        request: &mut PreviewRequest,
    ) -> io::Result<Option<String>> {
        let (ActionId::CreateNode, [child]) = (&request.verb, request.arguments.as_slice()) else {
            return Ok(None);
        };
        let revision = self.revision();
        let positions = self.positions.clone();
        let offer = self.offered_creation(path, child)?;
        let scope = offer.scope(path, &revision)?;
        if request.scope.is_none() {
            request.scope = Some(match positions {
                None => scope.clone(),
                Some(_) => offer.scope(path, &identity::with_suffix(revision, positions))?,
            });
        }
        Ok(Some(scope))
    }

    pub(crate) fn preview_action(
        &mut self,
        path: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Preview> {
        if !active() {
            return Err(io::Error::other("Action preview cancelled"));
        }
        if request.verb != ActionId::CreateNode
            && (!request.initialization.is_empty() || request.scope.is_some())
        {
            return Err(io::Error::other(
                "This action has no initialization properties",
            ));
        }
        let preview = match (&request.verb, request.arguments.as_slice()) {
            (ActionId::CreateNode, [child]) => {
                self.preview_creation(path, child, request, active)?
            }
            (ActionId::SetProperty, [key, value]) => {
                let reviewed = key.contains('.').then_some((key.as_str(), active));
                Preview::Complete(
                    self.edit_source()
                        .prepare_property(path, key, value, reviewed)?,
                )
            }
            (ActionId::MoveNode, args) => Preview::Complete(
                self.prepare_move(&ardent_core::actions::SiblingPlacement::parse(args)?)?,
            ),
            (ActionId::DeleteNode, []) => Preview::Complete(self.prepare_delete()?),
            _ => return Err(io::Error::other("Invalid action arguments")),
        };
        if !active() {
            return Err(io::Error::other("Action preview cancelled"));
        }
        Ok(preview)
    }

    fn preview_creation(
        &mut self,
        path: &str,
        child: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Preview> {
        let offer = self.offered_creation(path, child)?.clone();
        let scope = offer.scope(path, &self.scope_revision())?;
        if !request.accepts_scope(&scope) {
            return Err(initialization::stale());
        }
        let authorization = self
            .edit_source()
            .authorize_creation(path, &offer, active)?;
        let values = match offer.resolve_request(request).map_err(io::Error::other)? {
            Initialization::Outstanding(properties) => {
                return Ok(Preview::Outstanding { scope, properties });
            }
            Initialization::Complete(values) => values,
        };
        let insertion = self.scan_creation(values, authorization, active)?;
        Ok(Preview::Complete(insertion))
    }

    fn scan_creation(
        &mut self,
        inputs: CreationInputs<'_>,
        authorization: CreationAuthorization,
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedEdit> {
        let signature = inputs.signature();
        let index = self
            .index
            .ok_or_else(|| io::Error::other("The selected parent has no source"))?;
        let insertion = self
            .plugin
            .prepare_creation(&self.bytes, index, &inputs)
            .map_err(io::Error::other)?;
        let insertion = source_insertion::prepare(
            &self.file,
            &self.bytes,
            &self.outline,
            index,
            &signature.child_type,
            insertion,
            &mut self.plugin,
        )?;
        let outline = &insertion.outline;
        let rows = self
            .plugin
            .source_properties(&insertion.bytes, outline)
            .map_err(io::Error::other)?;
        initialization::ScannedCreation::new(&self.plugin, outline, &rows, &insertion.path)?
            .verify(&inputs, &self.definitions)?;
        ProposedCreation::new(&self.tags, insertion, &self.definitions, &self.rewritten)?.prepare(
            inputs,
            authorization,
            &self.root,
            self.reference_sources.config.clone(),
            self.positions.clone(),
            || {
                self.reference_sources.load(
                    &self.definitions,
                    self.staged_sources.as_deref(),
                    active,
                )
            },
        )
    }

    pub(crate) fn position_dependencies(
        &self,
        edit: Option<&PreparedEdit>,
    ) -> io::Result<identity::PositionDependencies> {
        let mut positions =
            identity::PositionDependencies::local(&self.file, self.positions.clone());
        if let Some(review) = edit.and_then(PreparedEdit::references) {
            positions.observe(review.positions.clone())?;
        }
        Ok(positions)
    }

    fn digest(
        &self,
        revision: &str,
        path: &str,
        request: &PreviewRequest,
        edit: &PreparedEdit,
    ) -> io::Result<String> {
        // The general source revision includes every numbered position in the file.
        // Heading review binds only the positions involved in this rename.
        let base;
        let (revision, positions) = if let Some(heading) = &edit.heading {
            base = self.revision();
            (
                base.as_str(),
                serde_json::to_value(&heading.publication().positions)?,
            )
        } else {
            (
                revision,
                serde_json::to_value(edit.references().map(|review| &review.positions))?,
            )
        };
        let encoded = serde_json::to_vec(&(
            path,
            revision,
            request.verb.as_str(),
            &request.arguments,
            &edit.path,
            edit.candidate_digest(),
            edit.creation
                .as_ref()
                .map(|creation| creation.destination().1),
            positions,
        ))?;
        Ok(structure::content_hash(&encoded))
    }

    // Each executed plan step checks its current authored positions under the project lock.
    // Review can stage candidate bytes before an earlier step has published its view changes.
    pub(crate) fn reviewed_digest(
        &self,
        path: &str,
        request: &PreviewRequest,
        edit: &PreparedEdit,
    ) -> io::Result<String> {
        self.digest(&self.revision(), path, request, edit)
    }

    pub(super) fn confirmed_browser_action(
        &mut self,
        revision: &str,
        path: &str,
        request: &PreviewRequest,
        digest: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedEdit> {
        let edit = self.confirmed_action(path, request, digest, active)?;
        if revision != self.action_revision {
            // The matching heading digest already checked its numbered positions.
            let base = self.revision();
            let same_source = revision == base
                || revision
                    .strip_prefix(&base)
                    .and_then(|suffix| suffix.strip_prefix(':'))
                    .is_some_and(|suffix| blake3::Hash::from_hex(suffix).is_ok());
            if edit.heading.is_none() || !same_source {
                return Err(io::Error::other(
                    "Source changed. Review the action again on the current revision.",
                ));
            }
        }
        Ok(edit)
    }

    pub(crate) fn confirmed_action(
        &mut self,
        path: &str,
        request: &PreviewRequest,
        digest: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedEdit> {
        let edit = self
            .preview_action(path, request, active)?
            .require_complete()?;
        if self.digest(&self.action_revision, path, request, &edit)? != digest {
            let mut message = String::from("The verified edit changed. Preview the action again.");
            if let Some(heading) = &edit.heading {
                let heading = heading.publication();
                let files = std::iter::once(self.file.clone())
                    .chain(
                        heading
                            .effects
                            .writes
                            .keys()
                            .chain(
                                heading
                                    .effects
                                    .reconciliation
                                    .files()
                                    .keys()
                                    .filter(|path| !heading.effects.writes.contains_key(*path)),
                            )
                            .map(|path| path.display().to_string()),
                    )
                    .collect::<Vec<_>>()
                    .join(", ");
                message.push_str(&format!(" Files in the current edit: {files}"));
            }
            return Err(io::Error::other(message));
        }
        Ok(edit)
    }

    pub(crate) fn public_preview(
        &mut self,
        path: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        self.preview_with_references(path, request, active)
            .map(|(preview, _)| preview)
    }

    fn preview_with_references(
        &mut self,
        path: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(ActionPreview, ReviewedReferences)> {
        match self.preview_action(path, request, active)? {
            Preview::Outstanding { scope, properties } => Ok((
                ActionPreview::Outstanding { scope, properties },
                ReviewedReferences::default(),
            )),
            Preview::Complete(edit) => {
                let preview = ActionPreview::Complete {
                    replacements: self.review_replacements(&edit)?,
                    notes: edit.review_notes()?,
                    moves: Vec::new(),
                    digest: self.digest(&self.action_revision, path, request, &edit)?,
                    node_path: edit.path,
                };
                let references = edit
                    .creation
                    .map(|creation| creation.into_references())
                    .or_else(|| {
                        edit.heading
                            .map(|heading| heading.publication().references.clone())
                    })
                    .unwrap_or_default();
                Ok((preview, references))
            }
        }
    }
}

impl Project {
    pub(crate) fn preview_agent_action(
        &self,
        path: &str,
        revision: &str,
        mut request: PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(ActionPreview, ReviewedReferences)> {
        if let Some(id) = request.workspace_id()? {
            let preview =
                self.preview_workspace_for_agent(path, revision, id, &request.arguments, active)?;
            return Ok((preview, ReviewedReferences::default()));
        }
        let mut selected = self.select(path, Some(revision), Some(active))?;
        if let (ActionId::SetProperty, [property, value]) =
            (&request.verb, request.arguments.as_mut_slice())
            && matches!(property.as_str(), "system.node.content" | "content")
        {
            selected.format_agent_contents(value);
        }
        selected.scope_creation(path, &mut request)?;
        selected.preview_with_references(path, &request, active)
    }

    pub(super) fn submit_preview(
        &self,
        path: &str,
        revision: &str,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        let selected = self.select_browser_action(path, None, &|| true)?;
        let verb = match request.verb {
            ActionId::CreateNode => ActionVerb::CreateNode,
            ActionId::SetProperty => ActionVerb::SetProperty,
            ActionId::MoveNode => ActionVerb::MoveNode,
            ActionId::DeleteNode => ActionVerb::DeleteNode,
            ActionId::Workspace(_) => return Err(io::Error::other("Expected a source action")),
        };
        let call = selected
            .definitions
            .action_call(verb, request.verb.as_str())
            .ok_or_else(|| io::Error::other("Missing source action call"))?;
        call.execute(verb, || {
            selected
                .commit(self, |selected| {
                    selected.confirmed_browser_action(revision, path, request, digest, &|| true)
                })
                .map(|(created, _, _)| created)
        })
    }
}
