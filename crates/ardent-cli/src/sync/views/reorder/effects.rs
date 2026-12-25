//! Derive the exact authored replacements before a caller sees the review.
use super::{
    BTreeMap, BTreeSet, MAX_SOURCE_BYTES, Path, PathBuf, Projection, Relocation, Rewritten, config,
    config_references, conflict, files, io, outline, parse, structure, tags,
};
use crate::sync::views::{
    ActionTags, Context, children, identity::HeadingPositions, parse_view, plugin_name, resolve,
    view_path,
};
use ardent_core::outline::Outline;
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{self, AnchorIndex, FieldValue, Fields, ViewEntry, ViewFile};
use std::sync::Arc;

#[derive(Default)]
pub(in crate::sync) struct Effects {
    pub rewritten: Rewritten,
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

fn missing_metadata(view: &ViewFile) -> bool {
    view.entries
        .iter()
        .any(|entry| entry.id.is_none() || entry.created.is_none())
}

fn checked_view(path: &Path, view: &ViewFile, limit: usize) -> io::Result<String> {
    let mut populated;
    let view = if missing_metadata(view) {
        // Reserve the widest serialized ID and timestamp. Only sync assigns their real values.
        populated = view.clone();
        for entry in &mut populated.entries {
            entry.id.get_or_insert_with(|| "0000000000".into());
            entry
                .created
                .get_or_insert_with(|| "2000-01-01T00:00:00.123456789Z".into());
        }
        &populated
    } else {
        view
    };
    let text = files::serialize(view, limit)
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
    parse_view(path, text.as_bytes())
        .map_err(|error| io::Error::other(format!("{}: {error}", path.display())))?;
    Ok(text)
}

pub(super) fn split_moves(
    path: &Path,
    view: &mut ViewFile,
    destinations: Vec<Option<PathBuf>>,
    moves: &mut BTreeMap<PathBuf, Vec<ViewEntry>>,
    limit: usize,
) -> io::Result<()> {
    if !destinations.iter().any(Option::is_some) {
        return Ok(());
    }
    // Sync saves the resolved source before it moves any entries out.
    checked_view(path, view, limit)?;
    for (entry, destination) in std::mem::take(&mut view.entries)
        .into_iter()
        .zip(destinations)
    {
        if let Some(dest) = destination {
            moves.entry(dest).or_default().push(entry);
        } else {
            view.entries.push(entry);
        }
    }
    Ok(())
}

impl Effects {
    fn touches_destination(&self, entry: &ViewEntry, project: Option<&BTreeSet<String>>) -> bool {
        let mut found = false;
        entry.visit_node_paths(project, |path| found |= self.destinations.contains(path));
        found
    }

    pub(in crate::sync) fn check_sync_views(&self, dir: &Path) -> io::Result<()> {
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

    fn project_entry(
        &mut self,
        path: &Path,
        old: &ViewEntry,
        new: &mut ViewEntry,
        file: &str,
        index: &AnchorIndex<'_>,
    ) -> io::Result<Option<PathBuf>> {
        let project = tags::is_tag_file(path).then_some(&self.literals);
        let recover_ref = new.refs.iter().any(|reference| {
            if index.node_type(&reference.path).is_some()
                || outline::source_file(&reference.path) != file
            {
                return false;
            }
            let mut link = reference.clone();
            index.resolve(&mut link).is_some() && self.destinations.contains(&link.path)
        });
        if recover_ref || self.touches_destination(new, project) {
            let refs = new.refs.clone();
            index.resolve_file_refs(new, project, file);
            if new.refs != refs {
                self.sync_views.entry(path.to_owned()).or_default();
            }
        }

        let remapped = old.anchor.link.path != new.anchor.link.path;
        let mut link = new.anchor.link.clone();
        let recover = outline::source_file(&link.path) == file;
        if let Some(owner) = resolve::anchor(index, &mut link, recover)
            && self.destinations.contains(&link.path)
        {
            let destination = view_path(owner, plugin_name(path)?);
            if !remapped || link != new.anchor.link || destination != path {
                new.anchor.link = link;
                self.sync_views.entry(path.to_owned()).or_default();
                self.sync_views.entry(destination.clone()).or_default();
                if remapped {
                    self.describe(path, old, new)?;
                }
                if !remapped || destination != path {
                    self.notes.push(format!(
                        "{} · reattach {} in {} with {}",
                        path.display(),
                        new.anchor.link.path,
                        destination.display(),
                        field_summary(&new.fields)?
                    ));
                }
                return Ok((destination != path).then_some(destination));
            }
        }
        if old != new {
            self.describe(path, old, new)?;
        }
        Ok(None)
    }

    pub(super) fn finish_views(
        &mut self,
        all: files::Files,
        index: Option<&AnchorIndex<'_>>,
        limit: usize,
    ) -> io::Result<()> {
        for (path, stored) in all {
            if let Some(revisions) = self.sync_views.get_mut(&path) {
                let text = checked_view(&path, &stored.view, limit)?;
                *revisions = (
                    self.original.get(&path).cloned(),
                    structure::content_hash(text.as_bytes()),
                );
            } else if !self.writes.contains_key(&path) {
                continue;
            }
            self.rewritten.insert(&path, stored.view)?;
        }
        if let Some(index) = index {
            let entries = self
                .rewritten
                .views
                .values()
                .filter_map(|views| views.get(TAG_VIEW))
                .flat_map(|view| &view.entries)
                .filter(|entry| self.destinations.contains(&entry.anchor.link.path));
            if let Some(path) = tags::duplicate_assignments(entries, index).first() {
                return Err(io::Error::other(tags::duplicate(path)));
            }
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
        (file, outline, definitions): (&str, &Outline, &TagDefinitions),
    ) -> io::Result<Context> {
        let mut context = Context::default();
        Arc::make_mut(&mut context.outlines).insert(file.to_owned(), outline.clone());
        if definitions.has_required_children() {
            let mut assignments = files::Files::new();
            for (path, stored) in all.iter().filter(|(path, _)| tags::is_tag_file(path)) {
                let view = &mut assignments.entry(path.clone()).or_default().view;
                view.entries.extend(
                    stored
                        .view
                        .entries
                        .iter()
                        .filter(|entry| outline::source_file(&entry.anchor.link.path) == file)
                        .cloned(),
                );
                self.tags(view);
            }
            children::project(
                dir,
                &mut context,
                &assignments,
                &Default::default(),
                definitions,
                true,
            )?;
        }
        Ok(context)
    }

    pub(in crate::sync) fn prepare(
        &self,
        dir: &Path,
        prior: &Rewritten,
        heading: Option<(&str, &Outline, &TagDefinitions)>,
    ) -> io::Result<Effects> {
        self.project(dir, prior, heading, Projection::default().load(dir)?)
    }

    fn project(
        &self,
        dir: &Path,
        prior: &Rewritten,
        heading: Option<(&str, &Outline, &TagDefinitions)>,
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
        let context = heading
            .map(|source| self.heading_context(dir, &all, source))
            .transpose()?;
        let index = context.as_ref().map(Context::index);
        if let Some(index) = &index {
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
        }
        let mut moves: BTreeMap<PathBuf, Vec<ViewEntry>> = BTreeMap::new();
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
            // The receipt replays only the path mapping. Sync resolves newly live anchors
            // after publication, so project those resolutions without changing receipt bytes.
            if changed {
                let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
                parse(encoded.as_bytes())?;
                effects.writes.insert(path.clone(), encoded);
            }
            if let (Some((file, _, _)), Some(index)) = (heading, &index) {
                let outgoing = stored
                    .view
                    .entries
                    .iter()
                    .zip(&mut view.entries)
                    .map(|(old, new)| effects.project_entry(path, old, new, file, index))
                    .collect::<io::Result<Vec<_>>>()?;
                if changed && missing_metadata(&view) {
                    effects.sync_views.entry(path.clone()).or_default();
                }
                split_moves(path, &mut view, outgoing, &mut moves, MAX_SOURCE_BYTES)?;
            }
            stored.view = view;
        }
        for (destination, entries) in moves {
            files::merge_entries(&mut all.entry(destination).or_default().view, entries);
        }
        effects.finish_views(all, index.as_ref(), MAX_SOURCE_BYTES)?;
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
            for owner in &effects.declarations {
                effects.notes.push(format!(
                    "{} · #{owner} · update declaration references",
                    config.display()
                ));
            }
            effects.rewritten.config = Some(updated.clone());
            effects.writes.insert(config, updated);
        }
        Ok(effects)
    }

    /// Only a new match or a changed replacement invalidates the search for incoming links.
    pub(in crate::sync) fn verify_membership(
        &self,
        assignments: &ActionTags,
        prepared: &Effects,
        positions: &HeadingPositions,
        (file, definitions, scan): (&str, &TagDefinitions, impl FnOnce() -> io::Result<Outline>),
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
            || changed.is_some()
            || self.literals != prepared.literals
            || all.len() + 1 != prepared.original.len()
        {
            let outline = scan()?;
            let current = self.project(
                dir,
                &Rewritten::default(),
                Some((file, &outline, definitions)),
                (all, config),
            )?;
            if current.destinations != prepared.destinations
                || current.sync_views != prepared.sync_views
                || current.writes != prepared.writes
            {
                return Err(conflict(changed.as_deref().unwrap_or(path)));
            }
        }
        Ok(changed_assignments)
    }
}
