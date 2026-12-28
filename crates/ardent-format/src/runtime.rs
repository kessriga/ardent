//! A typed component instance belongs to one format and survives successful scans and guest-reported errors.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use ardent_core::commands::CommandError;
use ardent_core::outline::ScannedNode;
use thiserror::Error;
use wasmtime::component::{Component, InstancePre, Linker, TypedFunc};
use wasmtime::{Cache, CacheConfig, Config, Engine, Store, StoreLimits, StoreLimitsBuilder};

mod actions;
pub mod computed;
mod deletion;
mod diagnostic;
mod highlight;
mod namespace;
pub(crate) use namespace::TagNamespace;
mod content_edits;
pub mod move_parameters;
pub(crate) mod node_functions;
mod nodes;
mod placement;
mod placement_discovery;
mod properties;
mod property_edits;
pub mod related_moves;
pub(crate) mod relocation;
mod rename_bindings;
mod rename_shorthands;
pub mod semantic_move;
mod tags;
pub(crate) use tags::segment as tag_segment;
pub mod value;
pub(crate) mod view;
mod wasi;

wasmtime::component::bindgen!({ path: "../../wit", world: "format-plugin" });
use exports::ardent::format::scanner::{self, ScanError};

pub(crate) const INTERFACE: &str = "ardent:format/scanner@0.1.0";
const MEMORY_BYTES: usize = 64 << 20;
/// Maximum source bytes that can fit in the linear memory receiving a scan's input.
pub const MAX_SOURCE_BYTES: usize = MEMORY_BYTES;
const CALL_FUEL: u64 = 5_000_000_000;

fn source_node_index(source: &[u8], index: usize) -> Result<Option<u32>, RuntimeError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(RuntimeError::Invalid("source exceeds action input limit"));
    }
    index
        .checked_sub(1)
        .map(u32::try_from)
        .transpose()
        .map_err(|_| RuntimeError::Invalid("node index exceeds format limit"))
}

#[derive(Debug, Error)]
pub enum RuntimeError {
    #[error("format request cancelled")]
    Cancelled,
    #[error(transparent)]
    Command(#[from] CommandError),
    #[error("component runtime: {}", diagnostic::runtime(.0))]
    Runtime(wasmtime::Error),
    #[error("syntax error at line {line}, column {column}")]
    Syntax { line: u32, column: u32 },
    #[error("component scan failed: {0}")]
    Failure(String),
    #[error("{0}")]
    Value(String),
    #[error("view rejected fields: {0}")]
    ViewFields(String),
    #[error("{0}")]
    Action(String),
    #[error("invalid component result: {0}")]
    Invalid(&'static str),
}

impl From<wasmtime::Error> for RuntimeError {
    fn from(error: wasmtime::Error) -> Self {
        Self::Runtime(error)
    }
}

pub(crate) struct Metadata {
    pub name: String,
    pub version: String,
    pub files: Vec<String>,
    pub prefixes: BTreeMap<String, Vec<String>>,
}

struct HostState {
    reviewed: Option<String>,
    values: value::ValuePlugins,
    node_functions: Option<Arc<node_functions::NodeFunctions>>,
    map_budget: computed::MapBudget,
    map_error: Option<computed::CelError>,
    limits: StoreLimits,
    view: Arc<view::ViewHost>,
    backlink_reads: BTreeSet<String>,
}

pub(crate) struct Runtime {
    compiled: FormatPluginPre<HostState>,
    active: Option<Instance>,
}

struct Instance {
    store: Store<HostState>,
    component: wasmtime::component::Instance,
    bindings: FormatPlugin,
    prepare_query: Option<TypedFunc<(), ()>>,
}

fn compile_component(
    bytes: &[u8],
    cache: Option<CacheConfig>,
    link_host: impl FnOnce(&mut Linker<HostState>) -> wasmtime::Result<()>,
) -> wasmtime::Result<InstancePre<HostState>> {
    compile_with_config(bytes, cache, link_host, Config::new())
}

fn compile_with_config(
    bytes: &[u8],
    cache: Option<CacheConfig>,
    link_host: impl FnOnce(&mut Linker<HostState>) -> wasmtime::Result<()>,
    mut config: Config,
) -> wasmtime::Result<InstancePre<HostState>> {
    config
        .consume_fuel(true)
        .relaxed_simd_deterministic(true)
        .cranelift_nan_canonicalization(true);
    // A read-only home can still run portable components without a compilation cache.
    config.cache(cache.and_then(|settings| Cache::new(settings).ok()));
    let engine = Engine::new(&config)?;
    let component = Component::from_binary(&engine, bytes)?;
    let mut linker = Linker::new(&engine);
    link_host(&mut linker)?;
    wasi::link(&mut linker, &component)?;
    linker.instantiate_pre(&component)
}

fn exports_interface(compiled: &InstancePre<HostState>, interface: &str) -> bool {
    compiled
        .component()
        .component_type()
        .exports(compiled.engine())
        .any(|(name, _)| name == interface)
}

fn limited_store(engine: &Engine) -> wasmtime::Result<Store<HostState>> {
    let limits = StoreLimitsBuilder::new()
        .memory_size(MEMORY_BYTES)
        .memories(4)
        .instances(16)
        .tables(16)
        .table_elements(65_536)
        .trap_on_grow_failure(true)
        .build();
    let mut store = Store::new(
        engine,
        HostState {
            reviewed: None,
            limits,
            view: Arc::default(),
            backlink_reads: BTreeSet::new(),
            values: Default::default(),
            node_functions: None,
            map_budget: Default::default(),
            map_error: None,
        },
    );
    store.limiter(|state| &mut state.limits);
    store.set_hostcall_fuel(MEMORY_BYTES);
    store.set_fuel(CALL_FUEL)?;
    Ok(store)
}

impl Runtime {
    #[cfg(test)]
    pub fn compile(bytes: &[u8]) -> Result<Self, RuntimeError> {
        Self::compile_using(bytes, Some(CacheConfig::new()))
    }

    pub fn compile_using(bytes: &[u8], cache: Option<CacheConfig>) -> Result<Self, RuntimeError> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let compiled = compile_with_config(bytes, cache, |_| Ok(()), config)?;
        if !exports_interface(&compiled, INTERFACE) {
            return Err(RuntimeError::Invalid(
                "missing ardent:format/scanner@0.1.0 export",
            ));
        }
        let compiled = FormatPluginPre::new(compiled)?;
        Ok(Self {
            compiled,
            active: None,
        })
    }

    fn call<T>(
        &mut self,
        run: impl FnOnce(&mut Instance) -> wasmtime::Result<T>,
    ) -> Result<T, RuntimeError> {
        let mut instance = match self.active.take() {
            Some(instance) => instance,
            None => Instance::new(&self.compiled)?,
        };
        instance.store.set_epoch_deadline(1);
        let engine = instance.store.engine().clone();
        let value = ardent_execution::interruptible(
            move || engine.increment_epoch(),
            || run(&mut instance),
        )
        .ok_or(RuntimeError::Cancelled)?
        .map_err(|error| {
            if matches!(
                error.downcast_ref::<wasmtime::Trap>(),
                Some(wasmtime::Trap::Interrupt)
            ) && ardent_execution::cancelled()
            {
                RuntimeError::Cancelled
            } else {
                RuntimeError::Runtime(error)
            }
        })?;
        if ardent_execution::cancelled() {
            return Err(RuntimeError::Cancelled);
        }
        // A trap poisons the instance. Only a completed call puts it back into service.
        self.active = Some(instance);
        Ok(value)
    }

    pub(crate) fn is_prepared(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|instance| instance.prepare_query.is_none())
    }

    pub(crate) fn warm_up(&mut self) -> Result<(), RuntimeError> {
        self.call(Instance::prepare)
    }

    pub fn describe(&mut self) -> Result<Metadata, RuntimeError> {
        let metadata = self.call(|i| {
            i.store.set_fuel(CALL_FUEL)?;
            i.bindings
                .ardent_format_scanner()
                .call_describe(&mut i.store)
        })?;
        let mut prefixes = BTreeMap::new();
        for prefix in metadata.prefixes {
            if prefixes.insert(prefix.name, prefix.files).is_some() {
                return Err(RuntimeError::Invalid("duplicate search prefix"));
            }
        }
        Ok(Metadata {
            name: metadata.name,
            version: metadata.version,
            files: metadata.files,
            prefixes,
        })
    }

    pub fn scan(&mut self, path: &str, source: &[u8]) -> Result<Vec<ScannedNode>, RuntimeError> {
        self.scan_with_fuel(path, source, CALL_FUEL)
    }

    fn scan_with_fuel(
        &mut self,
        path: &str,
        source: &[u8],
        fuel: u64,
    ) -> Result<Vec<ScannedNode>, RuntimeError> {
        let nodes = self.scan_nodes(source, fuel)?;
        let layouts = self.tag_layouts()?;
        let named = if layouts.is_empty() {
            Default::default()
        } else {
            let tags = self.tags(source, nodes.len() + 1)?.unwrap_or_default();
            tags.declared_names(layouts, &nodes)?
        };
        nodes::tree(nodes, path, source.len(), &named)
    }

    fn scan_nodes(&mut self, source: &[u8], fuel: u64) -> Result<Vec<scanner::Node>, RuntimeError> {
        let result = self.call(|i| {
            i.prepare()?;
            i.store.set_fuel(fuel)?;
            i.bindings
                .ardent_format_scanner()
                .call_scan(&mut i.store, source)
        })?;
        match result {
            Ok(nodes) => Ok(nodes),
            Err(ScanError::Failure(message)) => {
                Err(RuntimeError::Failure(diagnostic::summary(message)))
            }
            Err(ScanError::Syntax(
                scanner::Position { line: 0, .. } | scanner::Position { column: 0, .. },
            )) => Err(RuntimeError::Invalid("syntax positions count from one")),
            Err(ScanError::Syntax(scanner::Position { line, column })) => {
                Err(RuntimeError::Syntax { line, column })
            }
        }
    }
}

impl Instance {
    fn prepare(&mut self) -> wasmtime::Result<()> {
        if let Some(prepare) = self.prepare_query.take() {
            self.store.set_fuel(CALL_FUEL)?;
            prepare.call(&mut self.store, ())?;
        }
        Ok(())
    }

    fn new(compiled: &FormatPluginPre<HostState>) -> wasmtime::Result<Self> {
        let mut store = limited_store(compiled.engine())?;
        store.set_epoch_deadline(1);
        let instance = compiled.instance_pre().instantiate(&mut store)?;
        let bindings = FormatPlugin::new(&mut store, &instance)?;
        let prepare_query = instance
            .get_export_index(&mut store, None, "ardent:format/query-preparation@0.1.0")
            .map(|interface| {
                let prepare = instance
                    .get_export_index(&mut store, Some(&interface), "prepare")
                    .ok_or_else(|| wasmtime::Error::msg("query-preparation is missing prepare"))?;
                instance.get_typed_func(&mut store, prepare)
            })
            .transpose()?;
        Ok(Self {
            store,
            component: instance,
            bindings,
            prepare_query,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{error::Error, fs, path::Path};

    type TestResult = Result<(), Box<dyn Error>>;

    fn probe_bytes() -> std::io::Result<Vec<u8>> {
        fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../ardent-cli/tests/components/test-scanner.wasm"),
        )
    }

    #[test]
    fn interrupted_scanner_discards_only_the_armed_instance() -> TestResult {
        use std::sync::{Mutex, mpsc};
        use std::time::Duration;
        use wasmtime::{CallHook, Trap};

        let mut runtime = Runtime::compile(&probe_bytes()?)?;
        let expected = runtime.scan("file", b"next")?;
        let (ready, entered) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let timeout = Duration::from_secs(10);
        let job = ardent_execution::spawn(move || {
            let result = runtime.call(|i| {
                // The deterministic probe calls the host clock from inside scan.
                let mut pause = Some(Mutex::new(paused));
                i.store.call_hook(move |_, event| {
                    if matches!(event, CallHook::CallingHost)
                        && let Some(paused) = pause.take()
                    {
                        ready.send(()).expect("announce guest call");
                        paused
                            .into_inner()
                            .expect("receiver")
                            .recv_timeout(timeout)
                            .expect("resume guest");
                    }
                    Ok(())
                });
                let scan = i
                    .bindings
                    .ardent_format_scanner()
                    .call_scan(&mut i.store, b"deterministic");
                assert!(
                    matches!(
                        scan.as_ref().err().and_then(|e| e.downcast_ref::<Trap>()),
                        Some(Trap::Interrupt)
                    ),
                    "guest must trap before the cancellation check"
                );
                scan
            });
            assert!(matches!(result, Err(RuntimeError::Cancelled)));
            assert!(runtime.active.is_none());
            runtime
        })?;
        entered.recv_timeout(timeout)?;
        job.cancel();
        resume.send(())?;
        let mut runtime = job.join()?;
        assert_eq!(runtime.scan("file", b"next")?, expected);
        assert!(!matches!(
            runtime.scan_with_fuel("file", b"next", 0),
            Err(RuntimeError::Cancelled)
        ));
        assert_eq!(runtime.scan("file", b"next")?, expected);
        Ok(())
    }

    #[test]
    fn bounds_execution_and_recreates_the_store_after_a_trap() -> TestResult {
        let mut runtime = Runtime::compile(&probe_bytes()?)?;
        runtime.describe()?;
        assert!(runtime.highlight(b"file")?.is_empty());
        assert!(runtime.properties(b"file", 2)?.is_empty());
        assert!(runtime.scan_with_fuel("file", b"file", 0).is_err());
        assert!(runtime.active.is_none());
        assert_eq!(runtime.scan("file", b"next")?.len(), 1);
        let error = runtime
            .scan("file", b"memory")
            .expect_err("growth exceeds the guest memory cap");
        assert!(error.to_string().contains("grow"), "{error}");
        assert!(runtime.active.is_none());
        assert_eq!(runtime.scan("file", b"next")?.len(), 1);
        Ok(())
    }

    #[test]
    fn wasi_only_supplies_deterministic_process_inputs() -> TestResult {
        let bytes = probe_bytes()?;
        let mut runtime = Runtime::compile(&bytes)?;
        assert!(runtime.compiled.engine().get_relaxed_simd_deterministic());
        let first = runtime.scan("file", b"deterministic")?;
        assert!(
            first[0]
                .label
                .starts_with("0 arguments, 0 variables, 0 ns, hash "),
            "{first:?}"
        );
        assert_eq!(
            Runtime::compile(&bytes)?.scan("file", b"deterministic")?,
            first
        );
        for input in [b"filesystem".as_slice(), b"socket"] {
            assert!(runtime.scan("file", input).is_err());
            assert_eq!(runtime.scan("file", b"next")?.len(), 1);
        }
        Ok(())
    }

    #[test]
    fn requires_the_versioned_scanner_export() -> TestResult {
        let mut bytes = probe_bytes()?;
        let mut replaced = 0;
        for offset in 0..=bytes.len() - INTERFACE.len() {
            if bytes[offset..].starts_with(INTERFACE.as_bytes()) {
                bytes[offset + INTERFACE.len() - 1] = b'1';
                replaced += 1;
            }
        }
        assert!(replaced > 0);
        assert!(matches!(
            Runtime::compile(&bytes),
            Err(RuntimeError::Invalid(_))
        ));
        Ok(())
    }

    #[test]
    fn cold_and_warm_query_scans_get_the_same_file_budget() -> TestResult {
        let packages = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        for (name, source) in [("rust", "fn sample() {}"), ("markdown", "# Sample\n")] {
            let bytes = fs::read(packages.join(name).join("format.wasm"))?;
            let mut runtime = Runtime::compile(&bytes)?;
            runtime.describe()?;
            let preparation_pending = runtime
                .active
                .as_ref()
                .is_some_and(|i| i.prepare_query.is_some());
            assert!(
                preparation_pending,
                "{name} must defer query preparation until its first scan"
            );
            let scan = |r: &mut Runtime| r.scan_with_fuel("sample", source.as_bytes(), 1_000_000);
            let first = scan(&mut runtime)?;
            assert_eq!(first.len(), 1);
            assert_eq!(scan(&mut runtime)?, first);
            assert!(
                runtime
                    .scan_with_fuel("sample", source.as_bytes(), 0)
                    .is_err()
            );
            assert_eq!(scan(&mut runtime)?, first);
        }
        Ok(())
    }

    #[test]
    fn syntax_errors_preserve_a_usable_instance() -> TestResult {
        let bytes =
            fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust/format.wasm"))?;
        let mut rust = Runtime::compile(&bytes)?;
        let first = rust.scan("file", b"fn valid() {}")?;
        assert!(matches!(
            rust.scan("file", b"fn invalid("),
            Err(RuntimeError::Syntax { .. })
        ));
        assert!(rust.active.is_some());
        assert_eq!(rust.scan("file", b"fn valid() {}")?, first);
        Ok(())
    }
}
