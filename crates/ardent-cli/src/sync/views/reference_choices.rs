//! Resolve typed node references using the current project outlines and tag assignments.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::actions::DraftProperty;
use ardent_core::outline::Outline;
use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::{FieldValue, Reference};

pub(in crate::sync) mod declaration;

use super::{Context, blocked, children, files, tags};
use crate::sync::{CacheNames, Report, config_references};

struct Target {
    type_tag: String,
    assigned: Vec<String>,
}

struct Targets(BTreeMap<String, Target>);

/// A node's own reference properties can need format tags that do not appear in project config.
pub(in crate::sync) fn needs_catalog(root: &Path) -> io::Result<bool> {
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
            entry.properties.values().any(|member| {
                let definition = member.property_definition();
                definition.kind() == Some(ValueType::Tag) || definition.target_tag.is_some()
            })
        }))
}

pub(in crate::sync) fn capture_config_references(
    root: &Path,
    report: &Report,
    text: &str,
) -> io::Result<String> {
    let mut context = Context::read(root, &report.files)?;
    project_children(root, &mut context, &report.tag_definitions)?;
    config_references::resolve_text(text, &context.index(), false)
}

fn project_children(
    root: &Path,
    context: &mut Context,
    definitions: &TagDefinitions,
) -> io::Result<(files::Files, HashSet<PathBuf>)> {
    let (files, mut unreadable) = files::discover_matching(
        root,
        CacheNames::default(),
        &mut Vec::new(),
        tags::is_tag_file,
    )?;
    unreadable.extend(files::pending_endpoints(root)?);
    children::project(root, context, &files, &unreadable, definitions, false)?;
    Ok((files, unreadable))
}

impl Targets {
    fn read(
        root: &Path,
        sources: &[(String, Option<String>)],
        definitions: &TagDefinitions,
    ) -> io::Result<Self> {
        Self::from_context(root, Context::read(root, sources)?, definitions)
    }

    fn from_context(
        root: &Path,
        mut context: Context,
        definitions: &TagDefinitions,
    ) -> io::Result<Self> {
        let (files, unreadable) = project_children(root, &mut context, definitions)?;
        Ok(Self::from_files(
            root,
            &context,
            &files,
            &unreadable,
            definitions,
        ))
    }

    fn from_files(
        root: &Path,
        context: &Context,
        files: &files::Files,
        unreadable: &HashSet<PathBuf>,
        definitions: &TagDefinitions,
    ) -> Self {
        let index = context.index();
        let mut assignments = BTreeMap::new();
        for (file, stored) in files {
            if blocked(root, file, unreadable) {
                continue;
            }
            for entry in &stored.view.entries {
                let mut anchor = entry.anchor.link.clone();
                if index.resolve_exact(&mut anchor).is_some() {
                    assignments
                        .entry(anchor.path)
                        .and_modify(|previous| *previous = None)
                        .or_insert(Some(entry));
                }
            }
        }
        let mut targets = BTreeMap::new();
        for node in context.outlines.values().flat_map(|outline| &outline.nodes) {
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
        Self(targets)
    }

    fn accepts(&self, path: &str, required: Option<&str>, definitions: &TagDefinitions) -> bool {
        self.0.get(path).is_some_and(|target| {
            required
                .is_none_or(|tag| definitions.matches_tag(&target.type_tag, &target.assigned, tag))
        })
    }

    fn choices(&self, definition: &PropertyDefinition, tags: &TagDefinitions) -> Vec<FieldValue> {
        let accepts = |path: &str| self.accepts(path, definition.target_tag.as_deref(), tags);
        if let Some(fixed) = &definition.allowed_values {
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
pub(in crate::sync) struct CreationChoices(Targets);

impl CreationChoices {
    pub(in crate::sync) fn from_outlines(
        root: &Path,
        outlines: BTreeMap<String, Outline>,
        definitions: &TagDefinitions,
    ) -> io::Result<Self> {
        let context = Context {
            outlines: outlines.into(),
            source_hashes: BTreeMap::new(),
            incomplete_children: false,
            moved_parents: Default::default(),
        };
        Targets::from_context(root, context, definitions).map(Self)
    }

    pub(in crate::sync) fn apply(
        &self,
        fields: &mut [DraftProperty],
        definitions: &TagDefinitions,
    ) -> Result<(), String> {
        for field in fields
            .iter_mut()
            .filter(|field| field.required && field.value_type == ValueType::Reference)
        {
            let definition = definitions
                .property_definition(&field.declaration)
                .ok_or_else(|| format!("unknown reference declaration {}", field.declaration))?;
            let choices = self.0.choices(&definition, definitions);
            if choices.is_empty() {
                return Err(format!(
                    "no eligible references for {} on {}",
                    field.declaration, field.owner
                ));
            }
            if field.default_value.as_ref().is_some_and(|value| {
                field
                    .value_type
                    .parse_allowed(value, Some(&choices))
                    .is_none()
            }) {
                field.default_value = None;
            }
            field.allowed_values = Some(choices);
        }
        Ok(())
    }
}

/// Current eligible targets for the editor. The inspector retains the authored declaration and its order.
pub(crate) fn for_document(
    root: &Path,
    sources: &[(String, Option<String>)],
    tags: &TagDefinitions,
    properties: &BTreeMap<String, PropertyDefinition>,
) -> io::Result<BTreeMap<String, Vec<FieldValue>>> {
    let references: BTreeMap<_, _> = tags
        .reference_properties()
        .chain(
            properties
                .iter()
                .filter(|(_, definition)| definition.kind() == Some(ValueType::Reference))
                .map(|(key, definition)| (key.clone(), definition.clone())),
        )
        .collect();
    if references.is_empty() {
        return Ok(BTreeMap::new());
    }
    let targets = Targets::read(root, sources, tags)?;
    Ok(references
        .into_iter()
        .map(|(key, definition)| (key, targets.choices(&definition, tags)))
        .collect())
}

/// Recheck the target after sync and while holding the same project lock as the write.
pub(in crate::sync) fn validate(
    root: &Path,
    report: &Report,
    definition: &PropertyDefinition,
    draft: &str,
) -> io::Result<()> {
    if definition.kind() != Some(ValueType::Reference) {
        return Ok(());
    }
    let path = Reference::path_in_text(draft)
        .ok_or_else(|| io::Error::other("expected a node reference in the form @[node path]"))?;
    let targets = Targets::read(root, &report.files, &report.tag_definitions)?;
    if definition.parse(draft).is_none()
        || !targets.accepts(
            path,
            definition.target_tag.as_deref(),
            &report.tag_definitions,
        )
    {
        return Err(io::Error::other(format!(
            "{draft}: reference target is unavailable or outside its declaration"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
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
        let mut member = PropertyDefinition::new("Reference", false);
        member.target_tag = Some("review".into());
        let mut shown = BTreeMap::from([("check.owner".to_owned(), member.clone())]);
        let choices = for_document(root, &report.files, &report.tag_definitions, &shown)?;
        assert_eq!(
            choices["check.owner"],
            [
                FieldValue::Text("@[a.md]".into()),
                FieldValue::Text("@[b.md]".into()),
            ]
        );
        assert_eq!(shown["check.owner"], member);
        let mut fixed = member.clone();
        let marker = |file: &str| FieldValue::Text(format!("@[{file}]"));
        fixed.allowed_values = Some(vec![marker("c.md"), marker("b.md"), marker("a.md")]);
        shown.insert("check.owner".into(), fixed.clone());
        let choices = for_document(root, &report.files, &report.tag_definitions, &shown)?;
        assert_eq!(choices["check.owner"], [marker("b.md"), marker("a.md")]);
        assert_eq!(shown["check.owner"], fixed);
        assert!(validate(root, &report, &fixed, "@[c.md]").is_err());
        fixed.allowed_values = Some(vec![marker("a.md")]);
        assert!(validate(root, &report, &fixed, "@[b.md]").is_err());
        validate(root, &report, &member, "@[b.md]")?;
        assert!(validate(root, &report, &member, "@[c.md]").is_err());
        layout::write_atomic(
            root,
            super::super::view_path("b.md", TAG_VIEW),
            b"schema: 1\nentries: []\n",
        )?;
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
