//! Bind the active format's pure node functions to one document revision.
use std::collections::{BTreeMap, btree_map::Entry};
use std::sync::OnceLock;

use ardent_core::outline::Outline;

use super::computed::{Scalar, ScalarType, Signature};
use super::{CALL_FUEL, MAX_SOURCE_BYTES, RuntimeError, diagnostic};
use crate::FormatPlugin;

wasmtime::component::bindgen!({ path: "../../wit", world: "source-node-functions" });
use exports::ardent::format::node_functions as guest;

const INTERFACE: &str = "ardent:format/node-functions@0.1.0";

struct Function {
    local: String,
    signature: Signature,
    results: OnceLock<Result<BTreeMap<u32, Scalar>, String>>,
}

/// The source bytes and scanner identities used by calls from CEL. Each function
/// runs once on first use, including when a formula calls it on several children.
pub struct NodeFunctions {
    plugin: FormatPlugin,
    source: Vec<u8>,
    indices: Vec<Option<u32>>,
    source_nodes: usize,
    entries: BTreeMap<String, Function>,
}

impl NodeFunctions {
    /// Bind source functions for declaration checks before a document exists.
    pub fn declared_signatures(plugin: &FormatPlugin) -> Result<Vec<Signature>, RuntimeError> {
        Ok(Self::bind(&plugin.name, Self::declarations(plugin)?)?
            .into_values()
            .map(|function| function.signature)
            .collect())
    }

    pub fn for_document(
        plugin: &FormatPlugin,
        source: &[u8],
        outline: &Outline,
    ) -> Result<Option<Self>, RuntimeError> {
        let declarations = Self::declarations(plugin)?;
        if declarations.is_empty() {
            return Ok(None);
        }
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid(
                "node function input exceeds format limits",
            ));
        }
        let entries = Self::bind(&plugin.name, declarations)?;
        let mut source_nodes = 0u32;
        let mut indices = Vec::with_capacity(outline.nodes.len());
        for (index, node) in outline.nodes.iter().enumerate() {
            let scanner_index = if index > 0 && node.source_range().is_some() {
                let current = source_nodes;
                source_nodes = current
                    .checked_add(1)
                    .ok_or(RuntimeError::Invalid("too many source nodes"))?;
                Some(current)
            } else {
                None
            };
            indices.push(scanner_index);
        }
        Ok(Some(Self {
            plugin: plugin.clone(),
            source: source.to_vec(),
            indices,
            source_nodes: source_nodes as usize,
            entries,
        }))
    }

    fn declarations(plugin: &FormatPlugin) -> Result<Vec<guest::Declaration>, RuntimeError> {
        plugin.with_runtime(|runtime| {
            runtime.call(|i| {
                if i.component
                    .get_export_index(&mut i.store, None, INTERFACE)
                    .is_none()
                {
                    return Ok(Vec::new());
                }
                let api = SourceNodeFunctions::new(&mut i.store, &i.component)?;
                i.store.set_fuel(CALL_FUEL)?;
                api.ardent_format_node_functions()
                    .call_describe(&mut i.store)
            })
        })
    }

    fn bind(
        package: &str,
        declarations: Vec<guest::Declaration>,
    ) -> Result<BTreeMap<String, Function>, RuntimeError> {
        if declarations.len() > 64 {
            return Err(RuntimeError::Invalid(
                "node function input exceeds format limits",
            ));
        }
        let namespace = package.replace('-', "_");
        let mut entries = BTreeMap::new();
        for declaration in declarations {
            let local = declaration.name;
            if local.len() > 128
                || !local.starts_with(|c: char| c.is_ascii_alphabetic())
                || !local
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                return Err(RuntimeError::Invalid("invalid CEL function name"));
            }
            let returns = match declaration.returns {
                guest::ScalarType::Integer => ScalarType::Integer,
                guest::ScalarType::Boolean => ScalarType::Boolean,
                guest::ScalarType::Text => ScalarType::Text,
            };
            let name = format!("{namespace}.{local}");
            let Entry::Vacant(slot) = entries.entry(name.clone()) else {
                return Err(RuntimeError::Invalid("duplicate CEL function name"));
            };
            slot.insert(Function {
                local,
                signature: Signature { name, returns },
                results: OnceLock::new(),
            });
        }
        Ok(entries)
    }

    /// A provider revision can change the meaning of an otherwise identical signature.
    pub fn revision(&self) -> &str {
        &self.plugin.revision_hash
    }

    pub fn signatures(&self) -> Vec<Signature> {
        self.entries.values().map(|f| f.signature.clone()).collect()
    }

    pub(super) fn lookup(&self, name: &str, node: u32) -> Result<&Scalar, String> {
        let function = self
            .entries
            .get(name)
            .ok_or_else(|| format!("unknown function {name}"))?;
        let missing = || format!("{name} is unavailable on this node");
        let index = self
            .indices
            .get(node as usize)
            .copied()
            .flatten()
            .ok_or_else(missing)?;
        function
            .results
            .get_or_init(|| self.evaluate(function).map_err(|e| e.to_string()))
            .as_ref()
            .map_err(Clone::clone)?
            .get(&index)
            .ok_or_else(missing)
    }

    fn evaluate(&self, function: &Function) -> Result<BTreeMap<u32, Scalar>, RuntimeError> {
        let rows = self
            .plugin
            .with_runtime(|runtime| {
                runtime.call(|i| {
                    let api = SourceNodeFunctions::new(&mut i.store, &i.component)?;
                    i.prepare()?;
                    i.store.set_fuel(CALL_FUEL)?;
                    api.ardent_format_node_functions().call_evaluate(
                        &mut i.store,
                        &function.local,
                        &self.source,
                    )
                })
            })?
            .map_err(|e| RuntimeError::Failure(diagnostic::summary(e)))?;
        let mut results = BTreeMap::new();
        let mut budget = MAX_SOURCE_BYTES / self.entries.len();
        for row in rows {
            if row.node as usize >= self.source_nodes {
                return Err(RuntimeError::Invalid(
                    "node function returned an unknown node",
                ));
            }
            let (value, size) = match (function.signature.returns, row.value) {
                (ScalarType::Integer, guest::Scalar::Integer(v)) => (Scalar::Integer(v), 0),
                (ScalarType::Boolean, guest::Scalar::Boolean(v)) => (Scalar::Boolean(v), 0),
                (ScalarType::Text, guest::Scalar::Text(v)) => {
                    let len = v.len();
                    (Scalar::Text(v), len)
                }
                _ => {
                    return Err(RuntimeError::Invalid(
                        "node function returned the wrong type",
                    ));
                }
            };
            budget = budget
                .checked_sub(size + size_of::<(u32, Scalar)>())
                .ok_or(RuntimeError::Invalid(
                    "node function results exceed format limits",
                ))?;
            if results.insert(row.node, value).is_some() {
                return Err(RuntimeError::Invalid(
                    "node function returned a duplicate node",
                ));
            }
        }
        Ok(results)
    }
}
