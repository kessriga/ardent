use std::collections::{BTreeMap, BTreeSet};

use ardent_core::actions::{CreateArgument, CreateGrant, CreateSignature};
use ardent_core::tags::{FormatTag, ValueType};

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, diagnostic, source_node_index,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-actions" });
use exports::ardent::format::source_creation::Insertion;

mod rich {
    wasmtime::component::bindgen!({ path: "../../wit", world: "source-creation-arguments" });
    pub use exports::ardent::format::creation_arguments::{Metadata, ValueType};
}

impl Instance {
    fn argument_metadata(&mut self) -> wasmtime::Result<Option<rich::SourceCreationArguments>> {
        if self
            .component
            .get_export_index(
                &mut self.store,
                None,
                "ardent:format/creation-arguments@0.1.0",
            )
            .is_none()
        {
            return Ok(None);
        }
        let bindings = rich::SourceCreationArguments::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }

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
                if arg.name == "child-type"
                    || !super::tags::segment(&arg.name)
                    || !names.insert(arg.name.clone())
                {
                    return Err(RuntimeError::Invalid(
                        "invalid or duplicate create argument",
                    ));
                }
                let metadata =
                    self.call(|i| match i.argument_metadata()? {
                        Some(bindings) => bindings
                            .ardent_format_creation_arguments()
                            .call_describe(&mut i.store, source, parent, child, &arg.name),
                        None => Ok(None),
                    })?;
                let mut argument = CreateArgument::required(
                    &arg.name,
                    self.creation_constraint(child, &arg.name)?,
                );
                argument.required = arg.required;
                if let Some(metadata) = metadata {
                    apply_metadata(&mut argument, metadata)?;
                }
                arguments.push(argument);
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

fn apply_metadata(
    argument: &mut CreateArgument,
    metadata: rich::Metadata,
) -> Result<(), RuntimeError> {
    let valid = |text: &str| {
        !text.trim().is_empty() && text.len() <= 1024 && !text.chars().any(char::is_control)
    };
    if !valid(&metadata.description)
        || metadata
            .constraint
            .as_deref()
            .is_some_and(|text| !valid(text))
    {
        return Err(RuntimeError::Invalid("invalid creation argument metadata"));
    }
    argument.value_type = match metadata.value_type {
        rich::ValueType::Text => ValueType::String,
        rich::ValueType::Boolean => ValueType::Boolean,
        rich::ValueType::Integer => ValueType::Integer,
        rich::ValueType::Number => ValueType::Number,
    };
    argument.description = Some(metadata.description);
    if metadata.constraint.is_some() {
        argument.constraint = metadata.constraint;
    }
    Ok(())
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
    fn creation_metadata_rejects_blank_descriptions_and_control_characters() {
        for (description, constraint) in [(" ", None), ("A type", Some("line\nbreak"))] {
            let mut arg = CreateArgument::required("type", None);
            assert!(
                apply_metadata(
                    &mut arg,
                    rich::Metadata {
                        description: description.into(),
                        value_type: rich::ValueType::Text,
                        constraint: constraint.map(str::to_owned),
                    }
                )
                .is_err()
            );
        }
    }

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
