use ardent_core::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Registry, Runtime, RuntimeError};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-primary-property-edits" });

impl Runtime {
    pub(super) fn primary_property_edits(
        &mut self,
        format: &str,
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
                format,
                &declaration.tag,
                declaration.property,
                &mut budget,
            )?;
            result.push((format!("{format}.{}", declaration.tag), edit));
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
        if property != "root.name" && !self.member_keys(format, tag, budget)?.contains(&property) {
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
