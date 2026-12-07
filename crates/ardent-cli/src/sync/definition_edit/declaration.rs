use std::io;

use ardent_core::config::Config;
use ardent_core::properties::{DeclarationField, EditTarget};
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, Mapping, ScalarValue, YamlFile, YamlValue};

use super::{local_mapping, mapping_at, stale};
use crate::config_edit;

pub(super) fn edit(
    expected: &mut Config,
    doc: &Document,
    target: &EditTarget,
    field: DeclarationField,
    local: Option<&str>,
    draft: &str,
) -> io::Result<()> {
    let definitions = &mut expected.tag_definitions;
    let current = definitions
        .declaration_edit(&target.field, field)
        .ok_or_else(stale)?;
    if target.row_name != field.name()
        || target.entry != current.section
        || target.original != current.value
        || local != current.local.as_deref()
    {
        return Err(stale());
    }
    definitions
        .set_declaration_field(current.section, &target.field, field, draft)
        .map_err(io::Error::other)?;
    let updated = definitions
        .declaration_edit(&target.field, field)
        .ok_or_else(stale)?;
    if current.local == updated.local {
        return Ok(());
    }

    let (mapping, resolved) = if field.is_property() {
        let (owner, name) = target.field.rsplit_once('.').ok_or_else(stale)?;
        if current.section == "property-overrides" {
            mapping_at(doc, "tag-extensions", [owner, "property-overrides", name])?
        } else {
            property_mapping(doc, current.section, owner, name)?
        }
    } else {
        mapping_at(doc, current.section, [target.field.as_str()])?
    };
    let fields = resolved.as_mapping().ok_or_else(stale)?;
    let key = if field == DeclarationField::PropertyInline && fields.contains_key("visible") {
        "visible"
    } else {
        field.name()
    };
    if let Some(previous) = fields.get(key) {
        config_edit::detach_aliases(doc, &mapping, key, || Ok(previous.clone()))
            .map_err(io::Error::other)?;
        if field == DeclarationField::PropertyAllowedValues
            && let Some(sequence) = mapping.get_sequence(key)
            && let Some(values) = previous.as_sequence()
        {
            for (index, value) in values.iter().enumerate() {
                config_edit::detach_value_aliases(doc, sequence.get(index), || Ok(value.clone()))
                    .map_err(io::Error::other)?;
            }
        }
    }
    match field {
        DeclarationField::PropertyInline
        | DeclarationField::PropertyInheritValue
        | DeclarationField::PropertyRequired
        | DeclarationField::PropertyShowWhenEmpty
        | DeclarationField::TagShowWhenEmpty => {
            mapping.set(key, draft.parse::<bool>().map_err(io::Error::other)?);
        }
        DeclarationField::PropertyDescription
        | DeclarationField::TagDescription
        | DeclarationField::PropertyTargetTag
        | DeclarationField::PropertyAllowedValues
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
        DeclarationField::PropertyAllowedValues => {
            let values = updated.local.as_deref().ok_or_else(stale)?;
            let sequence = format!("values: {values}")
                .parse::<YamlFile>()
                .map_err(io::Error::other)?;
            let value = sequence
                .document()
                .and_then(|doc| doc.as_mapping())
                .and_then(|fields| fields.get_sequence("values"))
                .ok_or_else(stale)?;
            mapping.set(key, value);
        }
        _ => mapping.set(key, ScalarValue::double_quoted(draft)),
    }
    Ok(())
}

fn property_mapping(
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
        detailed.set("value-type", &declaration);
        members.set(name, detailed);
        // Only value-type existed; the other fields have no aliases to detach.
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
