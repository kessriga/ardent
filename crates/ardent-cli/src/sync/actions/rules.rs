//! Use the selected source and projected tag entries, including earlier steps of a hosted plan.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::actions::{ActionId, AvailableActions};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::{self, Outline};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::{DeletedSubtree, FieldValue, ViewFile};
use ardent_tui::Document;

use super::{PreparedEdit, Project, Report, Selection, discovery, source_edit::EditSource};
use crate::browse::{
    self,
    predicates::{self, Invocation, Phase},
};

use super::{StagedSource, WorkspaceRequest};
use crate::sync::views::{self, ActionTags, SourceViews, transfer::Rewritten};
use crate::sync::{settings, source};

fn project_catalog(
    root: &Path,
    prior: &Rewritten,
    tags: &ActionTags,
    active: &dyn Fn() -> bool,
) -> io::Result<Report> {
    let mut report = discovery::full_catalog(&Project::new(root), active)?;
    report.conflicting_tag_nodes.clone_from(&tags.conflicts);
    if let Some(definitions) = prior.definitions(root, &report)? {
        report.tag_definitions = definitions;
    }
    discovery::load_required_views(&root.join(ARDENT_DIR), &mut report)?;
    Ok(report)
}

pub(super) struct Candidate {
    pub document: Document,
    pub report: Report,
    pub rewritten: Option<Box<Rewritten>>,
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
        project_catalog(root, self.rewritten, tags, active)
    }

    fn current(&self, report: &Report) -> io::Result<(Document, predicates::ActionContext)> {
        let view = self
            .project_tags
            .and_then(|(_, tags, _)| tags.local_view())
            .cloned()
            .unwrap_or_default();
        browse::action_candidate(
            self.project_tags.map(|v| v.0),
            self.file,
            self.bytes,
            self.outline.clone(),
            self.plugin,
            report,
            SourceViews {
                tags: view,
                stored: self.staged_views.clone(),
            },
        )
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
        let candidate = self.candidate(bytes, outline, remapped, deleted, initialized, active)?;
        self.validate_candidate(&candidate, remapped, deleted)?;
        Ok(candidate.rewritten)
    }

    pub(super) fn needs_result(&self) -> bool {
        self.definitions.has_invariants()
            || self.project_tags.is_some_and(|(_, tags, _)| {
                self.definitions.has_project_requirements()
                    || tags
                        .local_view()
                        .is_some_and(|v| v.entries.iter().any(|e| !e.requires.is_empty()))
            })
    }

    pub(super) fn candidate(
        &self,
        bytes: &[u8],
        outline: &Outline,
        remapped: &BTreeMap<String, String>,
        deleted: Option<&DeletedSubtree>,
        initialized: Option<&ViewFile>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Candidate> {
        let report = self.catalog(active)?;
        let views = self.candidate_views(&report, remapped, deleted, initialized)?;
        let mut candidate = None;
        let mut updates = None;
        if let Some((root, tags, _)) = self.project_tags
            && self.definitions.has_invariants()
            && (!remapped.is_empty() || deleted.is_some())
        {
            let rewritten = self.rewritten.reorder(
                &root.join(ARDENT_DIR),
                self.definitions,
                remapped,
                deleted,
            )?;
            candidate =
                rewritten.check_related(root, &report, tags, Sources::Single(self), active)?;
            if self.staged_sources.is_some() {
                updates = Some(Box::new(rewritten));
            }
        }
        let after = browse::source_candidate(
            self.project_tags.map(|v| v.0),
            self.file,
            bytes,
            outline.clone(),
            self.plugin,
            candidate.as_ref().unwrap_or(&report),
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
        browse::check_calculations(
            &candidate.document,
            |_| true,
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
    doc: &Document,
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
    pub(super) fn check_prepared(&mut self, edit: &mut PreparedEdit) -> io::Result<()> {
        if !self.definitions.has_invariants() {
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
        if !self.definitions.has_invariants() {
            return Ok(());
        }
        let report = project_catalog(&self.root, &self.rewritten, &self.tags, active)?;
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
    Single(&'a EditSource<'a>),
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

    fn catalog(&self, root: &Path, report: &Report) -> io::Result<Option<Report>> {
        let Some(definitions) = self.definitions(root, report)? else {
            return Ok(None);
        };
        predicates::validate_change(
            &predicates::tag_failures(&report.tag_definitions, report)?,
            &predicates::tag_failures(&definitions, report)?,
            None,
        )?;
        Ok(Some(Report {
            tag_definitions: definitions,
            browse_formats: report.browse_formats.clone(),
            views: report.views.clone(),
            conflicting_tag_nodes: report.conflicting_tag_nodes.clone(),
            compilation_dir: report.compilation_dir.clone(),
            values: report.values.clone(),
            ..Default::default()
        }))
    }

    fn check_related(
        &self,
        root: &Path,
        report: &Report,
        tags: &ActionTags,
        sources: Sources<'_>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<Report>> {
        let candidate = self.catalog(root, report)?;
        if !report.outlines_complete
            && (candidate.is_some()
                || !self.views.is_empty()
                || matches!(sources, Sources::Workspace { .. }))
        {
            return Err(io::Error::other("Cannot verify all affected files"));
        }
        let unchanged = BTreeMap::new();
        let (paths, edited) = match &sources {
            Sources::Workspace { request, .. } => (
                request
                    .transfer
                    .as_ref()
                    .map_or(&unchanged, |transfer| &transfer.paths),
                Some(request.edit.result_path.as_str()),
            ),
            Sources::Single(_) => (&unchanged, None),
        };
        for tracked in &report.tracked_files {
            let file = &tracked.path;
            let (change, staged, stored, prior) = match &sources {
                Sources::Single(local) if local.file == file => continue,
                Sources::Single(local) => {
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
            if change.is_none() && candidate.is_none() && !self.views.contains_key(file) {
                continue;
            }
            if !active() {
                return Err(io::Error::other("Rule check cancelled"));
            }
            let original;
            let (before_bytes, after_bytes) = if let Some(change) = change {
                (&change.before, &change.after)
            } else if let Some(stage) = staged {
                (&stage.bytes, &stage.bytes)
            } else {
                original = source::read_relative(root, Path::new(file))?;
                (&original, &original)
            };
            let mut before = SourceViews {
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
            let mut load = |bytes: &[u8], views, catalog: &Report| {
                let outline = plugin.outline(file, bytes).map_err(io::Error::other)?;
                browse::source_candidate(Some(root), file, bytes, outline, &plugin, catalog, views)
            };
            let doc = load(after_bytes, after, candidate.as_ref().unwrap_or(report))?;
            browse::check_calculations(
                &doc,
                |_| true,
                edited,
                (paths, None),
                || load(before_bytes, before, report),
            )?;
        }
        Ok(candidate)
    }
}
