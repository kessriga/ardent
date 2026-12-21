//! Resolve typed node references using the current project outlines and tag assignments.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ardent_core::actions::DraftProperty;
use ardent_core::outline::{self, Outline};
use ardent_core::tags::{PropertyDefinition, TAG_VIEW, TagDefinitions, ValueType};
use ardent_core::view::{AnchorIndex, FieldValue, Reference, ViewEntry, ViewFile};
use ardent_eval::{ReferenceTarget as Target, ReferenceTargets, requirements};
use ardent_tui::ReferenceChoices;

pub(in crate::sync) mod declaration;

use super::{Context, blocked, children, files, tags};
use crate::sync::{CacheNames, Report, config_references};

#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Targets(pub(crate) Arc<ReferenceTargets>);

/// Node assignments and local properties can reference tags absent from the project configuration.
pub(in crate::sync) fn needs_catalog(root: &Path, tags: &TagDefinitions) -> io::Result<bool> {
    let (files, _) = files::discover_matching(
        root,
        CacheNames::default(),
        &mut Vec::new(),
        tags::is_tag_file,
    )?;
    Ok(files
        .values()
        .flat_map(|file| &file.view.entries)
        .any(|entry| {
            entry
                .assigned_tags()
                .iter()
                .any(|id| !tags.contains_tag(id))
                || entry.properties.values().any(|member| {
                    let definition = member.property_definition();
                    definition.kind().map(ValueType::choice_kind) == Some(ValueType::Tag)
                        || definition.value_type.target_tag().is_some()
                })
        }))
}

pub(in crate::sync) fn capture_config_references(
    root: &Path,
    report: &Report,
    text: &str,
) -> io::Result<String> {
    let mut context = Context::read(root, &report.files)?;
    project_children(
        root,
        &mut context,
        &report.tag_definitions,
        std::iter::empty(),
    )?;
    config_references::resolve_text(text, &context.index(), false)
}

type ProjectedTags<'a> = (&'a str, Option<&'a (Option<String>, ViewFile)>);

fn project_children<'a>(
    root: &Path,
    context: &mut Context,
    definitions: &TagDefinitions,
    projected: impl Iterator<Item = ProjectedTags<'a>>,
) -> io::Result<(files::Files, HashSet<PathBuf>)> {
    let (mut files, mut unreadable) = files::discover_matching(
        root,
        CacheNames::default(),
        &mut Vec::new(),
        tags::is_tag_file,
    )?;
    unreadable.extend(files::pending_endpoints(root)?);
    let mut projected_views = HashSet::new();
    for (source, staged) in projected {
        let path = super::view_path(source, TAG_VIEW);
        if let Some((revision, view)) = staged {
            if blocked(root, &path, &unreadable)
                || files.get(&path).and_then(|stored| stored.digest.as_ref()) != revision.as_ref()
            {
                return Err(io::Error::other(format!(
                    "Tag assignments for {source} changed during review."
                )));
            }
            files.entry(path.clone()).or_default().view.clone_from(view);
        }
        projected_views.insert(path);
    }
    children::project_with_resolution(root, context, &files, &unreadable, definitions, |path| {
        projected_views.contains(path)
    })?;
    if projected_views.is_empty() {
        return Ok((files, unreadable));
    }
    let index = context.index();
    for path in projected_views {
        if let Some(stored) = files.get_mut(&path) {
            for entry in &mut stored.view.entries {
                let mut link = entry.anchor.link.clone();
                if index.resolve(&mut link).is_some() {
                    entry.anchor.link = link;
                }
            }
        }
    }
    Ok((files, unreadable))
}

impl Targets {
    /// Replace whole files together so every receiver sees the same additions, moves and removals.
    pub(in crate::sync) fn proposed(
        &self,
        mut changed: BTreeMap<&str, (Outline, Option<&ViewFile>)>,
        definitions: &TagDefinitions,
        report: &Report,
    ) -> io::Result<Self> {
        if changed.is_empty() {
            return Ok(self.clone());
        }
        if definitions.has_required_children() {
            for (outline, view) in changed.values_mut() {
                children::compose_document(
                    *view,
                    outline,
                    definitions,
                    &report.conflicting_tag_nodes,
                )?;
            }
        }
        let index = AnchorIndex::new(changed.iter().map(|(&path, (outline, _))| (path, outline)));
        let mut next = Self::from_entries(
            &index,
            changed.values().map(|(outline, _)| outline),
            changed
                .values()
                .filter_map(|(_, view)| *view)
                .flat_map(|view| &view.entries),
            definitions,
        );
        let targets = Arc::make_mut(&mut next.0);
        for (path, target) in self.0.iter() {
            if !changed.contains_key(outline::source_file(path).as_str()) {
                targets.insert(path.clone(), target.clone());
            }
        }
        Ok(next)
    }

    pub(in crate::sync) fn read(
        root: &Path,
        sources: &[(String, Option<String>)],
        definitions: &TagDefinitions,
    ) -> io::Result<Self> {
        Self::from_context(root, &mut Context::read(root, sources)?, definitions)
    }

    fn from_context(
        root: &Path,
        context: &mut Context,
        definitions: &TagDefinitions,
    ) -> io::Result<Self> {
        let (files, unreadable) = project_children(root, context, definitions, std::iter::empty())?;
        Ok(Self::from_files(
            root,
            context,
            &files,
            &unreadable,
            definitions,
        ))
    }

    pub(super) fn from_files(
        root: &Path,
        context: &Context,
        files: &files::Files,
        unreadable: &HashSet<PathBuf>,
        definitions: &TagDefinitions,
    ) -> Self {
        let entries = files
            .iter()
            .filter(|(file, _)| tags::is_tag_file(file) && !blocked(root, file, unreadable))
            .flat_map(|(_, stored)| &stored.view.entries);
        Self::from_entries(
            &context.index(),
            context.outlines.values(),
            entries,
            definitions,
        )
    }

    fn from_entries<'a, 'b>(
        index: &AnchorIndex<'_>,
        outlines: impl Iterator<Item = &'a Outline>,
        entries: impl Iterator<Item = &'b ViewEntry>,
        definitions: &TagDefinitions,
    ) -> Self {
        let mut assignments = BTreeMap::new();
        for entry in entries {
            let mut anchor = entry.anchor.link.clone();
            if index.resolve_exact(&mut anchor).is_some() {
                assignments
                    .entry(anchor.path)
                    .and_modify(|previous| *previous = None)
                    .or_insert(Some(entry));
            }
        }
        let mut targets = BTreeMap::new();
        for node in outlines.flat_map(|outline| &outline.nodes) {
            let assigned = assignments
                .get(&node.path)
                .copied()
                .flatten()
                .and_then(|entry| tags::assignment(definitions, Some(&node.type_tag), entry).ok())
                .map(|assignment| assignment.tags.into_iter().map(|(id, _)| id).collect())
                .unwrap_or_default();
            targets.insert(
                node.path.clone(),
                Target {
                    type_tag: node.type_tag.clone(),
                    assigned,
                },
            );
        }
        Self(Arc::new(targets))
    }

    pub(super) fn accepts(
        &self,
        path: &str,
        required: Option<&str>,
        definitions: &TagDefinitions,
    ) -> bool {
        self.0
            .get(path)
            .is_some_and(|target| target.accepts(required, definitions))
    }

    pub(super) fn choices(
        &self,
        definition: &PropertyDefinition,
        tags: &TagDefinitions,
    ) -> Vec<FieldValue> {
        let accepts = |path: &str| self.accepts(path, definition.value_type.target_tag(), tags);
        if let Some(fixed) = definition.choices.allowed() {
            return fixed
                .iter()
                .filter_map(|value| {
                    let FieldValue::Text(text) = value else {
                        return None;
                    };
                    Reference::path_in_text(text)
                        .filter(|path| accepts(path))
                        .map(|_| value.clone())
                })
                .collect();
        }
        self.0
            .keys()
            .filter(|path| accepts(path))
            .map(|path| FieldValue::Text(format!("@[{path}]")))
            .collect()
    }
}

/// Required project members can also be filled by node creation, before the first sync.
pub(in crate::sync) struct CreationChoices {
    pub(in crate::sync) targets: Targets,
    assignments: Vec<ViewEntry>,
    outlines: Arc<BTreeMap<String, Outline>>,
}

impl CreationChoices {
    pub(in crate::sync) fn capture_project_config(&self, text: &str) -> io::Result<String> {
        let index = AnchorIndex::new(
            self.outlines
                .iter()
                .map(|(path, outline)| (path.as_str(), outline)),
        );
        config_references::resolve_text(text, &index, false)
    }

    pub(in crate::sync) fn from_outlines<'a>(
        root: &Path,
        outlines: BTreeMap<String, Outline>,
        definitions: &TagDefinitions,
        projected: impl Iterator<Item = ProjectedTags<'a>>,
    ) -> io::Result<Self> {
        let mut context = Context {
            outlines: outlines.into(),
            source_hashes: BTreeMap::new(),
            incomplete_children: false,
            moved_parents: Default::default(),
        };
        let (files, unreadable) = project_children(root, &mut context, definitions, projected)?;
        let assignments: Vec<_> = files
            .into_iter()
            .filter(|(file, _)| !blocked(root, file, &unreadable))
            .flat_map(|(_, file)| file.view.entries)
            .collect();
        let targets = Targets::from_entries(
            &context.index(),
            context.outlines.values(),
            assignments.iter(),
            definitions,
        );
        Ok(Self {
            targets,
            assignments,
            outlines: context.outlines,
        })
    }

    pub(in crate::sync) fn capture(
        &self,
        entries: &mut [ViewEntry],
        created: &Outline,
        moved: &BTreeMap<String, String>,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        let file = &created
            .nodes
            .first()
            .ok_or_else(|| io::Error::other("Missing creation outline root"))?
            .label;
        let outlines = self
            .outlines
            .iter()
            .map(|(path, previous)| (path.as_str(), if path == file { created } else { previous }));
        let after = AnchorIndex::new(outlines.clone());
        let targets = OnceCell::new();
        let literals = definitions.fixed_string_fields();
        for entry in entries {
            let mut missing = None;
            entry.capture_references(Some(&literals), |original| {
                self.targets.0.get(original)?;
                let relocated = outline::remap_path(moved, original);
                let reference = after.reference(relocated.as_deref().unwrap_or(original));
                if reference.is_none() {
                    missing = Some(original.to_owned());
                }
                reference
            });
            if let Some(path) = missing {
                return Err(io::Error::other(format!(
                    "Creation would remove the selected reference @[{path}]"
                )));
            }
            for (key, value) in &entry.fields {
                let Some(definition) = definitions.property_definition(key) else {
                    continue;
                };
                let Some(kind) = definition
                    .kind()
                    .filter(|kind| kind.choice_kind() == ValueType::Reference)
                else {
                    continue;
                };
                if definition.choices.allowed().is_none()
                    && definition.value_type.target_tag().is_none()
                {
                    continue;
                }
                let targets = targets.get_or_init(|| {
                    Targets::from_entries(
                        &after,
                        outlines.clone().map(|(_, outline)| outline),
                        self.assignments.iter(),
                        definitions,
                    )
                });
                for item in kind
                    .list_items(value)
                    .unwrap_or_else(|| vec![value.clone()])
                {
                    if definition
                        .choices
                        .allowed()
                        .is_some_and(|fixed| !fixed.contains(&item))
                    {
                        return Err(io::Error::other(format!(
                            "Creation would leave {key} with a reference outside its fixed choices"
                        )));
                    }
                    targets.require_current(&item, &definition, definitions)?;
                }
            }
        }
        Ok(())
    }

    pub(in crate::sync) fn apply(
        &self,
        fields: &mut [DraftProperty],
        definitions: &TagDefinitions,
    ) -> Result<(), String> {
        for field in fields.iter_mut().filter(|field| {
            field.required && field.value_type.choice_kind() == ValueType::Reference
        }) {
            let definition = definitions
                .property_definition(&field.declaration)
                .ok_or_else(|| format!("unknown reference declaration {}", field.declaration))?;
            let choices = self.targets.choices(&definition, definitions);
            if choices.is_empty()
                && !requirements::calculated_input(definitions, &field.declaration)
            {
                return Err(format!(
                    "no eligible references for {} on {}",
                    field.declaration, field.owner
                ));
            }
            if field.default_value.as_ref().is_some_and(|value| {
                definition.parse(value).is_none()
                    || field
                        .value_type
                        .parse_allowed(value, Some(&choices))
                        .is_none()
            }) {
                field.default_value = None;
            }
            field.allowed_values = Some(choices);
            if field
                .suggestion
                .as_ref()
                .is_some_and(|text| field.parse_value(text).is_none())
            {
                field.suggestion = None;
            }
        }
        Ok(())
    }
}

/// Load the catalog on the first reference edit in this document snapshot. A failed read can be retried.
pub(crate) fn for_document(
    root: PathBuf,
    sources: Arc<[(String, Option<String>)]>,
    tags: TagDefinitions,
) -> ReferenceChoices {
    let catalog = OnceLock::new();
    ReferenceChoices::new(move |definition| {
        let targets = match catalog.get() {
            Some(targets) => targets,
            None => {
                let targets = Targets::read(&root, &sources, &tags)?;
                catalog.get_or_init(|| targets)
            }
        };
        Ok(targets.choices(definition, &tags))
    })
}

/// Recheck the target after sync and while holding the same project lock as the write.
pub(in crate::sync) fn validate(
    root: &Path,
    report: &Report,
    definition: &PropertyDefinition,
    draft: &str,
) -> io::Result<()> {
    if let Some(ValueType::Plugin(name)) = definition.kind() {
        report
            .values
            .parse(&name, draft)
            .map_err(io::Error::other)?;
        return Ok(());
    }
    let Some(kind) = definition
        .kind()
        .filter(|kind| kind.choice_kind() == ValueType::Reference)
    else {
        return Ok(());
    };
    if kind == ValueType::Reference {
        return validate_choice(root, report, definition, draft);
    }
    let items = definition
        .parse(draft)
        .and_then(|value| kind.list_items(&value))
        .ok_or_else(|| io::Error::other("expected a list of permitted node references"))?;
    if items.is_empty() {
        return Ok(());
    }
    let targets = Targets::read(root, &report.files, &report.tag_definitions)?;
    for item in &items {
        targets.require_current(item, definition, &report.tag_definitions)?;
    }
    Ok(())
}

pub(in crate::sync) fn validate_default(
    root: &Path,
    report: &Report,
    key: &str,
    definition: &PropertyDefinition,
) -> io::Result<()> {
    if definition.default.is_some() {
        report
            .tag_definitions
            .property_default(key, definition, |text| {
                validate(root, report, definition, text).map_err(|error| error.to_string())
            })
            .map_err(io::Error::other)?;
    }
    Ok(())
}

/// New restrictions may only offer references that are eligible in the current project.
pub(in crate::sync) fn validate_fixed_choices(
    root: &Path,
    report: &Report,
    key: &str,
    definition: &PropertyDefinition,
) -> io::Result<()> {
    validate_default(root, report, key, definition)?;
    if definition.kind().map(ValueType::choice_kind) != Some(ValueType::Reference) {
        return Ok(());
    }
    let Some(choices) = definition.choices.allowed() else {
        return Ok(());
    };
    let targets = Targets::read(root, &report.files, &report.tag_definitions)?;
    for item in choices {
        targets.require_current(item, definition, &report.tag_definitions)?;
    }
    Ok(())
}

pub(in crate::sync) fn validate_choice(
    root: &Path,
    report: &Report,
    definition: &PropertyDefinition,
    draft: &str,
) -> io::Result<()> {
    let Some(kind) = definition
        .kind()
        .map(ValueType::choice_kind)
        .filter(|k| *k == ValueType::Reference)
    else {
        return Ok(());
    };
    let value = kind
        .parse_allowed(draft, definition.choices.allowed())
        .ok_or_else(|| {
            io::Error::other(format!(
                "{draft}: expected a permitted node reference in the form @[node path]"
            ))
        })?;
    let targets = Targets::read(root, &report.files, &report.tag_definitions)?;
    targets.require_current(&value, definition, &report.tag_definitions)
}

impl Targets {
    fn require_current(
        &self,
        value: &FieldValue,
        definition: &PropertyDefinition,
        defs: &TagDefinitions,
    ) -> io::Result<()> {
        let FieldValue::Text(marker) = value else {
            return Err(io::Error::other("expected a node reference"));
        };
        if !Reference::path_in_text(marker)
            .is_some_and(|p| self.accepts(p, definition.value_type.target_tag(), defs))
        {
            return Err(io::Error::other(format!(
                "{marker}: reference target is unavailable or outside its declaration"
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use ardent_core::tags::DeclaredType;
    use std::error::Error;
    use std::time::SystemTime;

    use ardent_core::config::Config;
    use ardent_core::layout;
    use ardent_core::outline::Outline;
    use ardent_core::structure::{Stamp, Structure};
    use ardent_core::tags::TAG_VIEW;

    use super::*;

    #[test]
    fn picker_and_save_follow_current_tags_across_files() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let definitions = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  review: {color: '#123456'}\n  urgent: {color: '#123456', tags: [review]}\n",
        )?.tag_definitions;
        let mut report = Report {
            tag_definitions: definitions,
            ..Report::default()
        };
        for (file, applied) in [
            ("a.md", Some("review")),
            ("b.md", Some("urgent")),
            ("c.md", None),
        ] {
            let outline = Outline::build("demo", file, b"", &[]);
            let node = &outline.nodes[0];
            if let Some(tag) = applied {
                let view = format!(
                    "schema: 1\nentries:\n  - anchor: {{path: {file}, fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [{tag}]}}\n",
                    node.fingerprint,
                );
                layout::write_atomic(
                    root,
                    super::super::view_path(file, TAG_VIEW),
                    view.as_bytes(),
                )?;
            }
            let structure = Structure::new(
                Stamp {
                    size: 0,
                    mtime: SystemTime::UNIX_EPOCH,
                    hash: String::new(),
                    format: "demo".into(),
                    format_version: "1".into(),
                    format_hash: String::new(),
                },
                outline,
            );
            layout::write_atomic(
                root,
                layout::structure_path(file),
                structure.to_yaml()?.as_bytes(),
            )?;
            report.files.push((file.to_owned(), None));
        }
        let member = PropertyDefinition::new(
            DeclaredType::from(ValueType::Reference)
                .with_target_tag("review")
                .expect("reference type"),
            false,
        );
        let targets = Targets::read(root, &report.files, &report.tag_definitions)?;
        assert_eq!(
            targets.choices(&member, &report.tag_definitions),
            [
                FieldValue::Text("@[a.md]".into()),
                FieldValue::Text("@[b.md]".into())
            ]
        );
        let mut fixed = member.clone();
        let marker = |file: &str| FieldValue::Text(format!("@[{file}]"));
        fixed
            .choices
            .resolve(vec![marker("c.md"), marker("b.md"), marker("a.md")]);
        assert_eq!(
            targets.choices(&fixed, &report.tag_definitions),
            [marker("b.md"), marker("a.md")]
        );
        assert!(validate(root, &report, &fixed, "@[c.md]").is_err());
        fixed.choices.resolve(vec![marker("a.md")]);
        assert!(validate(root, &report, &fixed, "@[b.md]").is_err());
        validate(root, &report, &member, "@[b.md]")?;
        assert!(validate(root, &report, &member, "@[c.md]").is_err());
        let mut list = PropertyDefinition::new(
            DeclaredType::from(ValueType::ReferenceList)
                .with_target_tag("review")
                .expect("reference type"),
            false,
        );
        validate(root, &report, &list, r#"["@[b.md]","@[a.md]","@[b.md]"]"#)?;
        validate(root, &report, &list, "[]")?;
        assert!(validate(root, &report, &list, r#"["@[b.md]","@[c.md]"]"#).is_err());
        assert!(validate(root, &report, &list, "@[a.md]").is_err());
        list.required = true;
        assert!(validate(root, &report, &list, "[]").is_err());
        list.choices.resolve(vec![marker("a.md")]);
        validate_choice(root, &report, &list, "@[a.md]")?;
        assert!(validate_choice(root, &report, &list, "@[b.md]").is_err());
        assert!(validate(root, &report, &list, r#"["@[b.md]"]"#).is_err());
        layout::write_atomic(
            root,
            super::super::view_path("b.md", TAG_VIEW),
            b"schema: 1\nentries: []\n",
        )?;
        list.choices.resolve(vec![marker("b.md"), marker("a.md")]);
        let error = validate_fixed_choices(root, &report, "review.peers", &list)
            .expect_err("a surviving option lost its target tag");
        assert!(error.to_string().contains("@[b.md]"));
        assert!(validate(root, &report, &member, "@[b.md]").is_err());
        Ok(())
    }

    #[test]
    fn typed_reference_needs_one_complete_marker() {
        let reference = r"@[notes.md#Review\[2\]]";
        assert_eq!(
            ValueType::Reference.parse(reference),
            Some(FieldValue::Text(reference.into()))
        );
        for invalid in ["notes.md", "@[]", "@[a.md] and @[b.md]", r"@[a.md\]"] {
            assert!(ValueType::Reference.parse(invalid).is_none());
        }
    }
}
