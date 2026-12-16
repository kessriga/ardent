use super::{CALL_FUEL, Instance, MAX_SOURCE_BYTES, RuntimeError};
use crate::FormatPlugin;

wasmtime::component::bindgen!({
    path: "../../wit",
    world: "source-move-parameters",
    additional_derives: [PartialEq, Eq, PartialOrd, Ord],
});
pub use exports::ardent::format::move_parameters::{Extent, Parameter, Substitution};

impl Instance {
    fn parameter_api(&mut self) -> wasmtime::Result<Option<SourceMoveParameters>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/move-parameters@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        SourceMoveParameters::new(&mut self.store, &self.component).map(Some)
    }
}

impl FormatPlugin {
    pub fn supports_move_parameters(&self) -> Result<bool, RuntimeError> {
        self.with_runtime(|runtime| runtime.call(|i| Ok(i.parameter_api()?.is_some())))
    }

    pub fn move_parameters(
        &self,
        source: &[u8],
        selected: Extent,
        parameters: &[Parameter],
        resolved: &[Extent],
    ) -> Result<Vec<Substitution>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let Some(api) = i.parameter_api()? else {
                    return Ok(Vec::new());
                };
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                api.ardent_format_move_parameters().call_propose(
                    &mut i.store,
                    source,
                    selected,
                    parameters,
                    resolved,
                )
            })
        })
    }
}
