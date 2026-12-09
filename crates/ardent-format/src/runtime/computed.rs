//! Execute project formulas in a metered CEL interpreter. Each instance owns one compiled expression.
use std::path::Path;
use std::sync::Arc;

use thiserror::Error;
use wasmtime::component::InstancePre;
use wasmtime::{CacheConfig, Store, Trap};

use super::{HostState, RuntimeError, compile_component, diagnostic, limited_store};

wasmtime::component::bindgen!({
    path: "../../wit/computed",
    world: "computed",
    additional_derives: [PartialEq, Eq, PartialOrd, Ord],
});
pub use ardent::computed::types::{FactInputs, Inputs as FormulaInputs};

const FUEL: u64 = 40_000_000;
const EXPRESSION_BYTES: usize = 16 * 1024;
pub const INPUT_BYTES: usize = 1024 * 1024;

/// Failures a project can encounter when compiling or running a CEL expression.
#[derive(Debug, Error)]
pub enum CelError {
    #[error("CEL expression exceeds 16 KiB")]
    ExpressionTooLarge,
    #[error("CEL input exceeds 1 MiB")]
    InputTooLarge,
    #[error("CEL execution limit exceeded")]
    ExecutionLimit,
    #[error("{0}")]
    Compile(String),
    #[error("{0}")]
    Evaluation(String),
    #[error("expected text, an integer, a finite number or a boolean")]
    UnsupportedResult,
    #[error("{}", diagnostic::runtime(.0))]
    Runtime(wasmtime::Error),
}

impl From<wasmtime::Error> for CelError {
    fn from(error: wasmtime::Error) -> Self {
        match error.downcast_ref::<Trap>() {
            Some(Trap::OutOfFuel) => Self::ExecutionLimit,
            _ => Self::Runtime(error),
        }
    }
}

impl From<EvaluationError> for CelError {
    fn from(error: EvaluationError) -> Self {
        match error {
            EvaluationError::ExecutionLimit => Self::ExecutionLimit,
            EvaluationError::UnsupportedResult => Self::UnsupportedResult,
            EvaluationError::Failure(reason) => Self::Evaluation(reason),
        }
    }
}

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

    pub fn compile(&self, expression: &str) -> Result<Formula, CelError> {
        if expression.len() > EXPRESSION_BYTES {
            return Err(CelError::ExpressionTooLarge);
        }
        let mut remaining = FUEL;
        let (active, inputs) = self.instantiate(expression, &mut remaining)?;
        Ok(Formula {
            engine: self.clone(),
            expression: expression.to_owned(),
            inputs,
            active: Some(active),
        })
    }

    fn instantiate(
        &self,
        expression: &str,
        remaining: &mut u64,
    ) -> Result<(Active, FormulaInputs), CelError> {
        let pre = &self.0;
        let mut store = limited_store(pre.engine())?;
        let (bindings, inputs) = metered(&mut store, remaining, |store| {
            let instance = pre.instantiate(&mut *store)?;
            let bindings = Computed::new(&mut *store, &instance)?;
            let inputs = bindings.call_compile(store, expression)?;
            Ok((bindings, inputs))
        })?;
        Ok(((store, bindings), inputs.map_err(CelError::Compile)?))
    }
}

type Active = (Store<HostState>, Computed);

fn metered<T>(
    store: &mut Store<HostState>,
    remaining: &mut u64,
    run: impl FnOnce(&mut Store<HostState>) -> wasmtime::Result<T>,
) -> Result<T, CelError> {
    let allowance = FUEL.min(*remaining);
    if allowance == 0 {
        return Err(CelError::ExecutionLimit);
    }
    store.set_fuel(allowance)?;
    let result = run(store);
    *remaining -= allowance - store.get_fuel()?;
    result.map_err(Into::into)
}

pub struct Formula {
    engine: CelEngine,
    expression: String,
    inputs: FormulaInputs,
    active: Option<Active>,
}

impl Formula {
    pub fn inputs(&self) -> &FormulaInputs {
        &self.inputs
    }

    /// Evaluate with a JSON object containing the node facts requested during compilation.
    pub fn evaluate(&mut self, input: &str) -> Result<String, CelError> {
        let mut remaining = u64::MAX;
        self.evaluate_metered(input, &mut remaining)
    }

    /// Charge execution and recovery after a trap against the caller's remaining fuel.
    pub fn evaluate_metered(
        &mut self,
        input: &str,
        remaining: &mut u64,
    ) -> Result<String, CelError> {
        if input.len() > INPUT_BYTES {
            return Err(CelError::InputTooLarge);
        }
        if *remaining == 0 {
            return Err(CelError::ExecutionLimit);
        }
        let (mut store, bindings) = match self.active.take() {
            Some(active) => active,
            None => self.engine.instantiate(&self.expression, remaining)?.0,
        };
        let result = metered(&mut store, remaining, |store| {
            bindings.call_evaluate(store, input)
        })?;
        // Only a trap invalidates the guest. An ordinary CEL error leaves it ready for another call.
        self.active = Some((store, bindings));
        result.map_err(Into::into)
    }
}
