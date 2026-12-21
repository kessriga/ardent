//! Check a project declaration against values already using it before publishing the edit.
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::{FieldValue, Reference};

use super::{Context, Targets, files, tags};
use crate::sync::{CacheNames, Report, actions, config_references, views::children};

pub(in crate::sync) struct Catalog {
    context: Context,
    targets: Targets,
}

impl Catalog {
    fn read(
        root: &Path,
        report: &Report,
        files: &files::Files,
        unreadable: &HashSet<PathBuf>,
    ) -> io::Result<Self> {
        let mut context = Context::read(root, &report.files)?;
        children::project(
            root,
            &mut context,
            files,
            unreadable,
            &report.tag_definitions,
            false,
        )?;
        let targets =
            Targets::from_files(root, &context, files, unreadable, &report.tag_definitions);
        Ok(Self { context, targets })
    }

    pub(in crate::sync) fn capture(&self, text: &str) -> io::Result<String> {
        config_references::resolve_text(text, &self.context.index(), false)
    }
}

pub(in crate::sync) fn validate(
    root: &Path,
    report: &Report,
    definitions: &TagDefinitions,
    target: &EditTarget,
) -> io::Result<Option<Catalog>> {
    use DeclarationField::*;
    let EditKind::Declaration { field, .. } = *target.kind.writer() else {
        return Ok(None);
    };
    if field == TagRequires {
        for key in &definitions.local_requirements(&target.field) {
            let def = definitions
                .property_for(&target.field, &[], key)
                .ok_or_else(|| io::Error::other(format!("unknown property {key}")))?;
            if let Some(ValueType::Plugin(id)) = def.kind() {
                for (owner, value) in definitions.configured_property_values(key) {
                    if definitions.matches_tag(owner, &[], &target.field)
                        && let FieldValue::Text(text) = value
                    {
                        report
                            .values
                            .parse(id.as_str(), &text)
                            .map_err(|e| io::Error::other(format!("{owner}: {key}: {e}")))?;
                    }
                }
            }
        }
        return Ok(None);
    }
    if !field.affects_default() {
        return Ok(None);
    }
    let key = target.field.as_str();
    let (_, member) = definitions
        .project_property_source(key)
        .ok_or_else(|| io::Error::other(format!("unknown property {key}")))?;
    let property = member.property_definition();
    super::validate_default(root, report, key, &property)?;
    if field == PropertyDefault {
        return Ok(None);
    }
    if field.is_reference_target() && property.value_type.target_tag().is_none() {
        return Ok(None);
    }
    let mut errors = Vec::new();
    let (files, unreadable) =
        files::discover_matching(root, CacheNames::default(), &mut errors, tags::is_tag_file)?;
    if !unreadable.is_empty() {
        return Err(io::Error::other(errors.join("\n")));
    }
    if files::pending_endpoints(root)?
        .iter()
        .any(|path| tags::is_tag_file(path))
    {
        return Err(io::Error::other(
            "A view move is pending. Sync before changing property restrictions.",
        ));
    }

    let kind = property
        .kind()
        .ok_or_else(|| io::Error::other(format!("{key}: unknown value type")))?;
    let catalog = (kind.choice_kind() == ValueType::Reference)
        .then(|| Catalog::read(root, report, &files, &unreadable))
        .transpose()?;
    let targets = catalog.as_ref().map(|catalog| &catalog.targets);
    if let Some(targets) = targets {
        targets.validate_choices(key, &property, report)?;
    }

    let assignments = files
        .values()
        .flat_map(|file| &file.view.entries)
        .filter_map(|entry| Some((entry.anchor.link.path.as_str(), entry.fields.get(key)?)));
    let validate_value = |owner: &str, value: &FieldValue| -> io::Result<()> {
        if kind
            .display(value)
            .and_then(|text| property.parse(&text))
            .is_none()
        {
            return Err(io::Error::other(format!(
                "{owner}: the saved value of {key} is outside the edited declaration"
            )));
        }
        if let (ValueType::Plugin(id), FieldValue::Text(text)) = (kind, value) {
            report
                .values
                .parse(id.as_str(), text)
                .map_err(|error| io::Error::other(format!("{owner}: {key}: {error}")))?;
        }
        if let Some(targets) = targets {
            targets.validate_saved_value(owner, value, &property, report)?;
        }
        Ok(())
    };
    for (owner, value) in assignments {
        validate_value(owner, value)?;
    }
    for (owner, value) in definitions.configured_property_values(key) {
        validate_value(owner, &value)?;
    }
    Ok(catalog)
}

impl Targets {
    fn validate_choices(
        &self,
        owner: &str,
        property: &PropertyDefinition,
        report: &Report,
    ) -> io::Result<()> {
        if let Some(default) = &property.default {
            self.validate_saved_value(owner, &default.clone().into(), property, report)?;
        }
        for value in property.choices.allowed().into_iter().flatten() {
            self.validate_reference(owner, value, property, report)?;
        }
        Ok(())
    }

    fn validate_saved_value(
        &self,
        owner: &str,
        value: &FieldValue,
        property: &PropertyDefinition,
        report: &Report,
    ) -> io::Result<()> {
        if property.kind() == Some(ValueType::ReferenceList) {
            let items = ValueType::ReferenceList.list_items(value).ok_or_else(|| {
                io::Error::other(format!("{owner}: expected a list of node references"))
            })?;
            for item in &items {
                self.validate_reference(owner, item, property, report)?;
            }
            return Ok(());
        }
        self.validate_reference(owner, value, property, report)
    }

    fn validate_reference(
        &self,
        owner: &str,
        value: &FieldValue,
        property: &PropertyDefinition,
        report: &Report,
    ) -> io::Result<()> {
        let path = match value {
            FieldValue::Text(marker) => Reference::path_in_text(marker),
            _ => None,
        }
        .ok_or_else(|| io::Error::other(format!("{owner}: expected a node reference")))?;
        if !self.0.contains_key(path) {
            let file = actions::source_file(path);
            if property.value_type.target_tag().is_some()
                && let Ok(i) = report.files.binary_search_by(|(name, _)| name.cmp(&file))
                && let Some(error) = &report.files[i].1
            {
                return Err(io::Error::other(format!(
                    "{owner}: cannot verify {path}: {error}"
                )));
            }
            return Ok(());
        }
        if self.accepts(
            path,
            property.value_type.target_tag(),
            &report.tag_definitions,
        ) {
            return Ok(());
        }
        Err(io::Error::other(format!(
            "{owner}: reference target {path:?} is unavailable or outside its declaration"
        )))
    }
}

/// Validate all fixed choices and the selected node-local reference against the same target catalog.
pub(in crate::sync) fn validate_member_references(
    root: &Path,
    report: &Report,
    updated: &PropertyDefinition,
    selected: Option<&FieldValue>,
) -> io::Result<()> {
    let definitions = &report.tag_definitions;
    let targets = Targets::read(root, &report.files, definitions)?;
    targets.validate_choices("allowed-values", updated, report)?;
    if let Some(selected) = selected {
        targets.validate_saved_value("saved value", selected, updated, report)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::{ReferenceTargets, Target};
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::tags::DeclaredType;

    #[test]
    fn a_target_tag_edit_checks_each_saved_list_item_but_keeps_an_existing_orphan()
    -> Result<(), Box<dyn std::error::Error>> {
        let report = Report {
            tag_definitions: Config::from_yaml(
                "schema: 1\ntag-definitions: {review: {color: '#123456'}}",
            )?
            .tag_definitions,
            ..Default::default()
        };
        let targets = Targets(
            ReferenceTargets::from([
                (
                    "a.md".into(),
                    Target {
                        type_tag: "system.node".into(),
                        assigned: vec!["review".into()],
                    },
                ),
                (
                    "b.md".into(),
                    Target {
                        type_tag: "system.node".into(),
                        assigned: vec![],
                    },
                ),
            ])
            .into(),
        );
        let mut list = PropertyDefinition::new(
            DeclaredType::from(ValueType::ReferenceList)
                .with_target_tag("review")
                .expect("reference type"),
            false,
        );
        let saved =
            |paths: &[&str]| FieldValue::Texts(paths.iter().map(|p| format!("@[{p}]")).collect());
        targets.validate_saved_value(
            "owner",
            &saved(&["a.md", "missing.md", "a.md"]),
            &list,
            &report,
        )?;
        let why = targets
            .validate_saved_value("owner", &saved(&["a.md", "b.md"]), &list, &report)
            .expect_err("b.md lacks the required tag");
        assert!(why.to_string().contains("b.md"));
        list.choices
            .resolve(vec![FieldValue::Text("@[a.md]".into())]);
        targets.validate_choices("choices", &list, &report)?;
        list.choices
            .resolve(vec![FieldValue::Text("@[b.md]".into())]);
        assert!(targets.validate_choices("choices", &list, &report).is_err());
        Ok(())
    }
}
