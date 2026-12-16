use std::collections::BTreeMap;

use wasmtime::component::InstancePre;

use super::{FUEL, HostState, Metadata, RuntimeError, instantiate, parse_instance};
use crate::runtime::exports_interface;

mod bindings {
    wasmtime::component::bindgen!({path: "../../wit/value", world: "default-provider"});
}

pub(super) fn load(
    compiled: &InstancePre<HostState>,
    metadata: &Metadata,
) -> Result<BTreeMap<String, String>, RuntimeError> {
    if !exports_interface(compiled, "ardent:value/defaults@0.1.0") {
        return Ok(BTreeMap::new());
    }
    let mut store = super::limited_store(compiled.engine())?;
    store.set_fuel(FUEL)?;
    let instance = compiled.instantiate(&mut store)?;
    let entries = bindings::DefaultProvider::new(&mut store, &instance)?
        .ardent_value_defaults()
        .call_describe_defaults(&mut store)?;
    validate(compiled, metadata, entries)
}

fn validate(
    compiled: &InstancePre<HostState>,
    metadata: &Metadata,
    entries: Vec<(String, Option<String>)>,
) -> Result<BTreeMap<String, String>, RuntimeError> {
    let mut missing: BTreeMap<_, _> = metadata
        .types
        .iter()
        .map(|ty| (ty.name.as_str(), ty))
        .collect();
    let mut values = BTreeMap::new();
    for (name, value) in entries {
        let ty = missing.remove(name.as_str()).ok_or_else(|| {
            RuntimeError::Value(format!(
                "{}.{name}: unknown or repeated default",
                metadata.name
            ))
        })?;
        if let Some(text) = value {
            let (mut store, bindings) = instantiate(compiled, FUEL)?;
            parse_instance(&bindings, &mut store, ty, &text).map_err(|e| {
                RuntimeError::Value(format!("{}.{name}: invalid default: {e}", metadata.name))
            })?;
            values.insert(name, text);
        }
    }
    if let Some(name) = missing.keys().next() {
        return Err(RuntimeError::Value(format!(
            "{}.{name}: missing default",
            metadata.name
        )));
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::value::ValuePlugin;

    #[test]
    fn defaults_cover_every_type_once_and_pass_the_provider_parser() -> Result<(), RuntimeError> {
        let bytes = include_bytes!("../../../../../plugins/datetime/value.wasm");
        let plugin = ValuePlugin::compile(bytes, None, "datetime", "0.1.0")?;
        assert!(exports_interface(
            &plugin.compiled,
            "ardent:value/defaults@0.1.0"
        ));
        assert!(plugin.defaults.is_empty());
        let check = |entries| validate(&plugin.compiled, &plugin.metadata, entries);
        let date = |day: &str| ("DateTime".into(), Some(day.to_owned()));
        assert_eq!(check(vec![date("2028-02-29")])?["DateTime"], "2028-02-29");
        assert!(check(vec![]).is_err());
        assert!(check(vec![("unknown".into(), None)]).is_err());
        assert!(check(vec![date("2028-02-29"), ("DateTime".into(), None)]).is_err());
        assert!(check(vec![date("2027-02-29")]).is_err());
        let legacy = include_bytes!("../../../tests/components/test-command.wasm");
        let plugin = ValuePlugin::compile(legacy, None, "datetime", "0.1.0")?;
        assert!(plugin.defaults.is_empty());
        Ok(())
    }
}
