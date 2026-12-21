//! Initialize newly required inputs in ordinary anchored entries before publishing a tag edit.
use std::cell::LazyCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::actions::DraftProperty;
use ardent_core::outline::{self, Outline};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, RequiredInput};
use ardent_core::tags::{
    PropertyBinding, PropertyDefinition, RequiredValueError, ResolvedProperty, TAG_VIEW,
    TagDefinitions, ValueType,
};
use ardent_core::view::{self, Anchor, AnchorIndex, FieldValue, Status, ViewEntry, ViewFile};
use ardent_core::{config, structure};
use ardent_eval::ResolvedFile;
use ardent_eval::inherited::RequirementValidator;
use ardent_eval::requirements::{self, DraftInputs, InputOrder};
use ardent_format::MAX_SOURCE_BYTES;

use super::{
    Candidates, Context, Defaults, children, context, files, read_regular, reference_choices,
    rename, reorder, tags, view_path,
};
use crate::sync::validation::{
    self, Declaration, Proposal, RequiredChecks, RequiredValues, Version,
};
use crate::{browse, sync::Report, tracked};

fn stale() -> io::Error {
    io::Error::other("The affected nodes changed. Review the requirement again.")
}

fn has_local_requirements(files: &files::Files) -> bool {
    files
        .values()
        .flat_map(|file| &file.view.entries)
        .any(|entry| !entry.requires.is_empty())
}

pub(super) fn has_value_checks(defs: &TagDefinitions, files: &files::Files) -> bool {
    defs.has_invariants() || defs.has_project_requirements() || has_local_requirements(files)
}

#[derive(Default)]
struct Plan {
    inputs: BTreeMap<String, Vec<(String, usize)>>,
    order: InputOrder,
    verify: RequiredChecks,
}

struct Change<'a> {
    dir: &'a Path,
    report: &'a Report,
    definitions: &'a TagDefinitions,
    context: &'a Context,
    target: &'a EditTarget,
    draft: &'a str,
}

fn distinct_receivers<'a>(
    entries: impl IntoIterator<Item = (&'a str, Option<&'a ViewEntry>)>,
    checked: &mut BTreeSet<(&'a str, &'a [String])>,
) -> impl Iterator<Item = (&'a str, &'a [String], Option<&'a ViewEntry>)> {
    entries.into_iter().filter_map(move |(base, entry)| {
        let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
        let local = entry.filter(|e| !e.requires.is_empty());
        (local.is_some() || checked.insert((base, tags))).then_some((base, tags, local))
    })
}

pub(super) fn check_entry(report: &Report, base: &str, entry: &ViewEntry) -> io::Result<()> {
    RequirementValidator::new(report)
        .check(
            &report.tag_definitions,
            report,
            base,
            entry.assigned_tags(),
            Some(entry),
        )
        .map(drop)
        .map_err(io::Error::other)
}

/// Keep errors with their views before reconciliation can rewrite an anchor or move an entry.
pub(super) fn check_candidates(
    defs: &TagDefinitions,
    report: &Report,
    candidates: &Candidates,
    index: &AnchorIndex<'_>,
    validator: &mut RequirementValidator,
) -> (HashSet<PathBuf>, Vec<String>) {
    let mut protected = HashSet::new();
    let mut shared = BTreeMap::new();
    let mut errors = Vec::new();
    for (path, entries) in candidates
        .iter()
        .filter(|(path, _)| tags::is_tag_file(path))
    {
        for candidate in entries.iter().filter(|candidate| candidate.valid) {
            let entry = &candidate.entry;
            let link = &entry.anchor.link;
            if link.status.is_orphan()
                || entry.requires.is_empty() && !entry.fields.contains_key("tags")
            {
                continue;
            }
            let Some(base) = index.node_type(&link.path) else {
                continue;
            };
            let tags = entry.assigned_tags();
            let result = if entry.requires.is_empty() {
                shared
                    .entry((base, tags))
                    .or_insert_with(|| validator.check(defs, report, base, tags, None).map(drop))
                    .clone()
            } else {
                validator
                    .check(defs, report, base, tags, Some(entry))
                    .map(drop)
            };
            if let Err(error) = result {
                protected.insert(path.clone());
                protected.insert(candidate.destination.clone());
                errors.push(format!("{}: {error}", path.display()));
            }
        }
    }
    (protected, errors)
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
    entries: &BTreeMap<&str, &'a ViewEntry>,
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

fn stored_property(
    defaults: &Defaults<'_>,
    index: usize,
    base: &str,
    entry: Option<&ViewEntry>,
    key: &str,
    definition: &PropertyDefinition,
) -> ResolvedProperty {
    let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
    let local = entry.and_then(|e| {
        e.fields
            .get(key)
            .cloned()
            .map(Some)
            .or_else(|| e.owned_empty.contains(key).then_some(None))
    });
    defaults.schema.resolve_property(
        base,
        tags,
        key,
        PropertyBinding {
            definition: Some(definition),
            local,
            child_default: defaults.child_default(index, key).map(|d| &d.value),
            supplied: None,
        },
    )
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
    let def = defs.property_definition(key)?;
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
    {
        return None;
    }
    match stored_property(defaults, index, base, entry, key, &def).required() {
        Ok(_) => Some(true),
        Err(RequiredValueError::Missing) => Some(false),
        Err(_) => None,
    }
}

type MissingValues = BTreeMap<(String, String), String>;

fn missing_value(path: &str, key: &str) -> String {
    validation::required_message(path, key, &RequiredValueError::Missing)
}

// Stop at the first key that needs a provider. The full evaluation then owns all checks for this file.
fn scalar_failures(
    defs: &TagDefinitions,
    outline: &Outline,
    entries: &BTreeMap<&str, &ViewEntry>,
    project: &BTreeSet<&str>,
) -> io::Result<Option<MissingValues>> {
    let mut failures = MissingValues::new();
    if project.is_empty() && entries.values().all(|e| e.requires.is_empty()) {
        return Ok(Some(failures));
    }
    let defaults =
        Defaults::resolve(defs, outline, &labels(outline, entries)).map_err(io::Error::other)?;
    let mut requirements = BTreeMap::new();
    for (index, node) in outline.nodes.iter().enumerate() {
        let entry = entries.get(node.path.as_str()).copied();
        let tags = entry.map_or(&[][..], ViewEntry::assigned_tags);
        let required = requirements
            .entry((&node.type_tag, tags))
            .or_insert_with(|| defs.requirements(&node.type_tag, tags))
            .as_ref()
            .map_err(|error| io::Error::other(error.to_string()))?;
        for key in required
            .keys()
            .filter(|key| project.contains(key.as_str()))
            .chain(entry.into_iter().flat_map(|e| &e.requires))
        {
            let Some(present) = scalar_present(&defaults, index, &node.type_tag, entry, key) else {
                return Ok(None);
            };
            if !present {
                failures.insert(
                    (node.path.clone(), key.clone()),
                    missing_value(&node.path, key),
                );
            }
        }
    }
    Ok(Some(failures))
}

pub(super) fn warnings<'a>(
    dir: &Path,
    report: &Report,
    outlines: impl Iterator<Item = (&'a String, &'a Outline)>,
    files: &files::Files,
    checks: &mut context::Checks,
) -> io::Result<Vec<String>> {
    let mut warnings = Vec::new();
    let empty = ViewFile::default();
    let defs = &report.tag_definitions;
    let check_invariants = defs.has_invariants();
    let project: BTreeSet<_> = defs.project_requirements().collect();
    let mut missing = MissingValues::new();
    let mut load = browse::requirement_candidates(dir, report, defs)?;
    for (file, outline) in outlines {
        let mut signature = checks.signature(report, files, file);
        if let Some(signature) = &signature
            && let Some(hit) = checks.take(file, signature)
        {
            if check_invariants {
                warnings.extend(hit.invariants.iter().cloned());
            }
            for (path, key, message) in &hit.missing {
                missing.insert((path.clone(), key.clone()), message.clone());
            }
            checks.current.insert(file.clone(), hit);
            continue;
        }
        let view = files
            .get(&view_path(file, TAG_VIEW))
            .map_or(&empty, |stored| &stored.view);
        let entries = entries_by_path(view)?;
        let mut diagnostics = context::Diagnostics::default();
        let failures = if !check_invariants
            && let Some(failures) = scalar_failures(defs, outline, &entries, &project)?
        {
            failures
        } else {
            let mut doc = load(file, view, DraftInputs::default())?;
            if doc.checked_references {
                signature = None;
            }
            if check_invariants {
                diagnostics.invariants = std::mem::take(&mut doc.invariant_failures)
                    .into_values()
                    .map(|(_, message)| message)
                    .collect();
                warnings.extend(diagnostics.invariants.iter().cloned());
            }
            let mut failures = MissingValues::new();
            for (index, node) in doc.outline.nodes.iter().enumerate() {
                let required = doc.required_keys(index).ok_or_else(stale)?;
                let entry = entries.get(node.path.as_str());
                for key in required
                    .iter()
                    .filter(|key| project.contains(key.as_str()))
                    .chain(entry.into_iter().flat_map(|e| &e.requires))
                {
                    if let Err(message) = validation::check_required(&doc, index, key) {
                        failures.insert((node.path.clone(), key.clone()), message);
                    }
                }
            }
            failures
        };
        if let Some(signature) = signature {
            diagnostics.signature = signature;
            diagnostics.missing = failures
                .iter()
                .map(|((path, key), message)| (path.clone(), key.clone(), message.clone()))
                .collect();
            checks.current.insert(file.clone(), diagnostics);
        }
        missing.extend(failures);
    }
    warnings.extend(missing.into_values());
    Ok(warnings)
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

    fn collect(
        &self,
        file: &str,
        view: &ViewFile,
        validator: &mut RequirementValidator,
        plan: &mut Plan,
    ) -> io::Result<()> {
        let outline = self.context.outlines.get(file).ok_or_else(stale)?;
        let entries = entries_by_path(view)?;
        plan.order
            .validate(
                validator,
                self.definitions,
                self.report,
                distinct_receivers(receivers(outline, &entries), &mut BTreeSet::new()),
            )
            .map_err(io::Error::other)?;
        let mut labels = labels(outline, &entries);
        let defaults =
            Defaults::resolve(self.definitions, outline, &labels).map_err(io::Error::other)?;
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
            Some(Defaults::resolve(previous, outline, &labels).map_err(io::Error::other)?)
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
                    if changed_default
                        || (assignment.is_some() && self.definitions.has_requirement(key))
                        || self.affected_provider(base, tags, key)
                    {
                        match scalar_present(&defaults, index, base, entry, key) {
                            Some(true) => {}
                            Some(false) => {
                                return Err(io::Error::other(missing_value(&node.path, key)));
                            }
                            None => plan
                                .verify
                                .entry(file.into())
                                .or_default()
                                .push((node.path.clone(), key.clone())),
                        }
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
                let provided = self.definitions.derived_property(base, tags, key)
                    || self.definitions.is_format_member(base, key)
                    || self.definitions.property_view(key).is_some();
                let calculated = self.definitions.custom_formula(&def).is_some();
                if provided || calculated {
                    plan.verify
                        .entry(file.into())
                        .or_default()
                        .push((node.path.clone(), key.clone()));
                    if provided || entry.is_some_and(|e| e.fields.contains_key(key)) {
                        continue;
                    }
                }
                if !calculated {
                    let property = stored_property(&defaults, index, base, entry, key, &def);
                    match property.required() {
                        Ok(value) => {
                            if let Some(kind) = def.kind()
                                && (matches!(kind, ValueType::Plugin(_))
                                    || kind.choice_kind() == ValueType::Reference)
                            {
                                let text = kind.display(value).ok_or_else(error)?;
                                reference_choices::validate(self.dir, self.report, &def, &text)?;
                            }
                            continue;
                        }
                        Err(RequiredValueError::Missing)
                            if !entry.is_some_and(|e| e.fields.contains_key(key)) => {}
                        Err(_) => return Err(error()),
                    }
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
        load: &mut impl FnMut(&str, &ViewFile, DraftInputs) -> io::Result<ResolvedFile>,
        files: &files::Files,
        field: &DraftProperty,
        receivers: &[(String, usize)],
    ) -> io::Result<Vec<(String, usize)>> {
        let key = &field.declaration;
        let mut missing = Vec::new();
        let empty = ViewFile::default();
        for group in receivers.chunk_by(|a, b| a.0 == b.0) {
            let file = &group[0].0;
            let view = files
                .get(&view_path(file, TAG_VIEW))
                .map_or(&empty, |stored| &stored.view);
            let mut draft = DraftInputs::default();
            for (file, index) in group {
                draft.include(&self.context.outlines[file].nodes[*index].path, field);
            }
            let document = load(file, view, draft)?;
            for (file, index) in group {
                let path = &self.context.outlines[file].nodes[*index].path;
                if document.needs_input(path, key).map_err(io::Error::other)? {
                    missing.push((file.clone(), *index));
                }
            }
        }
        Ok(missing)
    }

    fn initial_value(
        &self,
        mut field: DraftProperty,
        def: PropertyDefinition,
        answer: Option<&String>,
        count: usize,
        revision: &str,
    ) -> io::Result<FieldValue> {
        let key = &field.declaration;
        let kind = field.value_type;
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
            field.check_choices().map_err(io::Error::other)?;
            field.suggestion = default;
            return Err(io::Error::other(RequiredInput {
                revision: revision.into(),
                original: self.draft.into(),
                count,
                field,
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
        let mut load = browse::requirement_candidates(self.dir, self.report, self.definitions)?;
        for (key, receivers) in plan.order.ordered(&plan.inputs) {
            let mut def = self
                .definitions
                .property_definition(key)
                .ok_or_else(stale)?;
            def.required = true;
            let mut field =
                DraftProperty::required_stored(key, def.clone()).map_err(io::Error::other)?;
            if field.value_type.choice_kind() == ValueType::Reference {
                field.allowed_values = Some(
                    self.report
                        .reference_targets
                        .choices(&def, self.definitions),
                );
            }
            let missing;
            let nodes = if self.definitions.custom_formula(&def).is_some() {
                missing = self.missing_calculations(&mut load, files, &field, receivers)?;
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
                field,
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
) -> io::Result<(ViewFile, RequiredChecks)> {
    let change = Change {
        dir,
        report,
        definitions: &report.tag_definitions,
        context,
        target,
        draft: "",
    };
    let mut plan = Plan::default();
    change.collect(
        &target.file,
        &view,
        &mut RequirementValidator::new(report),
        &mut plan,
    )?;
    let path = view_path(&target.file, TAG_VIEW);
    files.entry(path.clone()).or_default().view = view;
    let snapshot = revision(report, context, files, "");
    change.fill(&plan, files, &snapshot)?;
    let view = std::mem::take(&mut files.get_mut(&path).ok_or_else(stale)?.view);
    Ok((view, plan.verify))
}

/// Build each catalog from the source scan, before adding any project's named children.
pub(super) struct Revision<'a> {
    dir: &'a Path,
    definitions: &'a TagDefinitions,
    pub context: Context,
    pub targets: Option<reference_choices::Targets>,
}

impl<'a> Revision<'a> {
    pub(super) fn prepare(
        dir: &'a Path,
        mut context: Context,
        files: &files::Files,
        definitions: &'a TagDefinitions,
        complete: bool,
    ) -> io::Result<Self> {
        children::project(
            dir,
            &mut context,
            files,
            &HashSet::new(),
            definitions,
            complete,
        )?;
        let targets = ardent_eval::needs_reference_targets(
            definitions,
            files.values().flat_map(|file| &file.view.entries),
        )
        .then(|| {
            reference_choices::Targets::from_files(
                dir,
                &context,
                files,
                &HashSet::new(),
                definitions,
            )
        });
        Ok(Self {
            dir,
            definitions,
            context,
            targets,
        })
    }

    pub(super) fn check(
        &self,
        report: &Report,
        files: &files::Files,
        mut proposal: Proposal<'_>,
    ) -> io::Result<()> {
        let dir = self.dir;
        let definitions = self.definitions;
        if !self.needs_evaluation(report, files, &proposal)? {
            return Ok(());
        }
        let root = dir.parent().ok_or_else(stale)?;
        proposal.definitions = Some(definitions.clone());
        proposal.targets = self.targets.clone();
        let original = LazyCell::new(|| rename::inventory(dir));
        let empty = ViewFile::default();
        proposal.check(
            report,
            |_| true,
            |tracked| {
                let path = view_path(&tracked.path, TAG_VIEW);
                let original = &original;
                let empty = &empty;
                Ok(move |version, candidates: &mut browse::Candidates| {
                    let entries = match version {
                        Version::Proposed => files,
                        Version::Current => LazyCell::force(original)
                            .as_ref()
                            .map_err(|e| io::Error::other(e.to_string()))?,
                    };
                    let view = entries.get(&path).map_or(empty, |stored| &stored.view);
                    candidates.view(root, &tracked.path, Some((TAG_VIEW, view)), None)
                })
            },
        )?;
        Ok(())
    }

    fn needs_evaluation(
        &self,
        report: &Report,
        files: &files::Files,
        proposal: &Proposal<'_>,
    ) -> io::Result<bool> {
        let definitions = self.definitions;
        let mut validator = RequirementValidator::new(report);
        // Declaration edits already checked this catalog while planning required inputs.
        if proposal.tag_edit.is_none() {
            validator
                .catalog(definitions, report)
                .map_err(io::Error::other)?;
        }
        let mut evaluate = !proposal.required.is_empty()
            || definitions.has_invariants()
            || requirements::has_required_calculations(definitions)
            || has_local_requirements(files);
        let check_all = matches!(proposal.values, RequiredValues::All)
            && definitions.has_project_requirements();
        if !evaluate && !check_all {
            return Ok(false);
        }
        if !report.outlines_complete || self.context.outlines.len() != report.files.len() {
            return Err(stale());
        }
        if !check_all {
            return Ok(true);
        }
        let project = definitions.project_requirements().collect();
        let mut checked = BTreeSet::new();
        let empty = ViewFile::default();
        for (file, outline) in self.context.outlines.iter() {
            let view = files
                .get(&view_path(file, TAG_VIEW))
                .map_or(&empty, |stored| &stored.view);
            let entries = entries_by_path(view)?;
            for (base, tags, entry) in
                distinct_receivers(receivers(outline, &entries), &mut checked)
            {
                validator
                    .check(definitions, report, base, tags, entry)
                    .map_err(io::Error::other)?;
            }
            if !evaluate {
                evaluate = scalar_failures(definitions, outline, &entries, &project)?
                    .is_none_or(|errors| !errors.is_empty());
            }
        }
        Ok(evaluate)
    }
}

pub(in crate::sync) fn publish(
    declaration: Declaration<'_>,
    mut validator: RequirementValidator,
    config: (&str, &str, &str),
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let Declaration {
        dir,
        report,
        definitions,
        target,
    } = declaration;
    let (original, edited, draft) = config;
    let mut files = rename::inventory(dir)?;
    let context = Context::read(dir, &report.files)?;
    if !report.outlines_complete || context.outlines.len() != report.files.len() {
        return Err(stale());
    }
    let proposed = Revision::prepare(dir, context, &files, definitions, report.outlines_complete)?;
    let context = &proposed.context;
    let snapshot = revision(report, context, &files, edited);
    let change = Change {
        dir,
        report,
        definitions,
        context,
        target,
        draft,
    };
    let mut plan = Plan::default();
    for file in context.outlines.keys() {
        let view = files.get(&view_path(file, TAG_VIEW)).map(|s| &s.view);
        change.collect(
            file,
            view.unwrap_or(&ViewFile::default()),
            &mut validator,
            &mut plan,
        )?;
    }
    let changed = change.fill(&plan, &mut files, &snapshot)?;
    proposed.check(
        report,
        &files,
        Proposal {
            required: plan.verify,
            tag_edit: Some(target),
            ..Default::default()
        },
    )?;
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
        declaration.check_bounds()?;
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
        if revision(report, context, &rename::inventory(dir)?, edited) != snapshot {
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
        let defaults =
            Defaults::resolve(&defs, &outline, &BTreeMap::new()).map_err(io::Error::other)?;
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
