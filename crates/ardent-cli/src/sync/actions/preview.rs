//! Resolve an action on a locked source snapshot without publishing its candidate.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use ardent_core::actions::ActionId;
use ardent_core::actions::{
    ActionPreview, CreateSignature, Created, DraftProperty, Initialization, PreviewRequest,
    PropertyBinding,
};
use ardent_core::tags::ActionVerb;
use ardent_core::{outline::Outline, structure};

use crate::sync::{
    creation_store,
    views::{Defaults, identity},
};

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
    fn offered_creation(
        &mut self,
        path: &str,
        child: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<CreateSignature> {
        let mut offers = self.create_offers(Some(child), active)?;
        if let Some(error) = offers.rejected.get(child) {
            return Err(io::Error::other(format!(
                "Cannot initialize {child} on {path}: {error}"
            )));
        }
        offers.signatures.pop().ok_or_else(|| {
            io::Error::other(format!("create-node {child} is not permitted on {path}"))
        })
    }

    fn revision(&self) -> String {
        action_revision(&self.plugin, &structure::content_hash(&self.bytes))
    }

    fn scope_revision(&self) -> String {
        identity::with_suffix(self.revision(), self.positions.clone())
    }

    pub(crate) fn positional_create(
        &mut self,
        path: &str,
        child: &str,
        values: &[String],
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreviewRequest> {
        let signature = self.offered_creation(path, child, active)?;
        let source_count = signature
            .properties
            .iter()
            .take_while(|p| !p.stored)
            .count();
        let (native, mut authored) = values.split_at(values.len().min(source_count));
        let mut request = PreviewRequest {
            verb: ActionId::CreateNode,
            arguments: vec![child.to_owned()],
            scope: Some(signature.scope(path, &self.scope_revision())?),
            initialization: signature
                .bind_positional(native)
                .map_err(io::Error::other)?,
        };
        while !authored.is_empty() {
            let Preview::Outstanding { scope, properties } =
                self.preview_action(path, &request, active)?
            else {
                return Err(io::Error::other(format!(
                    "too many initialization values for {child}"
                )));
            };
            if properties.is_empty() {
                return Err(io::Error::other(format!(
                    "too many initialization values for {child}"
                )));
            }
            let (batch, remaining) = authored.split_at(authored.len().min(properties.len()));
            authored = remaining;
            request.scope = Some(scope);
            request
                .initialization
                .extend(
                    properties
                        .into_iter()
                        .zip(batch)
                        .map(|(p, value)| PropertyBinding {
                            owner: p.owner,
                            declaration: p.declaration,
                            value: value.clone(),
                        }),
                );
        }
        Ok(request)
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
        let signature = self.offered_creation(path, child, active)?;
        let scope = signature.scope(path, &self.scope_revision())?;
        if request.scope.is_none() && !request.initialization.is_empty()
            || request
                .scope
                .as_deref()
                .is_some_and(|old| old.split('.').next() != Some(scope.as_str()))
        {
            return Err(initialization::stale());
        }
        let mut native = signature.clone();
        native.properties.retain(|field| !field.stored);
        let source_bindings: Vec<_> = request
            .initialization
            .iter()
            .filter(|binding| {
                native
                    .properties
                    .iter()
                    .any(|p| p.owner == binding.owner && p.declaration == binding.declaration)
            })
            .cloned()
            .collect();
        let Initialization::Complete(values) = native
            .resolve_values(&source_bindings)
            .map_err(io::Error::other)?
        else {
            if request.scope.as_ref().is_some_and(|old| old != &scope) {
                return Err(initialization::stale());
            }
            let Initialization::Outstanding(properties) = signature
                .resolve_values(&request.initialization)
                .map_err(io::Error::other)?
            else {
                return Err(io::Error::other("Missing source initialization"));
            };
            return Ok(Preview::Outstanding { scope, properties });
        };
        let (insertion, mut resolved) =
            self.scan_creation(&signature, &values, &source_bindings)?;
        let source_insertion::Insertion { mut edit, outline } = insertion;
        let references =
            self.reference_sources
                .for_fields(&resolved.properties, &self.definitions, active)?;
        if let Some(choices) = references {
            choices
                .apply(&mut resolved.properties, &self.definitions)
                .map_err(io::Error::other)?;
        }
        let candidate_scope = resolved.scope(&scope, &signature, &values, request)?;
        native
            .properties
            .extend(resolved.properties.iter().cloned());
        let mut pending = Vec::new();
        if let Initialization::Outstanding(properties) = native
            .resolve_values(&request.initialization)
            .map_err(io::Error::other)?
        {
            let (deferred, properties) = self.definitions.split_formula_inputs(properties);
            if !properties.is_empty() {
                return Ok(Preview::Outstanding {
                    scope: candidate_scope,
                    properties,
                });
            }
            pending = deferred;
        }
        let stored = resolved.stored(&self.root, &request.initialization)?;
        if !stored.is_empty() {
            edit.stored = Some(creation_store::prepare(
                &self.tags,
                &outline,
                stored,
                references,
                &edit.remapped,
                &self.definitions,
            )?);
        }
        let checks = resolved.calculations(&self.definitions, &outline)?;
        if !checks.is_empty() {
            let report = super::discovery::full_catalog(&Project::new(&self.root), active)?;
            let stamp = structure::Stamp {
                size: edit.bytes.len() as u64,
                mtime: std::time::SystemTime::UNIX_EPOCH,
                hash: structure::content_hash(&edit.bytes),
                format: self.plugin.name.clone(),
                format_version: self.plugin.version.clone(),
                format_hash: self.plugin.format_hash.clone(),
            };
            let view = edit
                .stored
                .as_ref()
                .map(|stored| stored.candidate())
                .or_else(|| self.tags.local_view())
                .cloned()
                .unwrap_or_default();
            let document = crate::browse::creation_candidate(
                &self.root,
                &self.file,
                &edit.bytes,
                structure::Structure::new(stamp, outline),
                &report,
                view,
            )?;
            let depths = if pending.len() > 1 {
                let receivers = document
                    .outline
                    .nodes
                    .iter()
                    .map(|node| node.type_tag.as_str())
                    .collect::<BTreeSet<_>>();
                crate::browse::validate_receivers(
                    &self.definitions,
                    &report,
                    receivers.into_iter().map(|base| (base, &[][..], None)),
                )
                .map_err(io::Error::other)?
            } else {
                BTreeMap::new()
            };
            let depth =
                |field: &DraftProperty| depths.get(&field.declaration).copied().unwrap_or_default();
            pending.sort_by_key(depth);
            let mut missing = Vec::new();
            for field in pending {
                if missing
                    .first()
                    .is_some_and(|first| depth(first) < depth(&field))
                {
                    break;
                }
                let path = resolved
                    .paths
                    .get(&field.owner)
                    .ok_or_else(initialization::stale)?;
                if !crate::browse::calculation_present(&document, path, &field.declaration)? {
                    missing.push(field);
                }
            }
            if !missing.is_empty() {
                return Ok(Preview::Outstanding {
                    scope: candidate_scope,
                    properties: missing,
                });
            }
            for (path, key) in checks {
                crate::browse::check_calculation(&document, &path, &key)?;
            }
        }
        edit.creation_rules = Some(resolved.rules);
        Ok(Preview::Complete(edit))
    }

    fn scan_creation(
        &mut self,
        signature: &CreateSignature,
        values: &[String],
        source_bindings: &[PropertyBinding],
    ) -> io::Result<(source_insertion::Insertion, initialization::ResolvedFields)> {
        let index = self
            .index
            .ok_or_else(|| io::Error::other("The selected parent has no source"))?;
        let insertion = self
            .plugin
            .prepare_create(&self.bytes, index, &signature.child_type, values)
            .map_err(io::Error::other)?;
        let mut insertion = source_insertion::prepare(
            &self.file,
            &self.bytes,
            &self.outline,
            index,
            &signature.child_type,
            insertion,
            &mut self.plugin,
        )?;
        let edit = &insertion.edit;
        let outline = &insertion.outline;
        let rows = self
            .plugin
            .source_properties(&edit.bytes, outline)
            .map_err(io::Error::other)?;
        let composed = self.tags.compose_local(outline, &self.definitions)?;
        let scanned = initialization::ScannedCreation::new(
            &self.plugin,
            outline,
            composed.as_ref(),
            &rows,
            &self.definitions,
        );
        let visible = composed.as_ref().unwrap_or(outline);
        creation_store::check_unassigned(
            &self.tags,
            &self.file,
            visible,
            &edit.path,
            &self.definitions,
        )?;
        let defaults = self.creation_defaults(index, visible)?;
        let fields = scanned.properties(signature, source_bindings, &edit.path, &defaults)?;
        if let Some(composed) = composed {
            insertion.outline = composed;
        }
        Ok((insertion, fields))
    }

    fn creation_defaults(&self, index: usize, visible: &Outline) -> io::Result<Defaults<'_>> {
        let mut parent_tags = BTreeMap::new();
        if self.definitions.has_child_defaults() {
            let parent = &self.outline.nodes[index];
            let assigned = self.tags.lookup(&self.file, self.tag_outline()).assigned(
                parent,
                &self.bytes,
                &self.definitions,
            )?;
            if let Some(parent_index) = visible.nodes.iter().position(|n| n.path == parent.path) {
                parent_tags.insert(parent_index, assigned);
            }
        }
        Ok(Defaults::resolve(&self.definitions, visible, &parent_tags))
    }

    fn digest(
        &self,
        revision: &str,
        path: &str,
        request: &PreviewRequest,
        edit: &PreparedEdit,
    ) -> io::Result<String> {
        let encoded = serde_json::to_vec(&(
            path,
            revision,
            request.verb.as_str(),
            &request.arguments,
            &request.initialization,
            &request.scope,
            &edit.path,
            edit.digest(),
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
                replacements: self.review_replacements(&edit)?,
                notes: Vec::new(),
                moves: Vec::new(),
                digest: self.digest(&self.action_revision, path, request, &edit)?,
                node_path: edit.path,
            }),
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
    ) -> io::Result<ActionPreview> {
        if let Some(id) = request.workspace_id()? {
            return self.preview_workspace_for_agent(
                path,
                revision,
                id,
                &request.arguments,
                active,
            );
        }
        let mut selected = self.select(path, Some(revision), Some(active))?;
        if let (ActionId::SetProperty, [property, value]) =
            (&request.verb, request.arguments.as_mut_slice())
            && matches!(property.as_str(), "system.node.content" | "content")
        {
            selected.format_agent_contents(value);
        }
        selected.public_preview(path, &request, active)
    }

    pub(super) fn submit_preview(
        &self,
        path: &str,
        revision: &str,
        request: &PreviewRequest,
        digest: &str,
    ) -> io::Result<Created> {
        let selected = self.select_browser_action(path, revision, &|| true)?;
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
                    selected.confirmed_action(path, request, digest, &|| true)
                })
                .map(|(created, _, _)| created)
        })
    }
}
