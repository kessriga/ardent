//! The checker and the runtime use the same node and contribution operations.
use super::{
    PluginSignature, ScalarType, Usage, entities, invoke, list_position, properties, source_range,
};
use cel::common::decls::Signature;
use cel::common::types::{BOOL_TYPE, INT_TYPE, MAP_TYPE, STRING_TYPE, Type};
use cel::{Env, ExecutionError};
use cel_core::CelType;

pub(super) enum NodeFunction {
    Position,
    Range,
    Format(ScalarType),
}

impl NodeFunction {
    pub(super) fn result(&self) -> (Type, CelType) {
        match self {
            Self::Position | Self::Format(ScalarType::Integer) => (INT_TYPE, CelType::Int),
            Self::Range => (MAP_TYPE, CelType::Message("Range".into())),
            Self::Format(ScalarType::Boolean) => (BOOL_TYPE, CelType::Bool),
            Self::Format(ScalarType::Text) => (STRING_TYPE, CelType::String),
        }
    }
}

pub(super) fn node_functions(
    formats: &[PluginSignature],
) -> impl Iterator<Item = (&str, NodeFunction)> {
    [
        ("listPosition", NodeFunction::Position),
        ("sourceRange", NodeFunction::Range),
    ]
    .into_iter()
    .chain(
        formats
            .iter()
            .map(|f| (f.name.as_str(), NodeFunction::Format(f.returns))),
    )
}

pub(super) fn contributions(usage: Option<&Usage>) -> &'static [&'static str] {
    match usage {
        Some(Usage::Property(kind) | Usage::Legacy(kind)) if !kind.is_list => &["replace"],
        Some(Usage::Guard | Usage::Invariant | Usage::Precondition(_)) => &[],
        _ => &["replace", "union"],
    }
}

pub(super) fn register(
    env: &mut Env,
    formats: &[PluginSignature],
    usage: Option<&Usage>,
) -> Result<(), String> {
    for (name, function) in node_functions(formats) {
        let id = format!("{name}({})", entities::NODE);
        let (result, _) = function.result();
        let signature = Signature::new(vec![Type::new_struct_type(entities::NODE)]).returns(result);
        match function {
            NodeFunction::Position => env.add_overload(name, &id, signature, list_position),
            NodeFunction::Range => env.add_overload(name, &id, signature, source_range),
            NodeFunction::Format(_) => {
                let operation = name.to_owned();
                env.add_overload_with(name, &id, signature, move |args| invoke(&operation, args))
            }
        }
        .map_err(|e| e.to_string())?;
    }
    for &name in contributions(usage) {
        env.add_overload_with(
            name,
            &format!("{name}(this)"),
            vec![MAP_TYPE],
            move |args| {
                let [value] = args.as_slice() else {
                    return Err(ExecutionError::invalid_argument_count(1, args.len()));
                };
                properties::Contribution::from_val(value.as_ref())
                    .ok_or_else(|| ExecutionError::function_error(name, "expected this"))?
                    .read(name)
            },
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}
