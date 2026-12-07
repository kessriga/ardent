//! Check a project declaration against values already using it before publishing the edit.
use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{PropertyDefinition, TagDefinitions, ValueType};
use ardent_core::view::{FieldValue, Reference};

use super::{Context, Targets, files, tags};
use crate::sync::{CacheNames, Report, config_references, views::children};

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
    let EditKind::Declaration { field, .. } = target.kind else {
        return Ok(None);
    };
    if !matches!(
        field,
        PropertyRequired | PropertyAllowedValues | PropertyTargetTag
    ) {
        return Ok(None);
    }
    let key = target.field.as_str();
    let (_, member) = definitions
        .project_property_source(key)
        .ok_or_else(|| io::Error::other(format!("unknown property {key}")))?;
    let property = member.property_definition();
    if field == PropertyRequired && !property.required
        || field == PropertyAllowedValues && property.allowed_values.is_none()
        || field == PropertyTargetTag && property.target_tag.is_none()
    {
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
    let catalog = (kind == ValueType::Reference && field != PropertyRequired)
        .then(|| Catalog::read(root, report, &files, &unreadable))
        .transpose()?;
    let targets = catalog.as_ref().map(|catalog| &catalog.targets);
    if let Some(targets) = targets {
        let previous = report
            .tag_definitions
            .project_property_source(key)
            .map(|(_, member)| member.property_definition());
        targets.validate_choices(key, previous.as_ref(), &property, definitions)?;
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
        if let Some(targets) = targets {
            targets.validate_reference(owner, value, &property, definitions, true)?;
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
        previous: Option<&PropertyDefinition>,
        property: &PropertyDefinition,
        definitions: &TagDefinitions,
    ) -> io::Result<()> {
        let previous: BTreeSet<_> = previous
            .and_then(|definition| definition.allowed_values.as_ref())
            .into_iter()
            .flatten()
            .filter_map(|value| match value {
                FieldValue::Text(marker) => Some(marker.as_str()),
                _ => None,
            })
            .collect();
        for value in property.allowed_values.iter().flatten() {
            let existing =
                matches!(value, FieldValue::Text(marker) if previous.contains(marker.as_str()));
            self.validate_reference(owner, value, property, definitions, existing)?;
        }
        Ok(())
    }

    fn validate_reference(
        &self,
        owner: &str,
        value: &FieldValue,
        property: &PropertyDefinition,
        definitions: &TagDefinitions,
        existing: bool,
    ) -> io::Result<()> {
        let path = match value {
            FieldValue::Text(marker) => Reference::path_in_text(marker),
            _ => None,
        }
        .ok_or_else(|| io::Error::other(format!("{owner}: expected a node reference")))?;
        if self.accepts(path, property.target_tag.as_deref(), definitions)
            || existing && !self.0.contains_key(path)
        {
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
    previous: &PropertyDefinition,
    updated: &PropertyDefinition,
    selected: Option<&FieldValue>,
) -> io::Result<()> {
    let definitions = &report.tag_definitions;
    let targets = Targets::read(root, &report.files, definitions)?;
    targets.validate_choices("allowed-values", Some(previous), updated, definitions)?;
    if let Some(selected) = selected {
        targets.validate_reference("saved value", selected, updated, definitions, true)?;
    }
    Ok(())
}
