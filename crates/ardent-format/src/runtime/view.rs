//! Bind the required stored view interface and its optional inline properties on the same instance.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use ardent_core::properties::Property;
use ardent_core::view::{FieldValue, Fields};
use wasmtime::component::InstancePre;
use wasmtime::{CacheConfig, Store};

use super::{
    CALL_FUEL, HostState, RuntimeError, compile_component, diagnostic, exports_interface,
    limited_store,
};

wasmtime::component::bindgen!({ path: "../../wit/view", world: "editable-stored-view" });
use ardent::plugin::types::{Field, Value};
use exports::ardent::plugin::{inline_properties, property_edits, stored};

mod host;
pub use host::{Backlink, ViewHost};

pub(crate) const INTERFACES: &str = "ardent:plugin/stored@0.1.0+ardent:plugin/inline-properties@0.1.0+ardent:plugin/property-edits@0.1.0";
const INLINE_PROPERTIES: &str = "ardent:plugin/inline-properties@0.1.0";
const PROPERTY_EDITS: &str = "ardent:plugin/property-edits@0.1.0";

/// A stored view that validates entry fields and may contribute properties to the open outline.
pub(crate) struct ViewRuntime {
    compiled: InstancePre<HostState>,
    active: Option<Instance>,
}

impl Clone for ViewRuntime {
    fn clone(&self) -> Self {
        Self {
            compiled: self.compiled.clone(),
            active: None,
        }
    }
}

struct Instance {
    store: Store<HostState>,
    stored: stored::Guest,
    properties: Option<inline_properties::Guest>,
    edits: Option<property_edits::Guest>,
}

impl Instance {
    fn new(compiled: &InstancePre<HostState>, host: &Arc<ViewHost>) -> wasmtime::Result<Self> {
        let mut store = limited_store(compiled.engine())?;
        store.data_mut().view = Arc::clone(host);
        let instance = compiled.instantiate(&mut store)?;
        let stored = stored::GuestIndices::new(compiled)?.load(&mut store, &instance)?;
        let properties = if exports_interface(compiled, INLINE_PROPERTIES) {
            Some(inline_properties::GuestIndices::new(compiled)?.load(&mut store, &instance)?)
        } else {
            None
        };
        Ok(Self {
            edits: if exports_interface(compiled, PROPERTY_EDITS) {
                Some(property_edits::GuestIndices::new(compiled)?.load(&mut store, &instance)?)
            } else {
                None
            },
            store,
            stored,
            properties,
        })
    }
}

impl ViewRuntime {
    pub(crate) fn compile(bytes: &[u8], cache: Option<CacheConfig>) -> Result<Self, RuntimeError> {
        let compiled = compile_component(bytes, cache, host::link)?;
        if !exports_interface(&compiled, "ardent:plugin/stored@0.1.0") {
            return Err(RuntimeError::Invalid(
                "missing ardent:plugin/stored@0.1.0 export",
            ));
        }
        Ok(Self {
            compiled,
            active: None,
        })
    }

    pub(crate) fn info(&mut self) -> Result<(String, String), RuntimeError> {
        let info = self.call(&Arc::default(), |i| i.stored.call_info(&mut i.store))?;
        Ok((info.name, info.version))
    }

    fn call<T>(
        &mut self,
        host: &Arc<ViewHost>,
        run: impl FnOnce(&mut Instance) -> wasmtime::Result<T>,
    ) -> Result<T, RuntimeError> {
        let mut instance = match self.active.take() {
            Some(mut i) => {
                i.store.data_mut().backlink_reads.clear();
                i.store.data_mut().view = Arc::clone(host);
                i
            }
            None => Instance::new(&self.compiled, host)?,
        };
        instance.store.set_fuel(CALL_FUEL)?;
        let result = run(&mut instance)?;
        self.active = Some(instance);
        Ok(result)
    }

    pub(crate) fn take_backlink_reads(&mut self) -> BTreeSet<String> {
        self.active
            .as_mut()
            .map(|instance| std::mem::take(&mut instance.store.data_mut().backlink_reads))
            .unwrap_or_default()
    }

    /// Validates the entry through the component, preserving the normalized field order.
    pub fn check(&mut self, host: &Arc<ViewHost>, fields: &Fields) -> Result<Fields, RuntimeError> {
        let input = guest_fields(fields)?;
        let result = self
            .call(host, |i| i.stored.call_check(&mut i.store, &input))?
            .map_err(|error| RuntimeError::ViewFields(diagnostic::summary(error)))?;
        let mut checked = Fields::new();
        for field in result {
            let value = match field.value {
                Value::Text(text) => FieldValue::Text(text),
                Value::Number(number) if number.is_finite() => match fields.get(&field.name) {
                    Some(original @ FieldValue::Integer(n)) if *n as f64 == number => {
                        original.clone()
                    }
                    Some(original @ FieldValue::Unsigned(n)) if *n as f64 == number => {
                        original.clone()
                    }
                    _ => FieldValue::Number(number),
                },
                Value::Number(_) => return Err(RuntimeError::Invalid("non-finite numeric field")),
                Value::Flag(flag) => FieldValue::Flag(flag),
                Value::Texts(texts) => FieldValue::Texts(texts),
            };
            if field.name.is_empty() || checked.insert(field.name, value).is_some() {
                return Err(RuntimeError::Invalid("empty or duplicate field name"));
            }
        }
        Ok(checked)
    }

    pub(crate) fn summary(
        &mut self,
        host: &Arc<ViewHost>,
        fields: &Fields,
    ) -> Result<String, RuntimeError> {
        let fields = guest_fields(fields)?;
        self.call(host, |i| i.stored.call_summary(&mut i.store, &fields))
    }

    /// Requests display values from already checked fields and the target node’s source properties.
    pub fn properties(
        &mut self,
        host: &Arc<ViewHost>,
        fields: &Fields,
        format: &str,
        source: &[Property],
    ) -> Result<Vec<Property>, RuntimeError> {
        let fields = guest_fields(fields)?;
        let result = self.call(host, |i| {
            let Some(bindings) = &i.properties else {
                return Ok(Vec::new());
            };
            let properties = guest_properties(source);
            bindings.call_properties(&mut i.store, &fields, format, &properties)
        })?;
        let mut names = HashSet::new();
        for property in &result {
            if property.name.trim().is_empty() || !names.insert(property.name.as_str()) {
                return Err(RuntimeError::Invalid("empty or duplicate property name"));
            }
        }
        Ok(result
            .into_iter()
            .map(|p| Property {
                name: p.name,
                value: p.value,
                inline: p.inline,
            })
            .collect())
    }

    pub(crate) fn edit_bindings(
        &mut self,
        host: &Arc<ViewHost>,
        fields: &Fields,
        format: &str,
        source: &[Property],
    ) -> Result<Vec<(usize, String)>, RuntimeError> {
        let fields = guest_fields(fields)?;
        self.call(host, |i| {
            let Some(edits) = &i.edits else {
                return Ok(Vec::new());
            };
            let bindings =
                edits.call_bindings(&mut i.store, &fields, format, &guest_properties(source))?;
            Ok(bindings
                .into_iter()
                .map(|b| (b.row as usize, b.field_name))
                .collect())
        })
    }

    pub(crate) fn validate_edit(
        &mut self,
        host: &Arc<ViewHost>,
        field: &str,
        draft: &str,
    ) -> Result<String, RuntimeError> {
        self.call(host, |i| match &i.edits {
            Some(edits) => edits.call_validate(&mut i.store, field, draft),
            None => Ok(Err("view plugin does not support edits".into())),
        })?
        .map_err(|reason| RuntimeError::ViewFields(diagnostic::summary(reason)))
    }
}

fn guest_properties(source: &[Property]) -> Vec<inline_properties::Property> {
    source
        .iter()
        .map(|p| inline_properties::Property {
            name: p.name.clone(),
            value: p.value.clone(),
            inline: p.inline,
        })
        .collect()
}

fn guest_integer(name: &str, integer: i128) -> Result<Value, RuntimeError> {
    let number = integer as f64;
    // A cast back to i64 or u64 would saturate at the maximum and hide rounding.
    if number as i128 != integer {
        return Err(RuntimeError::ViewFields(format!(
            "field {name} contains an integer the view plugin cannot represent exactly"
        )));
    }
    Ok(Value::Number(number))
}

fn guest_fields(fields: &Fields) -> Result<Vec<Field>, RuntimeError> {
    fields
        .iter()
        .map(|(name, value)| {
            Ok(Field {
                name: name.clone(),
                value: match value {
                    FieldValue::Text(text) => Value::Text(text.clone()),
                    FieldValue::Integer(number) => guest_integer(name, i128::from(*number))?,
                    FieldValue::Unsigned(number) => guest_integer(name, i128::from(*number))?,
                    FieldValue::Number(number) => Value::Number(*number),
                    FieldValue::Flag(flag) => Value::Flag(*flag),
                    FieldValue::Texts(texts) => Value::Texts(texts.clone()),
                    FieldValue::Values(_) => {
                        return Err(RuntimeError::Invalid(
                            "view plugin cannot receive a non-text list",
                        ));
                    }
                },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::InstalledPackages;

    fn release() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown-task")
    }

    #[test]
    fn stored_view_integers_must_cross_the_guest_boundary_exactly() {
        let convert = |value| guest_fields(&Fields::from([("counter".into(), value)]));
        for value in [
            FieldValue::Integer((1 << 53) + 1),
            FieldValue::Integer(-((1 << 53) + 1)),
            FieldValue::Integer(i64::MAX),
            FieldValue::Unsigned(u64::MAX),
        ] {
            assert!(
                matches!(convert(value), Err(RuntimeError::ViewFields(message)) if message.contains("counter"))
            );
        }
        for value in [
            FieldValue::Integer(1 << 53),
            FieldValue::Integer(i64::MIN),
            FieldValue::Unsigned(1 << 63),
        ] {
            assert!(convert(value).is_ok());
        }
    }

    #[test]
    fn checks_typed_fields_and_receives_the_target_format_and_source_values()
    -> Result<(), Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let installed = dir.path().join("plugins/markdown-task");
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", "view.wasm"] {
            fs::copy(release().join(file), installed.join(file))?;
        }
        let packages = InstalledPackages::discover(dir.path())?;
        let mut view = packages.load_view("markdown-task")?.ok_or("missing view")?;
        assert_eq!(view.name, "markdown-task");
        let mut fields = Fields::from([
            (
                "tags".into(),
                FieldValue::Texts(vec!["p1".into(), "home".into()]),
            ),
            ("deadline".into(), FieldValue::Text("2026-12-01".into())),
            ("urgent".into(), FieldValue::Flag(false)),
            ("priority".into(), FieldValue::Number(2.0)),
        ]);
        let checked = view.check(&fields)?;
        assert!(checked.iter().eq(fields.iter()));
        let source = [Property {
            name: "checked".into(),
            value: "false".into(),
            inline: true,
        }];
        assert!(view.properties(&checked, "rust", &source)?.is_empty());
        assert!(view.properties(&checked, "markdown", &[])?.is_empty());
        let rows = view.properties(&checked, "markdown", &source)?;
        assert_eq!(
            view.edit_bindings(&checked, "markdown", &source, &rows)?
                .get(&0)
                .map(String::as_str),
            Some("deadline"),
        );
        assert_eq!(view.validate_edit("deadline", "2028-02-29")?, "2028-02-29");
        let legacy = Fields::from([("deadline".into(), FieldValue::Text("next Friday".into()))]);
        assert_eq!(view.check(&legacy)?, legacy);
        assert!(view.validate_edit("tags", "2028-02-29").is_err());
        assert_eq!(
            rows,
            [Property {
                name: "deadline".into(),
                value: "2026-12-01".into(),
                inline: true
            }]
        );
        fields.insert("deadline".into(), FieldValue::Flag(true));
        assert!(matches!(
            view.check(&fields),
            Err(RuntimeError::ViewFields(_))
        ));
        Ok(())
    }

    #[test]
    fn stored_plugin_reads_current_outlines_and_backlink_summaries() -> Result<(), Box<dyn Error>> {
        use ardent_core::outline::{Outline, ScannedNode};

        let file = "src/notes.md";
        let target = "src/notes.md#Example";
        let outline = Outline::build(
            "markdown",
            file,
            b"Example",
            &[ScannedNode {
                kind: "heading".into(),
                declared_name: false,
                label: "Example".into(),
                range: 0..7,
                label_ranges: vec![],
                children: vec![],
            }],
        );
        let fields = Fields::from([
            ("file".into(), FieldValue::Text(file.into())),
            ("target".into(), FieldValue::Text(target.into())),
            ("text".into(), FieldValue::Text("See the plan".into())),
        ]);
        let mut runtime = ViewRuntime::compile(
            include_bytes!("../../tests/components/test-view.wasm"),
            None,
        )?;
        let empty = Arc::default();
        assert_eq!(runtime.check(&empty, &fields)?, fields);
        let mut host = ViewHost::default();
        Arc::make_mut(&mut host.outlines).insert(file.into(), outline);
        host.backlinks.insert(
            target.into(),
            vec![Backlink {
                view: "comments".into(),
                anchor: "plan.md".into(),
                summary: "Read this".into(),
            }],
        );
        let host = Arc::new(host);
        let checked = runtime.check(&host, &fields)?;
        assert_eq!(checked["last-label"], FieldValue::Text("Example".into()));
        assert_eq!(checked["last-parent"], FieldValue::Number(0.0));
        assert_eq!(
            checked["link-summary"],
            FieldValue::Text("Read this".into())
        );
        assert_eq!(runtime.summary(&host, &fields)?, "See the plan");
        let rows = runtime.properties(&host, &fields, "markdown", &[])?;
        assert!(
            rows.iter()
                .any(|p| p.name == "link-summary" && p.value == "Read this")
        );
        assert_eq!(runtime.check(&empty, &fields)?, fields);
        Ok(())
    }

    #[test]
    fn base_interface_still_validates_entries_without_inline_properties()
    -> Result<(), Box<dyn Error>> {
        let mut bytes = fs::read(release().join("view.wasm"))?;
        // Rename the optional interface to model an unrelated export on a base-only view.
        for offset in 0..bytes.len() {
            if bytes[offset..].starts_with(INLINE_PROPERTIES.as_bytes()) {
                bytes[offset + "ardent:plugin/".len()] = b'x';
            }
        }
        let mut view = ViewRuntime::compile(&bytes, None)?;
        let fields = Fields::from([("deadline".into(), FieldValue::Text("2026-12-01".into()))]);
        let host = Arc::default();
        let checked = view.check(&host, &fields)?;
        assert_eq!(fields, checked);
        let source = [Property {
            name: "checked".into(),
            value: "false".into(),
            inline: true,
        }];
        assert!(
            view.properties(&host, &checked, "markdown", &source)?
                .is_empty()
        );
        Ok(())
    }
}
