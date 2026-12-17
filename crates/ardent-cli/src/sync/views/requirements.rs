//! Initialize newly required inputs in ordinary anchored entries before publishing a tag edit.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::Path;

use ardent_core::actions::DraftProperty;
use ardent_core::properties::{EditKind, EditTarget, RequiredInput};
use ardent_core::tags::{TAG_VIEW, TagDefinitions};
use ardent_core::view::{self, Anchor, FieldValue, Status, ViewEntry, ViewFile};
use ardent_core::{config, structure};
use ardent_format::MAX_SOURCE_BYTES;

use super::{
    Context, Defaults, children, files, read_regular, reference_choices, rename, reorder, view_path,
};
use crate::{browse, sync::Report, tracked};

fn stale() -> io::Error {
    io::Error::other("The affected nodes changed. Review the requirement again.")
}

fn assigned(entry: &ViewEntry) -> &[String] {
    match entry.fields.get("tags") {
        Some(FieldValue::Texts(tags)) => tags,
        _ => &[],
    }
}

#[derive(Default)]
struct Plan {
    inputs: BTreeMap<String, Vec<(String, usize)>>,
    verify: BTreeMap<String, Vec<(usize, String)>>,
}

struct Change<'a> {
    dir: &'a Path,
    report: &'a Report,
    definitions: &'a TagDefinitions,
    context: &'a Context,
    target: &'a EditTarget,
    draft: &'a str,
}

impl Change<'_> {
    fn collect(&self, file: &str, view: &ViewFile, plan: &mut Plan) -> io::Result<()> {
        let outline = self.context.outlines.get(file).ok_or_else(stale)?;
        let mut entries = BTreeMap::new();
        for entry in &view.entries {
            if entry.anchor.link.status.is_orphan() {
                continue;
            }
            if entries
                .insert(entry.anchor.link.path.as_str(), entry)
                .is_some()
            {
                return Err(stale());
            }
        }
        let labels = outline
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, node)| Some((i, assigned(entries.get(node.path.as_str())?).to_vec())))
            .collect();
        let defaults = Defaults::resolve(self.definitions, outline, &labels);
        for (index, node) in outline.nodes.iter().enumerate() {
            let assignment = match self.target.kind.writer() {
                EditKind::AssignedTags { original, .. } if node.path == self.target.node => {
                    Some(original.as_slice())
                }
                EditKind::AssignedTags { .. } => continue,
                _ => None,
            };
            let entry = entries.get(node.path.as_str()).copied();
            let tags = entry.map_or(&[][..], assigned);
            let base = &node.type_tag;
            let before = self
                .report
                .tag_definitions
                .requirements(base, assignment.unwrap_or(tags))
                .map_err(io::Error::other)?;
            let after = self
                .definitions
                .requirements(base, tags)
                .map_err(io::Error::other)?;
            for key in after.keys().filter(|key| !before.contains_key(*key)) {
                if let Some(entry) = entry
                    && (entry.anchor.link.status != Status::Confirmed
                        || node.fingerprint != entry.anchor.link.fingerprint)
                {
                    return Err(stale());
                }
                let def = self
                    .definitions
                    .property_for(base, tags, key)
                    .ok_or_else(stale)?;
                let error =
                    || io::Error::other(format!("{}: invalid saved value for {key}", node.path));
                let cleared = entry.is_some_and(|e| e.owned_empty.contains(key));
                let local = entry.and_then(|e| e.fields.get(key));
                let provided = self.definitions.derived_property(base, key)
                    || self.definitions.is_format_member(base, key)
                    || self.definitions.property_view(key).is_some();
                if provided || self.definitions.custom_formula(&def).is_some() {
                    plan.verify
                        .entry(file.into())
                        .or_default()
                        .push((index, key.clone()));
                    if provided || local.is_some() {
                        continue;
                    }
                }
                let inherited = || {
                    defaults
                        .value(index, key)
                        .map(str::to_owned)
                        .or_else(|| self.definitions.prototype_value(base, tags, key))
                };
                let value = match local {
                    Some(v) => Some(
                        def.kind()
                            .and_then(|kind| kind.display(v))
                            .ok_or_else(error)?,
                    ),
                    None if cleared => None,
                    None => inherited(),
                };
                if let Some(value) = value {
                    def.parse(&value).ok_or_else(error)?;
                    reference_choices::validate(self.dir, self.report, &def, &value)?;
                    continue;
                }
                if !self
                    .definitions
                    .writable_instance_members(base, tags)
                    .map_err(io::Error::other)?
                    .contains_key(key)
                {
                    return Err(io::Error::other(format!(
                        "{}: no writer for {key}",
                        node.path
                    )));
                }
                plan.inputs
                    .entry(key.clone())
                    .or_default()
                    .push((file.into(), index));
            }
        }
        Ok(())
    }

    fn fill(
        &self,
        plan: &Plan,
        files: &mut files::Files,
        revision: &str,
    ) -> io::Result<BTreeSet<String>> {
        let answers = match &self.target.kind {
            EditKind::Initialize {
                question, answers, ..
            } => {
                if question.revision != revision
                    || answers.keys().any(|key| !plan.inputs.contains_key(key))
                {
                    return Err(stale());
                }
                Some(answers)
            }
            _ => None,
        };
        let mut used: HashSet<_> = files
            .values()
            .flat_map(|f| f.view.entries.iter().filter_map(|e| e.id.clone()))
            .collect();
        let mut changed = BTreeSet::new();
        for (key, nodes) in &plan.inputs {
            let mut def = self
                .definitions
                .property_definition(key)
                .ok_or_else(stale)?;
            def.required = true;
            let kind = def.kind().ok_or_else(stale)?;
            let default = self
                .definitions
                .property_default(key, &def, |text| {
                    reference_choices::validate(self.dir, self.report, &def, text)
                        .map_err(|e| e.to_string())
                })
                .ok()
                .flatten()
                .and_then(|v| kind.display(&v))
                .filter(|text| def.parse(text).is_some());
            let response =
                answers
                    .and_then(|a| a.get(key))
                    .or_else(|| match self.target.kind.writer() {
                        EditKind::AssignedTags { .. } => None,
                        _ => default.as_ref(),
                    });
            let Some(text) = response else {
                if def.choices.allowed().is_some_and(|choices| {
                    !choices
                        .iter()
                        .any(|v| kind.choice_kind().display(v).is_some_and(|s| !s.is_empty()))
                }) {
                    return Err(io::Error::other(format!("{key} has no permitted value")));
                }
                return Err(io::Error::other(RequiredInput {
                    revision: revision.into(),
                    original: self.draft.into(),
                    count: nodes.len(),
                    field: DraftProperty {
                        stored: true,
                        owner: ".".into(),
                        declaration: key.clone(),
                        description: def.description,
                        value_type: kind,
                        allowed_values: def.choices.into_allowed(),
                        constraint: None,
                        default_value: None,
                        suggestion: default,
                        required: true,
                    },
                }));
            };
            let value = def
                .parse(text)
                .ok_or_else(|| io::Error::other(format!("{key} requires a permitted {kind}")))?;
            reference_choices::validate(self.dir, self.report, &def, text)?;
            for (file, index) in nodes {
                let node = &self.context.outlines[file].nodes[*index];
                let view = &mut files.entry(view_path(file, TAG_VIEW)).or_default().view;
                if !view
                    .entries
                    .iter()
                    .any(|entry| entry.anchor.link.path == node.path)
                {
                    view.insert_by_id(ViewEntry {
                        id: Some(view::fresh_id(&mut used)),
                        created: Some(view::creation_time()),
                        anchor: Anchor::for_node(node),
                        fields: Default::default(),
                        properties: Default::default(),
                        requires: Vec::new(),
                        owned_empty: Default::default(),
                        disabled_action_candidates: Default::default(),
                        refs: Vec::new(),
                    });
                }
                let entry = view
                    .entries
                    .iter_mut()
                    .find(|entry| entry.anchor.link.path == node.path)
                    .ok_or_else(stale)?;
                if entry.anchor.link.status != Status::Confirmed || entry.fields.contains_key(key) {
                    return Err(stale());
                }
                entry.owned_empty.remove(key);
                entry.fields.insert(key.clone(), value.clone());
                self.context
                    .index()
                    .update_refs_after_edit(entry, Some(&self.definitions.fixed_string_fields()));
                changed.insert(file.clone());
            }
        }
        for (file, checks) in &plan.verify {
            let view = files
                .get(&view_path(file, TAG_VIEW))
                .map(|stored| stored.view.clone())
                .unwrap_or_default();
            let doc =
                browse::requirement_candidate(self.dir, self.report, self.definitions, file, view)?;
            for (index, key) in checks {
                let path = &self.context.outlines[file].nodes[*index].path;
                browse::check_calculation(&doc, path, key)?;
            }
        }
        Ok(changed)
    }
}

fn revision(report: &Report, context: &Context, files: &files::Files, draft: &str) -> String {
    let mut hash = DefaultHasher::new();
    report.tag_definitions.hash(&mut hash);
    context.source_hashes.hash(&mut hash);
    for (path, stored) in files {
        path.hash(&mut hash);
        stored.digest.hash(&mut hash);
    }
    draft.hash(&mut hash);
    hash.finish().to_string()
}

pub(super) fn assign(
    dir: &Path,
    report: &Report,
    context: &Context,
    files: &mut files::Files,
    target: &EditTarget,
    view: ViewFile,
) -> io::Result<ViewFile> {
    let change = Change {
        dir,
        report,
        definitions: &report.tag_definitions,
        context,
        target,
        draft: "",
    };
    let mut plan = Plan::default();
    change.collect(&target.file, &view, &mut plan)?;
    let path = view_path(&target.file, TAG_VIEW);
    files.entry(path.clone()).or_default().view = view;
    let snapshot = revision(report, context, files, "");
    change.fill(&plan, files, &snapshot)?;
    Ok(std::mem::take(
        &mut files.get_mut(&path).ok_or_else(stale)?.view,
    ))
}

pub(in crate::sync) fn publish(
    dir: &Path,
    report: &Report,
    definitions: &TagDefinitions,
    target: &EditTarget,
    config: (&str, &str, &str),
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let (original, edited, draft) = config;
    let mut files = rename::inventory(dir)?;
    let mut context = Context::read(dir, &report.files)?;
    if !report.outlines_complete || context.outlines.len() != report.files.len() {
        return Err(stale());
    }
    children::project(
        dir,
        &mut context,
        &files,
        &HashSet::new(),
        definitions,
        report.outlines_complete,
    )?;
    let snapshot = revision(report, &context, &files, edited);
    let change = Change {
        dir,
        report,
        definitions,
        context: &context,
        target,
        draft,
    };
    let mut plan = Plan::default();
    for file in context.outlines.keys() {
        let view = files.get(&view_path(file, TAG_VIEW)).map(|s| &s.view);
        change.collect(file, view.unwrap_or(&ViewFile::default()), &mut plan)?;
    }
    let changed = change.fill(&plan, &mut files, &snapshot)?;
    let mut writes = BTreeMap::from([(
        config::FILE_NAME.into(),
        (Some(original.to_owned()), edited.to_owned()),
    )]);
    for file in changed {
        let path = view_path(&file, TAG_VIEW);
        let stored = files.get(&path).ok_or_else(stale)?;
        let before = if let Some(digest) = &stored.digest {
            let bytes = read_regular(dir, &path)?;
            if &structure::content_hash(&bytes) != digest {
                return Err(stale());
            }
            Some(String::from_utf8(bytes).map_err(io::Error::other)?)
        } else {
            None
        };
        writes.insert(
            path,
            (before, files::serialize(&stored.view, MAX_SOURCE_BYTES)?),
        );
    }
    reorder::property::publish(dir, writes, active, || {
        let project = dir.parent().ok_or_else(stale)?;
        let walk = tracked::walk(project, report.edit_patterns.as_ref().ok_or_else(stale)?);
        if !walk.errors.is_empty()
            || walk
                .files
                .iter()
                .map(|file| &file.path)
                .ne(report.files.iter().map(|(path, _)| path))
        {
            return Err(stale());
        }
        for (file, hash) in &context.source_hashes {
            if &structure::content_hash(&read_regular(project, Path::new(file))?) != hash {
                return Err(stale());
            }
        }
        if revision(report, &context, &rename::inventory(dir)?, edited) != snapshot {
            return Err(stale());
        }
        Ok(())
    })
}
