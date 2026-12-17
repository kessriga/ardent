//! Ask a format plugin to move several definitions together and repair their callers.
pub use super::semantic_move::exports::ardent::format::related_moves::{
    CallerRequest, Extent, Kind, Pair, QueryGroup, Repair, RepairRequest, Transfer,
};
use super::semantic_move::exports::ardent::format::related_moves::{Guest, GuestIndices};
use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, RuntimeError, diagnostic,
    semantic_move::{Document, Plan, Request},
};
use crate::FormatPlugin;

impl Instance {
    fn related_api(&mut self) -> wasmtime::Result<Option<Guest>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/related-moves@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let api = GuestIndices::new(&self.component.instance_pre(&self.store))?
            .load(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(api))
    }
}

impl FormatPlugin {
    /// Ask for binding queries and identify transfers that need dependency repairs.
    /// Check each group against the corresponding subtree before answering its queries.
    ///
    /// # Errors
    /// Returns an error if the plugin lacks this interface or cannot process the batch.
    pub fn related_queries(
        &self,
        files: &[Document],
        movements: &[Request],
    ) -> Result<Vec<QueryGroup>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let Some(api) = i.related_api()? else {
                    return Ok(Err("Missing related Move support".to_string()));
                };
                api.call_query_batch(&mut i.store, files, movements)
            })
        })?
        .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))
    }

    /// Prepare one dependency repair plan per request for a single destination.
    /// Check each plan against its own answers and permissions before applying it.
    ///
    /// # Errors
    /// Returns an error if the plugin cannot prepare the batch, returns the wrong
    /// number of plans or names an invalid property.
    pub fn related_repairs(
        &self,
        files: &[Document],
        requests: &[RepairRequest],
    ) -> Result<Vec<Plan>, RuntimeError> {
        let mut plans = self
            .with_runtime(|runtime| {
                runtime.call(|i| {
                    let Some(api) = i.related_api()? else {
                        return Ok(Err("Missing related Move support".to_string()));
                    };
                    api.call_prepare_batch(&mut i.store, files, requests)
                })
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        if plans.len() != requests.len() {
            return Err(RuntimeError::Invalid(
                "Missing or unexpected trait Move repair plan",
            ));
        }
        for plan in &mut plans {
            self.qualify_repair_properties(plan)?;
        }
        Ok(plans)
    }

    /// Propose transfers between two files in pair order. A rejected batch returns `None`.
    ///
    /// # Errors
    /// Returns an error if a file exceeds the input limit or the plugin call fails.
    pub fn related_moves(
        &self,
        source: &[u8],
        destination: &[u8],
        pairs: &[Pair],
    ) -> Result<Option<Vec<Transfer>>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES || destination.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let Some(api) = i.related_api()? else {
                    return Ok(None);
                };
                api.call_propose(&mut i.store, source, destination, pairs)
            })
        })
    }

    /// Propose caller edits for one file in request order. A rejected file returns `None`.
    ///
    /// # Errors
    /// Returns an error if the source or a target exceeds the input limit or the plugin call fails.
    pub fn related_callers(
        &self,
        source: &[u8],
        requests: &[CallerRequest],
    ) -> Result<Option<Vec<Repair>>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES
            || requests.iter().any(|r| r.target.len() > MAX_SOURCE_BYTES)
        {
            return Err(RuntimeError::Invalid(
                "trait caller exceeds action input limit",
            ));
        }
        self.with_runtime(|runtime| {
            runtime.call(|i| {
                let Some(api) = i.related_api()? else {
                    return Ok(None);
                };
                api.call_callers(&mut i.store, source, requests)
            })
        })
    }
}
