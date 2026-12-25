//! Execute project formulas in a metered CEL interpreter. Each instance owns one compiled expression.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

use super::node_functions::NodeFunctions;
use super::value::ValuePlugins;
use ardent_core::commands::Operation;
use ardent_core::tags::{DependencyError, ValueType};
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
pub use ardent::computed::types::{
    Atom, Declaration, DeclaredType, EntityKind, MapKind, MapRequest, Scalar, ScalarType, Usage,
};

impl From<ValueType> for DeclaredType {
    fn from(kind: ValueType) -> Self {
        let element = kind.item_type();
        let item = match element.unwrap_or(kind) {
            ValueType::Boolean => Atom::Boolean,
            ValueType::Integer | ValueType::BoundedInteger(_) => Atom::Integer,
            ValueType::Number => Atom::Number,
            ValueType::Range => Atom::Range,
            ValueType::Plugin(id) => Atom::Plugin(id.to_string()),
            ValueType::Dyn | ValueType::Value => Atom::Dynamic,
            _ => Atom::Text,
        };
        Self {
            item,
            is_list: element.is_some(),
        }
    }
}

impl From<DeclaredType> for ResultType {
    fn from(declared: DeclaredType) -> Self {
        if declared.is_list {
            return Self::Items;
        }
        match declared.item {
            Atom::Integer => Self::Integer,
            Atom::Number => Self::Number,
            Atom::Boolean => Self::Boolean,
            Atom::Entity(_) | Atom::Text => Self::Text,
            Atom::Range => Self::Range,
            Atom::Dynamic => Self::JsonScalar,
            Atom::Plugin(name) => Self::Plugin(name),
        }
    }
}

impl MapRequest {
    /// A single key can narrow the set of declarations to visit.
    pub fn key(&self) -> Option<&str> {
        match self {
            Self::Contains(key) | Self::Key(key) => Some(key),
            Self::Remaining(_) => None,
        }
    }

    /// The guest lists the values it already holds in sorted order.
    pub fn includes(&self, name: &str) -> bool {
        match self {
            Self::Contains(key) | Self::Key(key) => key == name,
            Self::Remaining(cached) => cached
                .binary_search_by(|key| key.as_str().cmp(name))
                .is_err(),
        }
    }
}

/// A map belongs to one evaluation. Whole-map reads retain all dependency and error metadata.
pub trait CelMaps {
    fn read(&self, node: usize, kind: MapKind, request: &MapRequest) -> Result<String, CelError>;
}

/// The serialized variables and the document that owns their map handles.
#[derive(Clone, Copy)]
pub struct CelInput<'a> {
    pub json: &'a str,
    pub maps: Option<&'a dyn CelMaps>,
}

impl<'a> From<&'a String> for CelInput<'a> {
    fn from(json: &'a String) -> Self {
        Self::from(json.as_str())
    }
}

impl<'a> From<&'a str> for CelInput<'a> {
    fn from(json: &'a str) -> Self {
        Self { json, maps: None }
    }
}

// Wasmtime retains its store across evaluations. Borrow the document only for this synchronous
// call and clear it before entering a provider that can park the worker.
scoped_tls_hkt::scoped_thread_local!(static MAPS: for<'a> Option<&'a dyn CelMaps>);

#[derive(Default)]
pub(super) struct MapBudget {
    remaining: usize,
    sizes: BTreeMap<(u32, MapKind), MapSize>,
}

#[derive(Default)]
struct MapSize {
    bytes: usize,
    presence: BTreeMap<String, usize>,
}

impl MapSize {
    fn update(&mut self, request: MapRequest, text: &str) {
        // Count each entry with a trailing comma. The last comma becomes the closing brace.
        let entry_bytes = |len: usize| if len > 2 { len - 1 } else { 0 };
        let entries = entry_bytes(self.bytes);
        let added = entry_bytes(text.len());
        let replaced = match request {
            MapRequest::Contains(key) if added > 0 => {
                self.presence.insert(key, added).unwrap_or_default()
            }
            MapRequest::Contains(_) => 0,
            MapRequest::Key(key) => self.presence.remove(&key).unwrap_or_default(),
            MapRequest::Remaining(_) => std::mem::take(&mut self.presence).into_values().sum(),
        };
        self.bytes = 1 + (entries - replaced + added).max(1);
    }
}

impl MapBudget {
    fn charge(
        &mut self,
        node: u32,
        kind: MapKind,
        request: MapRequest,
        text: &str,
    ) -> Result<(), CelError> {
        let bytes = if kind == MapKind::Outline {
            text.len()
        } else {
            let size = self.sizes.entry((node, kind)).or_default();
            self.remaining += size.bytes;
            size.update(request, text);
            size.bytes
        };
        self.remaining = self
            .remaining
            .checked_sub(bytes)
            .ok_or(CelError::InputTooLarge)?;
        Ok(())
    }
}

fn read_map(
    mut store: StoreContextMut<'_, HostState>,
    (node, kind, request): (u32, MapKind, MapRequest),
) -> wasmtime::Result<(Result<String, String>,)> {
    if let Some(error) = &store.data().map_error {
        return Ok((Err(error.to_string()),));
    }
    let cost = 100
        + match &request {
            MapRequest::Contains(key) | MapRequest::Key(key) => key.len() as u64,
            MapRequest::Remaining(cached) => cached.iter().map(|key| key.len() as u64).sum(),
        };
    let remaining = store.get_fuel()?.checked_sub(cost).ok_or(Trap::OutOfFuel)?;
    let result = MAPS.with(|maps| {
        maps.ok_or_else(|| CelError::Evaluation("missing CEL map source".into()))?
            .read(node as usize, kind, &request)
    });
    let bytes = result.as_ref().map_or(INPUT_BYTES, String::len);
    // Let the guest unwind an oversized read without destroying its compiled program.
    let result = if let Some(fuel) = remaining.checked_sub(8 * bytes as u64) {
        store.set_fuel(fuel)?;
        result
    } else {
        Err(CelError::ExecutionLimit)
    };
    let state = store.data_mut();
    let result = result
        .and_then(|text| {
            state.map_budget.charge(node, kind, request, &text)?;
            Ok(text)
        })
        .map_err(|error| state.map_error.get_or_insert(error).to_string());
    Ok((result,))
}

fn link_functions(linker: &mut Linker<HostState>) -> wasmtime::Result<()> {
    let mut imports = linker.instance("ardent:computed/functions@0.1.0")?;
    imports.func_wrap("read-map", read_map)?;
    imports.func_wrap(
        "value-call",
        |mut store: StoreContextMut<'_, HostState>,
         (kind, op, input): (String, Option<String>, String)| {
            let mut fuel = store
                .get_fuel()?
                .checked_sub(input.len() as u64 + 100)
                .ok_or(Trap::OutOfFuel)?;
            let result = MAPS
                .set(None, || {
                    store
                        .data()
                        .values
                        .call(&kind, &input, op.as_deref(), &mut fuel)
                })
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
                .and_then(|functions| MAPS.set(None, || functions.lookup(&name, node)));
            let size = match &result {
                Ok(Scalar::Text(s)) | Err(s) => s.len(),
                _ => 8,
            };
            let remaining = store
                .get_fuel()?
                .checked_sub(size as u64 + 100)
                .ok_or(Trap::OutOfFuel)?;
            store.set_fuel(remaining)?;
            Ok((result.cloned(),))
        },
    )
}

const FUEL: u64 = 40_000_000;
const EXPRESSION_BYTES: usize = 16 * 1024;
pub const INPUT_BYTES: usize = 1024 * 1024;

/// Static declarations retained for checking and recovery. Each owner supplies
/// its aliases and local fields alongside the catalog's qualified names.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CelScope {
    pub declarations: Arc<Vec<Declaration>>,
    pub purpose: Usage,
    pub bindings: Arc<BTreeMap<String, String>>,
    pub properties: Vec<(String, DeclaredType)>,
    pub qualified: Arc<BTreeMap<String, DeclaredType>>,
}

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
    #[error(transparent)]
    Dependency(DependencyError),
    #[error("formula needs a value for this property")]
    MissingInput,
    #[error("{0}")]
    MissingNodeInput(String),
    #[error("Pending property: {0}")]
    PendingProperty(String),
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
            EvaluationError::Dependency((cause, path)) => {
                Self::Dependency(DependencyError { cause, path })
            }
            EvaluationError::MissingInput => Self::MissingInput,
            EvaluationError::MissingNodeInput(reason) => Self::MissingNodeInput(reason),
            EvaluationError::PendingProperty(key) => Self::PendingProperty(key),
        }
    }
}

/// The embedded interpreter, compiled once and shared by this project's formulas.
#[derive(Clone)]
pub struct CelEngine(Arc<InstancePre<HostState>>, ValuePlugins);

impl CelEngine {
    pub fn new(cache_dir: Option<&Path>) -> Result<Self, RuntimeError> {
        // The embedded component is immutable. Every formula still gets its own metered store.
        static COMPONENT: OnceLock<Arc<InstancePre<HostState>>> = OnceLock::new();
        if cache_dir.is_none()
            && let Some(component) = COMPONENT.get()
        {
            return Ok(Self(Arc::clone(component), ValuePlugins::default()));
        }
        let cache = cache_dir.map(|dir| {
            let mut cache = CacheConfig::new();
            cache.with_directory(dir);
            cache
        });
        let component = Arc::new(compile_component(
            include_bytes!("computed.wasm"),
            cache,
            link_functions,
        )?);
        if cache_dir.is_none() {
            let _ = COMPONENT.set(Arc::clone(&component));
        }
        Ok(Self(component, ValuePlugins::default()))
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
        self.compile_in(expression, signatures, None)
    }

    /// Check a declaration in its complete static scope and keep that scope for trap recovery.
    pub fn check(
        &self,
        expression: &str,
        signatures: &[Signature],
        scope: impl Into<Arc<CelScope>>,
    ) -> Result<Formula, CelError> {
        self.compile_in(expression, signatures, Some(scope.into()))
    }

    fn prepare_scope(&self, scope: &CelScope) -> Result<Scope, CelError> {
        let providers: Vec<_> = self
            .1
            .types()
            .map(|(name, ty)| {
                (
                    name,
                    ty.fields
                        .iter()
                        .map(|field| field.name.clone())
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        let arguments = match &scope.purpose {
            Usage::Precondition(arguments) => arguments.as_slice(),
            _ => &[],
        };
        let size = scope
            .properties
            .iter()
            .chain(arguments)
            .map(|(key, ty)| (key, ty))
            .chain(scope.qualified.iter())
            .map(|(key, ty)| {
                key.len()
                    + 24
                    + match &ty.item {
                        Atom::Plugin(id) => id.len(),
                        _ => 0,
                    }
            })
            .chain(
                scope
                    .bindings
                    .iter()
                    .map(|(name, id)| name.len() + id.len() + 16),
            )
            .chain(scope.declarations.iter().map(|d| {
                d.name.len()
                    + 24
                    + d.metadata
                        .iter()
                        .map(|(k, v)| k.len() + v.len() + 16)
                        .sum::<usize>()
            }))
            .chain(providers.iter().map(|(key, fields)| {
                key.len() + 16 + fields.iter().map(|name| name.len() + 8).sum::<usize>()
            }))
            .sum::<usize>();
        if size > INPUT_BYTES {
            return Err(CelError::InputTooLarge);
        }
        let mut properties = scope.properties.clone();
        properties.extend(
            scope
                .qualified
                .iter()
                .map(|(key, kind)| (key.clone(), kind.clone())),
        );
        if matches!(scope.purpose, Usage::Legacy(_) | Usage::Guard) {
            for (_, kind) in &mut properties {
                if !kind.is_list
                    && matches!(kind.item, Atom::Integer | Atom::Number | Atom::Boolean)
                {
                    kind.item = Atom::Text;
                }
            }
        }
        Ok(Scope {
            declarations: scope.declarations.as_ref().clone(),
            purpose: scope.purpose.clone(),
            bindings: scope
                .bindings
                .iter()
                .filter(|(_, id)| !id.is_empty())
                .map(|(name, id)| (name.clone(), id.clone()))
                .collect(),
            properties,
            providers,
        })
    }

    fn compile_in(
        &self,
        expression: &str,
        signatures: &[Signature],
        schema: Option<Arc<CelScope>>,
    ) -> Result<Formula, CelError> {
        if expression.len() > EXPRESSION_BYTES {
            return Err(CelError::ExpressionTooLarge);
        }
        let mut remaining = FUEL;
        let (active, checked) =
            self.instantiate(expression, signatures, schema.as_deref(), &mut remaining)?;
        Ok(Formula {
            engine: self.clone(),
            expression: expression.to_owned(),
            signatures: signatures.to_vec(),
            schema,
            checked,
            active: Some(active),
        })
    }

    fn instantiate(
        &self,
        expression: &str,
        signatures: &[Signature],
        schema: Option<&CelScope>,
        remaining: &mut u64,
    ) -> Result<(Active, Option<CheckedResult>), CelError> {
        let schema = schema.map(|scope| self.prepare_scope(scope)).transpose()?;
        let pre = &self.0;
        let mut store = limited_store(pre.engine())?;
        let (bindings, checked) = metered(&mut store, remaining, |store| {
            let instance = pre.instantiate(&mut *store)?;
            let bindings = Computed::new(&mut *store, &instance)?;
            let operations = self.1.operations();
            let effects = Operation::function_names();
            let checked = bindings.call_compile(
                store,
                expression,
                signatures,
                &operations,
                &effects,
                schema.as_ref(),
            )?;
            Ok((bindings, checked))
        })?;
        Ok(((store, bindings), checked.map_err(CelError::Compile)?))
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
    schema: Option<Arc<CelScope>>,
    checked: Option<CheckedResult>,
    active: Option<Active>,
}

impl Formula {
    /// Keep the checked scope after validation. A later evaluation
    /// creates a fresh instance from its own fuel budget.
    pub fn release_instances(&mut self) {
        self.active = None;
    }

    /// A released or trapped instance needs a fresh compilation before execution.
    pub fn needs_recovery(&self) -> bool {
        self.active.is_none()
    }

    pub fn checked(&self) -> Option<&CheckedResult> {
        self.checked.as_ref()
    }

    /// Evaluate with a JSON object containing the node facts requested during compilation.
    pub fn evaluate(&mut self, input: &str) -> Result<String, CelError> {
        let mut remaining = u64::MAX;
        self.evaluate_metered(input, &mut remaining)
    }

    /// Charge execution and recovery after a trap against the caller's remaining fuel.
    pub fn evaluate_metered<'a>(
        &mut self,
        input: impl Into<CelInput<'a>>,
        remaining: &mut u64,
    ) -> Result<String, CelError> {
        self.evaluate_property(input.into(), remaining, None, None)?
            .0
            .ok_or(CelError::UnsupportedResult)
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
        self.evaluate_property(input.into(), remaining, functions, kind.into())
            .map(|(value, _)| value)
    }

    /// Return the result and whether the formula read a contribution from this property.
    pub fn evaluate_property(
        &mut self,
        input: CelInput<'_>,
        remaining: &mut u64,
        functions: Option<Arc<NodeFunctions>>,
        kind: Option<ValueType>,
    ) -> Result<(Option<String>, bool), CelError> {
        let CelInput { json: input, maps } = input;
        if input.len() > INPUT_BYTES {
            return Err(CelError::InputTooLarge);
        }
        if *remaining == 0 {
            return Err(CelError::ExecutionLimit);
        }
        let (mut store, bindings) = match self.active.take() {
            Some(active) => active,
            None => {
                self.engine
                    .instantiate(
                        &self.expression,
                        &self.signatures,
                        self.schema.as_deref(),
                        remaining,
                    )?
                    .0
            }
        };
        store.data_mut().values = self.engine.1.clone();
        store.data_mut().node_functions = functions;
        store.data_mut().map_budget = MapBudget {
            remaining: INPUT_BYTES - input.len(),
            ..Default::default()
        };
        let result = metered(&mut store, remaining, |store| {
            MAPS.set(maps, || {
                bindings.call_evaluate(
                    store,
                    input,
                    &kind
                        .map(DeclaredType::from)
                        .map_or(ResultType::Scalar, ResultType::from),
                )
            })
        })?;
        // Only a trap invalidates the guest. An ordinary CEL error leaves it ready for another call.
        store.data_mut().node_functions = None;
        store.data_mut().map_budget = MapBudget::default();
        let error = store.data_mut().map_error.take();
        if matches!(error, Some(CelError::ExecutionLimit)) {
            *remaining = remaining.saturating_sub(store.get_fuel()?);
        }
        self.active = Some((store, bindings));
        if let Some(error) = error {
            return Err(error);
        }
        Ok((
            result.value.map_err(CelError::from)?,
            result.read_contribution,
        ))
    }
}

#[test]
fn the_input_limit_counts_the_same_map_in_either_order() -> Result<(), CelError> {
    let full = r#"{"note":"text","score":4}"#;
    let remaining = || MapRequest::Remaining(vec![]);
    let note = || (MapRequest::Key("note".into()), r#"{"note":"text"}"#);
    let score = || (MapRequest::Key("score".into()), r#"{"score":4}"#);
    let has_note = || (MapRequest::Contains("note".into()), r#"{"note":1}"#);
    let has_score = || (MapRequest::Contains("score".into()), r#"{"score":1}"#);
    for replies in [
        vec![(remaining(), full)],
        vec![
            (MapRequest::Key("missing".into()), "{}"),
            (remaining(), full),
        ],
        vec![note(), score()],
        vec![
            score(),
            note(),
            (
                MapRequest::Remaining(vec!["note".into(), "score".into()]),
                "{}",
            ),
        ],
        vec![has_note(), has_score(), (remaining(), full)],
        vec![has_note(), has_score(), score(), note()],
        vec![
            has_score(),
            note(),
            (MapRequest::Remaining(vec!["note".into()]), score().1),
        ],
    ] {
        let mut budget = MapBudget {
            remaining: full.len(),
            ..Default::default()
        };
        for (request, reply) in replies {
            budget.charge(0, MapKind::Properties, request, reply)?;
        }
        assert_eq!(budget.remaining, 0);
        assert!(matches!(
            budget.charge(0, MapKind::Views, remaining(), "{}"),
            Err(CelError::InputTooLarge)
        ));
    }
    Ok(())
}

#[test]
fn cel_resolves_the_selected_collection_and_shares_receiver_aliases()
-> Result<(), Box<dyn std::error::Error>> {
    use std::cell::RefCell;

    #[derive(Default)]
    struct Outline(RefCell<Vec<String>>);
    impl CelMaps for Outline {
        fn read(
            &self,
            node: usize,
            kind: MapKind,
            request: &MapRequest,
        ) -> Result<String, CelError> {
            let name = request
                .key()
                .ok_or_else(|| CelError::Evaluation("expected a variable".into()))?;
            self.0.borrow_mut().push(name.into());
            match (node, kind, name) {
                (7, MapKind::NodeFields, "name") => Ok(r#"{"name":"A"}"#.into()),
                (7, MapKind::Outline, "children" | "descendants") => Ok("[8]".into()),
                (8, MapKind::NodeFields, "label") => Ok(r#"{"label":"B"}"#.into()),
                _ => Err(CelError::InputTooLarge),
            }
        }
    }

    let maps = Outline::default();
    let mut formula = CelEngine::new(None)?.compile(
        "node.name == entity.name ? size(children) + children.size() : size(descendants)",
    )?;
    let input = CelInput {
        json: r#"{"\u0000ardent-node":7}"#,
        maps: Some(&maps),
    };
    for _ in 0..2 {
        let mut remaining = u64::MAX;
        assert_eq!(formula.evaluate_metered(input, &mut remaining)?, "2");
        assert_eq!(maps.0.take(), ["name", "children"]);
    }
    let mut formula = CelEngine::new(None)?
        .compile("type(node) == ardent.Node && children[0].label == descendants[0]['label']")?;
    let mut remaining = u64::MAX;
    assert_eq!(formula.evaluate_metered(input, &mut remaining)?, "true");
    assert_eq!(maps.0.take(), ["children", "label", "descendants"]);

    let mut formula = CelEngine::new(None)?.compile(
        "node == entity && children[0] == descendants[0] && descendants[0] in children &&
         node != children[0] && [children[0]] == descendants",
    )?;
    assert_eq!(formula.evaluate_metered(input, &mut remaining)?, "true");
    assert_eq!(maps.0.take(), ["children", "descendants"]);
    Ok(())
}

#[test]
fn map_handles_share_replies_only_within_the_same_evaluation()
-> Result<(), Box<dyn std::error::Error>> {
    use std::cell::RefCell;

    #[derive(Default)]
    struct Maps(RefCell<Vec<(usize, MapKind)>>);
    impl CelMaps for Maps {
        fn read(&self, node: usize, kind: MapKind, _: &MapRequest) -> Result<String, CelError> {
            self.0.borrow_mut().push((node, kind));
            Ok(format!(r#"{{"value":{node}}}"#))
        }
    }

    let maps = Maps::default();
    let mut formula = CelEngine::new(None)?.compile(
        "children[0].views.value == descendants[0].views.value &&
         children[0].properties.value == descendants[0].properties.value &&
         descendants[1].views.value != children[0].views.value",
    )?;
    let input = CelInput {
        json: r#"{"children":[{"properties":[1,true],"views":[1,false]}],
                   "descendants":[{"properties":[1,false],"views":[1,false]},{"views":[2,false]}]}"#,
        maps: Some(&maps),
    };
    for _ in 0..2 {
        let mut remaining = u64::MAX;
        assert_eq!(formula.evaluate_metered(input, &mut remaining)?, "true");
        let mut calls = maps.0.take();
        calls.sort();
        assert_eq!(
            calls,
            [
                (1, MapKind::Properties),
                (1, MapKind::ChildProperties),
                (1, MapKind::Views),
                (2, MapKind::Views),
            ]
        );
    }
    Ok(())
}

#[test]
fn tag_identity_ignores_receiver_values_and_declaration_metadata()
-> Result<(), Box<dyn std::error::Error>> {
    let engine = CelEngine::new(None)?;
    let scope = CelScope {
        declarations: Arc::new(
            [
                (EntityKind::Tag, "review"),
                (EntityKind::Tag, "other.review"),
                (EntityKind::Action, "review"),
            ]
            .map(|(kind, name)| Declaration {
                kind,
                name: name.into(),
                metadata: vec![("description".into(), "test".into())],
            })
            .into(),
        ),
        purpose: Usage::Invariant,
        properties: vec![("count".into(), ValueType::Integer.into())],
        bindings: Arc::default(),
        qualified: Arc::default(),
    };
    let input = r#"{"entity":{"qualified_name":"review","properties":{"count":-1,"broken":{"\u0000ardent-value":"failed"}}}}"#;
    for (expr, expected) in [
        (
            "entity != tag('review') || entity.properties.count >= 0",
            "false",
        ),
        ("tag('review') == entity", "true"),
        ("entity != tag('review')", "false"),
        ("entity in [tag('review')]", "true"),
        ("tag('review') in [entity]", "true"),
        ("tag('review') in {'tags':[entity]}.tags", "true"),
        (
            "entity in {'tags':[action('review'),tag('review')]}.tags",
            "true",
        ),
        ("{'node':entity}.node.properties.count == -1", "true"),
        ("[entity] == [tag('review')]", "true"),
        ("[entity][0] == tag('review')", "true"),
        ("[entity].only() == tag('review')", "true"),
        ("[entity].exists(t, t == tag('review'))", "true"),
        (
            "tag('review') in [entity].filter(t, t.name == 'review')",
            "true",
        ),
        ("(true ? [entity] : []) == [tag('review')]", "true"),
        ("entity in [tag('review'), action('review')]", "true"),
        ("entity in [tag('other.review'), action('review')]", "false"),
        (
            "entity in [action('review'), tag('review')].filter(t, true)",
            "true",
        ),
        ("entity in ([action('review')] + [tag('review')])", "true"),
        (
            "entity in (true ? [action('review'), tag('review')] : [])",
            "true",
        ),
        ("entity in ([tag('review')] + [])", "true"),
        (
            "[entity].exists(t, t == tag('review') && t.properties.count < 0)",
            "true",
        ),
        ("entity in [tag('other.review')]", "false"),
        ("entity == action('review')", "false"),
    ] {
        let mut rule = engine.check(expr, &[], scope.clone())?;
        assert_eq!(rule.evaluate(input)?, expected, "{expr}");
    }
    Ok(())
}

#[test]
fn action_arguments_and_lookups_share_native_declarations() -> Result<(), Box<dyn std::error::Error>>
{
    let property = EntityKind::Property;
    let engine = CelEngine::new(None)?;
    let scope = CelScope {
        declarations: Arc::new(
            [
                (property, "task.count"),
                (property, "review.count"),
                (property, "utils.checkbox.is-checked"),
                (EntityKind::Tag, "task"),
                (EntityKind::Action, "set-property"),
            ]
            .map(|(kind, name)| Declaration {
                kind,
                name: name.into(),
                metadata: vec![("description".into(), "test".into())],
            })
            .into(),
        ),
        purpose: Usage::Precondition(vec![
            (
                "property".into(),
                DeclaredType {
                    item: Atom::Entity(property),
                    is_list: false,
                },
            ),
            ("value".into(), ValueType::Integer.into()),
        ]),
        properties: vec![],
        bindings: Arc::new([("count".into(), "task.count".into())].into()),
        qualified: Arc::default(),
    };
    let input = |key: &str, value: i32| {
        format!(r#"{{"arguments":{{"property":"{key}","value":{value}}}}}"#)
    };
    let mut guard = engine.check(
        "arguments.property != property(task.count) || arguments.value >= 0",
        &[],
        scope.clone(),
    )?;
    for (name, value, expected) in [
        ("task.count", -1, "false"),
        ("task.count", 0, "true"),
        ("review.count", -1, "true"),
    ] {
        assert_eq!(guard.evaluate(&input(name, value))?, expected);
    }
    for expr in [
        "arguments.property != 'task.count'",
        "arguments.property == property('count')",
        "[{'count':'review.count'}].all(task,property(task.count) == property('review.count'))",
        "type(arguments.property) == ardent.Property",
        "type(node) == .ardent.Node",
        "[{'count':'review.count'}].all(task, property(.task.count) == arguments.property && property(task.count) != arguments.property)",
        "arguments.property.properties.description == 'test'",
        "has(arguments.property.name) && arguments.property['qualified_name'] == 'task.count'",
        "property('utils.checkbox.is-checked').name == 'is-checked'",
        "type(tag('task')) == ardent.Tag && type(action('set-property')) == ardent.Action",
        "type(node) == ardent.Node && node['name'] == node.name",
    ] {
        let mut formula = engine.check(expr, &[], scope.clone())?;
        assert_eq!(
            formula.evaluate(r#"{"arguments":{"property":"task.count"},"node":{"name":"A"}}"#)?,
            "true",
            "{expr}"
        );
    }
    assert!(
        engine
            .check(
                "property(task.unknown) == arguments.property",
                &[],
                scope.clone()
            )
            .is_err()
    );
    let mut local = engine.check(
        "property(self.count) == arguments.property && property('self.count') != property(task.count)",
        &[], scope.clone(),
    )?;
    let receiver = r#"{"\u0000ardent-declarations":{"self.count":"self:0000000000.count"},"arguments":{"property":"self:0000000000.count"}}"#;
    assert_eq!(local.evaluate(receiver)?, "true");
    let mut local_scope = scope.clone();
    local_scope.bindings = Arc::new(
        [
            ("count".into(), "self:0000000000.count".into()),
            ("self.count".into(), "self:0000000000.count".into()),
        ]
        .into(),
    );
    let mut aliases = engine.check(
        "property('count') == arguments.property && property(self.count).qualified_name == 'self.count'",
        &[], local_scope.clone(),
    )?;
    assert_eq!(aliases.evaluate(receiver)?, "true");
    let another = receiver.replacen("self:0000000000.count", "self:1111111111.count", 1);
    let stale = aliases
        .evaluate(&another)
        .expect_err("stale property argument");
    assert!(stale.to_string().contains("unknown declaration"), "{stale}");
    for expr in [
        "property('self:0000000000.count') == arguments.property",
        "property('self:' + '0000000000.count') == arguments.property",
    ] {
        let mut private = engine.check(expr, &[], local_scope.clone())?;
        let error = private.evaluate(receiver).expect_err(expr);
        assert!(error.to_string().contains("unknown declaration"), "{error}");
    }
    let mut absolute = engine.check(
        "[{'count':'task.count'}].all(self, property(.self.count) == arguments.property && property(self.count) == property(.task.count))",
        &[], scope.clone(),
    )?;
    assert_eq!(absolute.evaluate(receiver)?, "true");
    let mut direct = engine.check(
        "property(.self.count) == property(self.count) && property(.task.count) == property(task.count)",
        &[], scope.clone(),
    )?;
    assert_eq!(direct.evaluate(receiver)?, "true");
    let missing = local
        .evaluate(&input("task.count", 1))
        .expect_err("no local count");
    assert!(
        missing
            .to_string()
            .contains("unknown declaration self.count"),
        "{missing}"
    );
    assert_eq!(local.evaluate(receiver)?, "true");
    let lookup_cost = |count| -> Result<u64, Box<dyn std::error::Error>> {
        let mut catalog = scope.clone();
        Arc::make_mut(&mut catalog.declarations).extend((0..count).map(|i| Declaration {
            kind: property,
            name: format!("source.item{i:04}"),
            metadata: vec![],
        }));
        let mut probe = engine.check(
            "property(source.item0000) == arguments.property",
            &[],
            catalog,
        )?;
        let mut remaining = FUEL;
        assert_eq!(
            probe.evaluate_metered(input("source.item0000", 1).as_str(), &mut remaining)?,
            "true"
        );
        Ok(FUEL - remaining)
    };
    let one = lookup_cost(1)?;
    let many = lookup_cost(1200)?;
    assert!(
        many < 2 * one,
        "one lookup used {one} fuel for 1 declaration under source and {many} for 1200"
    );
    let mut missing = engine.check("property('task.unknown') == arguments.property", &[], scope)?;
    assert!(matches!(
        missing.evaluate(&input("task.count", 0)),
        Err(CelError::Evaluation(_))
    ));
    Ok(())
}

#[test]
fn list_indices_keep_the_bindings_that_choose_the_child() -> Result<(), Box<dyn std::error::Error>>
{
    let scope = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Property(ValueType::Integer.into()),
        properties: vec![
            ("count".into(), ValueType::Integer.into()),
            ("other".into(), ValueType::Integer.into()),
        ],
        bindings: Arc::default(),
        qualified: Arc::default(),
    };
    let engine = CelEngine::new(None)?;
    let children = "children.map(c,c.name=='T'?'a':'b')";
    let partition = "children.map(c,c.name=='T','a')+children.map(c,c.name!='T','b')";
    for compare in ["r.only()==r.only()", "r.only()==r[0]"] {
        let expr =
            format!("[{partition}].map(r,node.properties[{compare}?'count':'other']).only()");
        let mut formula = engine.check(&expr, &[], scope.clone())?;
        for (children, singleton) in [
            (r#"[{"name":"F"}]"#, true),
            (r#"[{"name":"T"}]"#, true),
            ("[]", false),
            (r#"[{"name":"T"},{"name":"F"}]"#, false),
        ] {
            let input = |fields: &str| {
                format!(r#"{{"node":{{"properties":{{{fields}}}}},"children":{children}}}"#)
            };
            let full = formula.evaluate(&input(r#""count":4,"other":8"#));
            let requested = formula.evaluate(&input(r#""count":4"#));
            if singleton {
                assert_eq!(full?, "4");
                assert_eq!(requested?, "4");
            } else {
                assert!(
                    matches!((full, requested), (Err(CelError::Evaluation(a)),Err(CelError::Evaluation(b))) if a==b)
                );
            }
        }
    }
    let shifted = format!("['x'].filter(s,node.in_section)+{children}");
    for (list, compare, expected) in [
        (shifted.clone(), "r[1]==r[1]", "4"),
        (shifted, "r[1]==r[2]", "8"),
        (
            format!("[{children}].map(m,children.map(c,m[c.list_position])).only()"),
            "r[0]==r[1]",
            "8",
        ),
        (
            format!("[{children}].map(m,children.map(c,m[node.list_position])).only()"),
            "r[0]==r[1]",
            "4",
        ),
        (
            "[['b','a']].map(m,children.map(c,m[node.list_position])).only()".into(),
            "r[0]==r[1]",
            "4",
        ),
    ] {
        let expr = format!("[{list}].map(r,node.properties[{compare}?'count':'other']).only()");
        let mut formula = engine.check(&expr, &[], scope.clone())?;
        let input = |fields: &str| {
            format!(
                r#"{{"node":{{"in_section":true,"list_position":1,"properties":{{{fields}}}}},"children":[{{"name":"F","list_position":0}},{{"name":"T","list_position":1}}]}}"#
            )
        };
        let requested = input(r#""count":4,"other":8"#);
        assert_eq!(
            formula.evaluate(&input(r#""count":4,"other":8,"extra":12"#))?,
            expected
        );
        assert_eq!(formula.evaluate(&requested)?, expected);
    }
    Ok(())
}

#[test]
fn boolean_map_selection_preserves_results_and_errors_with_only_requested_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let scope = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Property(ValueType::Integer.into()),
        properties: vec![
            ("count".into(), ValueType::Integer.into()),
            ("other".into(), ValueType::Integer.into()),
            ("coher".into(), ValueType::Boolean.into()),
            ("otunt".into(), ValueType::Boolean.into()),
        ],
        bindings: Arc::default(),
        qualified: Arc::default(),
    };
    let engine = CelEngine::new(None)?;
    for key in [
        "{true:'co',false:'ot'}[node.in_section?true:false]+(node.in_section?'unt':'her')",
        "({true:node.in_section,false:false}[node.in_section]?'co':'ot')+(node.in_section?'unt':'her')",
        "{true:(node.in_section?'count':'other')}[node.in_section || {false:true}[node.in_section]]",
        "{true:(node.in_section?'count':'other')}[{true:true}[node.in_section] || true]",
        "['count','other'].filter(k,({true:true}[node.in_section] || true) && k==(node.in_section?'count':'other')).only()",
    ] {
        let mut formula =
            engine.check(&format!("12 / node.properties[{key}]"), &[], scope.clone())?;
        for section in [true, false] {
            let input = |extra: &str| {
                format!(
                    r#"{{"node":{{"in_section":{section},"properties":{{"count":4,"other":0{extra}}}}}}}"#
                )
            };
            let full = formula.evaluate(&input(r#","coher":true,"otunt":false"#));
            let requested = formula.evaluate(&input(""));
            if section {
                assert_eq!(full?, "3");
                assert_eq!(requested?, "3");
            } else {
                assert!(
                    matches!((full, requested), (Err(CelError::Evaluation(a)),Err(CelError::Evaluation(b))) if a==b)
                );
            }
        }
    }
    Ok(())
}

#[test]
fn a_recovered_lookup_cannot_reverse_a_precondition() -> Result<(), Box<dyn std::error::Error>> {
    let engine = CelEngine::new(None)?;
    let rule = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Precondition(vec![]),
        properties: vec![],
        bindings: Arc::default(),
        qualified: Arc::default(),
    };
    for lookup in [
        "[true,false].filter(x,node.in_section)[0]",
        "[true,false].filter(x,node.in_section).only()",
        "{(node.in_section?1:0):(node.name=='A'?true:node.in_section)}[1]",
        "{(node.in_section?'y':'n'):(node.name=='A'?true:node.in_section)}.y",
    ] {
        let key = format!("{{true:(node.in_section?'count':'other')}}[{lookup} || true]");
        let expr = format!("!({key} in node.properties)");
        let mut formula = engine.check(&expr, &[], rule.clone())?;
        let full = r#"{"node":{"name":"A","in_section":false,"properties":{"count":4,"other":4}}}"#;
        assert_eq!(formula.evaluate(full)?, "false", "{expr}");
    }
    Ok(())
}

#[test]
fn nested_maps_and_independent_conditions_fit_the_compilation_budget()
-> Result<(), Box<dyn std::error::Error>> {
    let engine = CelEngine::new(None)?;
    let scope = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Property(ValueType::Integer.into()),
        properties: vec![],
        bindings: Arc::default(),
        qualified: Arc::default(),
    };
    let mut formula = engine.check(
        "[0,1,2,3,4,5].map(x,[0,1,2,3,4,5].map(y,[0,1,2,3,4,5].map(z,1+z)[0]+y)[0]+x)[0]",
        &[],
        scope.clone(),
    )?;
    assert_eq!(formula.evaluate("{}")?, "1");
    let sum = ["children.map(c,c.in_section?1:2)[0]"; 24].join("+");
    let mut repeated = engine
        .check(&sum, &[], scope.clone())
        .map_err(|error| format!("compiling 24 child maps: {error}"))?;
    assert_eq!(
        repeated.evaluate(r#"{"children":[{"in_section":true}]}"#)?,
        "24"
    );
    let count = 80;
    for ty in [Atom::Integer, Atom::Number] {
        let mut catalog = scope.clone();
        Arc::make_mut(&mut catalog.qualified).insert(
            "other.cost".into(),
            DeclaredType {
                item: ty,
                is_list: false,
            },
        );
        for key in ["node.name+'k{}'", "'k{}'+node.name"] {
            let mut fields = (0..count)
                .map(|n| format!("{}:1", key.replace("{}", &n.to_string())))
                .collect::<Vec<_>>();
            let mut formula = engine
                .check(
                    &format!("{{{}}}.size()", fields.join(",")),
                    &[],
                    catalog.clone(),
                )
                .map_err(|error| format!("compiling {count} keys with {key}: {error}"))?;
            assert_eq!(
                formula.evaluate(r#"{"node":{"name":"x"}}"#)?,
                count.to_string()
            );
            let mut indexed = catalog.clone();
            indexed
                .properties
                .push(("count".into(), ValueType::Integer.into()));
            let input = r#"{"node":{"name":"x","properties":{"count":4}}}"#;
            for (operand, expected) in [
                ("[0][int('0')]", "74"),
                ("node.properties['cou'+'nt']", "78"),
                ("{'properties':4}.properties", "78"),
            ] {
                let expr = format!("{{{}}}.size()+{operand}", fields[..74].join(","));
                let mut formula = engine
                    .check(&expr, &[], indexed.clone())
                    .map_err(|error| format!("compiling {key} with {operand}: {error}"))?;
                assert_eq!(formula.evaluate(input)?, expected, "{operand}");
            }
            for size in [count, 74] {
                fields.truncate(size);
                fields.push(fields[0].replace("node.name", "entity['name']"));
                let result = engine
                    .check(
                        &format!("{{{}}}.size()", fields.join(",")),
                        &[],
                        catalog.clone(),
                    )
                    .and_then(|mut formula| formula.evaluate(r#"{"node":{"name":"x"}}"#));
                match result {
                    Err(CelError::ExecutionLimit) if size == count => {}
                    Err(CelError::Evaluation(reason)) if reason.contains("repeated key") => {}
                    other => {
                        return Err(
                            format!("expected rejection of a repeated key, got {other:?}").into(),
                        );
                    }
                }
            }
        }
    }
    let items = (0..100)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let misses = (100..200)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    for count in [5, 6, 7] {
        let prefix: Vec<_> = (0..count).collect();
        let list = format!("({prefix:?}.filter(i,node.name.contains(string(i)))+[{items}])");
        let mut formula = engine.check(&format!("{list}[node.name.size()]"), &[], scope.clone())?;
        for (name, expected) in [("abc", "3"), ("0ab", "2"), ("01a", "1")] {
            let input = format!(r#"{{"node":{{"name":"{name}"}}}}"#);
            assert_eq!(formula.evaluate(&input)?, expected, "{list}");
        }
    }
    for (keys, expected) in [(&items, "1"), (&misses, "0")] {
        let text = format!("[{items}].map(k,k in [{keys}]?1:0)[0]");
        let mut membership = engine.check(&text, &[], scope.clone())?;
        assert_eq!(membership.evaluate("{}")?, expected);
    }
    for (body, index) in [("[x,x]", "[1]"), ("{'a':x,'b':x}", ".b")] {
        let mut nested = engine.check(
            &format!("[{items}].map(x,{body})[99]{index}"),
            &[],
            scope.clone(),
        )?;
        assert_eq!(nested.evaluate("{}")?, "99");
    }
    for product in [
        "x*x",
        "x*[x][0]",
        "[x][0]*[x].only()",
        "x*(node.in_section ? x : 1)",
        "x!=0 && x!=1 && x!=2 && x!=3 ? 1 : 0",
        "x==0 || x==1 || x==2 || x==3 ? 0 : 1",
        "(node.in_section || x==0) && x!=5 ? 0 : 1",
        "((node.in_section || x==0) && x!=5) || (node.in_section && x==5) ? 0 : 1",
    ] {
        let mut squares = engine.check(
            &format!("[{items}].map(x,{product})[0]"),
            &[],
            scope.clone(),
        )?;
        assert_eq!(squares.evaluate(r#"{"node":{"in_section":true}}"#)?, "0");
    }
    let sum = (0..12)
        .map(|i| format!("(node.name == '{i}' ? 1 : 2)"))
        .collect::<Vec<_>>()
        .join(" + ");
    for text in [
        sum.clone(),
        format!("[{sum}][0]"),
        format!("{{'v':{sum}}}.v"),
        format!("[{sum}].map(x,x).only()"),
    ] {
        let mut formula = engine.check(&text, &[], scope.clone())?;
        assert_eq!(
            formula.evaluate(r#"{"node":{"name":"3"}}"#)?,
            "23",
            "{text}"
        );
    }
    let weighted = (0..12)
        .map(|i| format!("(node.name == '{i}' ? {} : 0)", 1 << i))
        .collect::<Vec<_>>()
        .join(" + ");
    let mut declared = scope.clone();
    declared
        .properties
        .push(("count".into(), ValueType::Integer.into()));
    let mixed = (0..12)
        .map(|i| format!("(node.name == '{i}' ? node.properties.count : 0)"))
        .collect::<Vec<_>>()
        .join(" + ");
    let mut conditionals = engine.check(&mixed, &[], declared)?;
    assert_eq!(
        conditionals.evaluate(r#"{"node":{"name":"3","properties":{"count":7}}}"#)?,
        "7"
    );
    for size in [52, 53, 100] {
        let list = (0..size)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let text = format!("[{list}][node.name.size()]+[{list}][node.kind.size()]");
        let mut formula = engine.check(&text, &[], scope.clone())?;
        assert_eq!(
            formula.evaluate(r#"{"node":{"name":"abc","kind":"file"}}"#)?,
            "7"
        );
        let mut boolean = scope.clone();
        boolean.purpose = Usage::Property(ValueType::Boolean.into());
        for op in ["==", "<"] {
            let expr = format!("[{list}][node.name.size()]{op}[{list}][node.kind.size()]");
            let mut formula = engine.check(&expr, &[], boolean.clone())?;
            assert_eq!(
                formula.evaluate(r#"{"node":{"name":"abc","kind":"abc"}}"#)?,
                if op == "==" { "true" } else { "false" }
            );
        }
    }
    let mut boolean = scope.clone();
    boolean.purpose = Usage::Property(ValueType::Boolean.into());
    let mut matches = engine.check(
        &format!("[{items}].exists_one(x,node.name==string(x))"),
        &[],
        boolean.clone(),
    )?;
    for (name, expected) in [("99", "true"), ("100", "false")] {
        let input = format!(r#"{{"node":{{"name":"{name}"}}}}"#);
        assert_eq!(matches.evaluate(&input)?, expected);
    }
    for terms in [5, 6, 7] {
        let sum = |weight: fn(usize) -> usize| {
            (0..terms)
                .map(|i| format!("(node.name.contains('{i}')?{}:0)", weight(i)))
                .collect::<Vec<_>>()
                .join("+")
        };
        let a = sum(|i| 1 << i);
        let b = sum(|i| i + 1);
        let expr = format!("10*({a}) + 1 >= 9*({b}) - 1");
        let mut rule = engine.check(&expr, &[], boolean.clone())?;
        assert_eq!(rule.evaluate(r#"{"node":{"name":"13"}}"#)?, "true");
    }
    let mut range_scope = scope.clone();
    range_scope.purpose = Usage::Property(ValueType::Range.into());
    let mut range = engine.check(
        &format!("({weighted})>0 ? {{'start':1,'end':2}} : {{'start':0,'end':1}}"),
        &[],
        range_scope,
    )?;
    let mut remaining = u64::MAX;
    assert_eq!(
        range
            .evaluate_with_functions(
                r#"{"node":{"name":"3"}}"#,
                &mut remaining,
                None,
                ValueType::Range
            )?
            .as_deref(),
        Some("1..2")
    );
    let mut distinct = engine.check(
        &format!("[{{'v':{weighted}}}].map(x,x.v).only()"),
        &[],
        scope.clone(),
    )?;
    assert_eq!(distinct.evaluate(r#"{"node":{"name":"3"}}"#)?, "8");
    let key = (0..12)
        .map(|i| format!("(node.name == '{i}' ? 'a' : 'b')"))
        .collect::<Vec<_>>()
        .join(" + ");
    for text in [
        format!("({weighted}) in [8] ? 1 : 0"),
        format!("size({{({key}):'yes'}})"),
        format!("8 in {{({weighted}):'yes'}} ? 1 : 0"),
        format!("size({{({weighted}):'yes'}})"),
        format!("[1,2][({weighted})%2]"),
        format!("[{weighted}].map(x,node.properties[x>0?'count':'other']).only()"),
    ] {
        let mut formula = engine.check(&text, &[], scope.clone())?;
        assert_eq!(
            formula.evaluate(r#"{"node":{"name":"3","properties":{"count":1}}}"#)?,
            "1"
        );
    }
    let mut nested = engine.check(
        &format!("[{weighted}].map(x,['count'].map(k,node.properties[k]).only()+x).only()"),
        &[],
        scope.clone(),
    )?;
    assert_eq!(
        nested.evaluate(r#"{"node":{"name":"3","properties":{"count":4}}}"#)?,
        "12"
    );
    let mut guarded = engine.check(&format!("children.all(c,{sum} > 0) ? 1 : 0"), &[], scope)?;
    assert_eq!(guarded.evaluate(r#"{"children":[]}"#)?, "1");
    Ok(())
}

#[test]
fn property_lookup_fits_the_budget_at_either_end_of_the_catalog()
-> Result<(), Box<dyn std::error::Error>> {
    let engine = CelEngine::new(None)?;
    let integer = DeclaredType {
        item: Atom::Integer,
        is_list: false,
    };
    let key = |i| format!("source.item{i:04}");
    let scope = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Property(integer.clone()),
        properties: vec![("z".into(), integer.clone())],
        bindings: Arc::default(),
        qualified: Arc::new((0..1200).map(|i| (key(i), integer.clone())).collect()),
    };
    let mut owner = scope.clone();
    for i in 0..1200 {
        let short = format!("item{i:04}");
        owner.properties.push((short.clone(), integer.clone()));
        Arc::make_mut(&mut owner.bindings).insert(short, key(i));
        Arc::make_mut(&mut owner.declarations).push(Declaration {
            name: key(i),
            kind: EntityKind::Property,
            metadata: vec![],
        });
    }
    for start in [0, 1170] {
        let sum = (start..start + 30)
            .map(|i| format!("node.properties['{}']", key(i)))
            .collect::<Vec<_>>()
            .join(" + ");
        engine.check(&sum, &[], owner.clone())?;
    }
    for (size, target) in [(1200, 12), (4096, 4095), (4096, 4096)] {
        let mut catalog = scope.clone();
        catalog.qualified = Arc::new((0..size).map(|i| (key(i), integer.clone())).collect());
        let selector = key(target)
            .chars()
            .enumerate()
            .map(|(i, ch)| format!("(node.name == '{i}' ? 'x' : '{ch}')"))
            .collect::<Vec<_>>()
            .join("+");
        let mut formula = engine.check(&format!("node.properties[{selector}]"), &[], catalog)?;
        assert_eq!(
            formula.evaluate(&format!(
                r#"{{"node":{{"name":"A","properties":{{"{}":8}}}}}}"#,
                key(target)
            ))?,
            "8"
        );
    }
    let mut dense = scope;
    dense.qualified = Arc::new(
        (0..4096)
            .map(|i| (format!("p{i:012b}"), integer.clone()))
            .collect(),
    );
    let parts = (0..12)
        .map(|i| format!("(node.name=='{i}'?'0':'1')"))
        .collect::<Vec<_>>()
        .join("+");
    let expr = format!("node.properties['p'+{parts}]");
    engine.check(&expr, &[], dense.clone())?;
    Arc::make_mut(&mut dense.qualified)
        .get_mut("p111111111111")
        .ok_or("last key")?
        .item = Atom::Text;
    let mut formula = engine.check(&expr, &[], dense)?;
    let input = r#"{"node":{"name":"a","properties":{"p111111111111":"text"}}}"#;
    let mut budget = u64::MAX;
    assert!(
        formula
            .evaluate_with_functions(input, &mut budget, None, ValueType::Integer)
            .is_err()
    );
    Ok(())
}

#[test]
fn pending_reads_return_the_key_separately_from_failures() -> Result<(), Box<dyn std::error::Error>>
{
    let engine = CelEngine::new(None)?;
    let pending = r#"{"node":{"properties":{"review.count":{"\u0000ardent-value":false}}}}"#;
    for expr in ["node.properties['review.count']", "node.properties.size()"] {
        let mut formula = engine.compile(expr)?;
        assert!(
            matches!(formula.evaluate(pending), Err(CelError::PendingProperty(key)) if key == "review.count")
        );
    }
    let failed = pending.replace("false", r#""Pending property: review.count""#);
    let mut formula = engine.compile("node.properties['review.count']")?;
    assert!(matches!(
        formula.evaluate(&failed),
        Err(CelError::Evaluation(_))
    ));
    Ok(())
}

#[test]
fn bounds_execution_and_recovers_the_checked_scope() -> Result<(), Box<dyn std::error::Error>> {
    let engine = CelEngine::new(None)?;
    let integer = DeclaredType {
        item: Atom::Integer,
        is_list: false,
    };
    let mut scope = CelScope {
        declarations: Arc::default(),
        purpose: Usage::Property(integer.clone()),
        properties: vec![],
        bindings: Arc::default(),
        qualified: Arc::new(BTreeMap::from([(
            "catalog.scores".into(),
            DeclaredType {
                is_list: true,
                ..integer.clone()
            },
        )])),
    };
    let text = "node.properties['catalog.scores'].only()";
    let shared = Arc::new(scope.clone());
    let mut formula = engine.check(text, &[], Arc::clone(&shared))?;
    assert!(
        formula
            .schema
            .as_ref()
            .is_some_and(|schema| Arc::ptr_eq(schema, &shared))
    );
    let checked = formula.checked().ok_or("missing type")?;
    assert_eq!(checked.type_name, "dyn");
    assert_eq!(checked.start..checked.end, 0..u32::try_from(text.len())?);
    let input = r#"{"node":{"properties":{"catalog.scores":[5]}}}"#;
    assert!(matches!(
        formula.evaluate_metered(input, &mut 1),
        Err(CelError::ExecutionLimit)
    ));
    assert!(formula.needs_recovery());
    assert_eq!(formula.evaluate(input)?, "5");
    assert!(matches!(
        formula.evaluate(&" ".repeat(INPUT_BYTES + 1)),
        Err(CelError::InputTooLarge)
    ));
    assert!(
        formula
            .evaluate(r#"{"node":{"properties":{"catalog.scores":[]}}}"#)
            .is_err()
    );
    assert_eq!(formula.evaluate(input)?, "5");
    scope.purpose = Usage::Property(ValueType::Boolean.into());
    let mut wrong = engine.check(text, &[], scope.clone())?;
    let mut budget = u64::MAX;
    assert!(
        wrong
            .evaluate_with_functions(input, &mut budget, None, ValueType::Boolean)
            .is_err()
    );
    Arc::make_mut(&mut scope.qualified).insert("x".repeat(INPUT_BYTES), integer);
    assert!(matches!(
        engine.check("true", &[], scope),
        Err(CelError::InputTooLarge)
    ));
    Ok(())
}
