use std::collections::{BTreeMap, BTreeSet};

use super::tags::Registry;
use crate::CreationOffers;
use ardent_core::actions::{CreateGrant, CreateSignature, CreationInputs};
use ardent_core::tags::FormatTag;
mod drafts;

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, TagNamespace, diagnostic,
    source_node_index,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-actions-with-slots" });
use exports::ardent::format::{creation_slots, source_creation};
use source_creation::{Insertion, Signature};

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

    fn source_actions(&mut self) -> wasmtime::Result<Option<source_creation::Guest>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/source-creation@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let bindings =
            source_creation::GuestIndices::new(&self.component.instance_pre(&self.store))?
                .load(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
    fn prepare_insertion(
        &mut self,
        source: &[u8],
        parent: Option<u32>,
        child: &str,
        slots: &[Option<&str>],
    ) -> wasmtime::Result<Result<Insertion, String>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/creation-slots@0.1.0")
            .is_some()
        {
            let api = creation_slots::GuestIndices::new(&self.component.instance_pre(&self.store))?
                .load(&mut self.store, &self.component)?;
            self.prepare()?;
            self.store.set_fuel(CALL_FUEL)?;
            let values: Vec<_> = slots.iter().map(|value| value.map(str::to_owned)).collect();
            return api.call_prepare(&mut self.store, source, parent, child, &values);
        }
        let Some(api) = self.source_actions()? else {
            return Ok(Err("format does not support source creation".into()));
        };
        let Some(values) = legacy_arguments(slots) else {
            return Ok(Err(
                "This format needs creation-slots to omit an input before a supplied value".into(),
            ));
        };
        api.call_prepare(&mut self.store, source, parent, child, &values)
    }
}

/// Earlier components can express omission only at the end of the signature.
fn legacy_arguments(slots: &[Option<&str>]) -> Option<Vec<String>> {
    let len = slots.iter().rposition(Option::is_some).map_or(0, |i| i + 1);
    slots[..len]
        .iter()
        .map(|value| value.map(str::to_owned))
        .collect()
}

impl Runtime {
    pub(super) fn add_create_grants(
        &mut self,
        names: TagNamespace<'_>,
        types: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let grants = self.call(|i| match i.source_actions()? {
            Some(bindings) => bindings.call_grants(&mut i.store),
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
                Some(bindings) => bindings.call_signatures(&mut i.store, source, parent),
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

    pub(crate) fn prepare_creation(
        &mut self,
        names: TagNamespace<'_>,
        source: &[u8],
        parent: usize,
        inputs: &CreationInputs<'_>,
    ) -> Result<(usize, Vec<u8>), RuntimeError> {
        let child_type = inputs.signature().child_type.as_str();
        let (mut offers, wire_child) =
            self.bound_offers(names, source, parent, Some(child_type))?;
        if let Some(reason) = offers.rejected.remove(child_type) {
            return Err(RuntimeError::Action(reason));
        }
        let offer = offers.signatures.pop().ok_or(RuntimeError::Invalid(
            "creation choice has no supported property bindings",
        ))?;
        let slots = inputs.slots_for(&offer).map_err(RuntimeError::Action)?;
        let wire_child =
            wire_child.ok_or(RuntimeError::Invalid("missing selected creation signature"))?;
        let parent = source_node_index(source, parent)?;
        let result = self
            .call(|i| i.prepare_insertion(source, parent, &wire_child, slots))?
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
    use ardent_core::actions::Initialization;
    use std::error::Error;

    #[test]
    fn optional_inputs_keep_their_slots_across_the_component_boundary() -> Result<(), Box<dyn Error>>
    {
        let mut scanner =
            Runtime::compile(include_bytes!("../../tests/components/test-creation.wasm"))?;
        let names = TagNamespace {
            package: "probe",
            name: "probe",
        };
        let mut offers = scanner.creation_offers(names, b"sample", 0)?;
        assert!(offers.rejected.is_empty(), "{:?}", offers.rejected);
        let mut offer = offers.signatures.pop().ok_or("missing probe signature")?;
        for (flags, expected) in [
            ("--name=x", r#"[Some("x"), None, None, None]"#),
            ("--rank=4 --name=x", r#"[Some("x"), None, None, Some("4")]"#),
            (
                "--name=x --note= --rank=4",
                r#"[Some("x"), None, Some(""), Some("4")]"#,
            ),
            (
                "--active=false --name=x --note=ok --rank=0",
                r#"[Some("x"), Some("false"), Some("ok"), Some("0")]"#,
            ),
        ] {
            let flags: Vec<_> = flags.split_whitespace().map(str::to_owned).collect();
            let request = offer.named_request("root", "rev", &flags)?;
            let Initialization::Complete(inputs) = offer.resolve_values(&request.initialization)?
            else {
                return Err("missing required input".into());
            };
            assert_eq!(inputs.written().count(), flags.len());
            let (_, bytes) = scanner.prepare_creation(names, b"sample", 0, &inputs)?;
            assert_eq!(str::from_utf8(&bytes)?, expected);
        }
        let request =
            offer.named_request("root", "rev", &["--name=x".into(), "--active=".into()])?;
        assert!(offer.resolve_values(&request.initialization).is_err());

        offer.properties.swap(1, 2);
        let request =
            offer.named_request("root", "rev", &["--name=x".into(), "--note=ok".into()])?;
        let Initialization::Complete(inputs) = offer.resolve_values(&request.initialization)?
        else {
            return Err("missing required input".into());
        };
        assert!(
            matches!(scanner.prepare_creation(names, b"sample", 0, &inputs),
            Err(RuntimeError::Action(reason)) if reason.contains("inputs changed"))
        );
        Ok(())
    }

    #[test]
    fn earlier_components_receive_only_a_contiguous_prefix() {
        assert_eq!(legacy_arguments(&[None, None]), Some(vec![]));
        assert_eq!(
            legacy_arguments(&[Some("x"), Some(""), None]),
            Some(vec!["x".into(), "".into()])
        );
        assert_eq!(legacy_arguments(&[Some("x"), None, Some("4")]), None);
    }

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
                    context: Default::default(),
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
        assert!(scanner.content_edits(b"sample")?.is_empty());
        assert!(
            scanner
                .call(|i| i.prepare_insertion(b"sample", None, "demo.text", &[]))?
                .is_err()
        );
        scanner.scan("input.txt", b"sample")?;
        Ok(())
    }
}
