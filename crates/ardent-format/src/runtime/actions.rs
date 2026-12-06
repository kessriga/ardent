use std::collections::{BTreeMap, BTreeSet};

use super::tags::Registry;
use crate::CreationOffers;
use ardent_core::actions::{CreateGrant, CreateSignature};
use ardent_core::tags::FormatTag;
mod drafts;

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, TagNamespace, diagnostic,
    source_node_index,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-actions" });
use exports::ardent::format::source_creation::{Insertion, Signature};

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
        names: TagNamespace<'_>,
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
            let child = names.tag(&grant.child_type).ok_or(RuntimeError::Invalid(
                "invalid child type in create declaration",
            ))?;
            if !types.get(&child).is_some_and(|tag| tag.is_node) {
                return Err(RuntimeError::Invalid(
                    "unknown child type in create declaration",
                ));
            }
            if !seen.insert((grant.owner.clone(), child.clone())) {
                return Err(RuntimeError::Invalid("duplicate create declaration"));
            }
            let owner = types
                .get_mut(&format!("{}.{}", names.name, grant.owner))
                .ok_or(RuntimeError::Invalid("unknown tag in create declaration"))?;
            owner.actions.push(CreateGrant::new(child));
        }
        Ok(())
    }

    pub(crate) fn creation_offers(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        parent: usize,
    ) -> Result<CreationOffers, RuntimeError> {
        self.bound_offers(names, source, parent, None)
            .map(|(offers, _)| offers)
    }

    fn bound_offers(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        parent: usize,
        selected: Option<&str>,
    ) -> Result<(CreationOffers, Option<String>), RuntimeError> {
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
        if signatures.is_empty() {
            return Ok((CreationOffers::default(), None));
        }
        let declarations = self.tag_declarations()?;
        let registry = Registry::new(&declarations)?;
        collect_offers(names, signatures, selected, |signature, child| {
            self.bind_signature(names, source, parent, signature, child, &registry)
        })
    }

    fn bind_signature(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        parent: Option<u32>,
        signature: &Signature,
        child: &str,
        registry: &Registry<'_>,
    ) -> Result<CreateSignature, RuntimeError> {
        let wire_child = signature.child_type.as_str();
        let args = &signature.arguments;
        let mut seen = BTreeSet::new();
        if args.iter().any(|a| {
            a.name == "child-type" || !super::tags::segment(&a.name) || !seen.insert(&a.name)
        }) {
            return Err(RuntimeError::Invalid("invalid or duplicate create input"));
        }
        let inputs: Vec<_> = args.iter().map(|a| a.name.clone()).collect();
        let descriptor = self.call(|i| match i.creation_drafts()? {
            Some(bindings) => bindings
                .ardent_format_creation_drafts()
                .call_describe(&mut i.store, source, parent, wire_child, &inputs)
                .map(Some),
            None => Ok(None),
        })?;
        let shape = match descriptor {
            Some(shape) => shape.map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?,
            None => drafts::legacy(wire_child, &inputs, registry).ok_or(RuntimeError::Invalid(
                "creation choice has no supported property bindings",
            ))?,
        };
        let mut draft = drafts::resolve(
            names.name,
            child,
            drafts::qualify(names, shape)?,
            args,
            registry,
        )?;
        for (arg, property) in args.iter().zip(&mut draft.properties) {
            property.constraint = self.creation_constraint(wire_child, &arg.name)?;
            let metadata = self.call(|i| match i.argument_metadata()? {
                Some(bindings) => bindings.ardent_format_creation_arguments().call_describe(
                    &mut i.store,
                    source,
                    parent,
                    wire_child,
                    &arg.name,
                ),
                None => Ok(None),
            })?;
            if let Some(metadata) = metadata {
                drafts::apply_metadata(property, metadata)?;
            }
        }
        Ok(draft)
    }

    pub(crate) fn prepare_create(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        parent: usize,
        child_type: &str,
        arguments: &[String],
    ) -> Result<(usize, Vec<u8>), RuntimeError> {
        let (mut offers, wire_child) =
            self.bound_offers(names, source, parent, Some(child_type))?;
        if let Some(reason) = offers.rejected.remove(child_type) {
            return Err(RuntimeError::Action(reason));
        }
        let offer = offers.signatures.pop().ok_or(RuntimeError::Invalid(
            "creation choice has no supported property bindings",
        ))?;
        offer
            .validate_arguments(arguments)
            .map_err(RuntimeError::Action)?;
        let wire_child =
            wire_child.ok_or(RuntimeError::Invalid("missing selected creation signature"))?;
        let parent = source_node_index(source, parent)?;
        let result = self
            .call(|i| match i.source_actions()? {
                Some(bindings) => bindings.ardent_format_source_creation().call_prepare(
                    &mut i.store,
                    source,
                    parent,
                    &wire_child,
                    arguments,
                ),
                None => Ok(Err("format does not support source creation".into())),
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        checked_insertion(result, source.len())
    }
}

fn collect_offers(
    names: TagNamespace<'_>,
    signatures: Vec<Signature>,
    selected: Option<&str>,
    mut bind: impl FnMut(&Signature, &str) -> Result<CreateSignature, RuntimeError>,
) -> Result<(CreationOffers, Option<String>), RuntimeError> {
    let mut wire_child = None;
    let mut seen = BTreeSet::new();
    let mut result = CreationOffers::default();
    for signature in signatures {
        let Some(child) = names.tag(&signature.child_type) else {
            continue;
        };
        if let Some(selected) = selected {
            if selected != child {
                continue;
            }
            wire_child = Some(signature.child_type.clone());
        }
        if !seen.insert(child.clone()) {
            result
                .rejected
                .insert(child.clone(), "duplicate creation signature".into());
            continue;
        }
        match bind(&signature, &child) {
            Ok(draft) => result.signatures.push(draft),
            Err(error @ (RuntimeError::Invalid(_) | RuntimeError::Action(_))) => {
                result.rejected.insert(child.clone(), error.to_string());
            }
            Err(error) => return Err(error),
        }
    }
    result
        .signatures
        .retain(|s| !result.rejected.contains_key(&s.child_type));
    Ok((result, wire_child))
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
    fn discovery_keeps_valid_siblings_and_reports_rejected_children() -> Result<(), RuntimeError> {
        let signatures = [
            "demo.valid",
            "demo.missing",
            "demo.duplicate",
            "legacy.duplicate",
            "other.invalid",
        ]
        .into_iter()
        .map(|child| Signature {
            child_type: child.into(),
            arguments: Vec::new(),
        })
        .collect();
        let (offers, _) = collect_offers(
            TagNamespace {
                package: "legacy",
                name: "demo",
            },
            signatures,
            None,
            |s, child| {
                if s.child_type == "demo.missing" {
                    return Err(RuntimeError::Invalid("unknown draft binding"));
                }
                Ok(CreateSignature {
                    child_type: child.to_owned(),
                    nodes: Vec::new(),
                    properties: Vec::new(),
                })
            },
        )?;
        assert_eq!(offers.signatures.len(), 1);
        assert_eq!(offers.signatures[0].child_type, "demo.valid");
        assert_eq!(offers.rejected.len(), 2);
        assert!(offers.rejected["demo.missing"].contains("unknown draft binding"));
        assert!(offers.rejected["demo.duplicate"].contains("duplicate"));
        Ok(())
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
        assert!(
            scanner
                .creation_offers(
                    TagNamespace {
                        package: "demo",
                        name: "demo"
                    },
                    b"sample",
                    0
                )?
                .signatures
                .is_empty()
        );
        assert!(scanner.deletion_extent(b"sample", 1, 0..6)?.is_none());
        assert!(
            scanner
                .sibling_payloads(b"sample", &[1, 2], 0, 1)?
                .is_none()
        );
        assert!(
            scanner
                .property_edits(
                    TagNamespace {
                        package: "demo",
                        name: "demo"
                    },
                    b"sample",
                    1
                )?
                .is_empty()
        );
        assert!(scanner.prepare_property(b"sample", 1, "x", "y").is_err());
        assert!(scanner.node_edits(b"sample")?.is_empty());
        assert!(
            scanner
                .prepare_node_edit(b"sample", 1, NodeAction::SetContents, "name")
                .is_err()
        );
        assert!(
            scanner
                .prepare_create(
                    TagNamespace {
                        package: "demo",
                        name: "demo"
                    },
                    b"sample",
                    0,
                    "demo.text",
                    &[]
                )
                .is_err()
        );
        scanner.scan("input.txt", b"sample")?;
        Ok(())
    }
}
