//! Use the selected source and projected tag entries, including earlier steps of a hosted plan.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use ardent_core::actions::{ActionId, AvailableActions, CreateSignature};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::view::{FieldValue, ViewFile};
use ardent_eval::ResolvedFile;
use ardent_eval::predicates::{self, Invocation};

use super::{Project, Report, discovery, source_edit::EditSource};
use crate::browse;
use crate::sync::views::{ActionTags, transfer::Rewritten};

pub(super) enum Discovery {
    ChildTypes,
    Actions,
}

fn project_catalog(
    project: &Project,
    prior: &Rewritten,
    tags: &ActionTags,
    active: &dyn Fn() -> bool,
) -> io::Result<Report> {
    let root = &project.root;
    let mut report = discovery::full_catalog(project, active)?;
    report.conflicting_tag_nodes.clone_from(&tags.conflicts);
    if let Some(definitions) = prior.definitions(&root.join(ARDENT_DIR), &report.tag_definitions)? {
        report.tag_definitions = definitions;
    }
    discovery::load_precondition_views(&root.join(ARDENT_DIR), &mut report)?;
    Ok(report)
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
        let local;
        let project = if let Some(references) = self.references {
            &references.catalog.project
        } else {
            local = Project::new(root);
            &local
        };
        project_catalog(project, self.rewritten, tags, active)
    }

    pub(super) fn current(&self, active: &dyn Fn() -> bool) -> io::Result<RuleInputs> {
        let report = self.catalog(active)?;
        let empty = ViewFile::default();
        let view = self
            .project_tags
            .and_then(|(_, tags, _)| tags.local_view())
            .unwrap_or(&empty);
        let mut batch = browse::Candidates::new(&report);
        let load = || {
            self.references
                .ok_or_else(|| "No project reference targets".to_owned())?
                .load(&report.tag_definitions, self.staged_sources, active)
                .map(|choices| choices.targets.0.clone())
                .map_err(|error| error.to_string())
        };
        let doc = batch.source(
            self.project_tags.map(|v| v.0),
            self.file,
            self.bytes,
            self.outline.clone(),
            self.plugin,
            browse::Candidate {
                tags: Some(view),
                stored: Some(self.staged_views),
                references: self.references.map(|_| &load as &_),
            },
        )?;
        Ok(RuleInputs {
            doc,
            context: batch.into_context(),
            report,
        })
    }

    pub(super) fn check_assignment(&self) -> io::Result<Vec<String>> {
        if let Some((_, tags, anchors)) = self.project_tags
            && let Some(index) = self.index
        {
            // A missing assignment and an unreadable one cannot grant the same freedom to edit.
            tags.check_rule_inputs(anchors, &self.outline.nodes[index].path, self.definitions)?;
            return tags.lookup(self.file, anchors).assigned(
                &self.outline.nodes[index],
                self.bytes,
                self.definitions,
            );
        }
        Ok(Vec::new())
    }

    pub(super) fn check_call(
        &self,
        path: &str,
        call: Invocation<'_>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        Checks::new(self, active)?.check(path, call).map(drop)
    }

    pub(super) fn authorize_creation(
        &self,
        parent: &str,
        offer: &CreateSignature,
        active: &dyn Fn() -> bool,
    ) -> io::Result<CreationAuthorization> {
        let child = &offer.child_type;
        let targets = self.check_creation(parent, child, active)?;
        Ok(CreationAuthorization {
            parent: parent.into(),
            child: child.clone(),
            targets,
        })
    }

    fn check_creation(
        &self,
        parent: &str,
        child: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<BTreeSet<Arc<str>>> {
        let node = self
            .index
            .and_then(|i| self.outline.nodes.get(i))
            .filter(|node| node.path == parent)
            .ok_or_else(|| io::Error::other(format!("Missing creation parent {parent}")))?;
        let mut checks = Checks::new(self, active)?;
        let grants = self
            .definitions
            .create_grants(&node.type_tag, &checks.assigned)
            .map_err(io::Error::other)?;
        if !grants.contains(child) || super::creation_disabled(self.disabled_actions, parent, child)
        {
            return Err(io::Error::other(format!(
                "create-node {child} is not permitted on {parent}"
            )));
        }
        checks.check(parent, Invocation::create(child))
    }

    pub(super) fn explain(
        &self,
        scope: Discovery,
        offers: &mut AvailableActions,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if !self.definitions.has_preconditions() {
            return Ok(());
        }
        let mut checks = Checks::new(self, active)?;
        let mut explain = |path: &str, id: &str, selector: Option<&str>| -> io::Result<()> {
            let Some(inputs) = checks.for_action(path, id)? else {
                return Ok(());
            };
            let call = Invocation::discover(&inputs.doc.tag_definitions, id, selector);
            if let Err(error) = predicates::check(&inputs.doc, &mut inputs.context, path, call) {
                let key = selector.map_or_else(|| id.to_owned(), |s| format!("{id} {s}"));
                offers
                    .blocked
                    .entry(path.into())
                    .or_default()
                    .insert(key, error.to_string());
            }
            Ok(())
        };
        for creation in &offers.create {
            explain(&offers.node_path, "create-node", Some(&creation.child_type))?;
        }
        if matches!(scope, Discovery::ChildTypes) {
            return Ok(());
        }
        explain(&offers.node_path, "add-property", None)?;
        for p in &offers.set_property {
            explain(&p.node_path, "set-property", Some(&p.declaration))?;
        }
        if let Some(path) = &offers.delete {
            explain(path, "delete-node", None)?;
        }
        for action in &offers.workspace {
            if action.id != ActionId::MoveNode {
                explain(&action.node_path, action.id.as_str(), None)?;
            }
        }
        if (!offers.moves.is_empty()
            || offers
                .workspace
                .iter()
                .any(|o| o.id == ActionId::MoveNode && o.enabled))
            && let Some(inputs) = checks.for_action(&offers.node_path, "move-node")?
        {
            filter_moves(offers, &inputs.doc, &mut inputs.context, active)?;
        }
        Ok(())
    }
}

pub(super) struct RuleInputs {
    pub(super) doc: ResolvedFile,
    pub(super) context: predicates::ActionContext,
    pub(super) report: Report,
}

/// A prepared creation always depends on the original parent, even without a CEL rule.
pub(in crate::sync) struct CreationAuthorization {
    parent: String,
    child: String,
    targets: BTreeSet<Arc<str>>,
}

impl CreationAuthorization {
    pub(in crate::sync) fn targets(&self) -> impl Iterator<Item = &str> {
        self.targets.iter().map(AsRef::as_ref)
    }

    pub(super) fn recheck(&self, source: EditSource<'_>, tags: &ActionTags) -> io::Result<()> {
        let (root, _, anchors) = source
            .project_tags
            .ok_or_else(|| io::Error::other("Missing creation project"))?;
        let disabled = tags.disabled_actions(source.file, anchors, source.definitions)?;
        // Review can use a plan's projections. At publication earlier steps are already on disk.
        let current = EditSource {
            project_tags: Some((root, tags, anchors)),
            disabled_actions: &disabled,
            staged_views: &BTreeMap::new(),
            staged_sources: None,
            rewritten: &Rewritten::default(),
            ..source
        };
        let targets = current.check_creation(&self.parent, &self.child, &|| true)?;
        if !targets.is_subset(&self.targets) {
            return Err(io::Error::other(
                "Creation preconditions changed. Review the action again.",
            ));
        }
        Ok(())
    }
}

struct Checks<'a, 'b> {
    source: &'a EditSource<'b>,
    active: &'a dyn Fn() -> bool,
    assigned: Vec<String>,
    inputs: Option<RuleInputs>,
}

impl<'a, 'b> Checks<'a, 'b> {
    fn new(source: &'a EditSource<'b>, active: &'a dyn Fn() -> bool) -> io::Result<Self> {
        Ok(Self {
            source,
            active,
            assigned: source.check_assignment()?,
            inputs: None,
        })
    }

    fn check(&mut self, path: &str, call: Invocation<'_>) -> io::Result<BTreeSet<Arc<str>>> {
        if self.source.definitions.has_preconditions()
            && let Some(inputs) = self.for_action(path, call.action())?
        {
            return predicates::check(&inputs.doc, &mut inputs.context, path, call);
        }
        Ok(BTreeSet::new())
    }

    fn for_action(&mut self, path: &str, action: &str) -> io::Result<Option<&mut RuleInputs>> {
        let source = self.source;
        if self.inputs.is_none() {
            // A different receiver or a staged configuration needs the full projected document.
            if source.rewritten.config.is_none()
                && let Some(node) = source.index.and_then(|i| source.outline.nodes.get(i))
                && node.path == path
                && source
                    .definitions
                    .rules(&node.type_tag, &self.assigned, Some(action))
                    .map_err(io::Error::other)?
                    .is_empty()
            {
                return Ok(None);
            }
            self.inputs = Some(source.current(self.active)?);
        }
        Ok(self.inputs.as_mut())
    }
}

fn filter_moves(
    offers: &mut AvailableActions,
    doc: &ResolvedFile,
    context: &mut predicates::ActionContext,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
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
