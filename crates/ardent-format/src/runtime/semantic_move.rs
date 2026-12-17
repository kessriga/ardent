use super::{CALL_FUEL, Instance, RuntimeError, diagnostic};
use crate::FormatPlugin;
wasmtime::component::bindgen!({path:"../../wit",world:"related-semantic-relocation"});
pub use exports::ardent::format::semantic_move::{
    Document, Fact, ImportTarget, PathSyntax, Plan, Query, QueryKind, Repair, RepairKind, Request,
    Span,
};

use exports::ardent::format::semantic_move::{Guest, GuestIndices};

impl Instance {
    fn semantic_api(&mut self) -> wasmtime::Result<Guest> {
        let api = GuestIndices::new(&self.component.instance_pre(&self.store))?
            .load(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(api)
    }
}

impl FormatPlugin {
    pub fn move_destinations(
        &self,
        files: &[Document],
        movements: &[Request],
    ) -> Result<Vec<bool>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                i.semantic_api()?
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
                i.semantic_api()?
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
                    i.semantic_api()?
                        .call_prepare(&mut i.store, files, movement, answers)
                })
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        self.qualify_repair_properties(&mut plan)?;
        Ok(plan)
    }

    pub(super) fn qualify_repair_properties(&self, plan: &mut Plan) -> Result<(), RuntimeError> {
        for change in &mut plan.changes {
            if let RepairKind::Visibility(property) = &mut change.kind {
                *property = self.tag_namespace().provider_property(property)?;
            }
        }
        Ok(())
    }
}
