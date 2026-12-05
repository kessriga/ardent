//! Resolve an action on a locked source snapshot without publishing its candidate.
use std::io;

use ardent_core::actions::{
    ActionPreview, CreateSignature, Created, DraftProperty, Initialization, NodeAction,
    PreviewRequest, PropertyBinding,
};
use ardent_core::structure;
use ardent_core::tags::ActionVerb;

use crate::sync::creation_store;

use super::{PreparedEdit, Project, Selection, action_revision, source_insertion};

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
                    .map(|p| format!("{} on {}", p.declaration, p.owner))
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(io::Error::other(format!(
                    "Required initialization properties: {missing}"
                )))
            }
        }
    }
}

impl Selection {
    fn offered_creation(&self, path: &str, child: &str) -> io::Result<&CreateSignature> {
        if let Some(error) = self.creations.rejected.get(child) {
            return Err(io::Error::other(format!(
                "Cannot initialize {child} on {path}: {error}"
            )));
        }
        self.create_offers()
            .find(|signature| signature.child_type == child)
            .ok_or_else(|| {
                io::Error::other(format!("create-node {child} is not permitted on {path}"))
            })
    }

    fn revision(&self) -> String {
        action_revision(&self.plugin, &structure::content_hash(&self.bytes))
    }

    fn scope(&self, path: &str, signature: &CreateSignature) -> io::Result<String> {
        let encoded = serde_json::to_vec(&(path, self.revision(), signature))?;
        Ok(structure::content_hash(&encoded))
    }

    pub(crate) fn positional_create(
        &self,
        path: &str,
        child: &str,
        values: &[String],
    ) -> io::Result<PreviewRequest> {
        let signature = self.offered_creation(path, child)?;
        Ok(PreviewRequest {
            verb: ActionVerb::CreateNode,
            arguments: vec![child.to_owned()],
            scope: Some(self.scope(path, signature)?),
            initialization: signature
                .bind_positional(values)
                .map_err(io::Error::other)?,
        })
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
        if request.verb != ActionVerb::CreateNode
            && (!request.initialization.is_empty() || request.scope.is_some())
        {
            return Err(io::Error::other(
                "This action has no initialization properties",
            ));
        }
        let edit = match (request.verb, request.arguments.as_slice()) {
            (ActionVerb::CreateNode, [child]) => {
                let signature = self.offered_creation(path, child)?;
                let scope = self.scope(path, signature)?;
                if request.scope.as_ref().is_some_and(|old| old != &scope)
                    || request.scope.is_none() && !request.initialization.is_empty()
                {
                    return Err(io::Error::other(
                        "Initialization belongs to a different preview. Preview the selected action again.",
                    ));
                }
                match signature
                    .resolve_values(&request.initialization)
                    .map_err(io::Error::other)?
                {
                    Initialization::Outstanding(properties) => {
                        return Ok(Preview::Outstanding { scope, properties });
                    }
                    Initialization::Complete(values) => {
                        let signature = signature.clone();
                        self.prepare_creation(&signature, &values, &request.initialization)?
                    }
                }
            }
            (ActionVerb::SetProperty, [key, value]) => {
                let reviewed = key.contains('.').then_some((key.as_str(), active));
                self.prepare_property(path, key, value, reviewed)?
            }
            (ActionVerb::DeleteNode, []) => self.prepare_delete()?,
            (ActionVerb::SetContents, [value]) => {
                self.prepare_contents(NodeAction::SetContents, value, None)?
            }
            _ => return Err(io::Error::other("Invalid action arguments")),
        };
        if !active() {
            return Err(io::Error::other("Action preview cancelled"));
        }
        Ok(Preview::Complete(edit))
    }

    fn prepare_creation(
        &mut self,
        signature: &CreateSignature,
        values: &[String],
        bindings: &[PropertyBinding],
    ) -> io::Result<PreparedEdit> {
        let index = self
            .index
            .ok_or_else(|| io::Error::other("The selected parent has no source"))?;
        let insertion = self
            .plugin
            .prepare_create(&self.bytes, index, &signature.child_type, values)
            .map_err(io::Error::other)?;
        let (mut edit, outline) = source_insertion::prepare(
            &self.file,
            &self.bytes,
            &self.outline,
            index,
            &signature.child_type,
            insertion,
            &mut self.plugin,
        )?;
        let rows = self
            .plugin
            .source_properties(&edit.bytes, &outline)
            .map_err(io::Error::other)?;
        let composed = self.tags.compose_local(&outline, &self.definitions)?;
        let scanned = initialization::ScannedCreation::new(
            &outline,
            composed.as_ref(),
            &rows,
            &self.definitions,
        );
        let stored = scanned.verify(signature, bindings, &edit.path)?;
        if !stored.is_empty() {
            edit.stored = Some(creation_store::prepare(
                &self.tags,
                &self.file,
                composed.as_ref().unwrap_or(&outline),
                stored,
                self.staged_tags.as_ref().map(|tags| tags.candidate_bytes()),
            )?);
        }
        Ok(edit)
    }

    fn digest(
        &self,
        path: &str,
        request: &PreviewRequest,
        edit: &PreparedEdit,
    ) -> io::Result<String> {
        let encoded = serde_json::to_vec(&(
            path,
            self.revision(),
            match request.verb {
                ActionVerb::CreateNode => "create-node",
                ActionVerb::SetProperty => "set-property",
                ActionVerb::SetContents => "set-contents",
                ActionVerb::DeleteNode => "delete-node",
            },
            &request.arguments,
            &request.initialization,
            &request.scope,
            &edit.path,
            edit.digest(),
        ))?;
        Ok(structure::content_hash(&encoded))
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
        if self.digest(path, request, &edit)? != digest {
            return Err(io::Error::other(
                "The verified edit changed. Preview the action again.",
            ));
        }
        Ok(edit)
    }

    pub(crate) fn public_preview(
        &mut self,
        path: &str,
        request: &PreviewRequest,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ActionPreview> {
        match self.preview_action(path, request, active)? {
            Preview::Outstanding { scope, properties } => {
                Ok(ActionPreview::Outstanding { scope, properties })
            }
            Preview::Complete(edit) => Ok(ActionPreview::Complete {
                digest: self.digest(path, request, &edit)?,
                node_path: edit.path,
            }),
        }
    }
}

impl Project {
    pub(crate) fn preview_action_at(
        &self,
        path: &str,
        revision: Option<&str>,
        request: &PreviewRequest,
        hosted: Option<&dyn Fn() -> bool>,
    ) -> io::Result<ActionPreview> {
        let mut selected = self.select(path, revision, hosted)?;
        selected.public_preview(path, request, hosted.unwrap_or(&|| true))
    }

    pub(super) fn submit_preview(
        &self,
        path: &str,
        revision: &str,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        self.select(path, Some(revision), None)?
            .commit(self, |selected| {
                selected.confirmed_action(path, request, digest, &|| true)
            })
            .map(|(created, _, _)| created)
    }
}
