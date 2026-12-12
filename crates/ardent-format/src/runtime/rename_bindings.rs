use super::diagnostic;
use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-rename-bindings" });

impl Runtime {
    pub(crate) fn check_rename_binding(
        &mut self,
        source: &[u8],
        identifier_start: usize,
        new_name: &str,
        references: &[u32],
    ) -> Result<(), RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES || identifier_start >= source.len() {
            return Err(RuntimeError::Invalid("invalid source for binding rename"));
        }
        self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/rename-bindings@0.1.0")
                .is_none()
            {
                return Ok(Err(
                    "Update the format plugin to validate parameter renames".to_owned(),
                ));
            }
            let api = SourceRenameBindings::new(&mut i.store, &i.component)?;
            i.store.set_fuel(CALL_FUEL)?;
            api.ardent_format_rename_bindings().call_check(
                &mut i.store,
                source,
                identifier_start as u32,
                new_name,
                references,
            )
        })?
        .map_err(|err| RuntimeError::Action(diagnostic::summary(err)))
    }
}
