//! Pure calls to a value provider. Each invocation gets a fresh, limited store.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{HostState, RuntimeError, compile_component, limited_store};
use ardent_core::config;
use ardent_core::tags::ValueType;
use wasmtime::{CacheConfig, Store, component::InstancePre};

mod command;
mod defaults;
pub use command::ValueCommand;

mod bindings {
    wasmtime::component::bindgen!({path: "../../wit/value", world: "value-plugin"});
}
use bindings::exports::ardent::value::provider::Metadata;
pub use bindings::exports::ardent::value::provider::{Declaration, Instance};

const FUEL: u64 = 4_000_000;

pub struct ValuePlugin {
    compiled: InstancePre<HostState>,
    metadata: Metadata,
    defaults: BTreeMap<String, String>,
    commands: BTreeMap<String, Vec<ValueCommand>>,
    revision: String,
}

#[derive(Clone, Default)]
pub struct ValuePlugins(BTreeMap<String, Arc<ValuePlugin>>);

fn validate(info: &Metadata, name: &str, version: &str) -> Result<(), RuntimeError> {
    if info.name != name || info.version != version || info.types.is_empty() {
        return Err(RuntimeError::Invalid("value provider identity or types"));
    }
    let mut types = BTreeSet::new();
    let mut operations = BTreeSet::new();
    for ty in &info.types {
        let mut fields = BTreeSet::new();
        if !matches!(
            ValueType::from_member_type_name(&format!("{name}.{}", ty.name)),
            Some(ValueType::Plugin(_))
        ) || !types.insert(&ty.name)
            || ty.property_base.as_deref().is_some_and(|base| {
                !config::valid_property_name(base)
                    || info.types.iter().any(|other| base == other.name)
            })
            || ty.fields.is_empty()
            || ty.hint.chars().any(char::is_control)
            || ty
                .fields
                .iter()
                .any(|f| !config::valid_property_name(&f.name) || !fields.insert(&f.name))
            || ty.operations.iter().any(|op| {
                !config::valid_property_name(op) || op.contains('-') || !operations.insert(op)
            })
        {
            return Err(RuntimeError::Invalid(
                "invalid or duplicate value declaration",
            ));
        }
    }
    Ok(())
}

fn instantiate(
    compiled: &InstancePre<HostState>,
    fuel: u64,
) -> Result<(Store<HostState>, bindings::ValuePlugin), RuntimeError> {
    let mut store = limited_store(compiled.engine())?;
    store.set_fuel(fuel)?;
    let instance = compiled.instantiate(&mut store)?;
    let bindings = bindings::ValuePlugin::new(&mut store, &instance)?;
    Ok((store, bindings))
}

impl ValuePlugin {
    pub(crate) fn compile(
        bytes: &[u8],
        cache: Option<CacheConfig>,
        name: &str,
        version: &str,
    ) -> Result<Self, RuntimeError> {
        let compiled = compile_component(bytes, cache, |_| Ok(()))?;
        let (mut store, bindings) = instantiate(&compiled, FUEL)?;
        let metadata = bindings.ardent_value_provider().call_describe(&mut store)?;
        validate(&metadata, name, version)?;
        let commands = command::describe(&compiled, &metadata)?;
        let defaults = defaults::load(&compiled, &metadata)?;
        Ok(Self {
            defaults,
            commands,
            compiled,
            metadata,
            revision: ardent_core::structure::content_hash(bytes),
        })
    }
}

impl ValuePlugins {
    fn operation_types(&self) -> BTreeMap<String, Option<String>> {
        let mut names = BTreeMap::new();
        for (name, ty) in self.types() {
            for op in &ty.operations {
                let allowed = !matches!(op.as_str(), "only" | "sourceRange" | "listPosition");
                names
                    .entry(op.clone())
                    .and_modify(|kind| *kind = None)
                    .or_insert_with(|| allowed.then(|| name.clone()));
            }
        }
        names
    }

    pub fn conflicts(&self) -> impl Iterator<Item = String> {
        self.operation_types()
            .into_iter()
            .filter_map(|(op, kind)| kind.is_none().then_some(op))
    }

    pub(crate) fn operations(&self) -> Vec<(String, String)> {
        self.operation_types()
            .into_iter()
            .filter_map(|(op, ty)| Some((op, ty?)))
            .collect()
    }

    pub fn insert(&mut self, plugin: ValuePlugin) {
        self.0
            .insert(plugin.metadata.name.clone(), Arc::new(plugin));
    }

    pub fn revisions(&self) -> impl ExactSizeIterator<Item = (&str, &str)> {
        self.0
            .iter()
            .map(|(name, plugin)| (name.as_str(), plugin.revision.as_str()))
    }

    pub fn types(&self) -> impl Iterator<Item = (String, &Declaration)> {
        self.0.iter().flat_map(|(name, p)| {
            p.metadata
                .types
                .iter()
                .map(move |d| (format!("{name}.{}", d.name), d))
        })
    }

    /// Check provider availability for operations that do not supply text, such as clearing a value.
    pub fn require_type(&self, kind: &str) -> Result<(), RuntimeError> {
        self.resolve(kind).map(|_| ())
    }

    pub fn intrinsic_default(&self, kind: &str) -> Option<&str> {
        let (plugin, ty) = self.resolve(kind).ok()?;
        plugin.defaults.get(&ty.name).map(String::as_str)
    }

    pub fn commands(&self, kind: &str) -> &[ValueCommand] {
        self.resolve(kind)
            .ok()
            .and_then(|(plugin, ty)| plugin.commands.get(&ty.name))
            .map_or(&[], Vec::as_slice)
    }

    pub fn command_revision(&self, kind: &str, id: &str) -> Option<&str> {
        let (plugin, _) = self.resolve(kind).ok()?;
        let name = id.strip_prefix(&plugin.metadata.name)?.strip_prefix('.')?;
        self.commands(kind)
            .iter()
            .any(|cmd| cmd.name == name)
            .then_some(plugin.revision.as_str())
    }

    fn resolve(&self, kind: &str) -> Result<(&ValuePlugin, &Declaration), RuntimeError> {
        let (name, local) = kind
            .split_once('.')
            .ok_or(RuntimeError::Invalid("expected qualified type"))?;
        let plugin = self
            .0
            .get(name)
            .ok_or_else(|| RuntimeError::Value(format!("missing value plugin {name}")))?;
        let ty = plugin
            .metadata
            .types
            .iter()
            .find(|t| t.name == local)
            .ok_or_else(|| RuntimeError::Value(format!("unknown type {kind}")))?;
        Ok((plugin, ty))
    }

    pub fn parse(&self, kind: &str, text: &str) -> Result<BTreeMap<String, String>, RuntimeError> {
        let mut fuel = FUEL;
        self.call(kind, text, None, &mut fuel)
            .map(|(_, fields)| fields)
    }

    pub(super) fn call(
        &self,
        kind: &str,
        text: &str,
        operation: Option<&str>,
        fuel: &mut u64,
    ) -> Result<(String, BTreeMap<String, String>), RuntimeError> {
        let (plugin, ty) = self.resolve(kind)?;
        let allowance = FUEL.min(*fuel);
        *fuel -= allowance;
        let (mut store, bindings) = instantiate(&plugin.compiled, allowance)?;
        let guest = bindings.ardent_value_provider();
        let mut value = parse_instance(&bindings, &mut store, ty, text)?;
        if let Some(op) = operation {
            if !ty.operations.iter().any(|name| name == op) {
                return Err(RuntimeError::Invalid("operation does not accept this type"));
            }
            value = guest
                .call_apply(&mut store, &ty.name, op, &value)?
                .map_err(RuntimeError::Value)?;
            check(ty, &value)?;
            let parsed = guest
                .call_parse(&mut store, &ty.name, &value.text)?
                .map_err(RuntimeError::Value)?;
            if parsed.fields != value.fields || parsed.text != value.text {
                return Err(RuntimeError::Invalid("inconsistent operation result"));
            }
        }
        *fuel += store.get_fuel()?;
        let fields = ty
            .fields
            .iter()
            .zip(value.fields)
            .filter_map(|(field, v)| v.map(|v| (field.name.clone(), v)))
            .collect();
        Ok((value.text, fields))
    }
}

fn parse_instance(
    bindings: &bindings::ValuePlugin,
    store: &mut Store<HostState>,
    ty: &Declaration,
    text: &str,
) -> Result<Instance, RuntimeError> {
    let value = bindings
        .ardent_value_provider()
        .call_parse(store, &ty.name, text)?
        .map_err(RuntimeError::Value)?;
    check(ty, &value)?;
    if value.text != text {
        return Err(RuntimeError::Invalid("noncanonical value"));
    }
    Ok(value)
}

fn check(ty: &Declaration, value: &Instance) -> Result<(), RuntimeError> {
    if ty.fields.len() != value.fields.len()
        || ty
            .fields
            .iter()
            .zip(&value.fields)
            .any(|(f, v)| f.required && v.is_none())
    {
        return Err(RuntimeError::Invalid("invalid value fields"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CelEngine;

    #[test]
    fn formulas_cannot_call_actions() -> Result<(), RuntimeError> {
        let engine = CelEngine::new(None)?;
        assert!(engine.compile("1 + 1").is_ok());
        assert!(engine.compile("setProperty('new date')").is_err());
        Ok(())
    }

    #[test]
    fn datetime_checks_identity_shape_and_limits() -> Result<(), RuntimeError> {
        let bytes = include_bytes!("../../../../plugins/datetime/value.wasm");
        let mut plugin = ValuePlugin::compile(bytes, None, "datetime", "0.1.0")?;
        assert!(validate(&plugin.metadata, "other", "0.1.0").is_err());
        plugin.metadata.types.push(plugin.metadata.types[0].clone());
        assert!(validate(&plugin.metadata, "datetime", "0.1.0").is_err());
        plugin.metadata.types.pop();
        let ty = &mut plugin.metadata.types[0];
        assert_eq!(ty.property_base.as_deref(), Some("date-property"));
        for invalid in ["other.base", "DateTime", ""] {
            plugin.metadata.types[0].property_base = Some(invalid.into());
            assert!(validate(&plugin.metadata, "datetime", "0.1.0").is_err());
        }
        plugin.metadata.types[0].property_base = None;
        plugin.commands.clear();
        validate(&plugin.metadata, "datetime", "0.1.0")?;
        assert!(
            check(
                &plugin.metadata.types[0],
                &Instance {
                    text: String::new(),
                    fields: vec![]
                }
            )
            .is_err()
        );
        let mut providers = ValuePlugins::default();
        providers.insert(plugin);
        assert!(matches!(
            providers.parse("datetime.DateTime", "2026-02-29"),
            Err(RuntimeError::Value(message)) if message.contains("YYYY-MM-DD")
        ));
        assert!(
            providers
                .call("datetime.DateTime", "2028-02-28", None, &mut 1)
                .is_err()
        );
        let mut fuel = FUEL;
        let (text, fields) = providers.call(
            "datetime.DateTime",
            "2028-02-28",
            Some("nextDate"),
            &mut fuel,
        )?;
        assert_eq!(text, "2028-02-29");
        assert_eq!(fields["date"], text);
        assert!(fuel < FUEL);
        let engine = crate::CelEngine::new(None)?.with_values(providers.clone());
        assert!(
            engine
                .compile(r#"nextDate("2028-02-28").date"#)
                .and_then(|mut formula| formula.evaluate("{}"))
                .is_err()
        );
        let mut formula = engine
            .compile("nextDate(node.properties.due).date")
            .expect("date formula");
        let input = r#"{"node":{"properties":{"due":{"\u0000ardent-value":["due","datetime.DateTime","2028-02-28"]}}}}"#;
        assert!(formula.evaluate_metered(input, &mut 10).is_err());
        assert_eq!(formula.evaluate(input).expect("recovery"), "2028-02-29");
        let mut other = ValuePlugin::compile(bytes, None, "datetime", "0.1.0")?;
        other.metadata.name = "other".into();
        other.metadata.types[0].operations = vec!["nextDate".into(), "sourceRange".into()];
        providers.insert(other);
        assert_eq!(
            providers.conflicts().collect::<Vec<_>>(),
            ["nextDate", "sourceRange"]
        );
        assert_eq!(
            providers.operations(),
            [("previousDate".into(), "datetime.DateTime".into())]
        );
        Ok(())
    }
}
