use std::collections::{BTreeMap, BTreeSet};

use ardent_core::actions::{CreateArgument, CreateGrant, CreateSignature};
use ardent_core::tags::FormatTag;

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, diagnostic, source_node_index,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-actions" });
use exports::ardent::format::source_creation::Insertion;

impl Instance {
    fn source_actions(&mut self) -> wasmtime::Result<Option<SourceActions>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/source-creation@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let bindings = SourceActions::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
}

impl Runtime {
    pub(super) fn add_create_grants(
        &mut self,
        format: &str,
        types: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let grants = self.call(|i| match i.source_actions()? {
            Some(bindings) => bindings
                .ardent_format_source_creation()
                .call_grants(&mut i.store),
            None => Ok(Vec::new()),
        })?;
        let mut seen = BTreeSet::new();
        for grant in grants {
            if !types.contains_key(&grant.child_type) {
                return Err(RuntimeError::Invalid(
                    "unknown child type in create declaration",
                ));
            }
            if !seen.insert((grant.owner.clone(), grant.child_type.clone())) {
                return Err(RuntimeError::Invalid("duplicate create declaration"));
            }
            let owner = types
                .get_mut(&format!("{format}.{}", grant.owner))
                .ok_or(RuntimeError::Invalid("unknown tag in create declaration"))?;
            owner.actions.push(CreateGrant::new(grant.child_type));
        }
        Ok(())
    }

    pub(crate) fn create_signatures(
        &mut self,
        format: &str,
        source: &[u8],
        parent: usize,
    ) -> Result<Vec<CreateSignature>, RuntimeError> {
        let parent = source_node_index(source, parent)?;
        let signatures = self
            .call(|i| match i.source_actions()? {
                Some(bindings) => bindings.ardent_format_source_creation().call_signatures(
                    &mut i.store,
                    source,
                    parent,
                ),
                None => Ok(Ok(Vec::new())),
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        let mut children = BTreeSet::new();
        let mut result = Vec::new();
        for signature in signatures {
            let child = signature.child_type.as_str();
            if !child
                .strip_prefix(format)
                .and_then(|suffix| suffix.strip_prefix('.'))
                .is_some_and(super::tags::segment)
                || !children.insert(signature.child_type.clone())
            {
                return Err(RuntimeError::Invalid("invalid or duplicate create type"));
            }
            let mut names = BTreeSet::new();
            let mut arguments = Vec::new();
            for arg in signature.arguments {
                if !super::tags::segment(&arg.name) || !names.insert(arg.name.clone()) {
                    return Err(RuntimeError::Invalid(
                        "invalid or duplicate create argument",
                    ));
                }
                arguments.push(CreateArgument {
                    constraint: self.creation_constraint(child, &arg.name)?,
                    name: arg.name,
                    required: arg.required,
                });
            }
            result.push(CreateSignature {
                child_type: signature.child_type,
                arguments,
            });
        }
        Ok(result)
    }

    pub(crate) fn prepare_create(
        &mut self,
        source: &[u8],
        parent: usize,
        child_type: &str,
        arguments: &[String],
    ) -> Result<(usize, Vec<u8>), RuntimeError> {
        let parent = source_node_index(source, parent)?;
        let result = self
            .call(|i| match i.source_actions()? {
                Some(bindings) => bindings.ardent_format_source_creation().call_prepare(
                    &mut i.store,
                    source,
                    parent,
                    child_type,
                    arguments,
                ),
                None => Ok(Err("format does not support source creation".into())),
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        checked_insertion(result, source.len())
    }
}

fn checked_insertion(
    insertion: Insertion,
    source_len: usize,
) -> Result<(usize, Vec<u8>), RuntimeError> {
    let offset = insertion.offset as usize;
    if offset > source_len
        || insertion.bytes.is_empty()
        || source_len.saturating_add(insertion.bytes.len()) > MAX_SOURCE_BYTES
    {
        return Err(RuntimeError::Invalid(
            "empty or out-of-bounds source insertion",
        ));
    }
    Ok((offset, insertion.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::actions::NodeAction;
    #[test]
    fn rejects_empty_or_out_of_bounds_insertions() {
        for (offset, bytes) in [(0, vec![]), (2, vec![1])] {
            assert!(checked_insertion(Insertion { offset, bytes }, 1).is_err());
        }
    }

    #[test]
    fn scanner_without_actions_can_still_scan() -> Result<(), RuntimeError> {
        let mut scanner = Runtime::compile(include_bytes!(
            "../../../ardent-cli/tests/components/test-scanner.wasm"
        ))?;
        assert!(scanner.create_signatures("demo", b"sample", 0)?.is_empty());
        assert!(scanner.deletion_extent(b"sample", 1, 0..6)?.is_none());
        assert!(scanner.property_edits("demo", b"sample", 1)?.is_empty());
        assert!(scanner.prepare_property(b"sample", 1, "x", "y").is_err());
        assert!(scanner.node_edits(b"sample")?.is_empty());
        assert!(
            scanner
                .prepare_node_edit(b"sample", 1, NodeAction::SetContents, "name")
                .is_err()
        );
        assert!(
            scanner
                .prepare_create(b"sample", 0, "demo.text", &[])
                .is_err()
        );
        scanner.scan("input.txt", b"sample")?;
        Ok(())
    }
}
