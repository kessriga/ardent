//! Save a project property declaration while the project edit lock is held.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::config::{self, Config};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::TagDefinitions;
use ardent_core::{layout, yaml};
use tempfile::NamedTempFile;
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, Mapping, YamlFile, YamlValue};

mod child_default;
pub(in crate::sync) mod choice_yaml;
mod declaration;
mod member_order;
pub(in crate::sync) mod rename_yaml;
pub(in crate::sync) mod tag_yaml;

use super::{Report, config_references, source, views};
use crate::staging::Stage;
use crate::update;

pub(super) fn commit(
    root: &Path,
    target: &EditTarget,
    value: &str,
    active: &dyn Fn() -> bool,
    report: &Report,
) -> io::Result<()> {
    let path = root.join(config::FILE_NAME);
    let original = read_config(&path)?;
    if report
        .config_reference_source
        .as_ref()
        .is_some_and(|snapshot| snapshot != &original)
    {
        return Err(stale());
    }
    if let EditKind::AddProperty { member, .. } = &target.kind {
        views::reference_choices::validate_fixed_choices(
            root,
            report,
            &target.field,
            &member.property_definition(),
        )?;
    }
    let (edited, mut candidate) =
        edit_with(&original, target, value, &report.tag_definitions, |text| {
            super::settings::project(root, text, super::settings::Read::Browse)
        })?;
    crate::browse::validate_requirements(&candidate.tag_definitions, report)
        .map_err(io::Error::other)?;
    if target.kind.restoring()
        && let EditKind::TagField { owner, .. } = target.kind.writer()
        && let Some(definition) = candidate.tag_definitions.property_definition(&target.field)
        && candidate
            .tag_definitions
            .custom_formula(&definition)
            .is_some()
    {
        let results = crate::browse::tag_results(&candidate.tag_definitions, report);
        results
            .get(owner)
            .and_then(|fields| fields.get(&target.field))
            .ok_or_else(stale)?
            .as_ref()
            .map_err(|error| io::Error::other(format!("{}: {error}", target.field)))?;
    }
    if !target.kind.restoring()
        && target.kind.unset_declaration().is_none()
        && (matches!(target.kind.writer(), EditKind::TagField { .. })
            || matches!(target.kind.writer(), EditKind::ChildDefault { .. }) && !value.is_empty())
    {
        let definition = candidate
            .tag_definitions
            .property_definition(&target.field)
            .ok_or_else(stale)?;
        views::reference_choices::validate(root, report, &definition, value)?;
    }
    let integer_setting = matches!(
        target.kind.writer(),
        EditKind::Declaration {
            field: field @ DeclarationField::ValueTypeSetting { .. },
            ..
        } if !field.is_reference_target()
    );
    let catalog = if edited != original && !integer_setting {
        views::reference_choices::declaration::validate(
            root,
            report,
            &candidate.tag_definitions,
            target,
        )?
    } else {
        None
    };
    let edited = capture_new_references(root, report, edited, &mut candidate, catalog)?;
    if matches!(
        target.kind.writer(),
        EditKind::Declaration {
            field: DeclarationField::TagRequires,
            ..
        } | EditKind::AppendDeclaredTag { .. }
    ) && edited != original
    {
        return views::requirements::publish(
            root,
            report,
            &candidate.tag_definitions,
            target,
            (&original, &edited, value),
            active,
        );
    }
    publish(root, &original, &edited, || {
        if !active() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "The edit closed.",
            ));
        }
        if integer_setting && edited != original {
            views::reference_choices::declaration::validate(
                root,
                report,
                &candidate.tag_definitions,
                target,
            )?;
        }
        Ok(())
    })
}

fn capture_new_references(
    root: &Path,
    report: &Report,
    text: String,
    config: &mut Config,
    catalog: Option<views::reference_choices::declaration::Catalog>,
) -> io::Result<String> {
    if !config_references::has_references(config) {
        return Ok(text);
    }
    let paths = config_references::yaml::paths(&text)?;
    let recorded = config.refs.len();
    let retained: Vec<_> = std::mem::take(&mut config.refs)
        .into_iter()
        .filter(|r| paths.contains(&r.path))
        .collect();
    if paths.len() > retained.len() {
        return match catalog {
            Some(catalog) => catalog.capture(&text),
            None => views::reference_choices::capture_config_references(root, report, &text),
        };
    }
    if retained.len() == recorded {
        return Ok(text);
    }
    config_references::yaml::rewrite(&text, &BTreeMap::new(), &retained)
}

pub(super) fn publish(
    root: &Path,
    original: &str,
    edited: &str,
    before_write: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let path = root.join(config::FILE_NAME);
    let stage = Stage::new(&layout::create_dir(root, "cache/tmp")?)?;
    layout::write_atomic_checked(
        root,
        config::FILE_NAME,
        edited.as_bytes(),
        |_| {
            let candidate = NamedTempFile::new_in(stage.path())?;
            update::prepare_access(candidate.path(), &path).map_err(io::Error::other)?;
            Ok(candidate)
        },
        || {
            before_write()?;
            if read_config(&path)? != original {
                return Err(stale());
            }
            Ok(())
        },
    )
}

pub(super) fn read_config(path: &Path) -> io::Result<String> {
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other(
            "expected a regular project configuration file",
        ));
    }
    io::read_to_string(source::open_regular(path)?)
}

fn stale() -> io::Error {
    io::Error::other("The property definition changed. Reopen it to edit its current value.")
}

#[cfg(test)]
pub(in crate::sync) fn edit(
    original: &str,
    target: &EditTarget,
    value: &str,
    resolved: &TagDefinitions,
) -> io::Result<String> {
    edit_with(original, target, value, resolved, Config::browse_settings).map(|(text, _)| text)
}

fn edit_with(
    original: &str,
    target: &EditTarget,
    value: &str,
    resolved: &TagDefinitions,
    parse: impl Fn(&str) -> Result<Config, config::ConfigError>,
) -> io::Result<(String, Config)> {
    let mut expected = parse(original).map_err(io::Error::other)?;
    let file = original.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    crate::config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    expected.tag_definitions.use_format_metadata(resolved);
    match target.kind.writer() {
        EditKind::AppendDeclaredTag { owner, original } => {
            let definitions = &mut expected.tag_definitions;
            let section = definitions.declared_tags_section(owner).ok_or_else(stale)?;
            if section != target.entry
                || definitions
                    .inspect_tag(owner)
                    .is_none_or(|tag| tag.tags != *original)
            {
                return Err(stale());
            }
            definitions
                .append_declared_tag(owner, value)
                .map_err(io::Error::other)?;
            declaration::append_tag(&doc, section, owner, value)?;
            definitions
                .resolve_with_metadata(resolved)
                .map_err(io::Error::other)?;
        }
        EditKind::AddProperty {
            owner: PropertyOwner::Tag(owner),
            member,
        } => {
            let name = &target.field;
            let section = expected
                .tag_definitions
                .add_property(owner, name, member.clone())
                .map_err(io::Error::other)?;
            let (mapping, _) = mapping_at(&doc, section, [owner.as_str(), "properties"])?;
            let fields = BTreeMap::from([(name, member)]);
            let serialized = yaml::to_string(&fields)?;
            let field_file = serialized.parse::<YamlFile>().map_err(io::Error::other)?;
            let field = field_file
                .document()
                .ok_or_else(stale)?
                .get_resolved(name)
                .map_err(io::Error::other)?
                .ok_or_else(stale)?;
            mapping.set(name.as_str(), field);
            if let Some(value) = member.initial_list_value() {
                let key = format!("{owner}.{name}");
                let section = expected
                    .tag_definitions
                    .tag_field_section(owner)
                    .ok_or_else(stale)?;
                expected
                    .tag_definitions
                    .set_typed_tag_field(owner, &key, value.clone())
                    .map_err(io::Error::other)?;
                let (fields, resolved) = mapping_at(&doc, section, [owner.as_str(), "fields"])?;
                child_default::set_value(&doc, &fields, &resolved, &key, Some(value))?;
            }
        }
        EditKind::Declaration { .. } => {
            declaration::edit(&mut expected, &doc, target, value)?;
        }
        EditKind::TagField {
            owner,
            declaration,
            local,
        } => {
            let key = target.field.as_str();
            let defs = &mut expected.tag_definitions;
            let section = defs.tag_field_section(owner).ok_or_else(stale)?;
            if target.entry != section
                || target.row_name != key
                || defs.tag_field_kind(owner, key) != Some(*declaration)
                || defs.local_tag_field_value(owner, key) != local.as_ref()
                || defs.tag_property_value(owner, key).unwrap_or_default() != target.original
            {
                return Err(stale());
            }
            let was_empty = defs
                .owned_empty_tag_fields(owner)
                .is_some_and(|keys| keys.contains(key));
            let clearing = target.kind.unset_declaration();
            let typed = if let EditKind::RestoreValue { formula, .. } = &target.kind {
                let definition = defs.property_definition(key).ok_or_else(stale)?;
                if defs.formula(&definition) != formula.as_deref() || !value.is_empty() {
                    return Err(stale());
                }
                defs.restore_tag_field(owner, key)
                    .map_err(io::Error::other)?;
                None
            } else if let Some(declaration) = clearing {
                if declaration != key {
                    return Err(stale());
                }
                defs.unset_tag_field(owner, key).map_err(io::Error::other)?;
                None
            } else {
                defs.set_tag_field(owner, key, value)
                    .map_err(io::Error::other)?
            };
            let keys = defs.owned_empty_tag_fields(owner).ok_or_else(stale)?;
            if was_empty != keys.contains(key) {
                let (mapping, _) = mapping_at(&doc, section, [owner.as_str()])?;
                if keys.is_empty() {
                    mapping.remove("owned-empty");
                } else {
                    mapping.set(
                        "owned-empty",
                        YamlValue::Sequence(keys.iter().cloned().map(YamlValue::from).collect()),
                    );
                }
            }
            if typed.is_some() || local.is_some() || key == "system.property.formula" {
                let (mapping, resolved) = mapping_at(&doc, section, [owner.as_str(), "fields"])?;
                if key == "system.property.formula"
                    && resolved
                        .as_mapping()
                        .is_some_and(|fields| fields.contains_key("system.property.inherit-value"))
                {
                    child_default::set_value(
                        &doc,
                        &mapping,
                        &resolved,
                        "system.property.inherit-value",
                        None,
                    )?;
                }
                child_default::set_value(&doc, &mapping, &resolved, key, typed)?;
            }
        }
        EditKind::ChildDefault { .. } => {
            child_default::edit(&mut expected.tag_definitions, &doc, target, value)?
        }
        _ => return Err(stale()),
    }
    if matches!(
        target.kind.writer(),
        EditKind::Declaration {
            field: DeclarationField::ValueTypeSetting { .. },
            ..
        }
    ) && (original.contains(['&', '*']) || original.contains("<<"))
    {
        member_order::restore(&doc, &member_order::read(original)?)?;
    }
    if let EditKind::Declaration { field, .. } = target.kind.writer() {
        let owner = if field.is_property() {
            target.field.rsplit_once('.').ok_or_else(stale)?.0
        } else {
            &target.field
        };
        if matches!(target.entry.as_str(), "tag-definitions" | "tag-extensions") {
            declaration::migrate_requirements(
                &doc,
                &target.entry,
                owner,
                &expected.tag_definitions,
            )?;
        }
    }
    let rendered = file.to_string();
    let mut candidate = parse(&rendered).map_err(io::Error::other)?;
    if matches!(target.kind.writer(), EditKind::TagField { .. })
        && target.field == "system.property.type"
    {
        candidate
            .tag_definitions
            .resolve_with_metadata(resolved)
            .map_err(io::Error::other)?;
    } else {
        candidate.tag_definitions.use_format_metadata(resolved);
    }
    if candidate != expected {
        return Err(io::Error::other(
            "Editing this YAML definition would change other settings.",
        ));
    }
    Ok((rendered, candidate))
}

pub(in crate::sync) fn mapping_at<'a>(
    doc: &Document,
    section: &str,
    path: impl IntoIterator<Item = &'a str>,
) -> io::Result<(Mapping, YamlValue)> {
    let mut mapping = doc.as_mapping().ok_or_else(stale)?;
    // A top-level merge can supply the entire section.
    if !mapping.contains_key(section) {
        let inherited = mapping
            .merged(&doc.build_anchor_registry())
            .map_err(io::Error::other)?
            .get(section);
        if let Some(inherited) = inherited {
            mapping.set(section, inherited);
        } else {
            mapping.set(section, Mapping::new());
        }
    }
    let mut resolved = doc
        .get_resolved(section)
        .map_err(io::Error::other)?
        .ok_or_else(stale)?;
    mapping = local_mapping(doc, &mapping, section, &resolved)?;
    for key in path {
        resolved = resolved
            .as_mapping_mut()
            .and_then(|fields| fields.remove(key))
            .unwrap_or_else(YamlValue::mapping);
        mapping = local_mapping(doc, &mapping, key, &resolved)?;
    }
    Ok((mapping, resolved))
}

fn local_mapping(
    doc: &Document,
    parent: &Mapping,
    key: &str,
    original: &YamlValue,
) -> io::Result<Mapping> {
    crate::config_edit::detach_aliases(doc, parent, key, || Ok(original.clone()))
        .map_err(io::Error::other)?;
    if parent.get_mapping(key).is_none() {
        // Writing an explicit value overrides an inherited mapping on this node alone.
        parent.set(key, original);
    }
    parent.get_mapping(key).ok_or_else(stale)
}
