//! Report missing and invalid values after resolving stored contributions and formulas.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::outline::Outline;
use ardent_core::tags::{
    PropertyBinding, PropertyDefinition, RequiredValueError, ResolvedProperty, TAG_VIEW,
    TagDefinitions, ValueType, local,
};
use ardent_core::view::{AnchorIndex, ViewEntry, ViewFile};

use ardent_eval::inherited::RequirementValidator;

use super::{Candidates, Defaults, context, files, tags, view_path};
use crate::sync::validation;
use crate::{browse, sync::Report};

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
    defs.has_invariants()
        || defs.has_project_requirements()
        || has_local_requirements(files)
        || defs.has_property_formulas()
        || has_local_formulas(defs, files)
}

pub(super) fn has_local_formulas(defs: &TagDefinitions, files: &files::Files) -> bool {
    files
        .values()
        .flat_map(|file| &file.view.entries)
        .any(|entry| has_local_formula(defs, entry))
}

fn has_local_formula(defs: &TagDefinitions, entry: &ViewEntry) -> bool {
    entry
        .properties
        .values()
        .any(|member| defs.custom_formula(&member.property_definition()).is_some())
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

    let mut errors = Vec::new();
    for (path, entries) in candidates
        .iter()
        .filter(|(path, _)| tags::is_tag_file(path))
    {
        for candidate in entries.iter().filter(|candidate| candidate.valid) {
            let entry = &candidate.entry;
            let link = &entry.anchor.link;
            if link.status.is_orphan()
                || entry.requires.is_empty()
                    && entry.properties.is_empty()
                    && !entry.fields.contains_key("tags")
            {
                continue;
            }
            let Some(base) = index.node_type(&link.path) else {
                continue;
            };
            let errors_here = validator.local_errors(defs, report, base, entry);
            if !errors_here.is_empty() {
                protected.insert(path.clone());
                protected.insert(candidate.destination.clone());
                errors.extend(
                    errors_here
                        .into_values()
                        .map(|message| format!("{}: {message}", path.display())),
                );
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
    let check_formulas = defs.has_property_formulas();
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
            && !check_formulas
            && !entries.values().any(|entry| has_local_formula(defs, entry))
            && let Some(failures) = scalar_failures(defs, outline, &entries, &project)?
        {
            failures
        } else {
            let mut doc = load(file, view)?;
            if doc.checked_references {
                signature = None;
            }
            if check_invariants {
                diagnostics.invariants = std::mem::take(&mut doc.invariant_failures)
                    .into_values()
                    .collect();
                warnings.extend(diagnostics.invariants.iter().cloned());
            }
            let mut failures = MissingValues::new();
            for &slot in doc.expressions.keys() {
                if !doc.requirement_errors.contains_key(&slot)
                    && let Some(key) = doc.key(slot)
                    && let Some(error) = doc
                        .at(slot)
                        .and_then(|value| value.effective.as_ref().err())
                {
                    let path = &doc.outline.nodes[slot.0].path;
                    failures.insert(
                        (path.clone(), key.to_owned()),
                        format!("{path}: {}: {error}", local::display(key)),
                    );
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::{config, view::Status};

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
