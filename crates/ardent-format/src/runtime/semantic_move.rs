use super::{CALL_FUEL, RuntimeError, diagnostic};
use crate::FormatPlugin;
wasmtime::component::bindgen!({path:"../../wit",world:"semantic-relocation"});
pub use exports::ardent::format::semantic_move::{
    Document, Fact, ImportTarget, PathSyntax, Plan, Query, QueryKind, Repair, RepairKind, Request,
    Span,
};

impl FormatPlugin {
    pub fn move_destinations(
        &self,
        files: &[Document],
        movements: &[Request],
    ) -> Result<Vec<bool>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let binding = SemanticRelocation::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                binding
                    .ardent_format_semantic_move()
                    .call_eligible(&mut i.store, files, movements)
            })
        })?
        .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))
    }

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
        let mut plan = self
            .with_runtime(|runtime| {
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
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        for change in &mut plan.changes {
            if let RepairKind::Visibility(property) = &mut change.kind {
                *property = self.tag_namespace().provider_property(property)?;
            }
        }
        Ok(plan)
    }
}
