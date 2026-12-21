//! Writers supply proposed outlines, views and definitions. Compare the affected receivers before publication.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::outline::{self, Outline};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{RequiredValueError, TAG_VIEW, TagDefinitions};
use ardent_core::view::{DeletedSubtree, ViewFile};
use ardent_eval::{ResolvedFile, inherited::RequirementValidator, predicates, requirements};

use super::views::reference_choices::{self, Targets, declaration};
use super::{Report, TrackedFile, definition_edit};
use crate::browse::{self, Candidates};

pub(super) struct Declaration<'a> {
    pub dir: &'a Path,
    pub report: &'a Report,
    pub definitions: &'a TagDefinitions,
    pub target: &'a EditTarget,
}

impl Declaration<'_> {
    fn edits_bounds(&self) -> bool {
        matches!(
            self.target.kind.writer(),
            EditKind::Declaration {
                field: field @ DeclarationField::ValueTypeSetting { .. },
                ..
            } if !field.is_reference_target()
        )
    }

    // Re-read detached and orphaned values at the publication boundary on both save paths.
    pub(super) fn check_bounds(&self) -> io::Result<()> {
        if self.edits_bounds() {
            declaration::validate(self.dir, self.report, self.definitions, self.target)?;
        }
        Ok(())
    }

    pub(super) fn check(
        &self,
        draft: &str,
        (original, edited): (&str, &str),
    ) -> io::Result<(Option<RequirementValidator>, Option<declaration::Catalog>)> {
        let mut validator = RequirementValidator::new(self.report);
        validator
            .catalog(self.definitions, self.report)
            .map_err(io::Error::other)?;
        let target = self.target;
        if !target.kind.restoring()
            && target.kind.unset_declaration().is_none()
            && (matches!(target.kind.writer(), EditKind::TagField { .. })
                || matches!(target.kind.writer(), EditKind::ChildDefault { .. })
                    && !draft.is_empty())
        {
            let definition = self
                .definitions
                .property_definition(&target.field)
                .ok_or_else(definition_edit::stale)?;
            reference_choices::validate(self.dir, self.report, &definition, draft)?;
        }
        if original == edited {
            return Ok((None, None));
        }
        let catalog = if self.edits_bounds() {
            None
        } else {
            declaration::validate(self.dir, self.report, self.definitions, target)?
        };
        if self.affects_receivers() {
            return Ok((Some(validator), catalog));
        }
        predicates::validate_catalog(self.report, self.definitions, self.report, Some(target))?;
        Ok((None, catalog))
    }

    fn affects_receivers(&self) -> bool {
        let defs = self.definitions;
        if defs.has_invariants() || requirements::has_required_calculations(defs) {
            return true;
        }
        match self.target.kind.writer() {
            EditKind::Declaration {
                field: DeclarationField::TagRequires,
                ..
            }
            | EditKind::AppendDeclaredTag { .. } => true,
            EditKind::Declaration {
                field: DeclarationField::PropertyFormula,
                ..
            } => defs.has_project_requirements(),
            EditKind::TagField { .. } | EditKind::ChildDefault { .. } => {
                defs.has_requirement(&self.target.field)
                    || (self.target.field == "system.property.formula"
                        && defs.has_project_requirements())
            }
            _ => false,
        }
    }
}

/// Directly affected values must be valid even when they already failed on the previous revision.
pub(super) type RequiredChecks = BTreeMap<String, Vec<(String, String)>>;

pub(super) fn required_message(path: &str, key: &str, error: &RequiredValueError) -> String {
    format!("{path}: {key}: {error}")
}

pub(super) fn check_required(doc: &ResolvedFile, node: usize, key: &str) -> Result<(), String> {
    let receiver = doc.outline.nodes.get(node).ok_or("Missing receiver")?;
    doc.check_required(node, key)
        .map_err(|error| required_message(&receiver.path, key, &error))
}

#[derive(Default)]
pub(super) enum RequiredValues {
    #[default]
    Calculated,
    All,
}

#[derive(Default)]
pub(super) struct Proposal<'a> {
    pub definitions: Option<TagDefinitions>,
    pub targets: Option<Targets>,
    pub tag_edit: Option<&'a EditTarget>,
    pub required: RequiredChecks,
    pub values: RequiredValues,
    // Single-source previews validate the draft receiver after collecting its required answers.
    pub draft_file: Option<&'a str>,
    pub edited: Option<&'a str>,
    pub remapped: Option<&'a BTreeMap<String, String>>,
}

pub(super) enum Version {
    Current,
    Proposed,
}

impl Proposal<'_> {
    pub(super) fn project_outlines(
        &mut self,
        report: &Report,
        outlines: BTreeMap<&str, (Outline, Option<&ViewFile>)>,
    ) -> io::Result<()> {
        let definitions = self.definitions.as_ref().unwrap_or(&report.tag_definitions);
        self.targets = Some(
            report
                .reference_targets
                .proposed(outlines, definitions, report)?,
        );
        Ok(())
    }

    fn catalog(&mut self, report: &Report) -> Option<Report> {
        let targets = self
            .targets
            .take()
            .unwrap_or_else(|| report.reference_targets.clone());
        if self.definitions.is_none() && targets == report.reference_targets {
            return None;
        }
        Some(Report {
            tag_definitions: self
                .definitions
                .take()
                .unwrap_or_else(|| report.tag_definitions.clone()),
            reference_targets: targets,
            browse_formats: report.browse_formats.clone(),
            views: report.views.clone(),
            conflicting_tag_nodes: report.conflicting_tag_nodes.clone(),
            compilation_dir: report.compilation_dir.clone(),
            values: report.values.clone(),
            ..Default::default()
        })
    }

    pub(super) fn check<'a, F>(
        mut self,
        report: &'a Report,
        changed: impl Fn(&str) -> bool,
        mut prepare: impl FnMut(&'a TrackedFile) -> io::Result<F>,
    ) -> io::Result<Candidates>
    where
        F: FnMut(Version, &mut Candidates) -> io::Result<ResolvedFile>,
    {
        let catalog = self.catalog(report);
        if catalog.is_some() && !report.outlines_complete {
            return Err(io::Error::other("Cannot verify all affected files"));
        }
        let mut proposed = Candidates::new(catalog.as_ref().unwrap_or(report));
        let mut current = None;
        let unchanged = BTreeMap::new();
        for tracked in &report.tracked_files {
            if self.draft_file == Some(&tracked.path)
                || (catalog.is_none() && !changed(&tracked.path))
            {
                continue;
            }
            let mut load = prepare(tracked)?;
            let doc = load(Version::Proposed, &mut proposed)?;
            if let Some(checks) = self.required.remove(&tracked.path) {
                for (path, key) in checks {
                    let node = doc.receiver_index(&path).map_err(io::Error::other)?;
                    check_required(&doc, node, &key).map_err(io::Error::other)?;
                }
            }
            check_file(
                &doc,
                &self.values,
                self.edited,
                (self.remapped.unwrap_or(&unchanged), None),
                || {
                    load(
                        Version::Current,
                        current.get_or_insert_with(|| Candidates::new(report)),
                    )
                },
            )?;
        }
        if !self.required.is_empty() {
            return Err(io::Error::other("Cannot verify all affected files"));
        }
        if let Some(candidate) = catalog {
            predicates::validate_catalog(
                report,
                &candidate.tag_definitions,
                &candidate,
                self.tag_edit,
            )?;
        }
        Ok(proposed)
    }
}

impl RequiredValues {
    fn failures(&self, doc: &ResolvedFile) -> BTreeMap<(String, String), RequiredValueError> {
        let mut failures = BTreeMap::new();
        for (&slot, error) in &doc.requirement_errors {
            let Some(key) = doc.declarations.get(&slot) else {
                continue;
            };
            if doc.expressions.contains_key(&slot)
                || matches!(self, RequiredValues::All) && key.starts_with("@self:")
            {
                failures.insert(
                    (doc.outline.nodes[slot.0].path.clone(), key.clone()),
                    error.clone(),
                );
            }
        }
        // A removed provider can leave a requirement without any property slot.
        if matches!(self, RequiredValues::All) {
            for (index, node) in doc.outline.nodes.iter().enumerate() {
                for key in doc.required_keys(index).into_iter().flatten() {
                    if doc.tag_definitions.has_requirement(key)
                        && let Err(error) = doc.check_required(index, key)
                    {
                        failures.insert((node.path.clone(), key.clone()), error);
                    }
                }
            }
        }
        failures
    }
}

fn remap_failures<T>(
    failures: BTreeMap<(String, String), T>,
    (remapped, deleted): (&BTreeMap<String, String>, Option<&DeletedSubtree>),
) -> BTreeMap<(String, String), T> {
    if remapped.is_empty() && deleted.is_none() {
        return failures;
    }
    failures
        .into_iter()
        .filter(|((path, _), _)| !deleted.is_some_and(|subtree| subtree.contains(path)))
        .map(|((path, key), error)| {
            let path = outline::remap_path(remapped, &path).unwrap_or(path);
            ((path, key), error)
        })
        .collect()
}

/// Compare failures lazily so an unrelated pre-existing failure does not block repairs.
pub(super) fn check_file(
    candidate: &ResolvedFile,
    values: &RequiredValues,
    edited: Option<&str>,
    paths: (&BTreeMap<String, String>, Option<&DeletedSubtree>),
    previous: impl FnOnce() -> io::Result<ResolvedFile>,
) -> io::Result<()> {
    let previous = std::cell::LazyCell::new(|| {
        let mut doc = previous()?;
        doc.invariant_failures = remap_failures(doc.invariant_failures, paths);
        Ok::<_, io::Error>(doc)
    });
    let load_previous = || {
        previous
            .as_ref()
            .map_err(|error| io::Error::other(error.to_string()))
    };
    if !candidate.invariant_failures.is_empty() {
        predicates::validate_change(
            &load_previous()?.invariant_failures,
            &candidate.invariant_failures,
            edited,
        )?;
    }
    let errors = values.failures(candidate);
    if errors.is_empty() {
        return Ok(());
    }
    let before = remap_failures(values.failures(load_previous()?), paths);
    for (field, error) in errors {
        if before.get(&field) != Some(&error) {
            let (path, key) = field;
            return Err(io::Error::other(required_message(&path, &key, &error)));
        }
    }
    Ok(())
}

pub(super) fn check_view(
    dir: &Path,
    report: &Report,
    target: &EditTarget,
    view: &ViewFile,
    (declaration, draft): (&str, &str),
    required: RequiredChecks,
) -> io::Result<()> {
    let root = dir
        .parent()
        .ok_or_else(|| io::Error::other("missing project root"))?;
    let defs = &report.tag_definitions;
    if defs.has_preconditions() {
        let mut candidates = Candidates::new(report);
        let before = candidates.view(root, &target.file, None, None)?;
        let mut context = candidates.into_context();
        let args = [declaration.to_owned(), draft.to_owned()];
        for id in predicates::edit_actions(target, draft) {
            predicates::check(
                &before,
                &mut context,
                &target.node,
                predicates::Invocation {
                    id,
                    arguments: &args,
                },
                predicates::Phase::Execution,
            )?;
        }
    }
    let mut proposal = Proposal {
        required,
        edited: Some(&target.node),
        ..Default::default()
    };
    if matches!(target.kind.writer(), EditKind::AssignedTags { .. })
        && !report.reference_targets.0.is_empty()
    {
        let outline = browse::cached_structure(root, &target.file)?.outline;
        proposal.project_outlines(
            report,
            BTreeMap::from([(target.file.as_str(), (outline, Some(view)))]),
        )?;
    }
    proposal.check(
        report,
        |file| file == target.file,
        |tracked| {
            let file = tracked.path.as_str();
            Ok(move |version, candidates: &mut Candidates| {
                let editing = file == target.file && matches!(version, Version::Proposed);
                let restore = editing
                    && target.kind.restoring()
                    && matches!(
                        target.kind.writer(),
                        EditKind::Tag { .. } | EditKind::UnsetTag { .. }
                    );
                let doc = candidates.view(
                    root,
                    file,
                    editing.then_some((&target.plugin, view)),
                    restore.then_some(target),
                )?;
                if editing {
                    check_formula_input(&doc, target, view)?;
                }
                Ok(doc)
            })
        },
    )?;
    Ok(())
}

fn check_formula_input(doc: &ResolvedFile, target: &EditTarget, view: &ViewFile) -> io::Result<()> {
    if target.plugin != TAG_VIEW
        || !matches!(
            target.kind.writer(),
            EditKind::Tag { .. } | EditKind::UnsetTag { .. }
        )
        || target.kind.restoring()
        || target.kind.unset_declaration().is_some()
    {
        return Ok(());
    }
    let definitions = &doc.tag_definitions;
    let entry = view
        .entries
        .iter()
        .find(|entry| entry.anchor.link.path == target.node)
        .ok_or_else(|| io::Error::other("Missing edited entry"))?;
    let node = doc.receiver_index(&target.node).map_err(io::Error::other)?;
    if definitions.required_on_entry(
        Some(&doc.outline.nodes[node].type_tag),
        entry,
        &target.field,
    ) && definitions
        .entry_property_definition(entry, &target.field)
        .is_some_and(|def| definitions.custom_formula(&def).is_some())
    {
        check_required(doc, node, &target.field).map_err(io::Error::other)?;
    }
    Ok(())
}
