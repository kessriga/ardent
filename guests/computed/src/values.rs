use std::collections::HashMap;
use std::sync::Arc;

use super::{CowVal, Env, ExecutionError, Json, KeyRef, MAP_TYPE, Signature, Value, functions};
use cel::objects::Opaque;

pub(super) const KEY: &str = "\0ardent-value";

// Only a provider call can create this marker, even if a formula builds a map with identical fields.
#[derive(Debug, Eq, PartialEq)]
struct Identity {
    kind: String,
    text: String,
}

impl Opaque for Identity {
    fn runtime_type_name(&self) -> &str {
        "ardent.ValueIdentity"
    }
}

pub(super) fn text<'a>(value: &'a Value, kind: &str) -> Result<&'a str, String> {
    if let Value::Map(map) = value
        && let Some(Value::Opaque(token)) = map.get(&KeyRef::String(KEY))
        && let Some(identity) = token.downcast_ref::<Identity>()
        && identity.kind == kind
    {
        return Ok(&identity.text);
    }
    Err(format!("expected {kind}"))
}

fn call(kind: &str, op: Option<&str>, text: &str) -> Result<Value, String> {
    let (text, fields) = functions::value_call(kind, op, text)?;
    let mut map: HashMap<String, Value> = fields
        .into_iter()
        .map(|(key, value)| (key, value.into()))
        .collect();
    map.insert(
        KEY.into(),
        Value::Opaque(Arc::new(Identity {
            kind: kind.into(),
            text,
        })),
    );
    Ok(map.into())
}

pub(super) fn parse(input: &Json) -> Result<Value, ExecutionError> {
    let failed = |id: &str, cause: &str| {
        let detail = serde_json::json!([cause, [id]]);
        super::properties::dependency(&detail)
    };
    match input.as_array().map(Vec::as_slice) {
        Some([Json::String(id)]) => Err(failed(id, "ambiguous property")),
        Some([Json::String(id), Json::String(reason)]) => Err(failed(id, reason)),
        Some([Json::String(id), Json::String(kind), Json::String(value)]) => {
            call(kind, None, value).map_err(|error| failed(id, &error))
        }
        _ => Err(ExecutionError::function_error(
            "properties",
            "invalid typed input",
        )),
    }
}

pub(super) fn register(
    env: &mut Env,
    operations: Vec<(String, String)>,
) -> Result<Vec<String>, String> {
    let mut conflicts = Vec::new();
    for (name, kind) in operations {
        if env.function(&name).is_some() {
            conflicts.push(name);
            continue;
        }
        let op = name.clone();
        env.add_overload_with(
            &name,
            &format!("{name}(map)"),
            Signature::new(vec![MAP_TYPE]).returns(MAP_TYPE),
            move |args| {
                let [value] = args.as_slice() else {
                    return Err(ExecutionError::invalid_argument_count(1, args.len()));
                };
                let input = Value::try_from(value.as_ref())?;
                let result = text(&input, &kind)
                    .and_then(|v| call(&kind, Some(&op), v))
                    .map_err(|e| ExecutionError::function_error(&op, e))?;
                Ok(CowVal::Owned(result.try_into()?))
            },
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(conflicts)
}
