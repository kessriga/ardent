//! Execute project formulas in a metered CEL interpreter. Each instance owns one compiled expression.
use std::path::Path;
use std::sync::Arc;

use wasmtime::component::InstancePre;
use wasmtime::{CacheConfig, Store};

use super::{HostState, RuntimeError, compile_component, diagnostic, limited_store};

wasmtime::component::bindgen!({ path: "../../wit/computed", world: "computed" });

const FUEL: u64 = 40_000_000;
const EXPRESSION_BYTES: usize = 16 * 1024;
pub const INPUT_BYTES: usize = 1024 * 1024;

/// The embedded interpreter, compiled once and shared by this project's formulas.
#[derive(Clone)]
pub struct CelEngine(Arc<InstancePre<HostState>>);

impl CelEngine {
    pub fn new(cache_dir: Option<&Path>) -> Result<Self, RuntimeError> {
        let cache = cache_dir.map(|dir| {
            let mut cache = CacheConfig::new();
            cache.with_directory(dir);
            cache
        });
        Ok(Self(Arc::new(compile_component(
            include_bytes!("computed.wasm"),
            cache,
            |_| Ok(()),
        )?)))
    }

    pub fn compile(&self, expression: &str) -> Result<Formula, String> {
        if expression.len() > EXPRESSION_BYTES {
            return Err("CEL expression exceeds 16 KiB".into());
        }
        let (active, inputs) = self.instantiate(expression)?;
        Ok(Formula {
            engine: self.clone(),
            expression: expression.to_owned(),
            inputs,
            active: Some(active),
        })
    }

    fn instantiate(&self, expression: &str) -> Result<(Active, FormulaInputs), String> {
        let pre = &self.0;
        let mut store = limited_store(pre.engine()).map_err(|e| diagnostic::runtime(&e))?;
        store.set_fuel(FUEL).map_err(|e| diagnostic::runtime(&e))?;
        let instance = pre
            .instantiate(&mut store)
            .map_err(|e| diagnostic::runtime(&e))?;
        let bindings = Computed::new(&mut store, &instance).map_err(|e| diagnostic::runtime(&e))?;
        let inputs = bindings
            .call_compile(&mut store, expression)
            .map_err(|e| diagnostic::runtime(&e))??;
        Ok((
            (store, bindings),
            FormulaInputs {
                node: inputs.node,
                descendants: inputs.descendants,
                properties: inputs.properties,
                views: inputs.views,
            },
        ))
    }
}

type Active = (Store<HostState>, Computed);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FormulaInputs {
    pub node: bool,
    pub descendants: bool,
    pub properties: bool,
    pub views: bool,
}

pub struct Formula {
    engine: CelEngine,
    expression: String,
    inputs: FormulaInputs,
    active: Option<Active>,
}

impl Formula {
    pub fn inputs(&self) -> FormulaInputs {
        self.inputs
    }

    /// Evaluate with a JSON object containing the input node and its descendants.
    pub fn evaluate(&mut self, input: &str) -> Result<String, String> {
        if input.len() > INPUT_BYTES {
            return Err("CEL input exceeds 1 MiB".into());
        }
        let (mut store, bindings) = match self.active.take() {
            Some(active) => active,
            None => self.engine.instantiate(&self.expression)?.0,
        };
        store.set_fuel(FUEL).map_err(|e| diagnostic::runtime(&e))?;
        let result = bindings
            .call_evaluate(&mut store, input)
            .map_err(|e| diagnostic::runtime(&e))?;
        // A trap invalidates the guest instance, while an ordinary CEL error permits another call.
        self.active = Some((store, bindings));
        result
    }
}
