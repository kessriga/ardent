use super::{CALL_FUEL, MAX_SOURCE_BYTES, RuntimeError};
use crate::FormatPlugin;

wasmtime::component::bindgen!({path:"../../wit",world:"source-move-parameters"});
pub use exports::ardent::format::move_parameters::{Extent, Parameter, Substitution};

impl FormatPlugin {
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
                if i.component
                    .get_export_index(&mut i.store, None, "ardent:format/move-parameters@0.1.0")
                    .is_none()
                {
                    return Ok(Vec::new());
                }
                let api = SourceMoveParameters::new(&mut i.store, &i.component)?;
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
