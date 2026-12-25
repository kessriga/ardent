//! Derive the exact authored replacements before a caller sees the review.
use super::{
    BTreeMap, BTreeSet, MAX_SOURCE_BYTES, Path, PathBuf, Projection, Relocation, Rewritten, config,
    config_references, conflict, files, io, outline, parse, structure, tags,
};
use crate::sync::views::view_path;

#[derive(Default)]
pub(in crate::sync) struct Effects {
    pub rewritten: Rewritten,
    pub original: BTreeMap<PathBuf, String>,
    pub writes: BTreeMap<PathBuf, String>,
    pub nodes: BTreeSet<String>,
    pub declarations: BTreeSet<String>,
    literals: BTreeSet<String>,
    pub notes: Vec<String>,
    pub(super) recorded_strings: Option<BTreeSet<String>>,
    pub(super) used: BTreeSet<String>,
}

impl Relocation<'_> {
    pub(in crate::sync) fn prepare(&self, dir: &Path, prior: &Rewritten) -> io::Result<Effects> {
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
            if !self.view(&path, &mut view) {
                continue;
            }
            if let Some(fields) = project {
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
            for (old, new) in stored.view.entries.iter().zip(&view.entries) {
                if old == new {
                    continue;
                }
                let owner = &old.anchor.link.path;
                effects.nodes.insert(owner.clone());
                let detail = if owner != &new.anchor.link.path {
                    format!(
                        "move entry to {} with {}",
                        new.anchor.link.path,
                        serde_json::to_string(&new.fields)?
                    )
                } else {
                    "update references".to_owned()
                };
                effects
                    .notes
                    .push(format!("{} · {owner} · {detail}", path.display()));
            }
            let encoded = files::serialize(&view, MAX_SOURCE_BYTES)?;
            parse(encoded.as_bytes())?;
            effects.rewritten.insert(&path, view)?;
            effects.writes.insert(path, encoded);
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
        for (path, stored) in all {
            if prepared.original.get(&path) == stored.digest.as_ref()
                && self.literals == prepared.literals
            {
                continue;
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
