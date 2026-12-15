use super::{CALL_FUEL, RuntimeError, diagnostic};
use crate::FormatPlugin;
wasmtime::component::bindgen!({path:"../../wit",world:"semantic-relocation"});
pub use exports::ardent::format::semantic_move::*;

impl FormatPlugin {
    pub fn move_queries(
        &self,
        files: &[Document],
        movement: &Request,
    ) -> Result<Vec<Query>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let binding = SemanticRelocation::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                binding
                    .ardent_format_semantic_move()
                    .call_queries(&mut i.store, files, movement)
            })
        })?
        .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))
    }

    pub fn move_repairs(
        &self,
        files: &[Document],
        movement: &Request,
        answers: &[Fact],
    ) -> Result<Plan, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let binding = SemanticRelocation::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                binding.ardent_format_semantic_move().call_prepare(
                    &mut i.store,
                    files,
                    movement,
                    answers,
                )
            })
        })?
        .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))
    }
}
