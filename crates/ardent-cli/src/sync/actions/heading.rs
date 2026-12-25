//! Bind the verified provider edit to the original owners and the exact sidecar replacements.
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_actions::{Draft, Inputs, NAME, Origin, Proposal, ValidatedChange};
use ardent_core::actions::PropertyEdit;
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::{self, Outline};
use ardent_core::structure;
use ardent_core::tags::{ActionVerb, TAG_VIEW};
use ardent_eval::{ResolvedFile, inherited::ReferenceLoader, predicates};
use views::transfer::Rewritten;

use super::{
    EditSource, PreparedEdit, Project, Report, Selection, StagedSource, action_revision, discovery,
    properties, rules::RuleInputs, source, views,
};
use crate::browse;
use views::identity::{HeadingPositions, ReviewedReferences};
use views::reorder::{Effects, Relocation};

pub(in crate::sync) struct Heading {
    pub(super) proposal: Proposal,
    pub(super) references: ReviewedReferences,
    pub(super) positions: HeadingPositions,
    pub(super) effects: Effects,
}

enum OwnerInputs<'a> {
    Current(&'a mut ReviewedReferences),
    Proposed(&'a Rewritten),
}

impl EditSource<'_> {
    fn provider_revision(&self, offer: &PropertyEdit) -> io::Result<String> {
        let node = self
            .index
            .and_then(|index| self.outline.nodes.get(index))
            .ok_or_else(|| io::Error::other("Missing heading"))?;
        let grant = self
            .definitions
            .action_declarations(&node.type_tag, &self.check_assignment()?)
            .map_err(io::Error::other)?
            .into_iter()
            .find(|action| action.verb == ActionVerb::SetProperty && action.target == NAME)
            .ok_or_else(|| io::Error::other(format!("Missing name grant on {}", node.path)))?;
        let binding = serde_json::to_vec(&(
            grant.granted_by,
            &self.plugin.revision_hash,
            action_revision(self.plugin, &structure::content_hash(self.bytes)),
            &offer.property,
            &offer.target_type,
            &offer.range,
            &offer.constraint,
        ))?;
        Ok(structure::content_hash(&binding))
    }

    pub(super) fn prepare_heading(
        &self,
        origin: Origin,
        offer: &PropertyEdit,
        name: &str,
        (bytes, outline, paths): (&[u8], &Outline, &BTreeMap<String, String>),
        active: &dyn Fn() -> bool,
    ) -> io::Result<Heading> {
        let (root, tags, _) = self
            .project_tags
            .ok_or_else(|| io::Error::other("Missing rename project"))?;
        let index = self
            .index
            .ok_or_else(|| io::Error::other("Missing heading"))?;
        let target = &self.outline.nodes[index].path;
        let dir = root.join(ARDENT_DIR);
        let references = self
            .references
            .ok_or_else(|| io::Error::other("Missing rename catalog"))?;
        references.config.verify(&dir)?;
        let mut prior = self.rewritten.clone();
        for (file, stage) in self.staged_sources.into_iter().flatten() {
            let views = prior.views.entry(file.clone()).or_default();
            views.extend(stage.stored.clone());
            if let Some((_, tags)) = &stage.tags {
                views.insert(TAG_VIEW.into(), tags.clone());
            }
        }
        let mut effects = Relocation::new(paths, None, self.definitions).prepare(
            &dir,
            &prior,
            Some((self.file, outline, self.definitions)),
        )?;
        if prior
            .views
            .get(self.file)
            .and_then(|views| views.get(TAG_VIEW))
            .is_none()
            && effects.original.get(&tags.local) != tags.disk_revision.as_ref()
        {
            return Err(io::Error::other(format!(
                "{} changed during preparation",
                tags.local.display()
            )));
        }
        let replacements = effects
            .writes
            .iter()
            .map(|(path, text)| {
                (
                    path.clone(),
                    (
                        effects.original[path].clone(),
                        structure::content_hash(text.as_bytes()),
                    ),
                )
            })
            .collect();
        let draft = Draft {
            origin,
            target: target.clone(),
            name: name.into(),
            provider: self.provider_revision(offer)?,
            paths: paths.clone(),
            source: structure::content_hash(bytes),
            replacements,
            sync_views: effects.sync_views.clone(),
            destinations: effects.destinations.clone(),
            owners: effects.nodes.clone(),
            declarations: effects.declarations.clone(),
        };
        let mut state = self.heading_inputs(&draft, active)?;
        let provider = draft.provider.clone();
        let proposal = draft.prepare(state.inputs(&provider))?;
        let mut observed = state.observed;
        self.observe_rule_reads(proposal.reads(), &mut observed, active)?;
        let references = observed.bind(&dir, ())?.references;
        let positions = HeadingPositions::capture(
            &dir,
            proposal
                .request()
                .owners
                .iter()
                .map(String::as_str)
                .chain(proposal.reads()),
        )?;
        let result = &outline.nodes[index].path;
        effects.notes.insert(0, format!("{target} → {result}"));
        let projected =
            self.project_heading(&mut state.current.report, &effects, bytes, outline, active)?;
        for (path, cause) in proposal.diagnostics(&projected)? {
            effects.notes.push(format!("{path} · {cause}"));
        }
        if !effects.declarations.is_empty() {
            let report = &state.current.report;
            for ((owner, _), failure) in predicates::tag_failures(&report.tag_definitions, report)?
            {
                if effects.declarations.contains(&owner) {
                    effects.notes.push(failure);
                }
            }
        }
        Ok(Heading {
            proposal,
            references,
            positions,
            effects,
        })
    }

    fn observe_rule_reads<'a>(
        &self,
        reads: impl Iterator<Item = &'a str>,
        observed: &mut ReviewedReferences,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let references = self
            .references
            .ok_or_else(|| io::Error::other("Missing rename catalog"))?;
        let (_, tags, _) = self
            .project_tags
            .ok_or_else(|| io::Error::other("Missing rename project"))?;
        for path in reads {
            references
                .load(self.definitions, self.staged_sources, active)?
                .observe(path, path, observed)?;
            let file = outline::source_file(path);
            tags.observe_assignment(&file, observed);
            if !observed.providers.contains_key(&file) {
                let owner = references
                    .catalog
                    .owner(&file)
                    .ok_or_else(|| io::Error::other(format!("{file}: source is not tracked")))?;
                observed.providers.insert(file, owner.revision_hash.clone());
            }
        }
        Ok(())
    }

    fn project_heading(
        &self,
        report: &mut Report,
        effects: &Effects,
        bytes: &[u8],
        outline: &Outline,
        active: &dyn Fn() -> bool,
    ) -> io::Result<BTreeMap<String, ResolvedFile>> {
        let (root, tags, _) = self
            .project_tags
            .ok_or_else(|| io::Error::other("Missing rename project"))?;
        if let Some(defs) = effects
            .rewritten
            .definitions(&root.join(ARDENT_DIR), &report.tag_definitions)?
        {
            report.tag_definitions = defs;
        }
        let mut stored = self.staged_views.clone();
        let view = effects
            .rewritten
            .apply(self.file, &mut stored)
            .or_else(|| tags.local_view());
        let targets = OnceCell::new();
        let load = || {
            targets
                .get_or_init(|| {
                    let mut staged = self.staged_sources.cloned().unwrap_or_default();
                    StagedSource::project(&mut staged, self.file, bytes.to_owned());
                    for (file, stage) in &mut staged {
                        let revision = (file == self.file)
                            .then(|| tags.disk_revision.clone())
                            .flatten();
                        stage.apply_views(file, &effects.rewritten, revision);
                    }
                    self.references
                        .ok_or_else(|| "Missing reference catalog".to_owned())?
                        .choices(&report.tag_definitions, Some(&staged), active)
                        .map(|choices| choices.targets.0)
                        .map_err(|error| error.to_string())
                })
                .clone()
        };
        let mut batch = browse::Candidates::new(report);
        let mut projected = self.other_owners(
            &effects.nodes,
            &mut batch,
            OwnerInputs::Proposed(&effects.rewritten),
            &load,
        )?;
        let selected = batch.source(
            Some(root),
            self.file,
            bytes,
            outline.clone(),
            self.plugin,
            browse::Candidate {
                tags: view,
                stored: Some(&stored),
                references: Some(&load),
            },
        )?;
        projected.insert(self.file.to_owned(), selected);
        Ok(projected)
    }

    fn heading_inputs(&self, request: &Draft, active: &dyn Fn() -> bool) -> io::Result<State> {
        let (_, tags, anchors) = self
            .project_tags
            .ok_or_else(|| io::Error::other("Missing rename project"))?;
        for path in request.paths.keys() {
            tags.check_rule_inputs(anchors, path, self.definitions)?;
        }
        let current = self.current(active)?;
        let load = || {
            self.references
                .ok_or_else(|| "Missing reference catalog".to_owned())?
                .load(&current.doc.tag_definitions, self.staged_sources, active)
                .map(|catalog| catalog.targets.0.clone())
                .map_err(|error| error.to_string())
        };
        let mut observed = ReviewedReferences::default();
        observed
            .providers
            .insert(self.file.to_owned(), self.plugin.revision_hash.clone());
        observed.observe_tags(&tags.local, &tags.disk_revision);
        tags.observe_owners(&mut observed);
        let others = self.other_owners(
            &request.owners,
            &mut browse::Candidates::new(&current.report),
            OwnerInputs::Current(&mut observed),
            &load,
        )?;
        if matches!(request.origin, Origin::Command(_)) {
            for file in others.keys() {
                tags.observe_assignment(file, &mut observed);
            }
        }
        Ok(State {
            current,
            others,
            observed,
        })
    }

    fn other_owners(
        &self,
        owners: &BTreeSet<String>,
        batch: &mut browse::Candidates,
        mut inputs: OwnerInputs<'_>,
        load: &ReferenceLoader<'_>,
    ) -> io::Result<BTreeMap<String, ResolvedFile>> {
        let references = self
            .references
            .ok_or_else(|| io::Error::other("Missing reference catalog"))?;
        let root = &references.catalog.project.root;
        let mut others = BTreeMap::new();
        let files: BTreeSet<_> = owners
            .iter()
            .map(|path| outline::source_file(path))
            .filter(|file| file != self.file)
            .collect();
        for file in files {
            let mut plugin = references
                .catalog
                .owner(&file)
                .cloned()
                .ok_or_else(|| io::Error::other(format!("Missing owner in {file}")))?;
            let stage = self.staged_sources.and_then(|sources| sources.get(&file));
            let disk;
            let bytes = if let Some(stage) = stage {
                &stage.bytes
            } else {
                disk = source::read_relative(root, Path::new(&file))?;
                &disk
            };
            let outline = plugin.outline(&file, bytes).map_err(io::Error::other)?;
            let mut stored = stage.map(|stage| stage.stored.clone()).unwrap_or_default();
            let current = self
                .rewritten
                .apply(&file, &mut stored)
                .or_else(|| stage?.tags.as_ref().map(|(_, view)| view));
            let view = match &mut inputs {
                OwnerInputs::Current(observed) => {
                    observed.observe_file(file.clone(), &structure::content_hash(bytes));
                    observed
                        .providers
                        .insert(file.clone(), plugin.revision_hash.clone());
                    current
                }
                OwnerInputs::Proposed(changes) => changes.apply(&file, &mut stored).or(current),
            };
            let doc = batch.source(
                Some(root),
                &file,
                bytes,
                outline,
                &plugin,
                browse::Candidate {
                    tags: view,
                    stored: Some(&stored),
                    references: Some(load),
                },
            )?;
            others.insert(file, doc);
        }
        Ok(others)
    }
}

struct State {
    current: RuleInputs,
    others: BTreeMap<String, ResolvedFile>,
    observed: ReviewedReferences,
}

impl State {
    fn inputs<'a>(&'a mut self, provider: &'a str) -> Inputs<'a, Report> {
        Inputs {
            provider,
            receiver: &self.current.doc,
            context: &mut self.current.context,
            catalog: &self.current.report,
            other_files: &self.others,
        }
    }
}

impl Selection {
    pub(super) fn authorize_heading(
        &self,
        project: &Project,
        edit: &PreparedEdit,
        proposal: Proposal,
        positions: HeadingPositions,
        effects: &Effects,
        receipt: Option<&views::reorder::Receipt>,
    ) -> io::Result<ValidatedChange> {
        let dir = self.root.join(ARDENT_DIR);
        let request = proposal.request();
        let target = &request.target;
        let (mut current, _) = project.action_snapshot(
            target,
            Some(&self.action_revision),
            None,
            self.lock.try_clone()?,
            None,
            self.positions.clone(),
        )?;
        let mut source = current.edit_source();
        let offer = source
            .property_grants()?
            .into_iter()
            .find(|grant| Some(grant.target) == source.index && grant.edit.key() == NAME)
            .ok_or_else(|| {
                io::Error::other(format!(
                    "set-property {NAME} is no longer permitted on {target}"
                ))
            })?;
        if let Some(definition) = source.definitions.property_definition(NAME) {
            properties::validate_source_property(&definition, NAME, &request.name)?;
        }
        let provider = source.provider_revision(&offer.edit)?;
        let mut state = source.heading_inputs(request, &|| true)?;
        let mut observed = std::mem::take(&mut state.observed);
        proposal
            .validate(
                state.inputs(&provider),
                &edit.bytes,
                &effects.writes,
                |reads| {
                    source.observe_rule_reads(
                        reads.iter().map(AsRef::as_ref),
                        &mut observed,
                        &|| true,
                    )?;
                    #[cfg(test)]
                    if let Some(hook) = super::BEFORE_HEADING_WRITE.take() {
                        hook()?;
                    }
                    let (_, tags, anchors) = source
                        .project_tags
                        .ok_or_else(|| io::Error::other("Missing rename project"))?;
                    if let Some(changed) = Relocation::new(&edit.remapped, None, source.definitions)
                        .verify_membership(
                            tags,
                            effects,
                            &positions,
                            (source.file, source.definitions, || {
                                source
                                    .plugin
                                    .outline(source.file, &edit.bytes)
                                    .map_err(io::Error::other)
                            }),
                        )?
                    {
                        for path in edit.remapped.keys() {
                            changed.check_rule_inputs(anchors, path, source.definitions)?;
                        }
                        changed.observe_owners(&mut observed);
                    }
                    #[cfg(test)]
                    if let Some(hook) = super::AFTER_HEADING_SCAN.take() {
                        hook()?;
                    }
                    discovery::verify_providers(project, std::mem::take(&mut observed.providers))?;
                    observed.verify_values(&project.root, Some((source.file, source.bytes)))?;
                    source
                        .references
                        .ok_or_else(|| io::Error::other("Missing rename catalog"))?
                        .config
                        .verify(&dir)?;
                    if let Some(receipt) = receipt {
                        receipt.check_original_files(&dir)?;
                    }
                    effects.check_sync_views(&dir)
                },
            )
            .map_err(io::Error::from)
    }
}

#[cfg(test)]
impl Selection {
    pub(crate) fn test_heading_command(
        &mut self,
        path: &str,
        name: &str,
    ) -> io::Result<PreparedEdit> {
        use ardent_core::commands::CommandId;
        let command = CommandId::new("test.rename").expect("qualified command");
        self.edit_source()
            .prepare_from(path, NAME, name, None, Origin::Command(command))
    }
}
