//! A single compiled CEL formula evaluated within the host's Wasmtime store.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use ardent_computed_bindings::computed as bindings;
use bindings::Guest;
use bindings::ardent::computed::{
    functions,
    types::{
        EvaluationError, Inputs, ResultType, Scalar, ScalarType, Signature as PluginSignature,
    },
};
use cel::common::decls::Signature;
use cel::common::types::{
    BOOL_TYPE, CelBool, CelInt, CelNull, CelString, INT_TYPE, LIST_TYPE, MAP_TYPE, STRING_TYPE,
};
use cel::common::value::CowVal;
use cel::objects::KeyRef;
use cel::{Context, Env, ExecutionError, Program, RuntimeOptions, Value};
use serde_json::Value as Json;

mod inputs;
mod properties;
mod values;

pub struct Formula;

#[cfg(target_arch = "wasm32")]
bindings::export!(Formula with_types_in bindings);

struct Compiled {
    env: Arc<Env>,
    program: Program,
}

thread_local! {
    static PROGRAM: RefCell<Option<Compiled>> = const { RefCell::new(None) };
}

fn environment(
    functions: &[PluginSignature],
    operations: Vec<(String, String)>,
) -> Result<(Env, Vec<String>), String> {
    let mut env = Env::stdlib();
    env.set_options(RuntimeOptions::default().with_max_iterations(100_000));
    env.add_member_overload("only", "list.only()", LIST_TYPE, vec![], only)
        .and_then(|()| {
            env.add_overload(
                "listPosition",
                "listPosition(map)",
                Signature::new(vec![MAP_TYPE]).returns(INT_TYPE),
                list_position,
            )
        })
        .and_then(|()| {
            env.add_overload(
                "sourceRange",
                "sourceRange(map)",
                Signature::new(vec![MAP_TYPE]),
                source_range,
            )
        })
        .map_err(|e| e.to_string())?;
    for name in ["replace", "union"] {
        env.add_overload_with(
            name,
            &format!("{name}(map)"),
            Signature::new(vec![MAP_TYPE]),
            move |args| {
                let [property] = args.as_slice() else {
                    return Err(ExecutionError::invalid_argument_count(1, args.len()));
                };
                let value = property
                    .as_indexer()
                    .ok_or_else(|| ExecutionError::function_error(name, "expected this"))?
                    .get(&CelString::from(name))?;
                Ok(CowVal::Owned(value.into_owned()))
            },
        )
        .map_err(|e| e.to_string())?;
    }
    for function in functions {
        let name = function.name.clone();
        let kind = match function.returns {
            ScalarType::Boolean => BOOL_TYPE,
            ScalarType::Integer => INT_TYPE,
            ScalarType::Text => STRING_TYPE,
        };
        env.add_overload_with(
            &function.name,
            &format!("{}(map)", function.name),
            Signature::new(vec![MAP_TYPE]).returns(kind),
            move |args| invoke(&name, args),
        )
        .map_err(|e| e.to_string())?;
    }
    let conflicts = values::register(&mut env, operations)?;
    Ok((env, conflicts))
}

fn invoke<'b, 'v>(name: &str, args: Vec<CowVal<'b, 'v>>) -> Result<CowVal<'b, 'v>, ExecutionError> {
    let [node] = args.as_slice() else {
        return Err(ExecutionError::invalid_argument_count(1, args.len()));
    };
    let index = node
        .as_indexer()
        .and_then(|map| map.get(&CelString::from("node_id")).ok())
        .and_then(|v| u32::try_from(*v.downcast_ref::<CelInt>()?.inner()).ok())
        .ok_or_else(|| ExecutionError::function_error(name, "expected an outline node"))?;
    match functions::invoke(name, index).map_err(|e| ExecutionError::function_error(name, e))? {
        Scalar::Boolean(value) => Ok(CowVal::owned(CelBool::from(value))),
        Scalar::Integer(value) => Ok(CowVal::owned(CelInt::from(value))),
        Scalar::Text(value) => Ok(CowVal::owned(CelString::from(value))),
    }
}

impl Guest for Formula {
    fn compile(
        expression: String,
        functions: Vec<PluginSignature>,
        operations: Vec<(String, String)>,
        effects: Vec<String>,
    ) -> Result<Inputs, String> {
        PROGRAM.with_borrow_mut(|slot| {
            *slot = None;
            let (env, conflicts) = environment(&functions, operations)?;
            let inputs = inputs::analyze_with_functions(&expression, &functions, &env)?;
            let env = Arc::new(env);
            let program = env.compile(&expression).map_err(|e| e.to_string())?;
            if !conflicts.is_empty() || !effects.is_empty() {
                let refs = program.references();
                if let Some(name) = effects.iter().find(|name| refs.has_function(name)) {
                    return Err(format!("Action call {name} is unavailable in formulas"));
                }
                if let Some(name) = conflicts.iter().find(|name| refs.has_function(name)) {
                    return Err(format!(
                        "value operation conflicts with CEL function {name}"
                    ));
                }
            }
            *slot = Some(Compiled { env, program });
            Ok(inputs)
        })
    }

    fn evaluate(input: String, expected: ResultType) -> Result<Option<String>, EvaluationError> {
        let variables: HashMap<String, Json> = serde_json::from_str(&input)
            .map_err(|err| EvaluationError::Failure(err.to_string()))?;
        let value = PROGRAM.with_borrow(|slot| {
            let compiled = slot
                .as_ref()
                .ok_or_else(|| EvaluationError::Failure("no compiled formula".into()))?;
            let mut context = Context::with_env(Arc::clone(&compiled.env));
            for (name, value) in variables {
                let input = if matches!(name.as_str(), "this" | "arguments") {
                    properties::property(value)
                } else {
                    properties::variable(value)
                }
                .map_err(|e| EvaluationError::Failure(e.to_string()))?;
                context.add_variable_as_val(name, input);
            }
            compiled
                .program
                .execute(&context)
                .map_err(|error| match error {
                    ExecutionError::IterationBudgetExceeded { .. } => {
                        EvaluationError::ExecutionLimit
                    }
                    error => EvaluationError::Failure(error.to_string()),
                })
        })?;
        if value == Value::Null {
            return Ok(None);
        }
        let valid = match expected {
            ResultType::Integer => matches!(value, Value::Int(_) | Value::UInt(_)),
            ResultType::Number => matches!(value, Value::Int(_) | Value::UInt(_) | Value::Float(_)),
            ResultType::Boolean => matches!(value, Value::Bool(_)),
            ResultType::Text => matches!(value, Value::String(_)),
            _ => true,
        };
        if !valid {
            return Err(EvaluationError::Failure(format!(
                "result does not satisfy {expected:?}"
            )));
        }
        if matches!(expected, ResultType::Items) {
            let Value::List(items) = value else {
                return Err(EvaluationError::UnsupportedResult);
            };
            let items = items
                .iter()
                .map(|item| match item {
                    Value::Int(n) => Ok(Json::from(*n)),
                    Value::UInt(n) => Ok(Json::from(*n)),
                    Value::Float(n) if n.is_finite() => Ok(Json::from(*n)),
                    Value::Bool(v) => Ok(Json::from(*v)),
                    Value::String(s) => Ok(Json::from(s.as_str())),
                    _ => Err(EvaluationError::UnsupportedResult),
                })
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(Some(Json::Array(items).to_string()));
        }
        if let ResultType::Plugin(kind) = expected {
            return values::text(&value, &kind)
                .map(|text| Some(text.to_owned()))
                .map_err(EvaluationError::Failure);
        }
        if matches!(expected, ResultType::Range) {
            return range_endpoints(&value)
                .map(|(start, end)| Some(format!("{start}..{end}")))
                .ok_or_else(|| {
                    EvaluationError::Failure(
                        "expected a Range with ordered integer endpoints".into(),
                    )
                });
        }
        match value {
            Value::String(text) => Ok(Arc::unwrap_or_clone(text)),
            Value::Bool(flag) => Ok(flag.to_string()),
            Value::Int(n) => Ok(n.to_string()),
            Value::UInt(n) => Ok(n.to_string()),
            Value::Float(n) if n.is_finite() => Ok(n.to_string()),
            _ => Err(EvaluationError::UnsupportedResult),
        }
        .map(Some)
    }
}

fn range_endpoints(value: &Value) -> Option<(i64, i64)> {
    let Value::Map(map) = value else { return None };
    match (
        map.get(&KeyRef::String("start")),
        map.get(&KeyRef::String("end")),
    ) {
        (Some(Value::Int(start)), Some(Value::Int(end))) if map.map.len() == 2 && start <= end => {
            Some((*start, *end))
        }
        _ => None,
    }
}

fn source_range<'b, 'v>(args: Vec<CowVal<'b, 'v>>) -> Result<CowVal<'b, 'v>, ExecutionError> {
    let [node] = args.as_slice() else {
        return Err(ExecutionError::invalid_argument_count(1, args.len()));
    };
    let map = node
        .as_indexer()
        .ok_or_else(|| ExecutionError::function_error("sourceRange", "expected an outline node"))?;
    if !map
        .get(&CelString::from("kind"))
        .is_ok_and(|kind| kind.downcast_ref::<CelString>().is_some())
    {
        return Err(ExecutionError::function_error(
            "sourceRange",
            "expected an outline node",
        ));
    }
    match map.get(&CelString::from("source_range")) {
        Ok(span) => {
            if range_endpoints(&Value::try_from(span.as_ref())?).is_none() {
                return Err(ExecutionError::function_error(
                    "sourceRange",
                    "invalid source byte range",
                ));
            }
            Ok(CowVal::Owned(span.into_owned()))
        }
        Err(ExecutionError::NoSuchKey(_)) => Ok(CowVal::owned(CelNull)),
        Err(error) => Err(error),
    }
}

fn list_position<'b, 'v>(args: Vec<CowVal<'b, 'v>>) -> Result<CowVal<'b, 'v>, ExecutionError> {
    let [node] = args.as_slice() else {
        return Err(ExecutionError::invalid_argument_count(1, args.len()));
    };
    node.as_indexer()
        .and_then(|map| map.get(&CelString::from("list_position")).ok())
        .and_then(|value| value.downcast_ref::<CelInt>().copied())
        .map(CowVal::owned)
        .ok_or_else(|| ExecutionError::function_error("listPosition", "expected a list item"))
}

/// Select the unique match of a filtered list and report why selection failed.
fn only<'b, 'v>(args: Vec<CowVal<'b, 'v>>) -> Result<CowVal<'b, 'v>, ExecutionError> {
    let [list] = args.as_slice() else {
        return Err(ExecutionError::invalid_argument_count(1, args.len()));
    };
    let iterable = list
        .as_iterable()
        .ok_or_else(|| ExecutionError::function_error("only", "expected a list"))?;
    let mut items = iterable.iter();
    let item = items
        .next()
        .ok_or_else(|| ExecutionError::function_error("only", "no matching item"))?
        .clone_as_boxed();
    if items.next().is_some() {
        return Err(ExecutionError::function_error(
            "only",
            "ambiguous match: multiple items",
        ));
    }
    Ok(CowVal::Owned(item))
}

#[cfg(test)]
mod tests {
    use super::{Formula, Guest, ResultType};

    #[test]
    fn property_functions_preserve_typed_lists_and_absence()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"this":{"value":4,"replace":3,"union":[2,-1,4]}}"#;
        for (expr, kind, expected) in [
            ("this.value + replace(this)", ResultType::Scalar, Some("7")),
            (
                "union(this).filter(n, n > 0)",
                ResultType::Items,
                Some("[2,4]"),
            ),
            ("[]", ResultType::Items, Some("[]")),
            ("null", ResultType::Scalar, None),
            ("null", ResultType::Plugin("date".into()), None),
            ("''", ResultType::Scalar, Some("")),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(Formula::evaluate(input.into(), kind)?.as_deref(), expected);
        }
        Ok(())
    }

    #[test]
    fn only_selected_properties_decode_provider_values() -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"children":[{"properties":{"due":"ok"}},{"properties":{"due":{"\u0000ardent-value":["issue.due"]}}}]}"#;
        for (expr, expected) in [
            ("children[0].properties.due", "ok"),
            ("'due' in children[1].properties", "true"),
            ("children[1].properties.size()", "1"),
            ("children[1].properties == children[1].properties", "true"),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                Formula::evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
                expected
            );
        }
        Formula::compile("children[1].properties.due".into(), vec![], vec![], vec![])?;
        let error = Formula::evaluate(input.into(), ResultType::Scalar).expect_err("ambiguous");
        assert!(
            error.to_string().contains("issue.due: ambiguous property"),
            "{error}"
        );

        let raw =
            r#"{"node":{"views":{"test":[{"\u0000ardent-value":["issue.due"],"due":"raw"}]}}}"#;
        Formula::compile("node.views.test[0].due".into(), vec![], vec![], vec![])?;
        assert_eq!(
            Formula::evaluate(raw.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "raw"
        );
        Ok(())
    }

    #[test]
    fn reports_unknown_calls_even_when_their_arguments_are_dynamic() -> Result<(), String> {
        let inputs = Formula::compile(
            "badFunction(arguments.value) == 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            inputs.call_error.as_deref(),
            Some("unknown function badFunction")
        );
        let inputs = Formula::compile(
            "children.all(c, c.name.startsWith('A')) && nextDate(arguments.value).date > today"
                .into(),
            vec![],
            vec![("nextDate".into(), "datetime.DateTime".into())],
            vec![],
        )?;
        assert_eq!(inputs.call_error, None);
        Ok(())
    }

    #[test]
    fn conflicting_operations_only_affect_formulas_using_them() -> Result<(), String> {
        let ops = vec![("size".into(), "test.Type".into())];
        let error = Formula::compile("size(children)".into(), vec![], ops.clone(), vec![])
            .expect_err("collision");
        assert!(
            error.contains("conflicts with CEL function size"),
            "{error}"
        );
        Formula::compile("true".into(), vec![], ops, vec![])?;
        Ok(())
    }

    #[test]
    fn list_position_reads_only_the_requested_nodes_position()
    -> Result<(), Box<dyn std::error::Error>> {
        let inputs = Formula::compile(
            "listPosition(children[1]) + 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
        let child = inputs.children.expect("child input");
        assert!(child.list_position);
        assert!(child.properties.is_some_and(|p| p.is_empty()));
        assert!(child.views.is_some_and(|v| v.is_empty()));
        assert_eq!(
            Formula::evaluate(
                r#"{"children":[{},{"list_position":2}]}"#.into(),
                ResultType::Scalar
            )?
            .ok_or("missing value")?,
            "3"
        );
        let error = Formula::evaluate(r#"{"children":[{},{}]}"#.into(), ResultType::Scalar)
            .expect_err("non-list node");
        assert!(
            error.to_string().contains("expected a list item"),
            "{error}"
        );
        Ok(())
    }

    #[test]
    fn source_range_exposes_integer_fields_and_preserves_absence()
    -> Result<(), Box<dyn std::error::Error>> {
        let input =
            r#"{"children":[{"kind":"file","source_range":{"start":0,"end":0}},{"kind":"node"}]}"#;
        let inputs = Formula::compile("sourceRange(children[0])".into(), vec![], vec![], vec![])?;
        let facts = inputs.children.expect("requested child facts");
        assert!(facts.source_range);
        assert!(facts.properties.is_some_and(|p| p.is_empty()));
        assert_eq!(
            Formula::evaluate(input.into(), ResultType::Range)?.ok_or("missing value")?,
            "0..0"
        );
        Formula::compile("sourceRange(children[1])".into(), vec![], vec![], vec![])?;
        assert_eq!(Formula::evaluate(input.into(), ResultType::Range)?, None);
        Formula::compile(
            "sourceRange(children[1]) == null && sourceRange(children[0]).end == 0".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            Formula::evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "true"
        );
        for expr in [
            "sourceRange({}) == null",
            "sourceRange({'kind':'file', 'source_range':42}) + 1",
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            assert!(Formula::evaluate("{}".into(), ResultType::Scalar).is_err());
        }
        for invalid in [
            "'12..27'",
            "{'start':27,'end':12}",
            "{'start':12,'end':27,'extra':true}",
        ] {
            Formula::compile(invalid.into(), vec![], vec![], vec![])?;
            assert!(Formula::evaluate("{}".into(), ResultType::Range).is_err());
        }
        Ok(())
    }

    #[test]
    fn stored_integers_support_signed_and_unsigned_arithmetic()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"node":{"views":{"test":[{"signed":4,"unsigned":18446744073709551614}]}}}"#;
        Formula::compile(
            "node.views.test[0].signed + 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            Formula::evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "5"
        );
        Formula::compile(
            "node.views.test[0].unsigned + 1u".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            Formula::evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "18446744073709551615"
        );
        Ok(())
    }
}
