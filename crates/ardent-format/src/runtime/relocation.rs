use super::{CALL_FUEL, Instance, Runtime, RuntimeError, diagnostic, source_node_index};
use crate::FormatPlugin;
use ardent_core::outline::Outline;
use ardent_core::tags::{DeclarationValue, FormatTag};
use std::collections::{BTreeMap, BTreeSet};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-relocation" });
use exports::ardent::format::relocation::Receipt;
pub use exports::ardent::format::relocation::{Boundary, Selection};

impl Instance {
    fn relocation(&mut self) -> wasmtime::Result<Option<SourceRelocation>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/relocation@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let bindings = SourceRelocation::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
}

impl Runtime {
    pub(super) fn add_receipts(
        &mut self,
        format: &str,
        types: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let grants = self.call(|i| {
            let Some(bindings) = i.relocation()? else {
                return Ok(Vec::new());
            };
            bindings
                .ardent_format_relocation()
                .call_receipts(&mut i.store)
        })?;
        for Receipt { parent, children } in grants {
            let ids = children
                .iter()
                .map(|name| format!("{format}.{name}"))
                .collect::<BTreeSet<_>>();
            if ids.is_empty()
                || ids.len() != children.len()
                || ids.iter().any(|id| {
                    !types.get(id).is_some_and(|tag| tag.is_node) || id == &format!("{format}.file")
                })
            {
                return Err(RuntimeError::Invalid("invalid incoming subtree types"));
            }
            let owner = types
                .get_mut(&format!("{format}.{parent}"))
                .filter(|tag| tag.is_node)
                .ok_or(RuntimeError::Invalid("unknown receiving node type"))?;
            let value =
                DeclarationValue::List(ids.into_iter().map(DeclarationValue::Text).collect());
            if owner
                .fields
                .insert("system.node.receives".into(), value)
                .is_some()
            {
                return Err(RuntimeError::Invalid("duplicate subtree receipt"));
            }
        }
        Ok(())
    }
}

impl FormatPlugin {
    pub fn relocation(
        &self,
        source: &[u8],
        outline: &Outline,
        index: usize,
    ) -> Result<Option<Selection>, RuntimeError> {
        let Some(node) = source_node_index(source, index)? else {
            return Ok(None);
        };
        if outline.format_namespace() != Some(self.namespace.as_str()) {
            return Ok(None);
        }
        let selection = self
            .with_runtime(|runtime| {
                runtime.call(|i| {
                    let Some(bindings) = i.relocation()? else {
                        return Ok(Ok(None));
                    };
                    bindings
                        .ardent_format_relocation()
                        .call_select(&mut i.store, source, node)
                })
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        if let Some(s) = &selection {
            let range = s.start as usize..s.end as usize;
            if range.is_empty()
                || range.end > source.len()
                || outline.nodes.get(index).is_none_or(|n| n.range != range)
                || (!s.structural && s.semantic.is_none())
                || s.semantic.as_ref().is_some_and(|id| id.is_empty())
            {
                return Err(RuntimeError::Invalid(
                    "invalid relocation extent or operation",
                ));
            }
        }
        Ok(selection)
    }

    pub fn receiving_boundary(
        &self,
        source: &[u8],
        outline: &Outline,
        index: usize,
        payload: &[u8],
    ) -> Result<Option<Boundary>, RuntimeError> {
        let parent = source_node_index(source, index)?;
        source_node_index(payload, 0)?;
        if outline.format_namespace() != Some(self.namespace.as_str()) || payload.is_empty() {
            return Ok(None);
        }
        let boundary = self
            .with_runtime(|runtime| {
                runtime.call(|i| {
                    let Some(bindings) = i.relocation()? else {
                        return Ok(Ok(None));
                    };
                    bindings.ardent_format_relocation().call_insert(
                        &mut i.store,
                        source,
                        parent,
                        payload,
                    )
                })
            })?
            .map_err(|e| RuntimeError::Action(diagnostic::summary(e)))?;
        if let Some(b) = &boundary {
            let offset = b.offset as usize;
            if offset > source.len()
                || outline
                    .nodes
                    .get(index)
                    .is_none_or(|n| !(n.range.start..=n.range.end).contains(&offset))
                || !b
                    .prefix
                    .bytes()
                    .chain(b.suffix.bytes())
                    .all(|byte| byte.is_ascii_whitespace())
            {
                return Err(RuntimeError::Invalid("invalid subtree insertion boundary"));
            }
        }
        Ok(boundary)
    }
}
