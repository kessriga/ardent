//! Derive the exact authored replacements before a caller sees the review.
use super::project::ViewPlugins;
use super::{
    BTreeMap, BTreeSet, MAX_SOURCE_BYTES, Path, PathBuf, Projection, Relocation, Rewritten, config,
    config_references, conflict, files, io, outline, parse, structure, tags,
};
use crate::sync::actions::{StagedSource, discovery::SourceCatalog};
use crate::sync::views::{
    ActionTags, Context, EntryMetadata, ViewPlan, children, identity::HeadingPositions,
    reconcile::HeadingViews, resolve, view_path,
};
use ardent_core::outline::Outline;
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{self, FieldValue, Fields, ViewEntry, ViewFile};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::sync) struct Effects {
    pub rewritten: Rewritten,
    plan: ViewPlan,
    pub metadata: EntryMetadata,
    repair: Option<(String, config_references::Repair)>,
    pub reconciliation: String,
    project_matches: bool,
    pub original: BTreeMap<PathBuf, String>,
    pub writes: BTreeMap<PathBuf, String>,
    pub nodes: BTreeSet<String>,
    pub sync_views: BTreeMap<PathBuf, (Option<String>, String)>,
    pub(in crate::sync) destinations: BTreeSet<String>,
    pub declarations: BTreeSet<String>,
    literals: BTreeSet<String>,
    pub notes: Vec<String>,
    pub(super) recorded_strings: Option<BTreeSet<String>>,
    pub(super) used: BTreeSet<String>,
}

fn field_summary(fields: &Fields) -> io::Result<String> {
    const LIMIT: usize = 80;
    let mut parts = Vec::new();
    for (name, value) in fields {
        let summary = match value {
            FieldValue::Text(text) if text.chars().count() > LIMIT => {
                format!("{} characters", text.chars().count())
            }
            FieldValue::Texts(items)
                if items.len() > 5
                    || items.iter().map(|item| item.chars().count()).sum::<usize>() > LIMIT =>
            {
                format!("{} items", items.len())
            }
            FieldValue::Values(items) => format!("{} items", items.len()),
            _ => serde_json::to_string(value)?,
        };
        parts.push(format!("{name} = {summary}"));
    }
    Ok(parts.join(", "))
}

#[derive(Clone, Copy)]
pub(in crate::sync) struct Document<'a> {
    pub file: &'a str,
    pub bytes: &'a [u8],
    pub outline: &'a Outline,
    pub definitions: &'a TagDefinitions,
    pub metadata: Option<&'a EntryMetadata>,
    pub catalog: &'a SourceCatalog,
    pub staged: Option<&'a BTreeMap<String, StagedSource>>,
    pub active: &'a dyn Fn() -> bool,
}

impl Effects {
    fn touches_destination(&self, entry: &ViewEntry, project: Option<&BTreeSet<String>>) -> bool {
        let mut found = false;
        entry.visit_node_paths(project, |path| found |= self.destinations.contains(path));
        found
    }

    pub(in crate::sync) fn check_sync_views(&self, dir: &Path) -> io::Result<()> {
        let config = Path::new(config::FILE_NAME);
        if self.repair.is_some() && !self.writes.contains_key(config) {
            files::check_revision(dir, config, self.original.get(config).map(String::as_str))?;
        }
        for (path, (original, _)) in &self.sync_views {
            if !self.writes.contains_key(path) {
                files::check_revision(dir, path, original.as_deref())?;
            }
        }
        Ok(())
    }

    /// Sync starts after the receipt has published its path rewrites.
    pub(in crate::sync) fn guard_refresh(&self, expected: &mut super::actions::TagRevisions) {
        for (path, (original, _)) in &self.sync_views {
            expected.insert(path.clone(), original.clone());
        }
        for (path, text) in &self.writes {
            if path != Path::new(config::FILE_NAME) {
                expected.insert(path.clone(), Some(structure::content_hash(text.as_bytes())));
            }
        }
    }

    pub(in crate::sync) fn finish_config(self, dir: &Path) -> io::Result<ViewPlan> {
        if let Some((original, repair)) = self.repair {
            repair.publish(dir, &original)?;
        }
        Ok(self.plan)
    }

    fn resolve_views(
        &mut self,
        dir: &Path,
        all: &files::Files,
        before: &BTreeMap<PathBuf, ViewFile>,
        context: &Context,
        document: Document<'_>,
        plugins: &mut ViewPlugins,
    ) -> io::Result<()> {
        let index = context.index();
        let mut errors = Vec::new();
        let mut unreadable = Default::default();
        let mut candidates = resolve::entries(
            dir,
            all,
            context,
            (&index, document.definitions),
            resolve::Scope::Document {
                file: document.file,
                bytes: document.bytes,
                staged: document.staged,
            },
            &mut unreadable,
            &mut errors,
        )?;
        resolve::normalize(
            context,
            &index,
            true,
            &mut candidates,
            &mut plugins.loaded,
            &mut errors,
            |path, slot, entry| {
                let input = &all[path].view.entries[slot];
                before
                    .get(path)
                    .is_some_and(|old| &old.entries[slot] != input)
                    || self.touches_destination(input, None)
                    || self.touches_destination(entry, None)
            },
        )?;
        let mut affected: BTreeSet<_> = before.keys().cloned().collect();
        for (path, entries) in &mut candidates {
            let raw = &all[path].view;
            let original = before.get(path).unwrap_or(raw);
            for ((old, input), candidate) in original.entries.iter().zip(&raw.entries).zip(entries)
            {
                let new = &candidate.entry;
                let project = tags::is_tag_file(path).then_some(&self.literals);
                if old == input
                    && !self.touches_destination(input, project)
                    && !self.touches_destination(new, project)
                {
                    if new != input {
                        candidate.entry.clone_from(input);
                    }
                    candidate.destination.clone_from(path);
                    continue;
                }
                let moved = candidate.destination != *path;
                if new == old && !moved {
                    continue;
                }
                let reattached = self.destinations.contains(&new.anchor.link.path)
                    && (moved
                        || old.anchor.link.path == input.anchor.link.path
                            && input.anchor != new.anchor);
                if old != input || !reattached && old != new {
                    self.describe(path, old, new)?;
                }
                if reattached {
                    self.notes.push(format!(
                        "{} · reattach {} in {} with {}",
                        path.display(),
                        new.anchor.link.path,
                        candidate.destination.display(),
                        field_summary(&new.fields)?
                    ));
                }
                affected.insert(path.clone());
                affected.insert(candidate.destination.clone());
            }
        }
        self.metadata = document.metadata.cloned().unwrap_or_default();
        self.plan = ViewPlan::prepare(
            dir,
            all,
            &unreadable,
            candidates,
            |path| plugins.protected(path),
            (&mut errors, &mut self.notes),
            Some(HeadingViews {
                affected: &mut affected,
                metadata: &mut self.metadata,
                revisions: &mut self.sync_views,
            }),
        )?;
        for path in &affected {
            plugins.check(path)?;
        }
        for (path, (before, _)) in &mut self.sync_views {
            *before = self.original.get(path).cloned();
        }
        if !errors.is_empty() {
            return Err(io::Error::other(errors.join("\n")));
        }
        let results = self.plan.checked_results(MAX_SOURCE_BYTES)?;
        for path in affected {
            let view = results
                .get(path.as_path())
                .copied()
                .or_else(|| all.get(&path).map(|stored| &stored.view))
                .ok_or_else(|| conflict(&path))?;
            self.rewritten.insert(&path, view.clone())?;
        }
        let entries = self
            .rewritten
            .views
            .values()
            .filter_map(|views| views.get(TAG_VIEW))
            .flat_map(|view| &view.entries)
            .filter(|entry| self.destinations.contains(&entry.anchor.link.path));
        if let Some(path) = tags::duplicate_assignments(entries, &index).first() {
            return Err(io::Error::other(tags::duplicate(path)));
        }
        Ok(())
    }

    fn describe(&mut self, path: &Path, old: &ViewEntry, new: &ViewEntry) -> io::Result<()> {
        let owner = &old.anchor.link.path;
        if view::deleted_original_path(owner).is_none() {
            self.nodes.insert(owner.clone());
        }
        let detail = if owner != &new.anchor.link.path {
            format!(
                "move entry to {} with {}",
                new.anchor.link.path,
                field_summary(&new.fields)?
            )
        } else {
            "update references".to_owned()
        };
        self.notes
            .push(format!("{} · {owner} · {detail}", path.display()));
        Ok(())
    }
}

impl Relocation<'_> {
    fn heading_context(
        &self,
        dir: &Path,
        all: &files::Files,
        text: &str,
        document: Document<'_>,
        plugins: &ViewPlugins,
    ) -> io::Result<(Context, bool)> {
        let local = || {
            let mut context = Context::default();
            Arc::make_mut(&mut context.outlines)
                .insert(document.file.to_owned(), document.outline.clone());
            context
        };
        let mut context = local();
        if document.definitions.has_required_children() {
            let mut local_tags = files::Files::new();
            for (path, stored) in all.iter().filter(|(path, _)| tags::is_tag_file(path)) {
                let view = &mut local_tags.entry(path.clone()).or_default().view;
                view.entries.extend(
                    stored
                        .view
                        .entries
                        .iter()
                        .filter(|entry| {
                            outline::source_file(&entry.anchor.link.path) == document.file
                        })
                        .cloned(),
                );
            }
            children::project(
                dir,
                &mut context,
                &local_tags,
                &Default::default(),
                document.definitions,
                true,
            )?;
        }
        let needs_matches = {
            let index = context.index();
            let missing = |link: &view::Reference| {
                index.node_type(&link.path).is_none()
                    && index.matching_paths(&link.fingerprint).next().is_some()
            };
            all.values()
                .flat_map(|file| &file.view.entries)
                .any(|entry| {
                    (outline::source_file(&entry.anchor.link.path) == document.file
                        && missing(&entry.anchor.link))
                        || entry.refs.iter().any(missing)
                })
                || config_references::metadata(text)?.iter().any(missing)
        };
        // Exact links need only this file. Fingerprint ties and view snapshots need the project.
        let project = needs_matches || !plugins.loaded.is_empty();
        if project {
            context = local();
            document.catalog.scan_others(
                document.file,
                document.staged,
                document.active,
                |file, outline, hash| {
                    context.source_hashes.insert(file.clone(), hash);
                    Arc::make_mut(&mut context.outlines).insert(file, outline);
                },
            )?;
            children::project(
                dir,
                &mut context,
                all,
                &Default::default(),
                document.definitions,
                true,
            )?;
        }
        Ok((context, project))
    }

    pub(in crate::sync) fn prepare(
        &self,
        dir: &Path,
        prior: &Rewritten,
        heading: Option<Document<'_>>,
    ) -> io::Result<Effects> {
        self.project(dir, prior, heading, Projection::default().load(dir)?)
    }

    fn project(
        &self,
        dir: &Path,
        prior: &Rewritten,
        heading: Option<Document<'_>>,
        (mut all, bytes): (files::Files, Vec<u8>),
    ) -> io::Result<Effects> {
        for (file, views) in &prior.views {
            for (name, view) in views {
                let stored = all.entry(view_path(file, name)).or_default();
                stored.digest = Some(structure::content_hash(
                    files::serialize(view, MAX_SOURCE_BYTES)?.as_bytes(),
                ));
                stored.view.clone_from(view);
            }
        }
        let mut effects = Effects {
            literals: self.literals.clone(),
            ..Effects::default()
        };
        let mut originals = BTreeMap::new();
        for (path, stored) in &mut all {
            let before = stored.digest.take().ok_or_else(|| conflict(path))?;
            effects.original.insert(path.clone(), before);
            let project = tags::is_tag_file(path).then_some(&self.literals);
            if let Some(deleted) = self.deleted {
                for entry in &stored.view.entries {
                    entry.visit_node_paths(project, |p| {
                        if deleted.fingerprints.contains_key(p) {
                            effects.used.insert(p.to_owned());
                        }
                    });
                }
            }
            let mut view = stored.view.clone();
            let changed = self.view(path, &mut view);
            if changed && let Some(fields) = project {
                effects
                    .recorded_strings
                    .get_or_insert_with(BTreeSet::new)
                    .extend(
                        view.entries
                            .iter()
                            .flat_map(|entry| entry.fields.keys())
                            .filter(|key| fields.contains(*key))
                            .cloned(),
                    );
            }
            if changed {
                let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
                parse(encoded.as_bytes())?;
                effects.writes.insert(path.clone(), encoded);
                if heading.is_some() {
                    originals.insert(path.clone(), std::mem::replace(&mut stored.view, view));
                } else {
                    effects.rewritten.insert(path, view)?;
                }
            }
        }
        let text = prior
            .config
            .as_deref()
            .unwrap_or(std::str::from_utf8(&bytes).map_err(io::Error::other)?);
        let config = PathBuf::from(config::FILE_NAME);
        effects
            .original
            .insert(config.clone(), structure::content_hash(text.as_bytes()));
        if let Some(updated) = self.config(text)? {
            if let Some(deleted) = self.deleted {
                effects.used.extend(
                    config_references::yaml::paths(text)?
                        .into_iter()
                        .filter(|path| deleted.fingerprints.contains_key(path)),
                );
            }
            effects.declarations = config_references::yaml::affected_tags(text, self.paths)?;
            effects.rewritten.config = Some(updated.clone());
            effects.writes.insert(config.clone(), updated);
        }
        if let Some(document) = heading {
            let raw = effects.rewritten.config.as_deref().unwrap_or(text);
            let mut plugins = ViewPlugins::load(dir, raw, &all, document.file)?;
            let (context, project) = self.heading_context(dir, &all, raw, document, &plugins)?;
            effects.project_matches = project;
            let index = context.index();
            let reverse: BTreeMap<_, _> = self
                .paths
                .iter()
                .map(|(old, new)| (new.clone(), old.clone()))
                .collect();
            effects.destinations = index
                .nodes()
                .filter(|node| outline::remap_path(&reverse, &node.path).is_some())
                .map(|node| node.path.clone())
                .collect();
            if let Some(repair) = config_references::Repair::heading(
                dir,
                raw,
                document.definitions,
                &index,
                all.values()
                    .flat_map(|file| &file.view.entries)
                    .flat_map(|entry| &entry.refs),
                &effects.destinations,
                &mut effects.declarations,
            )? {
                let updated = repair.text.clone();
                effects.repair = Some((raw.to_owned(), repair));
                effects.rewritten.config = Some(updated);
            }
            effects.resolve_views(dir, &all, &originals, &context, document, &mut plugins)?;
            let config_revision = effects.rewritten.config.as_ref().map(|updated| {
                (
                    effects.original.get(&config),
                    structure::content_hash(updated.as_bytes()),
                )
            });
            effects.reconciliation = structure::content_hash(&serde_json::to_vec(&(
                plugins.revisions(),
                config_revision,
            ))?);
        }
        for owner in &effects.declarations {
            effects.notes.push(format!(
                "{} · #{owner} · update declaration references",
                config.display()
            ));
        }
        Ok(effects)
    }

    /// Only a new match or a changed replacement invalidates the search for incoming links.
    pub(in crate::sync) fn verify_membership(
        &self,
        assignments: &ActionTags,
        prepared: &Effects,
        positions: &HeadingPositions,
        document: Document<'_>,
    ) -> io::Result<Option<ActionTags>> {
        let dir = &assignments.dir;
        let (all, config) = Projection::default().load(dir)?;
        let changed_assignments = assignments.changed_foreign(&all);
        positions.verify(dir, &all, &config)?;
        for path in prepared.writes.keys().chain(prepared.sync_views.keys()) {
            if path != Path::new(config::FILE_NAME)
                && all.get(path).and_then(|stored| stored.digest.as_ref())
                    != prepared.original.get(path)
            {
                return Err(conflict(path));
            }
        }
        let path = Path::new(config::FILE_NAME);
        let config_changed = prepared.original.get(path) != Some(&structure::content_hash(&config));
        let changed = all
            .iter()
            .find(|(path, stored)| prepared.original.get(*path) != stored.digest.as_ref())
            .map(|(path, _)| path.clone());
        if config_changed
            || prepared.project_matches
            || !prepared.sync_views.is_empty()
            || prepared.repair.is_some()
            || changed.is_some()
            || self.literals != prepared.literals
            || all.len() + 1 != prepared.original.len()
        {
            let current =
                self.project(dir, &Rewritten::default(), Some(document), (all, config))?;
            if current.destinations != prepared.destinations
                || current.reconciliation != prepared.reconciliation
                || current.sync_views != prepared.sync_views
                || current.writes != prepared.writes
            {
                return Err(conflict(changed.as_deref().unwrap_or(path)));
            }
        }
        Ok(changed_assignments)
    }
}
