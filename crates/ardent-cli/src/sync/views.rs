//! Reconcile stored view entries against the completed source scan under the project lock.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet, btree_map::Entry};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::properties::{EditTarget, EditTargets, NodeProperties, Property};
use ardent_core::structure::Structure;
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{self, AnchorIndex, FieldValue, Fields, Reference, ViewEntry, ViewFile};
use ardent_eval::inherited::RequirementValidator;
use ardent_eval::predicates;
use ardent_format::{RuntimeError, ViewPlugin};

use super::source::read_relative as read_regular;
use super::{CacheNames, Report, config_references::Repair};
use crate::tracked::TrackedFile;

mod action_overrides;
pub(crate) mod choice_edit;
pub(crate) mod creation_store;
pub(crate) mod identity;
mod project_tags;
pub(in crate::sync) mod rename;
pub(super) mod reorder;
pub(super) mod requirements;
pub(crate) mod tag_lifecycle;
pub(crate) use action_overrides::disabled_actions;
pub(super) use action_overrides::save_action_enabled;
mod action_tags;
pub(crate) mod children;
pub(super) use action_tags::ActionTags;
pub(super) mod backlinks;
mod context;
pub(crate) use ardent_eval::{Defaults, ProviderErrors, SourceInputs, StoredInputs};
mod edit;
pub(super) use edit::commit;
#[cfg(test)]
pub(crate) use edit::save_edit;
pub(crate) use edit::save_edit_with_result;
mod files;
pub(crate) mod reference_choices;
mod tags;
pub(super) mod transfer;
mod unset_fields;
pub(crate) use tags::{TagRows, tag_properties};

use context::Context;
use files::Files;

fn view_path(source: &str, plugin: &str) -> PathBuf {
    Path::new("views")
        .join(source)
        .join(format!("{plugin}.yaml"))
}

fn plugin_name(path: &Path) -> io::Result<&str> {
    path.file_stem()
        .and_then(|p| p.to_str())
        .ok_or_else(|| io::Error::other(format!("invalid view name {}", path.display())))
}

struct Candidate {
    entry: ViewEntry,
    destination: PathBuf,
    valid: bool,
}

type Candidates = Vec<(PathBuf, Vec<Candidate>)>;

mod resolve;

fn blocked(root: &Path, path: &Path, unreadable: &HashSet<PathBuf>) -> bool {
    if unreadable.is_empty() {
        return false;
    }
    path.ancestors().any(|ancestor| {
        unreadable.contains(ancestor)
            || unreadable.iter().any(|pending| {
                // Discovery can align a directory's spelling while an interrupted move still uses its old name.
                let mut current = ancestor;
                let mut pending = pending.as_path();
                while current.file_name().is_some() && current.file_name() == pending.file_name() {
                    (current, pending) = (
                        current.parent().unwrap_or(current),
                        pending.parent().unwrap_or(pending),
                    );
                }
                same_file::is_same_file(root.join(current), root.join(pending)).unwrap_or(false)
            })
    })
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

pub(super) fn sync(
    root: &Path,
    tracked: &[TrackedFile],
    plugins: &mut [ViewPlugin],
    invalid_views: &HashSet<String>,
    config_refs: &[Reference],
    mode: &super::Run<'_>,
    report: &mut Report,
) -> io::Result<()> {
    let complete = report.outlines_complete;
    let preserve = |path: &Path| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|name| invalid_views.contains(name))
    };
    let pending = files::recover(root, &mut report.errors, preserve)?;
    let (mut files, mut unreadable) =
        files::discover(root, CacheNames::from_files(tracked), &mut report.errors)?;
    unreadable.extend(pending);
    for (path, expected) in &report.reviewed_tags {
        if files.get(path).and_then(|f| f.digest.as_ref()) != expected.as_ref() {
            return Err(io::Error::other(format!(
                "{} changed before refreshing the reviewed plan",
                path.display()
            )));
        }
    }
    let strict = matches!(mode, super::Run::Once);
    let validate_values = strict && requirements::has_value_checks(&report.tag_definitions, &files);
    // Only sync checks the full catalog, even when there are no required values.
    let mut signature = context::signature(report, plugins, complete, &files, strict);
    let mut previous = (complete && report.errors.is_empty() && unreadable.is_empty())
        .then(|| context::read(root))
        .flatten();
    let browsing = matches!(mode, super::Run::Browse { .. });
    let verified = previous.as_ref().is_some_and(|record| {
        record.signature == signature
            || browsing
                && record.signature == context::signature(report, plugins, complete, &files, true)
    });
    let mut records = context::FileRecords::new();
    if browsing && !verified {
        // Browse can update structures without rechecking diagnostics. Sync verifies each file before reuse.
        if let Some(record) = previous.take() {
            records = record.files;
            records.retain(|file, _| report.structure_inputs.contains_key(file));
        }
    } else if verified
        && !browsing
        && let Some(record) = previous.take()
    {
        report.warnings.extend(record.warnings);
    }
    let mut validator = RequirementValidator::new(report);
    let invalid_catalog = if !verified && strict {
        let errors = validator.catalog_errors(&report.tag_definitions, report);
        let invalid = !errors.is_empty();
        report.errors.extend(errors.into_values());
        invalid
    } else {
        false
    };
    if invalid_catalog && !requirements::has_local_formulas(&report.tag_definitions, &files) {
        return Ok(());
    }
    let needs_targets = (browsing || validate_values)
        && ardent_eval::needs_reference_targets(
            &report.tag_definitions,
            files.values().flat_map(|file| &file.view.entries),
        );
    if files.is_empty()
        && report.config_reference_source.is_none()
        && !validate_values
        && !needs_targets
    {
        if report.errors.is_empty() {
            backlinks::save(root, &files)?;
            if complete && !verified {
                context::save(root, &signature, &[], records)?;
            }
        }
        return Ok(());
    }
    if verified {
        backlinks::save(root, &files)?;
        identity::remember(root, &files);
    }
    if verified && strict {
        return Ok(());
    }
    let mut context = Context::read(root, &report.files)?;
    children::project(
        root,
        &mut context,
        &files,
        &unreadable,
        &report.tag_definitions,
        complete,
    )?;
    let index = context.index();
    let mut repair = if !verified
        && !invalid_catalog
        && let Some(original) = &report.config_reference_source
    {
        Repair::prepare(
            root,
            original,
            &report.tag_definitions,
            &index,
            complete,
            files
                .values()
                .flat_map(|file| &file.view.entries)
                .flat_map(|entry| &entry.refs),
        )?
    } else {
        None
    };
    let mut config_refs = Cow::Borrowed(config_refs);
    // A move can change backlink ordering. Recheck against the resulting file layout.
    for _ in 0..32 {
        let mut candidates = resolve::entries(
            root,
            &files,
            &context,
            (&index, &report.tag_definitions),
            complete,
            &mut unreadable,
            &mut report.errors,
        )?;
        let protected = if !verified {
            let (checked, protected) = checked_repair(
                report,
                &mut candidates,
                &index,
                &mut unreadable,
                strict.then_some(&mut validator),
                repair.take(),
                &config_refs,
            );
            // Local errors need resolved anchors, but a broken catalog must never publish repairs.
            if invalid_catalog {
                return Ok(());
            }
            if let Some(repair) = checked
                && let Some(original) = &report.config_reference_source
            {
                let (text, config) = repair.publish(root, original)?;
                report.tag_definitions = config.tag_definitions;
                config_refs = Cow::Owned(config.refs);
                report.config_reference_source = Some(text);
            }
            resolve::normalize(
                &context,
                &index,
                complete,
                &mut candidates,
                plugins,
                &mut report.errors,
            )?;
            protected
        } else {
            HashSet::new()
        };
        if matches!(mode, super::Run::Browse { .. }) {
            report.orphaned_references = candidates
                .iter()
                .flat_map(|(_, entries)| entries)
                .flat_map(|candidate| &candidate.entry.refs)
                .chain(config_refs.iter())
                .filter(|reference| reference.status.is_orphan())
                .map(|reference| reference.path.clone())
                .collect();
            report.authored_view_nodes = candidates
                .iter()
                .filter(|(path, _)| !tags::is_tag_file(path))
                .flat_map(|(_, entries)| entries)
                .filter(|candidate| {
                    candidate.valid
                        && !candidate.entry.fields.is_empty()
                        && !candidate.entry.anchor.link.status.is_orphan()
                })
                .map(|candidate| candidate.entry.anchor.link.path.clone())
                .collect();
        }
        if verified {
            if needs_targets {
                report.reference_targets = reference_choices::Targets::from_files(
                    root,
                    &context,
                    &files,
                    &unreadable,
                    &report.tag_definitions,
                );
            }
            if matches!(mode, super::Run::Browse { .. }) {
                report.positions = identity::positions(root, &files, &report.tag_definitions)?;
            }
            return context::install(&context, &candidates, plugins, &mut report.errors);
        }
        let invalid_tags = reconcile(
            root,
            &mut files,
            &mut unreadable,
            candidates,
            |path| preserve(path) || blocked(root, path, &protected),
            report,
        )?;
        let next = context::signature(report, plugins, complete, &files, strict);
        if next == signature {
            unreadable.extend(invalid_tags);
            unreadable.extend(protected);
            if needs_targets {
                report.reference_targets = reference_choices::Targets::from_files(
                    root,
                    &context,
                    &files,
                    &unreadable,
                    &report.tag_definitions,
                );
            }
            let prior_warnings = report.warnings.len();
            if validate_values {
                report.views = plugins.to_vec();
                let failures = predicates::tag_failures(&report.tag_definitions, report)?;
                report.warnings.extend(failures.into_values());
                let mut checks = context::Checks::new(
                    report,
                    complete
                        && report.errors.is_empty()
                        && !context.incomplete_children
                        && unreadable.is_empty(),
                    &files,
                    previous,
                );
                let warnings = requirements::warnings(
                    root,
                    report,
                    context.outlines.iter().filter(|(file, _)| {
                        unreadable.is_empty()
                            || !blocked(root, &view_path(file, TAG_VIEW), &unreadable)
                    }),
                    &files,
                    &mut checks,
                )?;
                records = checks.current;
                report.warnings.extend(warnings);
            }
            identity::remember(root, &files);
            if matches!(mode, super::Run::Browse { .. }) {
                report.positions = identity::positions(root, &files, &report.tag_definitions)?;
            }
            if report.errors.is_empty() {
                backlinks::save(root, &files)?;
                if complete && unreadable.is_empty() && !context.incomplete_children {
                    context::save(root, &next, &report.warnings[prior_warnings..], records)?;
                }
                for (path, after) in &mut report.reviewed_tags {
                    *after = files.get(path).and_then(|f| f.digest.clone());
                }
            }
            return Ok(());
        }
        signature = next;
    }
    Err(io::Error::other(
        "stored view fields did not stabilize after moving entries",
    ))
}

fn reconcile(
    root: &Path,
    files: &mut Files,
    unreadable: &mut HashSet<PathBuf>,
    candidates: Candidates,
    preserve: impl Fn(&Path) -> bool,
    report: &mut Report,
) -> io::Result<HashSet<PathBuf>> {
    let mut used = files
        .values()
        .flat_map(|file| file.view.entries.iter().filter_map(|e| e.id.clone()))
        .collect::<HashSet<_>>();
    // Entries that cannot be rewritten keep their IDs regardless of file order.
    let mut owners = BTreeMap::new();
    let mut reserve = |path: &Path, id: &str| {
        if let Some(first) = owners.insert(id.to_owned(), path.to_owned()) {
            let message = format!(
                "duplicate entry {id} in {} and {} cannot be repaired while both entries are preserved",
                root.join(first).display(),
                root.join(path).display()
            );
            if !report.errors.contains(&message) {
                report.errors.push(message);
            }
        }
    };
    for (path, file) in files
        .iter()
        .filter(|(path, _)| preserve(path) || blocked(root, path, unreadable))
    {
        for entry in &file.view.entries {
            if let Some(id) = &entry.id {
                reserve(path, id);
            }
        }
    }
    for (path, entries) in &candidates {
        if preserve(path) || blocked(root, path, unreadable) {
            continue;
        }
        for id in entries
            .iter()
            .filter(|candidate| !candidate.valid)
            .filter_map(|candidate| candidate.entry.id.as_ref())
        {
            reserve(path, id);
        }
    }
    let mut invalid_tags = HashSet::new();
    let mut moves = Vec::new();
    let created = view::creation_time();
    for (path, entries) in candidates {
        if preserve(&path) || blocked(root, &path, unreadable) {
            continue;
        }
        let stored = files
            .get_mut(&path)
            .ok_or_else(|| io::Error::other("missing source view"))?;
        let mut next = ViewFile::default();
        let mut insert = Vec::new();
        for (old, candidate) in stored.view.entries.iter().zip(entries) {
            if !candidate.valid {
                if tags::is_tag_file(&path) {
                    invalid_tags.extend([path.clone(), candidate.destination]);
                }
                next.entries.push(old.clone());
                continue;
            }
            let duplicate = old
                .id
                .as_ref()
                .and_then(|id| match owners.entry(id.clone()) {
                    Entry::Occupied(first) => Some(first.get().clone()),
                    Entry::Vacant(slot) => {
                        slot.insert(path.clone());
                        None
                    }
                });
            let mut entry = candidate.entry;
            let new_id = entry.id.is_none() || duplicate.is_some();
            if new_id {
                if let Some(first) = duplicate {
                    report.warnings.push(format!(
                        "duplicate entry {} in {} and {}; assigned a new ID in the latter",
                        entry.id.as_deref().unwrap_or_default(),
                        root.join(first).display(),
                        root.join(&path).display()
                    ));
                }
                entry.id = Some(view::fresh_id(&mut used));
            }
            entry.created.get_or_insert_with(|| created.clone());
            if candidate.destination != path
                && !preserve(&candidate.destination)
                && !blocked(root, &candidate.destination, unreadable)
            {
                moves.push((path.clone(), candidate.destination, entry.clone()));
            }
            if new_id {
                insert.push(entry);
            } else {
                next.entries.push(entry);
            }
        }
        for entry in insert {
            next.insert_by_id(entry);
        }
        if (next != stored.view || next.entries.is_empty())
            && let Err(err) = stored.save(root, &path, next)
        {
            report
                .errors
                .push(format!("{}: {err}", root.join(&path).display()));
            unreadable.insert(path);
        }
    }
    // Persist each destination before removing its source, including when files exchange entries.
    for group in moves.chunk_by(|a, b| a.0 == b.0 && a.1 == b.1) {
        let (path, destination, _) = &group[0];
        if blocked(root, path, unreadable) || blocked(root, destination, unreadable) {
            continue;
        }
        let result =
            files::move_whole_view(root, files, path, destination, group.len()).and_then(|moved| {
                if !moved {
                    let entries: Vec<_> = group.iter().map(|(_, _, entry)| entry).collect();
                    files::move_entries(root, files, path, destination, &entries)?;
                }
                Ok(())
            });
        if let Err(err) = result {
            report.errors.push(format!(
                "move from {} to {}: {err}",
                path.display(),
                destination.display()
            ));
            unreadable.extend([path.clone(), destination.clone()]);
        }
    }
    Ok(invalid_tags)
}

fn parse(bytes: &[u8]) -> io::Result<ViewFile> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    ViewFile::from_yaml(text).map_err(io::Error::other)
}

fn parse_view(path: &Path, bytes: &[u8]) -> io::Result<ViewFile> {
    let view = parse(bytes)?;
    if !tags::is_tag_file(path)
        && view
            .entries
            .iter()
            .any(|entry| !entry.properties.is_empty())
    {
        return Err(io::Error::other(
            "Only @tags.yaml entries can declare properties",
        ));
    }
    Ok(view)
}

fn view_entries<'a>(
    root: &Path,
    path: &Path,
    candidate: Option<&'a ViewFile>,
) -> io::Result<Cow<'a, [ViewEntry]>> {
    if let Some(view) = candidate {
        return Ok(Cow::Borrowed(&view.entries));
    }
    match read_regular(root, path) {
        Ok(bytes) => Ok(Cow::Owned(parse_view(path, &bytes)?.entries)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Cow::Borrowed(&[])),
        Err(error) => Err(error),
    }
}

struct Contribution {
    rows: Vec<Property>,
    bindings: BTreeMap<usize, String>,
}

impl Contribution {
    fn load(
        plugin: &mut ViewPlugin,
        checked: &Fields,
        format: &str,
        source: &[Property],
    ) -> Result<Self, RuntimeError> {
        let rows = plugin.properties(checked, format, source)?;
        let bindings = if rows.is_empty() {
            BTreeMap::new()
        } else {
            plugin
                .edit_bindings(checked, format, source, &rows)
                .unwrap_or_default()
        };
        Ok(Self { rows, bindings })
    }
}

/// Keep the stored entry's identity separate from the tag declaration shared by its rows.
#[derive(Default)]
pub(crate) struct ViewProperties {
    pub unset: unset_fields::UnsetFields,
    pub rows: Arc<NodeProperties>,
    pub edits: EditTargets,
    pub declarations: BTreeMap<(usize, usize), String>,
    pub view_declarations: BTreeMap<String, String>,
}

/// Share one lazy display index across the tag view and every stored view for the open file.
pub(crate) struct ViewSource<'a> {
    path: &'a str,
    structure: &'a Structure,
    index: OnceCell<AnchorIndex<'a>>,
}

impl<'a> ViewSource<'a> {
    pub(crate) fn new(path: &'a str, structure: &'a Structure) -> Self {
        Self {
            path,
            structure,
            index: OnceCell::new(),
        }
    }

    fn target(&self, anchor: &view::Anchor) -> Option<usize> {
        self.index
            .get_or_init(|| AnchorIndex::new([(self.path, &self.structure.outline)]))
            .display_target(self.path, anchor)
    }
}

pub(in crate::sync) fn remap_stored<'a>(
    stored: &mut BTreeMap<String, ViewFile>,
    dir: &Path,
    file: &str,
    views: impl IntoIterator<Item = &'a str>,
    paths: &BTreeMap<String, String>,
    deleted: Option<&view::DeletedSubtree>,
) -> io::Result<()> {
    if paths.is_empty() && deleted.is_none() {
        return Ok(());
    }
    for name in views {
        let path = view_path(file, name);
        let view = match stored.entry(name.to_owned()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => match read_regular(dir, &path) {
                Ok(bytes) => entry.insert(parse_view(&path, &bytes)?),
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            },
        };
        view.remap_after_deletion(paths, deleted, None);
    }
    Ok(())
}

pub(crate) fn properties(
    views: &mut [ViewPlugin],
    root: &Path,
    document: &ViewSource<'_>,
    source: &SourceInputs,
    mut stored: Option<&mut StoredInputs>,
    candidate: &BTreeMap<String, ViewFile>,
) -> ViewProperties {
    let (path, structure) = (document.path, document.structure);
    let mut declarations = BTreeMap::new();
    let mut view_declarations = BTreeMap::new();
    let mut unset = unset_fields::UnsetFields::default();
    let namespace = structure
        .outline
        .format_namespace()
        .unwrap_or(&structure.stamp.format);
    let mut combined = Arc::clone(&source.rows);
    let mut edits = EditTargets::new();
    for plugin in views {
        let relative = view_path(path, &plugin.name);
        let entries = match view_entries(root, &relative, candidate.get(&plugin.name)) {
            Ok(entries) => entries,
            Err(error) => {
                if let Some(inputs) = stored.as_deref_mut() {
                    inputs.errors.entry(plugin.name.clone()).or_default().file =
                        Some(error.to_string());
                }
                continue;
            }
        };
        unset.provider(plugin);
        for entry in entries.iter() {
            let Some(index) = document.target(&entry.anchor) else {
                continue;
            };
            let props = source.for_view(index, &structure.outline.nodes[index].type_tag);
            let result = plugin.check(&entry.fields);
            unset.entry(&plugin.name, index, entry, result.is_ok());
            let checked = match result {
                Ok(fields) => fields,
                Err(error) => {
                    if let Some(inputs) = stored.as_deref_mut() {
                        inputs
                            .errors
                            .entry(plugin.name.clone())
                            .or_default()
                            .entries
                            .entry(index)
                            .or_insert_with(|| error.to_string());
                    }
                    continue;
                }
            };
            let contribution = Contribution::load(plugin, &checked, namespace, &props);
            if let Some(inputs) = stored.as_deref_mut() {
                inputs
                    .entries
                    .entry(index)
                    .or_default()
                    .entry(plugin.name.clone())
                    .or_default()
                    .push(checked);
            }
            let Ok(contribution) = contribution else {
                continue;
            };
            if contribution.rows.is_empty() {
                continue;
            }
            let values = Arc::make_mut(&mut combined).entry(index).or_default();
            for (position, field) in contribution.bindings {
                if let Some(id) = &entry.id
                    && let Some(FieldValue::Text(original)) = entry.fields.get(&field)
                {
                    edits.insert(
                        (index, values.len() + position),
                        EditTarget {
                            kind: ardent_core::properties::EditKind::Stored,
                            file: path.to_owned(),
                            node: structure.outline.nodes[index].path.clone(),
                            plugin: plugin.name.clone(),
                            entry: id.clone(),
                            field,
                            row_name: contribution.rows[position].name.clone(),
                            original: original.clone(),
                        },
                    );
                }
            }
            for row in contribution.rows {
                let key = format!(
                    "@view.{}.{}.{}",
                    entry.id.as_deref().unwrap_or_default(),
                    plugin.name,
                    row.name
                );
                if let Some(declaration) = plugin.property_declaration(&row.name) {
                    view_declarations.insert(key.clone(), declaration.to_owned());
                }
                declarations.insert((index, values.len()), key);
                values.push(row);
            }
        }
    }
    ViewProperties {
        unset,
        rows: combined,
        edits,
        declarations,
        view_declarations,
    }
}
