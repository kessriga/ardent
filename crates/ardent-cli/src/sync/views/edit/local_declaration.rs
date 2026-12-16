//! Change one setting on a node's own property declaration under the view write lock.

use std::{io, path::Path};

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{TAG_VIEW, ValueType};
use ardent_core::view::{AnchorIndex, FieldValue, Status, ViewEntry};

use super::{Report, stale, tags};
use crate::sync::views::reference_choices;

pub(super) fn replace(
    root: &Path,
    report: &Report,
    entry: &mut ViewEntry,
    target: &EditTarget,
    draft: &str,
    index: &AnchorIndex<'_>,
) -> io::Result<()> {
    let EditKind::LocalDeclaration { field, member } = target.kind.writer() else {
        return Err(stale());
    };
    let link = &entry.anchor.link;
    if target.plugin != TAG_VIEW
        || target.row_name != format!("@self:{}.{}", target.entry, target.field)
        || link.path != target.node
        || link.status != Status::Confirmed
        || index
            .reference(&target.node)
            .is_none_or(|current| current.fingerprint != link.fingerprint)
    {
        return Err(stale());
    }

    let definitions = &report.tag_definitions;
    let current = entry.properties.get(&target.field).ok_or_else(stale)?;
    let value = current.declaration_editor_value(*field, definitions);
    if current != member || value != target.original {
        return Err(stale());
    }
    let mut updated = current.clone();
    if target.kind.restoring() {
        if *field != DeclarationField::PropertyFormula || !draft.is_empty() {
            return Err(stale());
        }
        updated.restore_formula().map_err(io::Error::other)?;
    } else if let Some(key) = target.kind.unset_declaration() {
        if !draft.is_empty() || field.unset_key() != Some(key) {
            return Err(stale());
        }
        match *field {
            DeclarationField::PropertyDefault => updated.clear_default(),
            DeclarationField::PropertyFormula => updated
                .set_declaration_field(&target.field, *field, "")
                .map_err(io::Error::other)?,
            DeclarationField::PropertyDescription => updated.own_empty_description(),
            _ => return Err(stale()),
        }
    } else {
        updated
            .set_declaration_field(&target.row_name, *field, draft)
            .map_err(io::Error::other)?;
    }
    if field.affects_default() {
        let property = updated.property_definition();
        reference_choices::validate_default(root, report, &target.row_name, &property)?;
        if *field == DeclarationField::PropertyRequired
            && property.required
            && let Some(ValueType::Plugin(id)) = property.kind()
            && let Some(FieldValue::Text(text)) =
                entry.fields.get(&format!("@self.{}", target.field))
        {
            report
                .values
                .parse(id.as_str(), text)
                .map_err(|error| io::Error::other(format!("{}: {error}", target.row_name)))?;
        }
    }
    entry.properties.insert(target.field.clone(), updated);
    if *field == DeclarationField::PropertyDefault {
        index.update_refs_after_edit(entry, Some(&definitions.fixed_string_fields()));
    }
    tags::assignment(definitions, index.node_type(&target.node), entry)
        .map_err(io::Error::other)?;

    if field.is_reference_target() {
        let key = format!("@self.{}", target.field);
        let definition = definitions
            .entry_property_definition(entry, &key)
            .ok_or_else(stale)?;
        reference_choices::declaration::validate_member_references(
            root,
            report,
            &definition,
            entry.fields.get(&key),
        )?;
    }
    Ok(())
}
