//! Initialize newly required inputs in ordinary anchored entries before publishing a tag edit.
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::Path;

use ardent_core::actions::DraftProperty;
use ardent_core::outline::{self, Outline};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, RequiredInput};
use ardent_core::tags::{PropertyDefinition, TAG_VIEW, TagDefinitions, ValueType};
use ardent_core::view::{self, Anchor, FieldValue, Status, ViewEntry, ViewFile};
use ardent_core::{config, structure};
use ardent_format::MAX_SOURCE_BYTES;

use super::{
    Context, Defaults, children, files, read_regular, reference_choices, rename, reorder, tags,
    view_path,
};
use crate::{browse, sync::Report, tracked};

fn stale() -> io::Error {
    io::Error::other("The affected nodes changed. Review the requirement again.")
}

#[derive(Default)]
struct Plan {
    inputs: BTreeMap<String, Vec<(String, usize)>>,
    depths: BTreeMap<String, usize>,
    verify: BTreeMap<String, Vec<(usize, String)>>,
    changed_defaults: BTreeSet<String>,
}

struct Change<'a> {
    dir: &'a Path,
    report: &'a Report,
    definitions: &'a TagDefinitions,
    context: &'a Context,
    target: &'a EditTarget,
    draft: &'a str,
}

pub(in crate::sync) fn affects_receivers(target: &EditTarget, defs: &TagDefinitions) -> bool {
    if defs.has_invariants() {
        return true;
    }
    match target.kind.writer() {
        EditKind::Declaration {
            field: DeclarationField::TagRequires,
            ..
        }
        | EditKind::AppendDeclaredTag { .. } => true,
        EditKind::TagField { .. } | EditKind::ChildDefault { .. } => {
            defs.has_requirement(&target.field)
                || (target.field == "system.property.formula" && defs.has_project_requirements())
        }
        EditKind::Declaration {
            field: DeclarationField::PropertyFormula,
            ..
        } => defs.has_project_requirements(),
        _ => false,
    }
}

pub(super) fn check_entries<'a>(
    defs: &TagDefinitions,
    report: &Report,
    entries: impl IntoIterator<Item = (&'a str, Option<&'a ViewEntry>)>,
) -> io::Result<BTreeMap<String, usize>> {
    let mut shared = BTreeSet::new();
    let mut local = Vec::new();
    for (base, entry) in entries {
        let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
        if entry.is_some_and(|e| !e.requires.is_empty()) {
            local.push((base, tags, entry));
        } else {
            shared.insert((base, tags));
        }
    }
    let receivers = shared
        .into_iter()
        .map(|(base, tags)| (base, tags, None))
        .chain(local);
    browse::validate_receivers(defs, report, receivers).map_err(io::Error::other)
}

fn entries_by_path(view: &ViewFile) -> io::Result<BTreeMap<&str, &ViewEntry>> {
    let mut entries = BTreeMap::new();
    for entry in &view.entries {
        let link = &entry.anchor.link;
        if !link.status.is_orphan() && entries.insert(link.path.as_str(), entry).is_some() {
            return Err(io::Error::other(tags::duplicate(&link.path)));
        }
    }
    Ok(entries)
}

fn receivers<'a>(
    outline: &'a Outline,
    entries: &'a BTreeMap<&str, &'a ViewEntry>,
) -> impl Iterator<Item = (&'a str, Option<&'a ViewEntry>)> {
    outline.nodes.iter().map(|node| {
        (
            node.type_tag.as_str(),
            entries.get(node.path.as_str()).copied(),
        )
    })
}

fn labels(outline: &Outline, entries: &BTreeMap<&str, &ViewEntry>) -> BTreeMap<usize, Vec<String>> {
    outline
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, node)| {
            Some((i, entries.get(node.path.as_str())?.assigned_tags().to_vec()))
        })
        .collect()
}

// Ordinary stored scalars need no scanner, view plugin or formula evaluation.
fn scalar_present(
    defaults: &Defaults<'_>,
    index: usize,
    base: &str,
    entry: Option<&ViewEntry>,
    key: &str,
) -> Option<bool> {
    let defs = defaults.schema;
    let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
    let mut def = defs.property_definition(key)?;
    let kind = def.kind()?;
    if !matches!(
        kind,
        ValueType::String
            | ValueType::Boolean
            | ValueType::Integer
            | ValueType::BoundedInteger(_)
            | ValueType::Number
    ) || key.starts_with("system.")
        || defs.formula(&def) != Some("replace(this)")
        || defs.is_format_member(base, key)
        || defs.property_view(key).is_some()
        || defs.derived_property(base, tags, key)
        || entry.is_some_and(|e| e.owned_empty.contains(key))
    {
        return None;
    }
    let value = match entry.and_then(|e| e.fields.get(key)) {
        Some(local) => kind.display(local)?,
        None => match defaults
            .value(index, key)
            .map(str::to_owned)
            .or_else(|| defs.prototype_value(base, tags, key))
        {
            Some(inherited) => inherited,
            None => return Some(false),
        },
    };
    def.required = true;
    def.parse(&value).map(|_| true)
}

type MissingValues = BTreeMap<(String, String), io::Error>;

pub(super) fn missing_values(
    dir: &Path,
    report: &Report,
    defs: &TagDefinitions,
    context: &Context,
    files: &files::Files,
    mut invariant_warnings: Option<&mut Vec<String>>,
) -> io::Result<MissingValues> {
    let empty = ViewFile::default();
    let mut views = Vec::new();
    for (file, outline) in context.outlines.iter() {
        let view = files
            .get(&view_path(file, TAG_VIEW))
            .map_or(&empty, |stored| &stored.view);
        views.push((file, outline, view, entries_by_path(view)?));
    }
    // Share compiled formulas between files with the same requirements.
    check_entries(
        defs,
        report,
        views
            .iter()
            .flat_map(|(_, outline, _, entries)| receivers(outline, entries)),
    )?;
    let mut missing = MissingValues::new();
    let mut load = browse::requirement_candidates(dir, report, defs)?;
    for (file, outline, view, entries) in views {
        let mut candidate = if let Some(warnings) = invariant_warnings.as_deref_mut() {
            let mut doc = load(file, view.clone())?;
            warnings.extend(
                std::mem::take(&mut doc.invariant_failures)
                    .into_values()
                    .map(|(_, message)| message),
            );
            Some(doc)
        } else {
            None
        };
        let defaults = Defaults::resolve(defs, outline, &labels(outline, &entries));
        for (index, node) in outline.nodes.iter().enumerate() {
            let entry = entries.get(node.path.as_str()).copied();
            let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
            let required = defs
                .requirements(&node.type_tag, tags)
                .map_err(io::Error::other)?;
            for key in required
                .keys()
                .filter(|key| defs.has_requirement(key))
                .chain(entry.into_iter().flat_map(|e| &e.requires))
            {
                if let Some(present) = scalar_present(&defaults, index, &node.type_tag, entry, key)
                {
                    if !present {
                        missing.insert(
                            (node.path.clone(), key.clone()),
                            browse::missing_value(&node.path, key),
                        );
                    }
                    continue;
                }
                if candidate.is_none() {
                    candidate = Some(load(file, view.clone())?);
                }
                if let Err(error) = browse::check_calculation(
                    candidate.as_ref().ok_or_else(stale)?,
                    &node.path,
                    key,
                ) {
                    missing.insert((node.path.clone(), key.clone()), error);
                }
            }
        }
    }
    Ok(missing)
}

impl Change<'_> {
    fn affected_provider(&self, base: &str, tags: &[String], key: &str) -> bool {
        match self.target.kind.writer() {
            EditKind::AppendDeclaredTag { owner, .. } => {
                self.definitions.matches_tag(base, tags, owner)
                    && self.definitions.has_requirement(key)
            }
            EditKind::TagField { owner, .. } => {
                if self.target.field == "system.property.formula" {
                    return self.definitions.has_requirement(key);
                }
                key == self.target.field && self.definitions.matches_tag(base, tags, owner)
            }
            EditKind::Declaration {
                field: DeclarationField::PropertyFormula,
                ..
            } => key == self.target.field,
            _ => false,
        }
    }

    fn collect(&self, file: &str, view: &ViewFile, plan: &mut Plan) -> io::Result<()> {
        let outline = self.context.outlines.get(file).ok_or_else(stale)?;
        let entries = entries_by_path(view)?;
        for (key, level) in
            check_entries(self.definitions, self.report, receivers(outline, &entries))?
        {
            let depth = plan.depths.entry(key).or_default();
            *depth = (*depth).max(level);
        }
        let mut labels = labels(outline, &entries);
        let defaults = Defaults::resolve(self.definitions, outline, &labels);
        let previous = &self.report.tag_definitions;
        let old_defaults = if previous.has_child_defaults() || self.definitions.has_child_defaults()
        {
            if let EditKind::AssignedTags { original, .. } = self.target.kind.writer() {
                let owner = outline
                    .nodes
                    .iter()
                    .position(|node| node.path == self.target.node)
                    .ok_or_else(stale)?;
                labels.insert(owner, original.clone());
            }
            Some(Defaults::resolve(previous, outline, &labels))
        } else {
            None
        };
        for (index, node) in outline.nodes.iter().enumerate() {
            let assignment = match self.target.kind.writer() {
                EditKind::AssignedTags { original, .. } if node.path == self.target.node => {
                    Some(original.as_slice())
                }
                EditKind::AssignedTags { .. }
                    if old_defaults.is_none()
                        || outline::parent_path(&node.path) != Some(self.target.node.as_str()) =>
                {
                    continue;
                }
                _ => None,
            };
            let entry = entries.get(node.path.as_str()).copied();
            let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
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
            for key in after.keys() {
                if before.contains_key(key) {
                    let changed_default = old_defaults
                        .as_ref()
                        .is_some_and(|old| old.value(index, key) != defaults.value(index, key));
                    if changed_default {
                        plan.changed_defaults.insert(node.path.clone());
                    }
                    if changed_default
                        || (assignment.is_some() && self.definitions.has_requirement(key))
                        || self.affected_provider(base, tags, key)
                    {
                        plan.verify
                            .entry(file.into())
                            .or_default()
                            .push((index, key.clone()));
                    }
                    continue;
                }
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
                let provided = self.definitions.derived_property(base, tags, key)
                    || self.definitions.is_format_member(base, key)
                    || self.definitions.property_view(key).is_some();
                let calculated = self.definitions.custom_formula(&def).is_some();
                if provided || calculated {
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
                let combined = if !cleared && self.definitions.formula(&def) == Some("union(this)")
                {
                    def.kind()
                        .and_then(|kind| self.definitions.union_value(base, tags, key, kind, local))
                } else {
                    None
                };
                let value = match combined.as_ref().or(local) {
                    Some(v)
                        if local.is_none()
                            && def
                                .kind()
                                .and_then(|kind| kind.list_items(v))
                                .is_some_and(|items| items.is_empty()) =>
                    {
                        None
                    }
                    Some(v) => Some(
                        def.kind()
                            .and_then(|kind| kind.display(v))
                            .ok_or_else(error)?,
                    ),
                    None if cleared || calculated => None,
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

    fn missing_calculations(
        &self,
        files: &files::Files,
        key: &str,
        receivers: &[(String, usize)],
    ) -> io::Result<Vec<(String, usize)>> {
        let mut missing = Vec::new();
        for group in receivers.chunk_by(|a, b| a.0 == b.0) {
            let file = &group[0].0;
            let view = files
                .get(&view_path(file, TAG_VIEW))
                .map(|stored| stored.view.clone())
                .unwrap_or_default();
            let document =
                browse::requirement_candidate(self.dir, self.report, self.definitions, file, view)?;
            for (file, index) in group {
                let path = &self.context.outlines[file].nodes[*index].path;
                if !browse::calculation_present(&document, path, key)? {
                    missing.push((file.clone(), *index));
                }
            }
        }
        Ok(missing)
    }

    fn initial_value(
        &self,
        key: &str,
        def: PropertyDefinition,
        answer: Option<&String>,
        count: usize,
        revision: &str,
    ) -> io::Result<FieldValue> {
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
        let response = answer.or_else(|| match self.target.kind.writer() {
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
                count,
                field: DraftProperty {
                    stored: true,
                    owner: ".".into(),
                    declaration: key.to_owned(),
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
        Ok(value)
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
        let anchors = LazyCell::new(|| self.context.index());
        let literals = LazyCell::new(|| self.definitions.fixed_string_fields());
        let mut inputs = plan.inputs.iter().collect::<Vec<_>>();
        inputs.sort_by_key(|(key, _)| plan.depths.get(*key).copied().unwrap_or_default());
        for (key, receivers) in inputs {
            let mut def = self
                .definitions
                .property_definition(key)
                .ok_or_else(stale)?;
            def.required = true;
            let missing;
            let nodes = if self.definitions.can_calculate_without_input(&def) {
                missing = self.missing_calculations(files, key, receivers)?;
                if missing.is_empty() {
                    if answers.is_some_and(|values| values.contains_key(key)) {
                        return Err(stale());
                    }
                    continue;
                }
                &missing
            } else {
                receivers
            };
            let value = self.initial_value(
                key,
                def,
                answers.and_then(|values| values.get(key)),
                nodes.len(),
                revision,
            )?;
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
                anchors.update_refs_after_edit(entry, Some(&literals));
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
            browse::check_child_calculations(
                self.dir,
                self.report,
                file,
                &doc,
                &plan.changed_defaults,
            )?;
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

pub(super) fn check_invariants(
    dir: &Path,
    report: &Report,
    definitions: &TagDefinitions,
    context: &Context,
    files: &files::Files,
) -> io::Result<()> {
    if definitions.has_invariants() {
        if !report.outlines_complete || context.outlines.len() != report.files.len() {
            return Err(stale());
        }
        browse::predicates::validate_change(
            &browse::predicates::tag_failures(&report.tag_definitions, report)?,
            &browse::predicates::tag_failures(definitions, report)?,
            None,
        )?;
        let original = LazyCell::new(|| rename::inventory(dir));
        let mut proposed = browse::requirement_candidates(dir, report, definitions)?;
        let mut current = browse::requirement_candidates(dir, report, &report.tag_definitions)?;
        for file in context.outlines.keys() {
            let view = files
                .get(&view_path(file, TAG_VIEW))
                .map(|stored| stored.view.clone())
                .unwrap_or_default();
            let after = proposed(file, view)?;
            if !after.invariant_failures.is_empty() {
                let prior = LazyCell::force(&original)
                    .as_ref()
                    .map_err(|e| io::Error::other(e.to_string()))?
                    .get(&view_path(file, TAG_VIEW))
                    .map(|stored| stored.view.clone())
                    .unwrap_or_default();
                let before = current(file, prior)?;
                browse::predicates::validate_change(
                    &before.invariant_failures,
                    &after.invariant_failures,
                    None,
                )?;
            }
        }
    }
    Ok(())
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
    check_invariants(dir, report, definitions, &context, &files)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_verification_hashes_check_plain_values_without_a_document() -> io::Result<()> {
        let defs = config::Config::from_yaml(
            "schema: 1\ntag-definitions:\n  review:\n    properties:\n      score: integer\n      due: string\n      total: {type: integer, formula: 'this.value + 1'}\n    fields: {review.score: 0}\n    requires: [review.score, review.due, review.total]\n",
        ).map_err(io::Error::other)?.tag_definitions;
        let outline = Outline::build("markdown", "notes.md", b"", &[]);
        let defaults = Defaults::resolve(&defs, &outline, &BTreeMap::new());
        let present = |key| scalar_present(&defaults, 0, "review", None, key);
        assert_eq!(present("review.score"), Some(true));
        assert_eq!(present("review.due"), Some(false));
        assert_eq!(present("review.total"), None);
        Ok(())
    }

    #[test]
    fn view_verification_hashes_skip_orphans_but_reject_duplicate_live_entries() -> io::Result<()> {
        let mut view = ViewFile::from_yaml("schema: 1\nentries:\n- anchor: {path: notes.md, fingerprint: '0000000000000000', status: confirmed}\n  fields: {}\n").map_err(io::Error::other)?;
        let mut duplicate = view.entries[0].clone();
        duplicate.anchor.link.status = Status::Orphan;
        view.entries.push(duplicate);
        assert_eq!(entries_by_path(&view)?.len(), 1);
        view.entries[1].anchor.link.status = Status::Confirmed;
        assert!(entries_by_path(&view).is_err());
        Ok(())
    }
}
