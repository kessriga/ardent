use std::collections::{BTreeMap, hash_map::DefaultHasher};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost, TagInputs, TagReview};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::structure;
use ardent_core::tags::{PropertyChoice, TAG_VIEW, TagDefinitions};
use ardent_eval::inherited;
use ardent_format::MAX_SOURCE_BYTES;
use yaml_edit::YamlFile;

use super::{
    edit, files,
    identity::{ReviewedCandidate, ReviewedReferences},
    read_regular, reorder, tag_lifecycle, view_path,
};
use crate::sync::{
    self, Project, Report, TagEditLock,
    actions::{self, discovery},
    definition_edit, settings,
};

fn revision(schema: &TagDefinitions, config: &str) -> String {
    let mut hash = DefaultHasher::new();
    schema.hash(&mut hash);
    format!(
        "{}:{}",
        structure::content_hash(config.as_bytes()),
        hash.finish()
    )
}

fn stale() -> io::Error {
    io::Error::other("The tag or its target changed. Review the current tags.")
}

fn insert_tag(original: &str, inputs: TagInputs<'_>) -> io::Result<String> {
    let name = inputs.name();
    let file = original.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    crate::config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    let (tags, _) = definition_edit::mapping_at(&doc, "tag-definitions", [])?;
    if tags.contains_key(name) {
        return Err(stale());
    }
    let entry = inputs
        .into_declaration()?
        .to_string()
        .parse::<YamlFile>()
        .map_err(io::Error::other)?
        .document()
        .and_then(|d| d.as_mapping())
        .ok_or_else(stale)?;
    tags.set(name, entry);
    Ok(file.to_string())
}

type Writes = BTreeMap<PathBuf, (Option<String>, String)>;

struct ProposedTag {
    text: String,
    schema: TagDefinitions,
    review: ReviewedCandidate,
}

fn add_assignment(
    dir: &Path,
    report: &mut Report,
    name: &str,
    target: &EditTarget,
    writes: &mut Writes,
) -> io::Result<String> {
    let mut target = target.clone();
    let kind = &mut target.kind;
    let EditKind::AssignedTags { original, tags, .. } = kind else {
        return Err(stale());
    };
    tags.clone_from(original);
    let already_assigned = tags.iter().any(|id| id == name);
    if !already_assigned {
        tags.push(name.to_owned());
        discovery::load_precondition_views(dir, report)?;
    }
    // A newly discovered source can still be waiting for its first background scan.
    for (file, error) in &mut report.files {
        if !dir.join(layout::structure_path(file)).try_exists()? {
            *error = Some("Source has not been synced yet".into());
            report.outlines_complete = false;
        }
    }
    let (context, mut entries) = edit::snapshot(dir, report, &mut [], &target)?;
    let source_hash = context
        .source_hashes
        .get(&target.file)
        .cloned()
        .ok_or_else(stale)?;
    if already_assigned {
        return Ok(source_hash);
    }
    let path = view_path(&target.file, TAG_VIEW);
    let digest = entries.get(&path).and_then(|stored| stored.digest.as_ref());
    let original = match digest {
        Some(digest) => {
            let bytes = read_regular(dir, &path)?;
            if &structure::content_hash(&bytes) != digest {
                return Err(stale());
            }
            Some(String::from_utf8(bytes).map_err(io::Error::other)?)
        }
        None => None,
    };
    let view = edit::unset::candidate(dir, report, &mut entries, &context, &target, "")?;
    writes.insert(path, (original, files::serialize(&view, MAX_SOURCE_BYTES)?));
    Ok(source_hash)
}

impl Project {
    pub(crate) fn property_catalog(
        &self,
        active: &dyn Fn() -> bool,
    ) -> io::Result<BTreeMap<String, PropertyChoice>> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = sync::edit_lock(&dir, active)?;
        let mut choices = discovery::full_property_catalog(self, active)?;
        // Keep separate declarations on duplicate or detached anchors distinguishable.
        for (_, stored) in super::rename::inventory(&dir)? {
            for (index, entry) in stored.view.entries.into_iter().enumerate() {
                if !active() {
                    return Err(io::Error::other("Property lookup cancelled"));
                }
                for (name, member) in entry.properties.iter() {
                    let owner = &entry.anchor.link.path;
                    let mut label = format!("⁘{owner}.{name}");
                    if choices.contains_key(&label) {
                        let identity = entry.id.clone().unwrap_or_else(|| (index + 1).to_string());
                        label = format!("⁘{owner} [{identity}].{name}");
                    }
                    choices.insert(
                        label,
                        PropertyChoice {
                            name: name.clone(),
                            member: Ok(member.clone()),
                        },
                    );
                }
            }
        }
        Ok(choices)
    }

    pub(crate) fn tag_choices(&self) -> io::Result<TagDefinitions> {
        let _lock = actions::try_project_lock(&self.root.join(ARDENT_DIR))?;
        Ok(discovery::full_catalog(self, &|| true)?.tag_definitions)
    }

    fn proposed_tag(
        &self,
        draft: &TagDraft,
        report: &mut Report,
        original: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProposedTag> {
        let inputs = draft.resolve(&report.tag_definitions)?;
        let mut references = None;
        let mut selected = Vec::new();
        for (field, value) in inputs.fields() {
            if field.requires_target_check(value) && references.is_none() {
                references = Some(discovery::tag_references(self, report, active)?);
            }
            discovery::validate_value(
                &self.root,
                field,
                value,
                references.as_ref().map(|choices| &choices.targets),
                &report.tag_definitions,
                |path| selected.push(path.to_owned()),
            )?;
        }
        let dir = self.root.join(ARDENT_DIR);
        let text = insert_tag(original, inputs)?;
        let (text, review) = match references {
            Some(choices) => choices.capture_project_config(&dir, &text, &selected)?,
            None => {
                let review = ReviewedReferences::default().bind(&dir, &text)?;
                (text, review)
            }
        };
        let config =
            settings::project(&dir, &text, settings::Read::Browse).map_err(io::Error::other)?;
        let mut schema = config.tag_definitions;
        schema
            .resolve_with_metadata(&report.tag_definitions)
            .map_err(io::Error::other)?;
        Ok(ProposedTag {
            text,
            schema,
            review,
        })
    }

    fn lock_tag_edit(&self, dir: &Path, active: &dyn Fn() -> bool) -> io::Result<File> {
        match self.tag_edit_lock {
            TagEditLock::Try => actions::try_project_lock(dir),
            TagEditLock::Wait => Ok(sync::edit_lock(dir, active)?),
        }
    }

    fn save_tag(
        &self,
        name: &str,
        create: Option<&TagReview>,
        target: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = self.lock_tag_edit(&dir, active)?;
        sync::recover_interrupted_edits(&self.root)?;
        let (mut report, original) = discovery::editable_catalog(self, active)?;
        let mut writes = Writes::new();
        let references = if let Some(review) = create {
            if revision(&report.tag_definitions, &original) != review.catalog_revision() {
                return Err(stale());
            }
            let proposed = self.proposed_tag(review.draft(), &mut report, &original, active)?;
            if proposed.review.approval_digest()? != review.digest() {
                return Err(stale());
            }
            report.tag_definitions = proposed.schema;
            writes.insert(
                config::FILE_NAME.into(),
                (Some(original.clone()), proposed.text),
            );
            proposed.review.references
        } else if report.tag_definitions.contains_tag(name) {
            ReviewedReferences::default()
        } else {
            return Err(stale());
        };
        let source = target
            .map(|t| add_assignment(&dir, &mut report, name, t, &mut writes))
            .transpose()?;
        reorder::property::publish(&dir, writes, active, || {
            if definition_edit::read_config(&dir.join(config::FILE_NAME))? != original {
                return Err(stale());
            }
            if let Some((target, hash)) = target.zip(source.as_ref())
                && &structure::content_hash(&read_regular(&self.root, Path::new(&target.file))?)
                    != hash
            {
                return Err(stale());
            }
            references.verify(&self.root, None)
        })?;
        if let Some(saved) = &self.saved_tag_definitions {
            let _ = saved.send(report.tag_definitions);
        }
        Ok(())
    }

    pub(crate) fn review_tag(
        &self,
        draft: &TagDraft,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(TagReview, ReviewedReferences)> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = self.lock_tag_edit(&dir, active)?;
        let (mut report, config) = discovery::editable_catalog(self, active)?;
        let revision = revision(&report.tag_definitions, &config);
        let proposed = self.proposed_tag(draft, &mut report, &config, active)?;
        let review = TagReview::new(draft.clone(), revision, proposed.review.approval_digest()?);
        Ok((review, proposed.review.references))
    }
}

impl TagHost for Project {
    fn preview_tag(&self, draft: &TagDraft, active: &dyn Fn() -> bool) -> io::Result<TagReview> {
        self.review_tag(draft, active).map(|(review, _)| review)
    }

    fn catalog(&self, active: &dyn Fn() -> bool) -> io::Result<TagCatalog> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = sync::edit_lock(&dir, active)?;
        let (mut report, config) = discovery::editable_catalog(self, active)?;
        if ardent_eval::needs_reference_targets(&report.tag_definitions, std::iter::empty()) {
            discovery::tag_references(self, &mut report, active)?;
        }
        let results = inherited::tag_results(&report.tag_definitions, &report);
        let definitions = report.tag_definitions;
        Ok(TagCatalog {
            results,
            revision: revision(&definitions, &config),
            definitions,
        })
    }
    fn create_tag(
        &self,
        review: &TagReview,
        assign: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.save_tag(&review.draft().name, Some(review), assign, active)
    }
    fn assign_tag(&self, name: &str, target: &EditTarget) -> io::Result<()> {
        self.save_tag(name, None, Some(target), &|| true)
    }
    fn tag_revision(&self, name: &str) -> io::Result<String> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = actions::try_project_lock(&dir)?;
        sync::recover_interrupted_edits(&self.root)?;
        tag_lifecycle::revision(&dir, &mut discovery::full_catalog(self, &|| true)?, name)
    }
    fn tag_uses(&self, name: &str) -> io::Result<(usize, String)> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = actions::try_project_lock(&dir)?;
        sync::recover_interrupted_edits(&self.root)?;
        tag_lifecycle::preview(&dir, &mut discovery::full_catalog(self, &|| true)?, name)
    }
    fn change_tag(&self, name: &str, replacement: Option<&str>, revision: &str) -> io::Result<()> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = actions::try_project_lock(&dir)?;
        sync::recover_interrupted_edits(&self.root)?;
        tag_lifecycle::commit(
            &dir,
            &mut discovery::full_catalog(self, &|| true)?,
            name,
            replacement,
            revision,
            &|| true,
        )
    }
}

#[cfg(test)]
mod tests;
