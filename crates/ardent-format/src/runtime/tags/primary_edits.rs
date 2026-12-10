use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};
use ardent_core::tags::FormatTag;
use std::collections::BTreeMap;

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Registry, Runtime, RuntimeError, TagNamespace};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-primary-property-edits" });

impl Runtime {
    pub(super) fn primary_property_edits(
        &mut self,
        names: TagNamespace<'_>,
        registry: &Registry<'_>,
    ) -> Result<Vec<(String, NodeEditDeclaration)>, RuntimeError> {
        let declarations = self.call(|i| {
            if i.component
                .get_export_index(
                    &mut i.store,
                    None,
                    "ardent:format/primary-property-edits@0.1.0",
                )
                .is_none()
            {
                return Ok(Vec::new());
            }
            let bindings = SourcePrimaryPropertyEdits::new(&mut i.store, &i.component)?;
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            bindings
                .ardent_format_primary_property_edits()
                .call_declarations(&mut i.store)
        })?;
        let mut budget = MAX_SOURCE_BYTES;
        let mut result = Vec::new();
        for declaration in declarations {
            let edit = registry.primary_property(
                names.name,
                &declaration.tag,
                names.property(&declaration.property)?,
                &mut budget,
            )?;
            result.push((format!("{}.{}", names.name, declaration.tag), edit));
        }
        Ok(result)
    }
}

impl Registry<'_> {
    pub(super) fn primary_property(
        &self,
        format: &str,
        tag: &str,
        property: String,
        budget: &mut usize,
    ) -> Result<NodeEditDeclaration, RuntimeError> {
        if !self.members.contains_key(tag) {
            return Err(RuntimeError::Invalid(
                "primary property edit for an unknown tag",
            ));
        }
        if property != "system.root.name"
            && !self.member_keys(format, tag, budget)?.contains(&property)
        {
            return Err(RuntimeError::Invalid(
                "primary edit must name a property of the tag",
            ));
        }
        Ok(NodeEditDeclaration {
            action: PrimaryAction::SetProperty(property),
            editor: ArgumentEditor::SingleLine,
        })
    }
}

pub(super) fn install_primary_edit(
    tags: &mut BTreeMap<String, FormatTag>,
    owner: &str,
    edit: NodeEditDeclaration,
) -> Result<(), RuntimeError> {
    let tag = tags.get_mut(owner).ok_or(RuntimeError::Invalid(
        "node edit declared on an unknown tag",
    ))?;
    if !tag.is_node {
        return Err(RuntimeError::Invalid(
            "a format mixin cannot declare a primary node edit",
        ));
    }
    if tag.edit_action.is_some() {
        return Err(RuntimeError::Invalid("duplicate default node edit"));
    }
    tag.edit_action = Some(edit);
    Ok(())
}
