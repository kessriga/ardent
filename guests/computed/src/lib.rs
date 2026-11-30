//! A single compiled CEL formula evaluated within the host's Wasmtime store.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use ardent_computed_bindings::computed as bindings;
use bindings::Guest;
use bindings::ardent::computed::types::{EvaluationError, Inputs};
use cel::{Context, Env, ExecutionError, Program, RuntimeOptions, Value};
use serde_json::Value as Json;

mod inputs;

pub struct Formula;

#[cfg(target_arch = "wasm32")]
bindings::export!(Formula with_types_in bindings);

thread_local! {
    static ENV: Arc<Env> = {
        let mut env = Env::stdlib();
        env.set_options(RuntimeOptions::default().with_max_iterations(100_000));
        Arc::new(env)
    };
    static PROGRAM: RefCell<Option<Program>> = const { RefCell::new(None) };
}

impl Guest for Formula {
    fn compile(expression: String) -> Result<Inputs, String> {
        PROGRAM.with_borrow_mut(|slot| {
            *slot = None;
            let inputs = inputs::analyze(&expression)?;
            *slot = Some(
                ENV.with(|env| env.compile(&expression))
                    .map_err(|err| err.to_string())?,
            );
            Ok(inputs)
        })
    }

    fn evaluate(input: String) -> Result<String, EvaluationError> {
        let variables: HashMap<String, Json> = serde_json::from_str(&input)
            .map_err(|err| EvaluationError::Failure(err.to_string()))?;
        let mut context = Context::with_env(ENV.with(Arc::clone));
        for (name, value) in variables {
            context.add_variable_from_value(name, input_value(value)?);
        }
        let value = PROGRAM.with_borrow(|slot| {
            let program = slot
                .as_ref()
                .ok_or_else(|| EvaluationError::Failure("no compiled formula".into()))?;
            program.execute(&context).map_err(|error| match error {
                ExecutionError::IterationBudgetExceeded { .. } => EvaluationError::ExecutionLimit,
                error => EvaluationError::Failure(error.to_string()),
            })
        })?;
        match value {
            Value::String(text) => Ok(Arc::unwrap_or_clone(text)),
            Value::Bool(flag) => Ok(flag.to_string()),
            Value::Int(n) => Ok(n.to_string()),
            Value::UInt(n) => Ok(n.to_string()),
            Value::Float(n) if n.is_finite() => Ok(n.to_string()),
            _ => Err(EvaluationError::UnsupportedResult),
        }
    }
}

fn input_value(value: Json) -> Result<Value, EvaluationError> {
    Ok(match value {
        Json::Null => Value::Null,
        Json::Bool(flag) => Value::Bool(flag),
        Json::String(text) => text.into(),
        Json::Number(n) => {
            // Stored YAML fields prefer signed integers whenever they fit.
            if let Some(n) = n.as_i64() {
                Value::Int(n)
            } else if let Some(n) = n.as_u64() {
                Value::UInt(n)
            } else {
                Value::Float(
                    n.as_f64()
                        .ok_or_else(|| EvaluationError::Failure("invalid numeric input".into()))?,
                )
            }
        }
        Json::Array(items) => items
            .into_iter()
            .map(input_value)
            .collect::<Result<Vec<_>, _>>()?
            .into(),
        Json::Object(fields) => fields
            .into_iter()
            .map(|(key, value)| Ok((key, input_value(value)?)))
            .collect::<Result<HashMap<_, _>, EvaluationError>>()?
            .into(),
    })
}

#[cfg(test)]
mod tests {
    use super::{Formula, Guest};

    #[test]
    fn stored_integers_support_signed_and_unsigned_arithmetic()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"node":{"views":{"test":[{"signed":4,"unsigned":18446744073709551614}]}}}"#;
        Formula::compile("node.views.test[0].signed + 1".into())?;
        assert_eq!(Formula::evaluate(input.into())?, "5");
        Formula::compile("node.views.test[0].unsigned + 1u".into())?;
        assert_eq!(Formula::evaluate(input.into())?, "18446744073709551615");
        Ok(())
    }
}
