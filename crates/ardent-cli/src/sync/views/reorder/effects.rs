//! Derive the exact authored replacements before a caller sees the review.
use super::{
    BTreeMap, BTreeSet, MAX_SOURCE_BYTES, Path, PathBuf, Projection, Relocation, Rewritten, config,
    config_references, conflict, files, io, outline, parse, structure, tags,
};
use crate::sync::views::view_path;
use ardent_core::outline::Outline;
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{self, AnchorIndex, FieldValue, Fields, ViewEntry};

#[derive(Default)]
pub(in crate::sync) struct Effects {
    pub rewritten: Rewritten,
    pub original: BTreeMap<PathBuf, String>,
    pub writes: BTreeMap<PathBuf, String>,
    pub nodes: BTreeSet<String>,
    pub reattachments: BTreeMap<PathBuf, String>,
    destinations: BTreeSet<String>,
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

impl Effects {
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
    pub(in crate::sync) fn prepare(
        &self,
        dir: &Path,
        prior: &Rewritten,
        heading: Option<(&str, &Outline)>,
    ) -> io::Result<Effects> {
        let (mut all, bytes) = Projection::default().load(dir)?;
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
        let index = heading.map(|source| AnchorIndex::new([source]));
        if let Some((_, outline)) = heading {
            let reverse: BTreeMap<_, _> = self
                .paths
                .iter()
                .map(|(old, new)| (new.clone(), old.clone()))
                .collect();
            effects.destinations = outline
                .nodes
                .iter()
                .filter(|node| outline::remap_path(&reverse, &node.path).is_some())
                .map(|node| node.path.clone())
                .collect();
        }
        for (path, stored) in all {
            let before = stored.digest.ok_or_else(|| conflict(&path))?;
            effects.original.insert(path.clone(), before);
            let project = tags::is_tag_file(&path).then_some(&self.literals);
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
            let changed = self.view(&path, &mut view);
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
            if let Some(index) = &index {
                for (old, new) in stored.view.entries.iter().zip(&mut view.entries) {
                    let link = &mut new.anchor.link;
                    if old.anchor.link.path == link.path
                        && effects.destinations.contains(&link.path)
                        && index.resolve_exact(link).is_some()
                    {
                        effects
                            .reattachments
                            .insert(path.clone(), effects.original[&path].clone());
                        effects.notes.push(format!(
                            "{} · reattach {} with {}",
                            path.display(),
                            link.path,
                            field_summary(&new.fields)?
                        ));
                    } else if old != new {
                        effects.describe(&path, old, new)?;
                    }
                }
            }
            if changed || effects.reattachments.contains_key(&path) {
                effects.rewritten.insert(&path, view)?;
            }
        }
        if let Some(index) = &index {
            let entries = effects
                .rewritten
                .views
                .values()
                .filter_map(|views| views.get(TAG_VIEW))
                .flat_map(|view| &view.entries)
                .filter(|entry| effects.destinations.contains(&entry.anchor.link.path));
            if let Some(path) = tags::duplicate_assignments(entries, index).first() {
                return Err(io::Error::other(tags::duplicate(path)));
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
        dir: &Path,
        prepared: &Effects,
    ) -> io::Result<()> {
        let (all, config) = Projection::default().load(dir)?;
        for path in prepared.writes.keys().chain(prepared.reattachments.keys()) {
            if path != Path::new(config::FILE_NAME)
                && all.get(path).and_then(|stored| stored.digest.as_ref())
                    != prepared.original.get(path)
            {
                return Err(conflict(path));
            }
        }
        for (path, stored) in all {
            let same = prepared.original.get(&path) == stored.digest.as_ref();
            if same && self.literals == prepared.literals {
                continue;
            }
            if !same
                && stored
                    .view
                    .entries
                    .iter()
                    .any(|entry| prepared.destinations.contains(&entry.anchor.link.path))
            {
                return Err(conflict(&path));
            }
            let mut view = stored.view;
            let changed = self.view(&path, &mut view);
            match prepared.writes.get(&path) {
                Some(expected)
                    if changed && *expected == files::serialize(&view, MAX_SOURCE_BYTES)? => {}
                None if !changed => {}
                _ => return Err(conflict(&path)),
            }
        }
        let path = Path::new(config::FILE_NAME);
        if prepared.original.get(path) != Some(&structure::content_hash(&config))
            && config_references::yaml::paths(
                std::str::from_utf8(&config).map_err(io::Error::other)?,
            )?
            .iter()
            .any(|p| outline::remap_path(self.paths, p).is_some())
        {
            return Err(conflict(path));
        }
        Ok(())
    }
}
