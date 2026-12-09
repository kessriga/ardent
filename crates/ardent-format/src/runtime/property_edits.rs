use crate::PropertyUnset;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, TagNamespace, diagnostic,
    source_node_index, tags,
};
use ardent_core::actions::PropertyEdit;
use ardent_core::outline::Outline;
use ardent_core::tags::FormatTag;

wasmtime::component::bindgen!({ path: "../../wit", world: "property-actions" });

mod unsets {
    wasmtime::component::bindgen!({ path: "../../wit", world: "source-property-unsets" });
}

mod batch {
    wasmtime::component::bindgen!({ path: "../../wit", world: "editable-properties" });
}

impl Instance {
    fn property_actions(&mut self) -> wasmtime::Result<Option<PropertyActions>> {
        if self
            .component
            .get_export_index(
                &mut self.store,
                None,
                "ardent:format/source-property-edits@0.1.0",
            )
            .is_none()
        {
            return Ok(None);
        }
        let bindings = PropertyActions::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
}

impl Runtime {
    pub(crate) fn property_unsets(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        outline: &Outline,
    ) -> Result<BTreeMap<(usize, String), PropertyUnset>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        let (syntax, removals) = self
            .call(|i| {
                if i.component
                    .get_export_index(&mut i.store, None, "ardent:format/property-unsets@0.1.0")
                    .is_none()
                {
                    return Ok(Ok((Vec::new(), Vec::new())));
                }
                let api = unsets::SourcePropertyUnsets::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                let api = api.ardent_format_property_unsets();
                let syntax = api.call_syntax(&mut i.store)?;
                Ok(api
                    .call_discover(&mut i.store, source)?
                    .map(|removals| (syntax, removals)))
            })?
            .map_err(|why| RuntimeError::Action(diagnostic::summary(why)))?;
        let mut delimiters = BTreeMap::<_, Vec<_>>::new();
        for form in syntax {
            delimiters
                .entry(names.property(&form.property)?)
                .or_default()
                .push((form.prefix, form.suffix));
        }
        let mut result = BTreeMap::new();
        for edit in removals {
            let node = usize::try_from(edit.node)
                .ok()
                .and_then(|i| i.checked_add(1))
                .ok_or(RuntimeError::Invalid("invalid unset node"))?;
            let owner = outline
                .nodes
                .get(node)
                .ok_or(RuntimeError::Invalid("unknown unset node"))?;
            let range = checked_range(source, edit.start, edit.end)?;
            let value = checked_range(source, edit.value_start, edit.value_end)?;
            let key = names.property(&edit.property)?;
            if value.is_empty()
                || !delimiters.get(&key).is_some_and(|forms| {
                    forms.iter().any(|(prefix, suffix)| {
                        matches_delimiters(source, &range, &value, prefix, suffix)
                    })
                })
                || range.start < owner.range.start
                || range.end > owner.range.end
                || result
                    .insert(
                        (node, key),
                        PropertyUnset {
                            removal: range,
                            value,
                        },
                    )
                    .is_some()
            {
                return Err(RuntimeError::Invalid(
                    "duplicate or invalid source unset range",
                ));
            }
        }
        Ok(result)
    }

    pub(crate) fn editable_properties(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        outline: &Outline,
    ) -> Result<Option<BTreeMap<usize, Vec<String>>>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        self.call(|i| {
            if i.component
                .get_export_index(
                    &mut i.store,
                    None,
                    "ardent:format/editable-source-properties@0.1.0",
                )
                .is_none()
            {
                return Ok(None);
            }
            let bindings = batch::EditableProperties::new(&mut i.store, &i.component)?;
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            Ok(Some(
                bindings
                    .ardent_format_editable_source_properties()
                    .call_discover(&mut i.store, source)?,
            ))
        })?
        .map(|result| {
            let mut rows = BTreeMap::new();
            for entry in result.map_err(|error| RuntimeError::Action(diagnostic::summary(error)))? {
                let index = usize::try_from(entry.node)
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .filter(|&n| n < outline.nodes.len())
                    .ok_or(RuntimeError::Invalid("invalid editable property node"))?;
                let mut keys = BTreeSet::new();
                let properties = entry
                    .properties
                    .iter()
                    .map(|key| names.property(key))
                    .collect::<Result<Vec<_>, _>>()?;
                if !properties.iter().all(|key| keys.insert(key))
                    || rows.insert(index, properties).is_some()
                {
                    return Err(RuntimeError::Invalid(
                        "duplicate or invalid editable property declaration",
                    ));
                }
            }
            Ok(rows)
        })
        .transpose()
    }

    pub(super) fn add_property_grants(
        &mut self,
        format: &str,
        tags: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let grants = self.call(|i| match i.property_actions()? {
            Some(bindings) => bindings
                .ardent_format_source_property_edits()
                .call_grants(&mut i.store),
            None => Ok(Vec::new()),
        })?;
        let mut seen = BTreeSet::new();
        for grant in grants {
            let owner = format!("{format}.{}", grant.owner);
            let tag = tags
                .get_mut(&owner)
                .ok_or(RuntimeError::Invalid("unknown tag in set-property grant"))?;
            let builtin = grant.property == "system.root.name"
                || (tag.is_node && grant.property == "system.node.content");
            if !builtin && !tag.properties.contains_key(&grant.property) {
                return Err(RuntimeError::Invalid(
                    "set-property grant names an undeclared source property",
                ));
            }
            let key = if builtin {
                grant.property
            } else {
                format!("{owner}.{}", grant.property)
            };
            if !seen.insert((owner, key.clone())) {
                return Err(RuntimeError::Invalid("duplicate source property grant"));
            }
            tag.set_properties.push(key);
        }
        Ok(())
    }

    pub(super) fn creation_constraint(
        &mut self,
        child_type: &str,
        argument: &str,
    ) -> Result<Option<String>, RuntimeError> {
        let constraint = self.call(|i| match i.property_actions()? {
            Some(bindings) => bindings
                .ardent_format_source_property_edits()
                .call_creation_constraint(&mut i.store, child_type, argument),
            None => Ok(None),
        })?;
        Ok(constraint.map(diagnostic::summary))
    }

    pub(crate) fn property_edits(
        &mut self,
        namespace: TagNamespace<'_>,
        source: &[u8],
        owner_index: usize,
    ) -> Result<Vec<PropertyEdit>, RuntimeError> {
        let Some(owner) = source_node_index(source, owner_index)? else {
            return Ok(Vec::new());
        };
        let edits = self
            .call(|i| match i.property_actions()? {
                Some(bindings) => bindings.ardent_format_source_property_edits().call_edits(
                    &mut i.store,
                    source,
                    owner,
                ),
                None => Ok(Ok(Vec::new())),
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        let mut names = BTreeSet::new();
        let mut result = Vec::new();
        for edit in edits {
            let range = checked_range(source, edit.start, edit.end)?;
            let target_type = namespace
                .tag(&edit.target_type)
                .ok_or(RuntimeError::Invalid(
                    "invalid source property edit target type",
                ))?;
            if !(matches!(
                edit.property.as_str(),
                "system.root.name" | "system.node.content"
            ) || tags::segment(&edit.property))
                || !names.insert(edit.property.clone())
                || edit.constraint.is_empty()
            {
                return Err(RuntimeError::Invalid(
                    "invalid or duplicate source property edit",
                ));
            }
            result.push(PropertyEdit {
                target_type,
                property: edit.property,
                range,
                constraint: diagnostic::summary(edit.constraint),
            });
        }
        Ok(result)
    }

    pub(crate) fn prepare_property(
        &mut self,
        source: &[u8],
        owner_index: usize,
        property: &str,
        value: &str,
    ) -> Result<(Range<usize>, Vec<u8>), RuntimeError> {
        let owner = source_node_index(source, owner_index)?.ok_or(RuntimeError::Invalid(
            "file root has no editable source declaration",
        ))?;
        if value.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid(
                "source property value exceeds source limit",
            ));
        }
        let edit = self
            .call(|i| match i.property_actions()? {
                Some(bindings) => bindings.ardent_format_source_property_edits().call_prepare(
                    &mut i.store,
                    source,
                    owner,
                    property,
                    value,
                ),
                None => Ok(Err(
                    "format does not support source property edits".to_owned()
                )),
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        let range = checked_range(source, edit.start, edit.end)?;
        if (source.len() - range.len()).saturating_add(edit.bytes.len()) > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid(
                "source property edit exceeds source limit",
            ));
        }
        Ok((range, edit.bytes))
    }
}

fn matches_delimiters(
    source: &[u8],
    range: &Range<usize>,
    value: &Range<usize>,
    prefix: &str,
    suffix: &str,
) -> bool {
    source
        .get(range.start..value.start)
        .is_some_and(|bytes| bytes.trim_ascii() == prefix.as_bytes())
        && source
            .get(value.end..range.end)
            .is_some_and(|bytes| bytes.trim_ascii() == suffix.as_bytes())
}

fn checked_range(source: &[u8], start: u32, end: u32) -> Result<Range<usize>, RuntimeError> {
    let range = start as usize..end as usize;
    if range.start > range.end || range.end > source.len() {
        return Err(RuntimeError::Invalid(
            "source property range is out of bounds",
        ));
    }
    Ok(range)
}

#[cfg(test)]
mod unset_tests {
    use super::*;

    #[test]
    fn only_removes_the_declared_delimiters_around_the_value() {
        assert!(matches_delimiters(b"[ note ]", &(0..8), &(2..6), "[", "]"));
        assert!(matches_delimiters(b" as note", &(0..8), &(4..8), "as", ""));
        assert!(!matches_delimiters(
            b"pub async ",
            &(0..10),
            &(0..3),
            "",
            ""
        ));
        assert!(!matches_delimiters(
            b"pub /*keep*/ ",
            &(0..13),
            &(0..3),
            "",
            ""
        ));
    }
}
