use super::{CALL_FUEL, Runtime, RuntimeError, diagnostic, source_node_index};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-placement-discovery" });

impl Runtime {
    pub(crate) fn independent_siblings(
        &mut self,
        source: &[u8],
        siblings: &[usize],
    ) -> Result<Option<bool>, RuntimeError> {
        let mut indices = Vec::with_capacity(siblings.len());
        for &sibling in siblings {
            let Some(index) = source_node_index(source, sibling)? else {
                return Ok(None);
            };
            indices.push(index);
        }
        self.call(|i| {
            let has =
                |store: &mut _, name| i.component.get_export_index(store, None, name).is_some();
            if !has(&mut i.store, "ardent:format/sibling-placement@0.1.0") {
                return Ok(Ok(None));
            }
            if !has(&mut i.store, "ardent:format/placement-discovery@0.1.0") {
                return Ok(Ok(Some(false)));
            }
            let bindings = SourcePlacementDiscovery::new(&mut i.store, &i.component)?;
            i.prepare()?;
            i.store.set_fuel(CALL_FUEL)?;
            Ok(bindings
                .ardent_format_placement_discovery()
                .call_independent(&mut i.store, source, &indices)?
                .map(Some))
        })?
        .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))
    }
}
