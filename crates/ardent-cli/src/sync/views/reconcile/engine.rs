//! Compute a stable layout before storage sees any of the writes.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::tags::TagDefinitions;
use ardent_core::view::{AnchorIndex, Reference, ViewFile};
use ardent_eval::inherited::RequirementValidator;
use ardent_format::ViewPlugin;

use super::super::{
    Candidate, Candidates, Context, Files, Report, blocked, context, requirements, resolve, tags,
};
use super::{EntryMetadata, HeadingViews, Originals, Plan, scope};
use crate::sync::config_references::Repair;

pub(in crate::sync::views) struct Engine<'a> {
    pub root: &'a Path,
    pub files: &'a Files,
    pub context: &'a Context,
    pub index: &'a AnchorIndex<'a>,
    pub plugins: &'a mut [ViewPlugin],
    pub invalid_views: &'a HashSet<String>,
    pub unreadable: &'a mut HashSet<PathBuf>,
}

pub(in crate::sync::views) struct Project<'a> {
    pub report: &'a mut Report,
    pub validator: Option<&'a mut RequirementValidator>,
    pub config_refs: &'a [Reference],
    pub verified: bool,
    pub invalid_catalog: bool,
}

pub(in crate::sync::views) struct Heading<'a> {
    pub document: resolve::Document<'a>,
    pub definitions: &'a TagDefinitions,
    pub config: &'a str,
    pub original_config: &'a str,
    pub before: &'a BTreeMap<PathBuf, ViewFile>,
    pub destinations: &'a BTreeSet<String>,
    pub metadata: Option<&'a EntryMetadata>,
}

#[derive(Default)]
pub(in crate::sync::views) struct Resolution {
    pub plan: Plan,
    pub candidates: Candidates,
    pub repair: Option<Repair>,
    pub protected: HashSet<PathBuf>,
    pub(super) metadata: EntryMetadata,
    pub(super) scope: HeadingViews,
    pub declarations: BTreeSet<String>,
    pub warnings: Vec<String>,
    errors: Vec<String>,
}

impl Engine<'_> {
    fn resolve(
        &mut self,
        definitions: &TagDefinitions,
        scope: resolve::Scope<'_>,
    ) -> io::Result<Resolution> {
        let mut errors = Vec::new();
        let candidates = resolve::entries(
            self.root,
            self.files,
            self.context,
            (self.index, definitions),
            scope,
            self.unreadable,
            &mut errors,
        )?;
        Ok(Resolution {
            candidates,
            errors,
            ..Resolution::default()
        })
    }

    fn references(&self) -> impl Iterator<Item = &Reference> {
        self.files
            .values()
            .flat_map(|file| &file.view.entries)
            .flat_map(|entry| &entry.refs)
    }

    pub(in crate::sync::views) fn project(
        mut self,
        project: Project<'_>,
    ) -> io::Result<Resolution> {
        let Project {
            report,
            validator,
            config_refs,
            verified,
            invalid_catalog,
        } = project;
        let complete = report.outlines_complete;
        let mut result = self.resolve(
            &report.tag_definitions,
            resolve::Scope::Project { complete },
        )?;
        report.errors.append(&mut result.errors);
        if verified {
            context::install(
                self.context,
                &result.candidates,
                self.plugins,
                &mut report.errors,
            )?;
            return Ok(result);
        }
        let repair = if !invalid_catalog && let Some(original) = &report.config_reference_source {
            Repair::prepare(
                self.root,
                original,
                &report.tag_definitions,
                self.index,
                complete,
                self.references(),
            )?
        } else {
            None
        };
        (result.repair, result.protected) = checked_repair(
            report,
            &mut result.candidates,
            self.index,
            self.unreadable,
            validator,
            repair,
            config_refs,
        );
        if !invalid_catalog {
            self.settle(&mut result, complete, None)?;
            for error in result.errors.drain(..) {
                if !report.errors.contains(&error) {
                    report.errors.push(error);
                }
            }
            report.warnings.append(&mut result.warnings);
        }
        Ok(result)
    }

    pub(in crate::sync::views) fn heading(
        mut self,
        edit: Heading<'_>,
    ) -> io::Result<scope::HeadingResult> {
        let mut result = self.resolve(edit.definitions, resolve::Scope::Document(edit.document))?;
        result.repair = Repair::heading(
            self.root,
            edit.config,
            edit.definitions,
            self.index,
            self.references(),
            edit.destinations,
            &mut result.declarations,
        )?;
        result.metadata = edit.metadata.cloned().unwrap_or_default();
        edit.select(self.files, &mut result.candidates);
        self.settle(&mut result, true, Some(&edit))?;
        if !result.errors.is_empty() {
            return Err(io::Error::other(result.errors.join("\n")));
        }
        let entries = result
            .plan
            .entries(Some(self.files), &result.candidates)
            .filter(|(path, _, entry)| {
                tags::is_tag_file(path) && edit.destinations.contains(&entry.anchor.link.path)
            })
            .map(|(_, _, entry)| entry);
        if let Some(path) = tags::duplicate_assignments(entries, self.index).first() {
            return Err(io::Error::other(tags::duplicate(path)));
        }
        result.finish(self.files, &edit)
    }

    fn original_plugins(
        &self,
        edit: &Heading<'_>,
        candidates: &Candidates,
    ) -> io::Result<(Vec<ViewPlugin>, scope::Failures)> {
        let mut plugins = self.plugins.to_vec();
        let mut context = Context {
            outlines: Arc::clone(&self.context.outlines),
            ..Context::default()
        };
        Arc::make_mut(&mut context.outlines).insert(
            edit.document.file.to_owned(),
            edit.document.original.clone(),
        );
        let entries = candidates.iter().flat_map(|(path, _)| {
            let input = edit.before.get(path).unwrap_or(&self.files[path].view);
            input
                .entries
                .iter()
                .enumerate()
                .map(move |(slot, entry)| (path.as_path(), slot, entry))
        });
        let mut summaries = context::Summaries::default();
        context::install_entries(
            &context,
            entries,
            &mut plugins,
            &mut Vec::new(),
            Some(&mut summaries),
        )?;
        let failures = summaries
            .rows
            .into_iter()
            .filter_map(|row| {
                row.failure
                    .map(|failure| ((row.file, row.slot), failure.reason))
            })
            .collect();
        Ok((plugins, failures))
    }

    /// Keep original slots stable for ID ownership and approval. Only the projected layout
    /// determines the order of backlinks that a plugin observes.
    fn settle(
        &mut self,
        result: &mut Resolution,
        complete: bool,
        heading: Option<&Heading<'_>>,
    ) -> io::Result<()> {
        let (mut previous, earlier_errors) = match heading {
            Some(edit) if !self.plugins.is_empty() => {
                self.original_plugins(edit, &result.candidates)?
            }
            _ => Default::default(),
        };
        let invalid = |path: &Path| {
            path.file_stem()
                .and_then(|n| n.to_str())
                .is_some_and(|n| self.invalid_views.contains(n))
        };
        let protected = |path: &Path| {
            invalid(path)
                || blocked(self.root, path, self.unreadable)
                || blocked(self.root, path, &result.protected)
        };
        let mut targets = BTreeSet::new();
        for _ in 0..32 {
            let mut selected =
                heading.map(|edit| edit.changes(self.files, &result.candidates, &targets));
            let (mut errors, mut warnings) = (Vec::new(), Vec::new());
            let plan = Plan::prepare(
                self.root,
                Originals {
                    files: self.files,
                    before: heading.map(|edit| edit.before),
                },
                &result.candidates,
                protected,
                (&mut errors, &mut warnings),
                &mut result.metadata,
                selected.as_mut(),
            )?;
            let mut summaries = context::Summaries::default();
            if !self.plugins.is_empty() {
                context::install_entries(
                    self.context,
                    plan.entries(heading.map(|_| self.files), &result.candidates),
                    self.plugins,
                    &mut errors,
                    heading.map(|_| &mut summaries),
                )?;
                if scope::normalize(
                    self.index,
                    complete,
                    &mut result.candidates,
                    self.plugins,
                    &mut previous,
                    selected.as_mut(),
                    &mut errors,
                )? {
                    continue;
                }
            }
            if let Some(mut selected) = selected {
                if let Some(path) = selected.affected_paths().find(|path| invalid(path)) {
                    return Err(io::Error::other(format!(
                        "{}: fix the invalid view plugin or finish its update before renaming",
                        path.display()
                    )));
                }
                let observed = selected.validate(
                    &plan,
                    self.files,
                    summaries,
                    &earlier_errors,
                    self.plugins,
                    &mut errors,
                )?;
                if observed != targets {
                    targets = observed;
                    continue;
                }
                result.scope = selected;
            }
            result.errors.extend(errors);
            result.warnings = warnings;
            result.plan = plan;
            return Ok(());
        }
        Err(io::Error::other(
            "stored view fields did not converge during validation",
        ))
    }
}

fn preserve_defaults(entries: &[Candidate], can_check_targets: bool) -> bool {
    entries.iter().any(|candidate| {
        candidate.entry.properties.values().any(|member| {
            (!candidate.valid && member.explicit_default().is_some())
                || (!can_check_targets && member.default_references().next().is_some())
        })
    })
}

fn checked_repair(
    report: &mut Report,
    candidates: &mut Candidates,
    index: &AnchorIndex<'_>,
    unreadable: &mut HashSet<PathBuf>,
    validator: Option<&mut RequirementValidator>,
    repair: Option<Repair>,
    config_refs: &[Reference],
) -> (Option<Repair>, HashSet<PathBuf>) {
    let definitions = repair
        .as_ref()
        .map_or(&report.tag_definitions, |r| &r.config.tag_definitions);
    report.conflicting_tag_nodes = tags::validate(
        candidates,
        definitions,
        index,
        &report.values,
        &mut report.errors,
    );
    // Only standalone sync treats a broken local declaration as a verification error.
    let (protected, invalid_receivers) = validator
        .map(|validator| {
            requirements::check_candidates(definitions, report, candidates, index, validator)
        })
        .unwrap_or_default();
    for message in invalid_receivers {
        if !report.errors.contains(&message) {
            report.errors.push(message);
        }
    }
    let mut invalid_field = false;
    let can_check_targets = report.outlines_complete && unreadable.is_empty();
    if can_check_targets {
        for (owner, message) in tags::validate_references(
            candidates,
            definitions,
            index,
            repair.as_ref().map_or(config_refs, |r| &r.config.refs),
        ) {
            match owner {
                tags::ReferenceOwner::Field => invalid_field = true,
                tags::ReferenceOwner::Default => report.invalid_config_value = true,
                tags::ReferenceOwner::Local(path) => {
                    unreadable.insert(path);
                }
            }
            if !report.errors.contains(&message) {
                report.errors.push(message);
            }
        }
    }
    for (path, entries) in candidates.iter() {
        if preserve_defaults(entries, can_check_targets) {
            unreadable.insert(path.clone());
        }
    }
    let repair = repair.filter(|repair| {
        // Existing anchors may still follow moves when an unrelated field is invalid.
        protected.is_empty()
            && !report.invalid_config_value
            && (can_check_targets || !repair.has_reference_defaults())
            && (!invalid_field || repair.recovers_existing)
    });
    (repair, protected)
}
