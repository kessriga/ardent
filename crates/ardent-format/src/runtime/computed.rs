//! Execute project formulas in a metered CEL interpreter. Each instance owns one compiled expression.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use super::node_functions::NodeFunctions;
use super::value::ValuePlugins;
use ardent_core::commands::Operation;
use ardent_core::tags::ValueType;
use thiserror::Error;
use wasmtime::component::{InstancePre, Linker};
use wasmtime::{CacheConfig, Store, StoreContextMut, Trap};

use super::{HostState, RuntimeError, compile_component, diagnostic, limited_store};

wasmtime::component::bindgen!({
    path: "../../wit/computed",
    world: "computed",
    additional_derives: [PartialEq, Eq, PartialOrd, Ord, Hash],
});
use ardent::computed::types::EvaluationError;
pub use ardent::computed::types::{FactInputs, Inputs as FormulaInputs, Scalar, ScalarType};

fn link_functions(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    let mut imports = linker.instance("ardent:computed/functions@0.1.0")?;
    imports.func_wrap(
        "value-call",
        |mut store: StoreContextMut<'_, HostState>,
         (kind, op, input): (String, Option<String>, String)| {
            let mut fuel = store
                .get_fuel()?
                .checked_sub(input.len() as u64 + 100)
                .ok_or(Trap::OutOfFuel)?;
            let result = store
                .data()
                .values
                .call(&kind, &input, op.as_deref(), &mut fuel)
                .map(|(text, fields)| (text, fields.into_iter().collect::<Vec<_>>()))
                .map_err(|e| e.to_string());
            store.set_fuel(fuel)?;
            Ok((result,))
        },
    )?;
    imports.func_wrap(
        "invoke",
        |mut store: StoreContextMut<'_, HostState>, (name, node): (String, u32)| {
            let functions = store.data().node_functions.clone();
            let result = functions
                .as_ref()
                .ok_or_else(|| "no format functions for this document".to_owned())
                .and_then(|functions| functions.lookup(&name, node));
            let size = match &result {
                Ok(Scalar::Text(s)) | Err(s) => s.len(),
                _ => 8,
            };
            let remaining = store
                .get_fuel()?
                .checked_sub(size as u64 + 100)
                .ok_or(Trap::OutOfFuel)?;
            store.set_fuel(remaining)?;
            let digest = &mut store.data_mut().function_results;
            name.hash(digest);
            result.hash(digest);
            Ok((result.cloned(),))
        },
    )
}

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
    #[error("formula needs a value for this property")]
    MissingInput,
    #[error("{0}")]
    MissingNodeInput(String),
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
            EvaluationError::MissingInput => Self::MissingInput,
            EvaluationError::MissingNodeInput(reason) => Self::MissingNodeInput(reason),
        }
    }
}

/// The embedded interpreter, compiled once and shared by this project's formulas.
#[derive(Clone)]
pub struct CelEngine(Arc<InstancePre<HostState>>, ValuePlugins);

impl CelEngine {
    pub fn new(cache_dir: Option<&Path>) -> Result<Self, RuntimeError> {
        let cache = cache_dir.map(|dir| {
            let mut cache = CacheConfig::new();
            cache.with_directory(dir);
            cache
        });
        Ok(Self(
            Arc::new(compile_component(
                include_bytes!("computed.wasm"),
                cache,
                link_functions,
            )?),
            ValuePlugins::default(),
        ))
    }

    pub fn with_values(&self, values: ValuePlugins) -> Self {
        Self(self.0.clone(), values)
    }

    pub fn compile(&self, expression: &str) -> Result<Formula, CelError> {
        self.compile_with_functions(expression, &[])
    }

    /// Compile against the functions declared by the document's format plugin.
    pub fn compile_with_functions(
        &self,
        expression: &str,
        signatures: &[Signature],
    ) -> Result<Formula, CelError> {
        if expression.len() > EXPRESSION_BYTES {
            return Err(CelError::ExpressionTooLarge);
        }
        let mut remaining = FUEL;
        let (active, inputs) = self.instantiate(expression, signatures, &mut remaining)?;
        Ok(Formula {
            engine: self.clone(),
            expression: expression.to_owned(),
            signatures: signatures.to_vec(),
            inputs,
            active: Some(active),
            analysis: None,
        })
    }

    fn instantiate(
        &self,
        expression: &str,
        signatures: &[Signature],
        remaining: &mut u64,
    ) -> Result<(Active, FormulaInputs), CelError> {
        let pre = &self.0;
        let mut store = limited_store(pre.engine())?;
        let (bindings, inputs) = metered(&mut store, remaining, |store| {
            let instance = pre.instantiate(&mut *store)?;
            let bindings = Computed::new(&mut *store, &instance)?;
            let operations = self.1.operations();
            let effects = Operation::function_names();
            let inputs =
                bindings.call_compile(store, expression, signatures, &operations, &effects)?;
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
    signatures: Vec<Signature>,
    inputs: FormulaInputs,
    active: Option<Active>,
    analysis: Option<Active>,
}

impl Formula {
    /// A trap discards the instance. Recompile it before sharing the formula with a new document.
    pub fn needs_recovery(&self) -> bool {
        self.active.is_none()
    }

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
        self.evaluate_with_functions(input, remaining, None, None)?
            .ok_or(CelError::UnsupportedResult)
    }

    /// Compare the format results read by the last evaluation across two document revisions.
    pub fn format_result_hash(&self) -> u64 {
        self.active
            .as_ref()
            .map_or(0, |(store, _)| store.data().function_results.finish())
    }

    /// Evaluate with the node functions for this source revision and charge the caller's budget.
    /// Omit the result type only for callers that expect an unquoted scalar spelling.
    pub fn evaluate_with_functions(
        &mut self,
        input: &str,
        remaining: &mut u64,
        functions: Option<Arc<NodeFunctions>>,
        kind: impl Into<Option<ValueType>>,
    ) -> Result<Option<String>, CelError> {
        self.evaluate_property(
            input,
            remaining,
            functions,
            kind.into(),
            None,
            InputMode::Actual,
        )
    }

    /// Draft checks reuse their own interpreter so a trap leaves the live formula intact.
    /// Append property reads even when a calculation fails.
    pub fn evaluate_property(
        &mut self,
        input: &str,
        remaining: &mut u64,
        functions: Option<Arc<NodeFunctions>>,
        kind: Option<ValueType>,
        reads: Option<&mut Vec<String>>,
        mode: InputMode,
    ) -> Result<Option<String>, CelError> {
        let instance = match &mode {
            InputMode::Actual => &mut self.active,
            InputMode::Unknown | InputMode::Answer(_) => &mut self.analysis,
        };
        if let Some((store, _)) = instance {
            store.data_mut().function_results = DefaultHasher::new();
        }
        let answer_bytes = match &mode {
            InputMode::Answer(text) => text.len(),
            _ => 0,
        };
        if input.len().saturating_add(answer_bytes) > INPUT_BYTES {
            return Err(CelError::InputTooLarge);
        }
        if *remaining == 0 {
            return Err(CelError::ExecutionLimit);
        }
        let (mut store, bindings) = match instance.take() {
            Some(active) => active,
            None => {
                self.engine
                    .instantiate(&self.expression, &self.signatures, remaining)?
                    .0
            }
        };
        store.data_mut().values = self.engine.1.clone();
        store.data_mut().node_functions = functions;
        let result = metered(&mut store, remaining, |store| {
            bindings.call_evaluate(
                store,
                input,
                &match kind {
                    None => ResultType::Scalar,
                    Some(list) if list.item_type().is_some() => ResultType::Items,
                    Some(ValueType::Range) => ResultType::Range,
                    Some(ValueType::Integer | ValueType::BoundedInteger(_)) => ResultType::Integer,
                    Some(ValueType::Number) => ResultType::Number,
                    Some(ValueType::Boolean) => ResultType::Boolean,
                    Some(ValueType::Dyn | ValueType::Value) => ResultType::JsonScalar,
                    Some(ValueType::Plugin(name)) => ResultType::Plugin(name.to_string()),
                    Some(_) => ResultType::Text,
                },
                reads.is_some(),
                &mode,
            )
        })?;
        // Only a trap invalidates the guest. An ordinary CEL error leaves it ready for another call.
        store.data_mut().node_functions = None;
        *instance = Some((store, bindings));
        if let Some(reads) = reads {
            reads.extend(result.reads);
        }
        result.value.map_err(Into::into)
    }
}
