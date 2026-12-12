//! Save a project property declaration while the project edit lock is held.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::config::{self, Config};
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::TagDefinitions;
use ardent_core::view::FieldValue;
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
            &member.property_definition(),
        )?;
    }
    let (edited, mut candidate) =
        edit_with(&original, target, value, &report.tag_definitions, |text| {
            super::settings::project(root, text, super::settings::Read::Browse)
        })?;
    if !value.is_empty()
        && target.kind.unset_declaration().is_none()
        && matches!(
            target.kind.writer(),
            EditKind::TagField { .. } | EditKind::ChildDefault { .. }
        )
        && let Some(definition) = candidate.tag_definitions.property_definition(&target.field)
    {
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
    target
        .kind
        .validate_reset(
            &target.field,
            expected
                .tag_definitions
                .property_definition(&target.field)
                .as_ref(),
            value,
        )
        .map_err(io::Error::other)?;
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
        EditKind::Declaration { field, local } => {
            declaration::edit(&mut expected, &doc, target, *field, local.as_deref(), value)?;
        }
        EditKind::TagField { owner, local } => {
            let key = target.field.as_str();
            let defs = &mut expected.tag_definitions;
            let section = defs.tag_field_section(owner).ok_or_else(stale)?;
            if target.entry != section
                || target.row_name != key
                || defs.local_tag_field(owner, key).as_ref() != local.as_ref()
                || defs.tag_property_value(owner, key).unwrap_or_default() != target.original
            {
                return Err(stale());
            }
            let was_empty = defs
                .owned_empty_tag_fields(owner)
                .is_some_and(|keys| keys.contains(key));
            let clearing = target.kind.unset_declaration();
            let typed = if let Some(declaration) = clearing {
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
            if typed.is_some() || local.is_some() {
                let (mapping, resolved) = mapping_at(&doc, section, [owner.as_str(), "fields"])?;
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

pub(in crate::sync) fn inheritance_config(
    root: &Path,
    original: &str,
    target: &EditTarget,
    value: &str,
    defs: &TagDefinitions,
    detached: &BTreeMap<String, Option<FieldValue>>,
) -> io::Result<String> {
    let parse = |text: &str| super::settings::project(root, text, super::settings::Read::Browse);
    let mut edit = target.clone();
    edit.kind = target.kind.writer().clone();
    let (rendered, mut expected) = edit_with(original, &edit, value, defs, parse)?;
    if detached.is_empty() {
        return Ok(rendered);
    }
    let file = rendered.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    for (owner, copy) in detached {
        let key = target.field.as_str();
        let section = expected
            .tag_definitions
            .tag_field_section(owner)
            .ok_or_else(stale)?;
        if let Some(copy) = copy {
            expected
                .tag_definitions
                .set_typed_tag_field(owner, key, copy.clone())
                .map_err(io::Error::other)?;
            let (fields, resolved) = mapping_at(&doc, section, [owner.as_str(), "fields"])?;
            child_default::set_value(&doc, &fields, &resolved, key, Some(copy.clone()))?;
        } else {
            expected
                .tag_definitions
                .unset_tag_field(owner, key)
                .map_err(io::Error::other)?;
            let keys = expected
                .tag_definitions
                .owned_empty_tag_fields(owner)
                .ok_or_else(stale)?;
            let (mapping, _) = mapping_at(&doc, section, [owner.as_str()])?;
            mapping.set(
                "owned-empty",
                YamlValue::Sequence(keys.iter().cloned().map(YamlValue::from).collect()),
            );
        }
    }
    let text = file.to_string();
    let mut parsed = parse(&text).map_err(io::Error::other)?;
    parsed.tag_definitions.use_format_metadata(defs);
    // Detaching a utility tag can introduce the first explicit reference to its namespace.
    if !expected.matches_plugin_selection(parsed) {
        return Err(io::Error::other(
            "Changing inheritance would modify other settings.",
        ));
    }
    Ok(text)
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
