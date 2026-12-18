use std::collections::{BTreeMap, hash_map::DefaultHasher};
use std::fs::File;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::actions::DraftProperty;
use ardent_core::config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::structure;
use ardent_core::tags::{PropertyChoice, RequiredValueError};
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::FieldValue;
use ardent_format::MAX_SOURCE_BYTES;
use yaml_edit::{ScalarValue, YamlFile};

use super::reference_choices::CreationChoices;
use super::{edit, files, read_regular, reorder, tag_lifecycle, view_path};
use crate::browse;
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

fn insert_tag(
    original: &str,
    draft: &TagDraft,
    values: BTreeMap<String, FieldValue>,
) -> io::Result<String> {
    let file = original.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    crate::config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    let (tags, _) = definition_edit::mapping_at(&doc, "tag-definitions", [])?;
    if tags.contains_key(draft.name.as_str()) {
        return Err(stale());
    }
    let entry = yaml_edit::Mapping::new();
    entry.set("base", ScalarValue::double_quoted(&draft.type_tag));
    if !values.is_empty() {
        let fields = serde_json::to_string(&values)?
            .parse::<YamlFile>()
            .map_err(io::Error::other)?
            .document()
            .and_then(|d| d.as_mapping())
            .ok_or_else(stale)?;
        entry.set("fields", fields);
    }
    tags.set(draft.name.as_str(), entry);
    Ok(file.to_string())
}

fn proposed_tag(
    dir: &Path,
    report: &Report,
    original: &str,
    draft: &TagDraft,
    outstanding: &mut Vec<DraftProperty>,
) -> io::Result<(String, TagDefinitions)> {
    let values = draft.values(&report.tag_definitions)?;
    let text = insert_tag(original, draft, values)?;
    let config = settings::project(dir, &text, settings::Read::Browse).map_err(io::Error::other)?;
    let mut schema = config.tag_definitions;
    schema
        .resolve_with_metadata(&report.tag_definitions)
        .map_err(io::Error::other)?;
    browse::validate_requirements(&schema, report).map_err(io::Error::other)?;
    if let Some(results) = browse::tag_results(&schema, report).get(&draft.name) {
        let required = schema
            .requirements(&draft.name, &[])
            .map_err(io::Error::other)?;
        outstanding.retain(|field| !matches!(results.get(&field.declaration), Some(Ok(Some(_)))));
        for (key, result) in results {
            if required.contains_key(key)
                && let Err(reason) = result
                && !(matches!(reason, RequiredValueError::Missing)
                    && outstanding.iter().any(|field| &field.declaration == key))
            {
                return Err(io::Error::other(format!("{key}: {reason}")));
            }
        }
    }
    if outstanding.is_empty() && schema.has_invariants() {
        browse::predicates::validate_change(
            &browse::predicates::tag_failures(&report.tag_definitions, report)?,
            &browse::predicates::tag_failures(&schema, report)?,
            Some(&draft.name),
        )?;
    }
    Ok((text, schema))
}

type Writes = BTreeMap<PathBuf, (Option<String>, String)>;

fn add_assignment(
    dir: &Path,
    report: &mut Report,
    name: &str,
    target: &EditTarget,
    writes: &mut Writes,
) -> io::Result<String> {
    let mut target = target.clone();
    let kind = match &mut target.kind {
        EditKind::Initialize { writer, .. } => writer.as_mut(),
        kind => kind,
    };
    let EditKind::AssignedTags { original, tags, .. } = kind else {
        return Err(stale());
    };
    tags.clone_from(original);
    let already_assigned = tags.iter().any(|id| id == name);
    if !already_assigned {
        tags.push(name.to_owned());
        discovery::load_required_views(dir, report)?;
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

    fn tag_fields(
        &self,
        draft: &TagDraft,
        report: &mut Report,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(Vec<DraftProperty>, Option<CreationChoices>)> {
        let mut required = draft.required_fields(&report.tag_definitions)?;
        let references = discovery::tag_creation_references(self, report, &required, active)?;
        if let Some(references) = &references {
            references
                .apply(&mut required, &report.tag_definitions)
                .map_err(io::Error::other)?;
        }
        for (key, value) in &draft.fields {
            let field = required
                .iter()
                .find(|field| &field.declaration == key)
                .ok_or_else(|| io::Error::other(format!("Unexpected tag creation field {key}")))?;
            discovery::validate_value(&self.root, field, value)?;
            if field.parse_value(value).is_none() {
                return Err(io::Error::other(format!("Ineligible value for {key}")));
            }
        }
        required.retain(|field| !draft.fields.contains_key(&field.declaration));
        Ok((required, references))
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
        create: Option<(&TagDraft, &str)>,
        target: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = self.lock_tag_edit(&dir, active)?;
        sync::recover_interrupted_edits(&self.root)?;
        let mut report = discovery::full_catalog(self, active)?;
        let original = definition_edit::read_config(&dir.join(config::FILE_NAME))?;
        let mut writes = Writes::new();
        if let Some((draft, reviewed)) = create {
            if revision(&report.tag_definitions, &original) != reviewed {
                return Err(stale());
            }
            let (mut outstanding, references) = self.tag_fields(draft, &mut report, active)?;
            let (text, schema) = proposed_tag(&dir, &report, &original, draft, &mut outstanding)?;
            if let Some(field) = outstanding.first() {
                return Err(io::Error::other(format!(
                    "{} is required",
                    field.declaration
                )));
            }
            report.tag_definitions = schema;
            let text = if let Some(references) = references {
                references.capture_project_config(&text)?
            } else {
                text
            };
            writes.insert(config::FILE_NAME.into(), (Some(original.clone()), text));
        } else if !report.tag_definitions.contains_tag(name) {
            return Err(stale());
        }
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
            Ok(())
        })?;
        if let Some(saved) = &self.saved_tag_definitions {
            let _ = saved.send(report.tag_definitions);
        }
        Ok(())
    }
}

impl TagHost for Project {
    fn preview_tag(
        &self,
        draft: &TagDraft,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(String, Vec<DraftProperty>)> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = self.lock_tag_edit(&dir, active)?;
        let mut report = discovery::full_catalog(self, active)?;
        let config = definition_edit::read_config(&dir.join(config::FILE_NAME))?;
        let revision = revision(&report.tag_definitions, &config);
        let (fields, _) = self.tag_fields(draft, &mut report, active)?;
        let (mut deferred, required) = report.tag_definitions.split_formula_inputs(fields);
        if !required.is_empty() {
            return Ok((revision, required));
        }
        proposed_tag(&dir, &report, &config, draft, &mut deferred)?;
        Ok((revision, deferred))
    }

    fn catalog(&self, active: &dyn Fn() -> bool) -> io::Result<TagCatalog> {
        let dir = self.root.join(ARDENT_DIR);
        let _lock = sync::edit_lock(&dir, active)?;
        let config = definition_edit::read_config(&dir.join(config::FILE_NAME))?;
        let report = discovery::full_catalog(self, active)?;
        let results = crate::browse::tag_results(&report.tag_definitions, &report);
        let definitions = report.tag_definitions;
        Ok(TagCatalog {
            results,
            revision: revision(&definitions, &config),
            definitions,
        })
    }
    fn create_tag(
        &self,
        draft: &TagDraft,
        revision: &str,
        assign: Option<&EditTarget>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.save_tag(&draft.name, Some((draft, revision)), assign, active)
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
