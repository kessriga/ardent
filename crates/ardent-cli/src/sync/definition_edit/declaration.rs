use std::{collections::BTreeMap, io};

use ardent_core::config::Config;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{DeclarationEdit, DeclaredType, MemberDefinition, TagDefinitions};
use ardent_core::view::FieldValue;
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, Mapping, ScalarValue, YamlValue};

use super::{local_mapping, mapping_at, stale};
use crate::config_edit;

pub(super) fn append_tag(doc: &Document, section: &str, owner: &str, id: &str) -> io::Result<()> {
    let (mapping, resolved) = mapping_at(doc, section, [owner])?;
    let fields = resolved.as_mapping().ok_or_else(stale)?;
    let tags = fields
        .get("tags")
        .cloned()
        .unwrap_or_else(|| YamlValue::Sequence(Vec::new()));
    config_edit::detach_aliases(doc, &mapping, "tags", || Ok(tags.clone()))
        .map_err(io::Error::other)?;
    if mapping.get_sequence("tags").is_none() {
        mapping.set("tags", tags);
    }
    let sequence = mapping.get_sequence("tags").ok_or_else(stale)?;
    // Older files store applications separately, after the prototypes in effective order.
    if let Some(legacy) = fields.get("tag-applications") {
        config_edit::detach_aliases(doc, &mapping, "tag-applications", || Ok(legacy.clone()))
            .map_err(io::Error::other)?;
        for application in legacy.as_sequence().ok_or_else(stale)? {
            sequence.push(application.clone());
        }
        mapping.set("tag-applications", YamlValue::Sequence(Vec::new()));
    }
    sequence.push(ScalarValue::double_quoted(id));
    Ok(())
}

pub(super) fn edit(
    expected: &mut Config,
    doc: &Document,
    target: &EditTarget,
    draft: &str,
) -> io::Result<()> {
    let EditKind::Declaration {
        field,
        local,
        member,
    } = target.kind.writer()
    else {
        return Err(stale());
    };
    let field = *field;
    let definitions = &mut expected.tag_definitions;
    let current = definitions
        .declaration_edit(&target.field, field)
        .ok_or_else(stale)?;
    if target.row_name != field.name()
        || target.entry != current.section
        || target.original != current.value
        || local != &current.local
        || member != &current.member
    {
        return Err(stale());
    }
    let computed = field == DeclarationField::PropertyFormula
        && definitions.authored_formula(&target.field).is_some();
    if target.kind.restoring() {
        if field != DeclarationField::PropertyFormula || !draft.is_empty() {
            return Err(stale());
        }
        definitions
            .restore_property_formula(&target.field)
            .map_err(io::Error::other)?;
    } else if let Some(key) = target.kind.unset_declaration() {
        if !draft.is_empty() || field.unset_key() != Some(key) {
            return Err(stale());
        }
        match field {
            DeclarationField::PropertyFormula => definitions
                .clear_property_formula(&target.field)
                .map_err(io::Error::other)?,
            DeclarationField::PropertyDefault => definitions
                .clear_property_default(&target.field)
                .map_err(io::Error::other)?,
            DeclarationField::TagDescription | DeclarationField::PropertyDescription => definitions
                .own_empty_description(&target.field, field)
                .map_err(io::Error::other)?,
            _ => return Err(stale()),
        }
    } else {
        definitions
            .set_declaration_field(current.section, &target.field, field, draft)
            .map_err(io::Error::other)?;
    }
    let updated = definitions
        .declaration_edit(&target.field, field)
        .ok_or_else(stale)?;
    if current.local == updated.local {
        return Ok(());
    }

    if computed {
        let (owner, _) = target.field.rsplit_once('.').ok_or_else(stale)?;
        if let Some(text) = definitions.authored_formula(&target.field) {
            let (mapping, resolved) =
                mapping_at(doc, current.section, [owner, "computed", &target.field])?;
            return super::child_default::set_value(
                doc,
                &mapping,
                &resolved,
                "formula",
                Some(FieldValue::Text(text.into())),
            );
        }
        let (mapping, resolved) = mapping_at(doc, current.section, [owner, "computed"])?;
        super::child_default::set_value(doc, &mapping, &resolved, &target.field, None)?;
        if updated.local.is_none() && matches!(member.as_deref(), Some(MemberDefinition::Type(_))) {
            return Ok(());
        }
    }
    write_setting(doc, definitions, target, field, &updated, draft)
}

fn write_setting(
    doc: &Document,
    definitions: &TagDefinitions,
    target: &EditTarget,
    field: DeclarationField,
    updated: &DeclarationEdit,
    draft: &str,
) -> io::Result<()> {
    let (mapping, resolved) = if field.is_property() {
        let (owner, name) = target.field.rsplit_once('.').ok_or_else(stale)?;
        if target.entry.as_str() == "property-overrides" {
            if updated.local.is_none() {
                let (parent, fields) =
                    mapping_at(doc, "tag-extensions", [owner, "property-overrides"])?;
                return super::child_default::set_value(doc, &parent, &fields, name, None);
            }
            mapping_at(doc, "tag-extensions", [owner, "property-overrides", name])?
        } else {
            property_mapping(doc, target.entry.as_str(), owner, name)?
        }
    } else {
        mapping_at(doc, target.entry.as_str(), [target.field.as_str()])?
    };
    let fields = resolved.as_mapping().ok_or_else(stale)?;
    if field == DeclarationField::TagRules {
        let rules = definitions.local_rules(&target.field);
        let encoded =
            YamlValue::parse_raw(&serde_json::to_string(&rules)?).map_err(io::Error::other)?;
        let new = encoded.as_mapping().ok_or_else(stale)?;
        for key in ["invariants", "preconditions"] {
            edit_type_value(doc, &mapping, key, fields.get(key), new.get(key))?;
        }
        if target.entry == "tag-definitions"
            && doc
                .get_resolved("tag-extensions")
                .map_err(io::Error::other)?
                .and_then(|section| section.as_mapping()?.get(&target.field).cloned())
                .is_some()
        {
            let (extension, previous) = mapping_at(doc, "tag-extensions", [target.field.as_str()])?;
            for key in ["invariants", "preconditions"] {
                edit_type_value(
                    doc,
                    &extension,
                    key,
                    previous.as_mapping().and_then(|m| m.get(key)),
                    None,
                )?;
            }
        }
        return Ok(());
    }
    if field.is_property() && target.entry != "property-overrides" {
        if let Some(old) = fields.get("inherit-value") {
            config_edit::detach_aliases(doc, &mapping, "inherit-value", || Ok(old.clone()))
                .map_err(io::Error::other)?;
            mapping.remove("inherit-value");
            if definitions
                .project_property_source(&target.field)
                .is_some_and(|(_, member)| {
                    member
                        .local_declaration_value(DeclarationField::PropertyFormula)
                        .as_deref()
                        == Some("")
                })
            {
                mapping.set("formula", ScalarValue::null());
            }
        }
        if field == DeclarationField::PropertyFormula {
            if let Some(old) = fields.get("formula") {
                config_edit::detach_aliases(doc, &mapping, "formula", || Ok(old.clone()))
                    .map_err(io::Error::other)?;
            }
            match updated.local.as_deref() {
                None => {
                    mapping.remove("formula");
                }
                Some("") => mapping.set("formula", ScalarValue::null()),
                Some(text) => mapping.set("formula", ScalarValue::double_quoted(text)),
            }
            return Ok(());
        }
    }
    if field == DeclarationField::PropertyDefault {
        let (_, member) = definitions
            .project_property_source(&target.field)
            .ok_or_else(stale)?;
        return super::child_default::set_value(
            doc,
            &mapping,
            &resolved,
            "default",
            member.explicit_default().cloned().map(Into::into),
        );
    }
    if matches!(
        field,
        DeclarationField::PropertyShowWhenEmpty | DeclarationField::TagShowWhenEmpty
    ) && updated.local.is_none()
    {
        return super::child_default::set_value(doc, &mapping, &resolved, field.name(), None);
    }
    if matches!(field, DeclarationField::ValueTypeSetting { .. }) {
        let kind = definitions
            .project_property_source(&target.field)
            .map(|(_, member)| member.declared_type())
            .ok_or_else(stale)?;
        if let Some(legacy) = fields.get("target-tag") {
            config_edit::detach_aliases(doc, &mapping, "target-tag", || Ok(legacy.clone()))
                .map_err(io::Error::other)?;
            mapping.remove("target-tag");
            if mapping
                .merged(&doc.build_anchor_registry())
                .map_err(io::Error::other)?
                .contains_key("target-tag")
            {
                mapping.set("target-tag", ScalarValue::null());
            }
        }
        return set_value_type(doc, &mapping, &resolved, kind);
    }
    let key = if field == DeclarationField::PropertyInline && fields.contains_key("visible") {
        "visible"
    } else {
        field.name()
    };
    if let Some(previous) = fields.get(key) {
        config_edit::detach_aliases(doc, &mapping, key, || Ok(previous.clone()))
            .map_err(io::Error::other)?;
    }
    match field {
        DeclarationField::TagRequires => {
            write_requirements(
                &mapping,
                definitions.requirements_in(&target.entry, &target.field),
            );
            if target.entry == "tag-definitions"
                && doc
                    .get_resolved("tag-extensions")
                    .map_err(io::Error::other)?
                    .and_then(|section| section.as_mapping()?.get(&target.field).cloned())
                    .is_some()
            {
                let (extension, fields) =
                    mapping_at(doc, "tag-extensions", [target.field.as_str()])?;
                if let Some(previous) = fields.as_mapping().and_then(|m| m.get("requires")) {
                    config_edit::detach_aliases(doc, &extension, "requires", || {
                        Ok(previous.clone())
                    })
                    .map_err(io::Error::other)?;
                    write_requirements(&extension, &[]);
                }
                migrate_requirements(doc, "tag-extensions", &target.field, definitions)?;
            }
        }
        DeclarationField::PropertyInline
        | DeclarationField::PropertyShowWhenEmpty
        | DeclarationField::TagShowWhenEmpty => {
            mapping.set(key, draft.parse::<bool>().map_err(io::Error::other)?);
        }
        DeclarationField::PropertyDescription
        | DeclarationField::TagDescription
        | DeclarationField::TagColor
            if updated.local.is_none() =>
        {
            mapping.remove(key);
            // An optional field needs an explicit null to mask its merge source.
            if mapping
                .merged(&doc.build_anchor_registry())
                .map_err(io::Error::other)?
                .get(key)
                .is_some()
            {
                mapping.set(key, ScalarValue::null());
            }
        }
        _ => mapping.set(key, ScalarValue::double_quoted(draft)),
    }
    Ok(())
}

fn set_value_type(
    doc: &Document,
    mapping: &Mapping,
    original: &YamlValue,
    kind: DeclaredType,
) -> io::Result<()> {
    let fields = original.as_mapping().ok_or_else(stale)?;
    let key = "type";
    let encoded = serde_json::to_string(&kind)?;
    let value = YamlValue::parse_raw(&encoded).map_err(io::Error::other)?;
    edit_type_value(doc, mapping, key, fields.get(key), Some(&value))
}

fn edit_type_value(
    doc: &Document,
    parent: &Mapping,
    key: &str,
    original: Option<&YamlValue>,
    updated: Option<&YamlValue>,
) -> io::Result<()> {
    if original == updated {
        return Ok(());
    }
    if let Some(original) = original {
        config_edit::detach_aliases(doc, parent, key, || Ok(original.clone()))
            .map_err(io::Error::other)?;
    }
    if let Some((mapping, old)) = parent
        .get_mapping(key)
        .zip(original.and_then(YamlValue::as_mapping))
    {
        let new = updated.and_then(YamlValue::as_mapping);
        if let Some(new) = new
            && (!mapping.contains_key("<<") || old.keys().all(|key| new.contains_key(key)))
        {
            for (name, value) in old {
                edit_type_value(doc, &mapping, name, Some(value), new.get(name))?;
            }
            for (name, value) in new.iter().filter(|(name, _)| !old.contains_key(*name)) {
                mapping.set(name.as_str(), value);
            }
            return Ok(());
        }
        detach_nested_aliases(doc, &mapping, old)?;
    }
    if let Some(value) = updated {
        parent.set(key, value);
    } else {
        parent.remove(key);
    }
    Ok(())
}

// Replacing a whole type can remove anchors nested inside it. Preserve their readers first.
fn detach_nested_aliases(
    doc: &Document,
    mapping: &Mapping,
    original: &BTreeMap<String, YamlValue>,
) -> io::Result<()> {
    for (name, value) in original {
        config_edit::detach_aliases(doc, mapping, name, || Ok(value.clone()))
            .map_err(io::Error::other)?;
        if let Some((child, fields)) = mapping.get_mapping(name).zip(value.as_mapping()) {
            detach_nested_aliases(doc, &child, fields)?;
        }
    }
    Ok(())
}

fn write_requirements(mapping: &Mapping, requires: &[String]) {
    mapping.set(
        "requires",
        YamlValue::Sequence(requires.iter().cloned().map(YamlValue::from).collect()),
    );
}

pub(super) fn migrate_requirements(
    doc: &Document,
    section: &str,
    owner: &str,
    defs: &TagDefinitions,
) -> io::Result<()> {
    let Some(tag) = doc.get_resolved(section).map_err(io::Error::other)? else {
        return Ok(());
    };
    let Some(properties) = tag
        .as_mapping()
        .and_then(|tags| tags.get(owner))
        .and_then(YamlValue::as_mapping)
        .and_then(|t| t.get("properties"))
        .and_then(YamlValue::as_mapping)
    else {
        return Ok(());
    };
    let mut migrated = false;
    for (name, value) in properties {
        if value
            .as_mapping()
            .is_some_and(|fields| fields.contains_key("required"))
        {
            let (property, _) = property_mapping(doc, section, owner, name)?;
            property.remove("required");
            migrated = true;
        }
    }
    if migrated {
        let (tag, _) = mapping_at(doc, section, [owner])?;
        write_requirements(&tag, defs.requirements_in(section, owner));
    }
    Ok(())
}

pub(super) fn property_mapping(
    doc: &Document,
    section: &str,
    owner: &str,
    name: &str,
) -> io::Result<(Mapping, YamlValue)> {
    let (members, mut resolved) = mapping_at(doc, section, [owner, "properties"])?;
    let declaration = resolved
        .as_mapping_mut()
        .and_then(|members| members.remove(name))
        .ok_or_else(stale)?;
    if declaration.is_scalar() {
        config_edit::detach_aliases(doc, &members, name, || Ok(declaration.clone()))
            .map_err(io::Error::other)?;
        let detailed = Mapping::new_flow();
        detailed.set("type", &declaration);
        members.set(name, detailed);
        // Only type existed; the other fields have no aliases to detach.
        return Ok((
            members.get_mapping(name).ok_or_else(stale)?,
            YamlValue::mapping(),
        ));
    }
    Ok((
        local_mapping(doc, &members, name, &declaration)?,
        declaration,
    ))
}

#[cfg(test)]
mod tests;
