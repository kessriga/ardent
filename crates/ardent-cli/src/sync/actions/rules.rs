//! Use the selected source and projected tag entries, including earlier steps of a hosted plan.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::actions::{ActionId, AvailableActions};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::{self, Outline};
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{DeletedSubtree, FieldValue, ViewFile};
use ardent_eval::ResolvedFile;
use ardent_eval::predicates::{self, Invocation, Phase};
use ardent_eval::requirements::DraftInputs;

use super::{PreparedEdit, Project, Report, Selection, discovery, source_edit::EditSource};
use super::{ReferenceSources, StagedSource, WorkspaceRequest};
use crate::browse;
use crate::sync::validation::{self, Proposal, Version};
use crate::sync::views::{self, ActionTags, SourceViews, transfer::Rewritten};
use crate::sync::{settings, source};

fn project_catalog(
    root: &Path,
    prior: &Rewritten,
    tags: &ActionTags,
    references: Option<&ReferenceSources>,
    staged: Option<&BTreeMap<String, StagedSource>>,
    active: &dyn Fn() -> bool,
) -> io::Result<Report> {
    let mut report = discovery::full_catalog(&Project::new(root), active)?;
    report.conflicting_tag_nodes.clone_from(&tags.conflicts);
    if let Some(definitions) = prior.definitions(root, &report)? {
        report.tag_definitions = definitions;
    }
    if ardent_eval::needs_reference_targets(&report.tag_definitions, tags.entries()) {
        report.reference_targets = match references {
            Some(ReferenceSources::Ready(choices)) => choices.targets.clone(),
            _ => {
                discovery::live_choices(
                    root,
                    &report.tracked_files,
                    &mut report.browse_formats,
                    staged,
                    &report.tag_definitions,
                    active,
                )?
                .targets
            }
        };
    }
    discovery::load_required_views(&root.join(ARDENT_DIR), &mut report)?;
    Ok(report)
}

pub(super) struct Candidate {
    pub document: ResolvedFile,
    pub report: Report,
    pub rewritten: Option<Box<Rewritten>>,
}

fn needs_result(definitions: &TagDefinitions, tags: Option<&ActionTags>) -> bool {
    definitions.has_invariants()
        || tags.is_some_and(|tags| {
            definitions.has_project_requirements()
                || tags.entries().any(|entry| !entry.requires.is_empty())
        })
}

impl EditSource<'_> {
    fn catalog(&self, active: &dyn Fn() -> bool) -> io::Result<Report> {
        let Some((root, tags, _)) = self.project_tags else {
            return Ok(Report {
                tag_definitions: self.definitions.clone(),
                browse_formats: vec![self.plugin.clone()],
                ..Default::default()
            });
        };
        project_catalog(
            root,
            self.rewritten,
            tags,
            self.references,
            self.staged_sources,
            active,
        )
    }

    fn current(&self, report: &Report) -> io::Result<(ResolvedFile, predicates::ActionContext)> {
        let view = self
            .project_tags
            .and_then(|(_, tags, _)| tags.local_view())
            .cloned()
            .unwrap_or_default();
        let mut batch = browse::Candidates::new(report);
        let doc = batch.source(
            self.project_tags.map(|v| v.0),
            self.file,
            self.bytes,
            self.outline.clone(),
            self.plugin,
            SourceViews {
                draft: DraftInputs::default(),
                tags: view,
                stored: self.staged_views.clone(),
            },
        )?;
        Ok((doc, batch.into_context()))
    }

    fn check_assignment(&self) -> io::Result<()> {
        if let Some((_, tags, anchors)) = self.project_tags
            && let Some(index) = self.index
        {
            // A missing assignment and an unreadable one cannot grant the same freedom to edit.
            tags.check_rule_inputs(anchors, &self.outline.nodes[index].path, self.definitions)?;
            tags.lookup(self.file, anchors).assigned(
                &self.outline.nodes[index],
                self.bytes,
                self.definitions,
            )?;
        }
        Ok(())
    }

    pub(super) fn check_call(
        &self,
        path: &str,
        id: &str,
        arguments: &[String],
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if !self.definitions.has_preconditions() && !self.definitions.has_invariants() {
            return Ok(());
        }
        self.check_assignment()?;
        if !self.definitions.has_preconditions() {
            return Ok(());
        }
        let report = self.catalog(active)?;
        let (doc, mut context) = self.current(&report)?;
        predicates::check(
            &doc,
            &mut context,
            path,
            Invocation { id, arguments },
            Phase::Execution,
        )
    }

    fn candidate_views(
        &self,
        report: &Report,
        remapped: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        initialized: Option<&ViewFile>,
    ) -> io::Result<SourceViews> {
        let view = if let Some(view) = initialized {
            view.clone()
        } else {
            let mut view = self
                .project_tags
                .and_then(|(_, tags, _)| tags.local_view())
                .cloned()
                .unwrap_or_default();
            view.remap_after_deletion(
                remapped,
                deleted,
                Some(&self.definitions.fixed_string_fields()),
            );
            view
        };
        let mut views = SourceViews {
            draft: DraftInputs::default(),
            tags: view,
            stored: self.staged_views.clone(),
        };
        if let Some((root, _, _)) = self.project_tags {
            views::remap_stored(
                &mut views.stored,
                &root.join(ARDENT_DIR),
                self.file,
                report.views.iter().map(|view| view.name.as_str()),
                remapped,
                deleted,
            )?;
        }
        Ok(views)
    }

    pub(super) fn check_result(
        &self,
        bytes: &[u8],
        outline: &Outline,
        remapped: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        initialized: Option<&ViewFile>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<Box<Rewritten>>> {
        if !self.needs_result() {
            return Ok(None);
        }
        let candidate = self.candidate(
            bytes,
            outline,
            remapped,
            deleted,
            (initialized, DraftInputs::default()),
            active,
        )?;
        self.validate_candidate(&candidate, remapped, deleted)?;
        Ok(candidate.rewritten)
    }

    pub(super) fn needs_result(&self) -> bool {
        needs_result(self.definitions, self.project_tags.map(|(_, tags, _)| tags))
    }

    pub(super) fn candidate(
        &self,
        bytes: &[u8],
        outline: &Outline,
        remapped: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        (initialized, draft): (Option<&ViewFile>, DraftInputs),
        active: &dyn Fn() -> bool,
    ) -> io::Result<Candidate> {
        let report = self.catalog(active)?;
        let mut views = self.candidate_views(&report, remapped, deleted, initialized)?;
        views.draft = draft;
        let mut candidate = None;
        let mut updates = None;
        let moved = !remapped.is_empty() || deleted.is_some();
        if let Some((root, tags, _)) = self.project_tags
            && (moved || !report.reference_targets.0.is_empty())
        {
            let rewritten = if moved {
                self.rewritten.reorder(
                    &root.join(ARDENT_DIR),
                    self.definitions,
                    remapped,
                    deleted,
                )?
            } else {
                Rewritten::default()
            };
            let sources = Sources::Single {
                local: self,
                outline,
                view: &views.tags,
            };
            candidate = Some(rewritten.check_related(root, &report, tags, sources, active)?);
            if moved && self.staged_sources.is_some() {
                updates = Some(Box::new(rewritten));
            }
        }
        let after = candidate
            .unwrap_or_else(|| browse::Candidates::new(&report))
            .source(
                self.project_tags.map(|v| v.0),
                self.file,
                bytes,
                outline.clone(),
                self.plugin,
                views,
            )?;
        Ok(Candidate {
            document: after,
            report,
            rewritten: updates,
        })
    }

    pub(super) fn validate_candidate(
        &self,
        candidate: &Candidate,
        remapped: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
    ) -> io::Result<()> {
        let selected = self
            .index
            .and_then(|i| self.outline.nodes.get(i))
            .filter(|n| !deleted.is_some_and(|d| d.contains(&n.path)))
            .map(|n| outline::remap_path(remapped, &n.path).unwrap_or_else(|| n.path.clone()));
        validation::check_file(
            &candidate.document,
            &validation::RequiredValues::Calculated,
            selected.as_deref(),
            (remapped, deleted),
            || self.current(&candidate.report).map(|(doc, _)| doc),
        )
    }

    pub(super) fn explain(
        &self,
        offers: &mut AvailableActions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if !self.definitions.has_preconditions() {
            return Ok(());
        }
        self.check_assignment()?;
        let report = self.catalog(active)?;
        let (doc, mut context) = self.current(&report)?;
        let mut explain = |path: &str, id: &str, selectors: &[String]| {
            if let Err(error) = predicates::check(
                &doc,
                &mut context,
                path,
                Invocation {
                    id,
                    arguments: selectors,
                },
                Phase::Discovery,
            ) {
                let key = selectors
                    .first()
                    .map_or_else(|| id.to_owned(), |selector| format!("{id} {selector}"));
                offers
                    .blocked
                    .entry(path.into())
                    .or_default()
                    .insert(key, error.to_string());
            }
        };
        explain(&offers.node_path, "add-property", &[]);
        for p in &offers.set_property {
            explain(
                &p.node_path,
                "set-property",
                std::slice::from_ref(&p.declaration),
            );
        }
        for c in &offers.create {
            explain(
                &offers.node_path,
                "create-node",
                std::slice::from_ref(&c.child_type),
            );
        }
        if let Some(path) = &offers.delete {
            explain(path, "delete-node", &[]);
        }
        for action in &offers.workspace {
            if action.id != ActionId::MoveNode {
                explain(&action.node_path, action.id.as_str(), &[]);
            }
        }
        filter_moves(offers, &doc, &mut context, active)
    }
}

fn filter_moves(
    offers: &mut AvailableActions,
    doc: &ResolvedFile,
    context: &mut predicates::ActionContext,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    if offers.moves.is_empty()
        && !offers
            .workspace
            .iter()
            .any(|o| o.id == ActionId::MoveNode && o.enabled)
    {
        return Ok(());
    }
    let path = &offers.node_path;
    if !active() {
        return Err(io::Error::other("Rule check cancelled"));
    }
    let mut check = match predicates::move_checks(doc, context, path) {
        Ok(check) => check,
        Err(reason) => {
            offers.moves.clear();
            offers
                .workspace
                .retain(|o| o.id != ActionId::MoveNode || !o.enabled);
            offers
                .blocked
                .entry(path.clone())
                .or_default()
                .insert("move-node".into(), reason.to_string());
            return Ok(());
        }
    };
    let mut cancelled = false;
    let mut rejected = BTreeMap::new();
    let mut allowed = |direction: &str, target: &str| {
        if cancelled || !active() {
            cancelled = true;
            return false;
        }
        match check(direction, target) {
            Ok(()) => true,
            Err(error) => {
                rejected.insert(format!("move-node {direction} {target}"), error.to_string());
                false
            }
        }
    };
    offers
        .moves
        .retain(|p| allowed(p.direction.as_str(), &p.sibling));
    offers.workspace.retain_mut(|offer| {
        if offer.id != ActionId::MoveNode || !offer.enabled {
            return true;
        }
        let Some(parents) = offer
            .arguments
            .last_mut()
            .and_then(|a| a.allowed_values.as_mut())
        else {
            return true;
        };
        parents.retain(|parent| {
            let FieldValue::Text(destination) = parent else {
                return false;
            };
            if allowed("into", destination) {
                return true;
            }
            offer.destination_effects.remove(destination);
            false
        });
        !parents.is_empty()
    });
    if cancelled {
        return Err(io::Error::other("Rule check cancelled"));
    }
    let Some(reason) = rejected.values().next() else {
        return Ok(());
    };
    let blocked = offers.blocked.entry(path.clone()).or_default();
    if offers.moves.is_empty()
        && !offers
            .workspace
            .iter()
            .any(|o| o.id == ActionId::MoveNode && o.enabled)
        && rejected.values().all(|other| other == reason)
    {
        blocked.insert("move-node".into(), reason.clone());
    } else {
        blocked.extend(rejected);
    }
    Ok(())
}

impl Selection {
    pub(super) fn needs_result(&self) -> bool {
        needs_result(&self.definitions, Some(&self.tags))
    }

    pub(super) fn check_prepared(&mut self, edit: &mut PreparedEdit) -> io::Result<()> {
        if !self.needs_result() {
            return Ok(());
        }
        let outline = self
            .plugin
            .outline(&self.file, &edit.bytes)
            .map_err(io::Error::other)?;
        edit.rewritten = self.edit_source().check_result(
            &edit.bytes,
            &outline,
            &edit.remapped,
            edit.deleted.as_deref(),
            None,
            &|| true,
        )?;
        Ok(())
    }

    pub(super) fn check_workspace_result(
        &self,
        request: &WorkspaceRequest,
        rewritten: &Rewritten,
        staged: &BTreeMap<String, StagedSource>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if !self.needs_result() {
            return Ok(());
        }
        let report = project_catalog(
            &self.root,
            &self.rewritten,
            &self.tags,
            Some(&self.reference_sources),
            self.staged_sources.as_deref(),
            active,
        )?;
        let workspace = Sources::Workspace {
            request,
            staged,
            selected: self,
        };
        rewritten.check_related(&self.root, &report, &self.tags, workspace, active)?;
        Ok(())
    }
}

enum Sources<'a> {
    Single {
        local: &'a EditSource<'a>,
        outline: &'a Outline,
        view: &'a ViewFile,
    },
    Workspace {
        request: &'a WorkspaceRequest,
        staged: &'a BTreeMap<String, StagedSource>,
        selected: &'a Selection,
    },
}

impl Rewritten {
    fn definitions(&self, root: &Path, report: &Report) -> io::Result<Option<TagDefinitions>> {
        let Some(text) = &self.config else {
            return Ok(None);
        };
        let mut definitions =
            settings::project(&root.join(ARDENT_DIR), text, settings::Read::Browse)
                .map_err(io::Error::other)?
                .tag_definitions;
        definitions
            .resolve_with_metadata(&report.tag_definitions)
            .map_err(io::Error::other)?;
        Ok((definitions != report.tag_definitions).then_some(definitions))
    }

    fn check_related(
        &self,
        root: &Path,
        report: &Report,
        tags: &ActionTags,
        sources: Sources<'_>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<browse::Candidates> {
        if !report.outlines_complete
            && (!self.views.is_empty() || matches!(sources, Sources::Workspace { .. }))
        {
            return Err(io::Error::other("Cannot verify all affected files"));
        }
        let mut proposal = Proposal {
            definitions: self.definitions(root, report)?,
            ..Default::default()
        };
        if !report.reference_targets.0.is_empty() {
            let mut outlines = BTreeMap::new();
            match &sources {
                Sources::Single {
                    local,
                    outline,
                    view,
                } => {
                    outlines.insert(local.file, ((*outline).clone(), Some(*view)));
                }
                Sources::Workspace {
                    request, selected, ..
                } => {
                    for tracked in &report.tracked_files {
                        let file = tracked.path.as_str();
                        let Some(change) = request.edit.files.get(file) else {
                            continue;
                        };
                        if !active() {
                            return Err(io::Error::other("Rule check cancelled"));
                        }
                        let outline = report.browse_formats[tracked.format]
                            .clone()
                            .outline(file, &change.after)
                            .map_err(io::Error::other)?;
                        let view = self
                            .views
                            .get(file)
                            .and_then(|views| views.get(TAG_VIEW))
                            .or_else(|| selected.rewritten.views.get(file)?.get(TAG_VIEW))
                            .or(tags.view_for(file)?);
                        outlines.insert(file, (outline, view));
                    }
                }
            }
            proposal.project_outlines(report, outlines)?;
        }
        match &sources {
            Sources::Single { local, .. } => proposal.draft_file = Some(local.file),
            Sources::Workspace { request, .. } => {
                proposal.edited = Some(&request.edit.result_path);
                proposal.remapped = request.transfer.as_ref().map(|transfer| &transfer.paths);
            }
        }
        let changed = |file: &str| {
            self.views.contains_key(file)
                || matches!(&sources, Sources::Workspace { request, .. } if request.edit.files.contains_key(file))
        };
        proposal.check(report, changed, |tracked| {
            let file = &tracked.path;
            let (change, staged, stored, prior) = match &sources {
                Sources::Single { local, .. } => {
                    let stage = local.staged_sources.and_then(|files| files.get(file));
                    (None, stage, stage.map(|s| &s.stored), local.rewritten)
                }
                Sources::Workspace {
                    request,
                    staged,
                    selected,
                } => {
                    let stage = staged.get(file);
                    let stored = if file == &selected.file {
                        Some(&selected.staged_views)
                    } else {
                        stage.map(|s| &s.stored)
                    };
                    (
                        request.edit.files.get(file),
                        stage,
                        stored,
                        selected.rewritten.as_ref(),
                    )
                }
            };
            if !active() {
                return Err(io::Error::other("Rule check cancelled"));
            }
            let original = if change.is_none() && staged.is_none() {
                source::read_relative(root, Path::new(file))?
            } else {
                Vec::new()
            };
            let mut before = SourceViews {
                draft: DraftInputs::default(),
                tags: tags.view_for(file)?.cloned().unwrap_or_default(),
                stored: stored.cloned().unwrap_or_default(),
            };
            if let Some(tags) = prior.apply(file, &mut before.stored) {
                before.tags.clone_from(tags);
            }
            let mut after = before.clone();
            if let Some(tags) = self.apply(file, &mut after.stored) {
                after.tags.clone_from(tags);
            }
            let mut plugin = report.browse_formats[tracked.format].clone();
            Ok(move |version, batch: &mut browse::Candidates| {
                let (bytes, views) = match version {
                    Version::Proposed => (change.map(|c| &c.after), &mut after),
                    Version::Current => (change.map(|c| &c.before), &mut before),
                };
                let bytes = bytes
                    .or_else(|| staged.map(|stage| &stage.bytes))
                    .unwrap_or(&original);
                let outline = plugin.outline(file, bytes).map_err(io::Error::other)?;
                batch.source(
                    Some(root),
                    file,
                    bytes,
                    outline,
                    &plugin,
                    std::mem::take(views),
                )
            })
        })
    }
}
