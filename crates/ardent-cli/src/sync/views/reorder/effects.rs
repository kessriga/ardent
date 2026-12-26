//! Derive the exact authored replacements before a caller sees the review.
use super::project::ViewPlugins;
use super::{
    BTreeMap, BTreeSet, MAX_SOURCE_BYTES, Path, PathBuf, Projection, Relocation, Rewritten, config,
    config_references, conflict, files, io, outline, parse, structure, tags,
};
use crate::sync::actions::{StagedSource, discovery::SourceCatalog};
use crate::sync::views::{
    ActionTags, Context, EntryMetadata, ViewPlan, children,
    identity::HeadingPositions,
    reconcile::{Change, Detail, Engine, Heading, Reconciliation},
    resolve, view_path,
};
use ardent_core::outline::Outline;
use ardent_core::tags::TagDefinitions;
use ardent_core::view::{self, FieldValue, Fields};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::sync) struct Effects {
    pub rewritten: Rewritten,
    pub reconciliation: Reconciliation,
    repair: Option<(String, config_references::Repair)>,
    project_matches: bool,
    pub original: BTreeMap<PathBuf, String>,
    pub writes: BTreeMap<PathBuf, String>,
    pub nodes: BTreeSet<String>,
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
    pub original: &'a Outline,
    pub definitions: &'a TagDefinitions,
    pub metadata: Option<&'a EntryMetadata>,
    pub catalog: &'a SourceCatalog,
    pub staged: Option<&'a BTreeMap<String, StagedSource>>,
    pub active: &'a dyn Fn() -> bool,
}

impl Effects {
    fn describe(&mut self, change: Change) -> io::Result<()> {
        let path = change.path.display();
        let new = change.entry;
        let mut metadata = Vec::new();
        if let Some(id) = change.assigned_id {
            metadata.push(format!("assign ID {id}"));
        }
        if change.added_creation_time {
            metadata.push("add creation time".to_owned());
        }
        if let Some(position) = change.position {
            metadata.push(format!("move to position {}", position + 1));
        }
        let suffix = if metadata.is_empty() {
            String::new()
        } else {
            format!(" · entry {} · {}", change.slot + 1, metadata.join(", "))
        };
        if change.edit.is_none() && change.reattach.is_none() && !suffix.is_empty() {
            self.notes
                .push(format!("{path} · {}{suffix}", new.anchor.link.path));
        }
        if let Some(edit) = change.edit {
            let original = &edit.original_anchor;
            let detail = match edit.detail {
                Detail::Anchor => format!(
                    "move entry to {} with {}",
                    new.anchor.link.path,
                    field_summary(&new.fields)?
                ),
                Detail::Fields => {
                    format!("update stored fields with {}", field_summary(&new.fields)?)
                }
                Detail::FieldsAndReferences => format!(
                    "update references and stored fields with {}",
                    field_summary(&new.fields)?
                ),
                Detail::References => "update references".to_owned(),
                Detail::LiveReferences => "activate stored references".to_owned(),
            };
            let detail = match &edit.moved_to {
                Some(target) => format!("move to {} and {detail}", target.display()),
                None => detail,
            };
            self.notes
                .push(format!("{path} · {original} · {detail}{suffix}"));
        }
        if let Some(target) = change.reattach {
            self.notes.push(format!(
                "{path} · reattach {} in {} with {}{suffix}",
                new.anchor.link.path,
                target.display(),
                field_summary(&new.fields)?
            ));
        }
        Ok(())
    }

    pub(in crate::sync) fn check_sync_views(&self, dir: &Path) -> io::Result<()> {
        let config = Path::new(config::FILE_NAME);
        if self.repair.is_some() && !self.writes.contains_key(config) {
            files::check_revision(dir, config, self.original.get(config).map(String::as_str))?;
        }
        for (path, original) in self.reconciliation.files() {
            if !self.writes.contains_key(path) {
                files::check_revision(dir, path, original.as_deref())?;
            }
        }
        Ok(())
    }

    /// Sync starts after the receipt has published its path rewrites.
    pub(in crate::sync) fn guard_refresh(&self, expected: &mut super::actions::TagRevisions) {
        for (path, original) in self.reconciliation.files() {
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
        Ok(self.reconciliation.into_plan())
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
        reverse: &BTreeMap<String, String>,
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
            all.iter().any(|(path, file)| {
                let literals = tags::is_tag_file(path).then_some(&self.literals);
                file.view.entries.iter().any(|entry| {
                    if (outline::source_file(&entry.anchor.link.path) == document.file
                        && missing(&entry.anchor.link))
                        || entry.refs.iter().any(missing)
                    {
                        return true;
                    }
                    // A rewritten entry must resolve all its paths, including uncached markers.
                    let mut touched = false;
                    let mut outside = false;
                    entry.visit_node_paths(literals, |path| {
                        touched |= outline::remap_path(reverse, path).is_some();
                        outside |= index.node_type(path).is_none();
                    });
                    touched && outside
                })
            }) || config_references::metadata(text)?.iter().any(missing)
        };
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
            let before = stored.digest.clone().ok_or_else(|| conflict(path))?;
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
            let mut plugins = ViewPlugins::load(dir, raw, &all)?;
            let reverse: BTreeMap<_, _> = self
                .paths
                .iter()
                .map(|(old, new)| (new.clone(), old.clone()))
                .collect();
            let (context, project) =
                self.heading_context(dir, &all, raw, document, &plugins, &reverse)?;
            effects.project_matches = project;
            let index = context.index();
            effects.destinations = index
                .nodes()
                .filter(|node| outline::remap_path(&reverse, &node.path).is_some())
                .map(|node| node.path.clone())
                .collect();
            let resolved = Engine {
                root: dir,
                files: &all,
                context: &context,
                index: &index,
                plugins: &mut plugins.loaded,
                invalid_views: &plugins.invalid,
                unreadable: &mut Default::default(),
            }
            .heading(Heading {
                document: resolve::Document {
                    file: document.file,
                    bytes: document.bytes,
                    staged: document.staged,
                    original: document.original,
                    outlines_complete: project,
                },
                definitions: document.definitions,
                config: raw,
                original_config: text,
                before: &originals,
                destinations: &effects.destinations,
                metadata: document.metadata,
            })?;
            if let Some(repair) = resolved.repair {
                let updated = repair.text.clone();
                effects.repair = Some((raw.to_owned(), repair));
                effects.rewritten.config = Some(updated);
            }
            for change in resolved.changes {
                effects.describe(change)?;
            }
            effects.nodes = resolved.owners;
            effects.declarations.extend(resolved.declarations);
            effects.notes.extend(resolved.warnings);
            for (path, view) in resolved.views {
                effects.rewritten.insert(&path, view)?;
            }
            effects.reconciliation = resolved.publication;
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
        for (path, original) in prepared.reconciliation.files() {
            if all.get(path).and_then(|stored| stored.digest.as_ref()) != original.as_ref() {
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
            || !prepared.reconciliation.files().is_empty()
            || prepared.repair.is_some()
            || changed.is_some()
            || self.literals != prepared.literals
            || all.len() + 1 != prepared.original.len()
        {
            let current =
                self.project(dir, &Rewritten::default(), Some(document), (all, config))?;
            if current.destinations != prepared.destinations
                || current.reconciliation.approval() != prepared.reconciliation.approval()
                || current.writes != prepared.writes
            {
                return Err(conflict(changed.as_deref().unwrap_or(path)));
            }
        }
        Ok(changed_assignments)
    }
}
