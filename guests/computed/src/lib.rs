//! A single compiled CEL formula evaluated within the host's Wasmtime store.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use ardent_computed_bindings::computed as bindings;
use bindings::Guest;
use bindings::ardent::computed::{
    functions,
    types::{
        Evaluation, EvaluationError, InputMode, Inputs, ResultType, Scalar, ScalarType,
        Signature as PluginSignature,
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
    reads_entity: bool,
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
            let (mut env, conflicts) = environment(&functions, operations)?;
            let inputs = inputs::analyze_with_functions(&expression, &functions, &env)?;
            if inputs.variables.iter().any(|name| name == "this")
                || [&inputs.node, &inputs.children, &inputs.descendants]
                    .into_iter()
                    .flatten()
                    .any(|facts| facts.properties.is_none())
            {
                properties::register_comparisons(&mut env)?;
            }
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
            let reads_entity = inputs.variables.iter().any(|name| name == "entity");
            *slot = Some(Compiled {
                env,
                program,
                reads_entity,
            });
            Ok(inputs)
        })
    }

    fn evaluate(
        input: String,
        expected: ResultType,
        track_reads: bool,
        mode: InputMode,
    ) -> Evaluation {
        let reads = track_reads.then(properties::Reads::default);
        let value = run(&input, reads.as_ref(), mode, expected);
        Evaluation {
            value,
            reads: reads.map(properties::collected).unwrap_or_default(),
        }
    }
}

fn run(
    input: &str,
    reads: Option<&properties::Reads>,
    mode: InputMode,
    expected: ResultType,
) -> Result<Option<String>, EvaluationError> {
    let variables: HashMap<String, Json> =
        serde_json::from_str(input).map_err(|err| EvaluationError::Failure(err.to_string()))?;
    PROGRAM.with_borrow(|slot| {
        let pending = properties::Pending::default();
        let compiled = slot
            .as_ref()
            .ok_or_else(|| EvaluationError::Failure("no compiled formula".into()))?;
        let mut context = Context::with_env(Arc::clone(&compiled.env));
        let alias_node = compiled.reads_entity && !variables.contains_key("entity");
        for (name, value) in variables {
            let track = reads.filter(|_| name == "node" || name == "entity");
            let input = properties::variable(&name, value, &pending, track, &mode)
                .map_err(|e| EvaluationError::Failure(e.to_string()))?;
            // Both names refer to the same receiver. Transfer its fields only once.
            if alias_node && name == "node" {
                context.add_variable_as_val("entity", input.clone_as_boxed());
            }
            context.add_variable_as_val(name, input);
        }
        let result = compiled.program.execute(&context);
        if let Some(key) = pending.get() {
            return Err(EvaluationError::Failure(format!("Pending property: {key}")));
        }
        let value = result.map_err(evaluation_error)?;
        if matches!(mode, InputMode::Unknown) && properties::unknown(&value) {
            return Err(EvaluationError::MissingInput);
        }
        result_text(value, expected)
    })
}

fn evaluation_error(error: ExecutionError) -> EvaluationError {
    match error {
        ExecutionError::UndeclaredReference(ref name)
            if matches!(
                name.as_str(),
                "node" | "entity" | "children" | "descendants"
            ) =>
        {
            EvaluationError::MissingNodeInput(error.to_string())
        }
        ExecutionError::IterationBudgetExceeded { .. } => EvaluationError::ExecutionLimit,
        ExecutionError::FunctionError { function, message } if function == properties::PENDING => {
            EvaluationError::Failure(format!("Pending property: {message}"))
        }
        error if properties::needs_input(&error) => EvaluationError::MissingInput,
        error => EvaluationError::Failure(error.to_string()),
    }
}

fn result_text(value: Value, expected: ResultType) -> Result<Option<String>, EvaluationError> {
    if value == Value::Null || properties::absent(&value) {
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
                EvaluationError::Failure("expected a Range with ordered integer endpoints".into())
            });
    }
    match value {
        Value::String(text) if matches!(expected, ResultType::JsonScalar) => {
            Ok(Json::from(text.as_str()).to_string())
        }
        Value::String(text) => Ok(Arc::unwrap_or_clone(text)),
        Value::Bool(flag) => Ok(flag.to_string()),
        Value::Int(n) => Ok(n.to_string()),
        Value::UInt(n) => Ok(n.to_string()),
        Value::Float(n) if n.is_finite() => Ok(Json::from(n).to_string()),
        _ => Err(EvaluationError::UnsupportedResult),
    }
    .map(Some)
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
    use super::{EvaluationError, Formula, Guest, InputMode, ResultType};

    fn evaluate(input: String, kind: ResultType) -> Result<Option<String>, String> {
        Formula::evaluate(input, kind, false, InputMode::Actual)
            .value
            .map_err(|error| format!("{error:?}"))
    }

    #[test]
    fn only_a_reached_node_read_needs_a_node() -> Result<(), String> {
        for (expr, missing) in [
            ("true ? 1 / 0 : node.name", false),
            ("false ? 1 / 0 : node.name", true),
            ("children.size()", true),
            ("entity.properties.score", true),
            ("descendants.size()", true),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let result =
                Formula::evaluate("{}".into(), ResultType::Scalar, false, InputMode::Actual);
            assert_eq!(
                matches!(result.value, Err(EvaluationError::MissingNodeInput(_))),
                missing,
                "{expr}"
            );
        }
        Ok(())
    }

    #[test]
    fn reads_follow_the_executed_branch_even_when_evaluation_fails() -> Result<(), String> {
        let input = r#"{"node":{"name":"New","properties":{}}}"#;
        for (expr, read) in [
            (
                r#"node.name == "New" ? 1 / 0 : node.properties.score"#,
                false,
            ),
            (
                r#"node.name == "New" ? null : node.properties.score"#,
                false,
            ),
            ("node.properties.score * 2", true),
            ("has(node.properties.score) ? 1 : null", true),
            (r#""score" in node.properties ? 1 : null"#, true),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let result =
                Formula::evaluate(input.into(), ResultType::Integer, true, InputMode::Actual);
            assert_eq!(
                result.reads,
                if read { vec!["score"] } else { vec![] },
                "{expr}"
            );
        }
        Ok(())
    }

    #[test]
    fn supplying_an_answer_can_reveal_a_prerequisite() -> Result<(), String> {
        let input = r#"{"node":{"properties":{}},"this":{"value":null}}"#;
        Formula::compile(
            "this.value == null ? null : node.properties.score".into(),
            vec![],
            vec![],
            vec![],
        )?;
        let result = Formula::evaluate(input.into(), ResultType::Integer, true, InputMode::Actual);
        assert!(result.reads.is_empty());
        let probe = Formula::evaluate(input.into(), ResultType::Integer, true, InputMode::Unknown);
        assert_eq!(probe.reads, ["score"]);
        Ok(())
    }

    #[test]
    fn only_inputs_that_affect_the_result_can_explain_absence() -> Result<(), String> {
        let input = r#"{"node":{"name":"New"},"this":{"value":null,"replace":null}}"#;
        for (expr, dependent) in [
            (r#"node.name == "New" ? null : this.value"#, false),
            (r#"node.name == "New" ? "" : replace(this)"#, false),
            ("this.value == null ? null : this.value", true),
            (r#"this.value in {"green": 1} ? this.value : """#, true),
            (r#"this.value in {} ? this.value : """#, false),
            (
                r#"this.value == null ? null : (node.name == "New" ? null : this.value)"#,
                false,
            ),
            (
                r#"node.name == "New" ? null : (this.value == null ? null : this.value)"#,
                false,
            ),
            (
                r#"type(this.value) == null_type ? null : (node.name == "New" ? "" : this.value)"#,
                false,
            ),
            (
                r#"this == {"value":null,"replace":null} ? null : this.value"#,
                true,
            ),
            (
                r#"this in [{"value":null,"replace":null}] ? null : this.value"#,
                true,
            ),
            (
                r#"this.value == null || node.name == "New" ? null : this.value"#,
                false,
            ),
            (
                r#"node.name == "New" || this.value == null ? null : this.value"#,
                false,
            ),
            (
                r#"this.value != null && node.name != "New" ? this.value : null"#,
                false,
            ),
            ("[this.value, null][1]", false),
            ("[this.value == null, null][1]", false),
            ("[type(this.value), null][1]", false),
            ("null in [this.value, null] ? null : this.value", false),
            ("[this.value, null][0]", true),
            (r#"this.value in [null] ? "" : this.value"#, true),
            (r#"type(this.value) == null_type ? null : this.value"#, true),
            (r#"this.value == "ok" ? this.value : null"#, true),
            (r#"this == null ? this.value : null"#, false),
            (r#"size(this) == 2 ? null : this.value"#, false),
            (
                r#"{"value": this.value, "name": node.name} == {"value": null, "name": "Old"} ? this.value : null"#,
                false,
            ),
            ("replace(this)", true),
            (r#"this["value"]"#, true),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let result = evaluate(input.into(), ResultType::Text)?;
            assert!(result.as_deref().is_none_or(str::is_empty));
            let probe =
                Formula::evaluate(input.into(), ResultType::Text, false, InputMode::Unknown);
            match probe.value {
                Ok(text) => assert!(
                    !dependent && text.as_deref().is_none_or(str::is_empty),
                    "{expr}"
                ),
                Err(EvaluationError::MissingInput) => assert!(dependent, "{expr}"),
                Err(error) => return Err(format!("{expr}: {error:?}")),
            }
        }
        Ok(())
    }

    #[test]
    fn probes_return_concrete_results_and_check_the_declared_type() -> Result<(), String> {
        let input = r#"{"this":{"value":null}}"#;
        Formula::compile(
            r#"this.value == null ? null : "green""#.into(),
            vec![],
            vec![],
            vec![],
        )?;
        let text = Formula::evaluate(input.into(), ResultType::Text, false, InputMode::Unknown);
        assert_eq!(
            text.value.map_err(|e| format!("{e:?}"))?.as_deref(),
            Some("green")
        );
        let integer =
            Formula::evaluate(input.into(), ResultType::Integer, false, InputMode::Unknown);
        assert!(matches!(integer.value, Err(EvaluationError::Failure(_))));
        Ok(())
    }

    #[test]
    fn list_input_can_change_an_empty_union_but_not_a_discarded_one() -> Result<(), String> {
        for (expr, dependent) in [
            ("union(this)", true),
            ("union(this).filter(x, x > 0)", true),
            ("[union(this), []][1]", false),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let input = r#"{"this":{"union":[]}}"#;
            let result = evaluate(input.into(), ResultType::Items)?;
            assert_eq!(result.as_deref(), Some("[]"));
            let probe =
                Formula::evaluate(input.into(), ResultType::Items, false, InputMode::Unknown);
            if dependent {
                assert!(
                    matches!(probe.value, Err(EvaluationError::MissingInput)),
                    "{expr}"
                );
            } else {
                assert_eq!(
                    probe.value.map_err(|e| format!("{e:?}"))?.as_deref(),
                    Some("[]")
                );
            }
        }
        Ok(())
    }

    #[test]
    fn node_rules_share_one_receiver() -> Result<(), Box<dyn std::error::Error>> {
        Formula::compile("node.name == entity.name".into(), vec![], vec![], vec![])?;
        assert_eq!(
            evaluate(r#"{"node":{"name":"review"}}"#.into(), ResultType::Boolean)
                .map_err(|e| format!("{e:?}"))?
                .as_deref(),
            Some("true")
        );
        Ok(())
    }

    #[test]
    fn property_functions_preserve_typed_lists_and_absence()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"this":{"value":4,"replace":3,"union":[2,-1,4]}}"#;
        for (expr, kind, expected) in [
            ("this.value + replace(this)", ResultType::Scalar, Some("7")),
            ("3.0", ResultType::Number, Some("3.0")),
            ("-0.0", ResultType::Number, Some("-0.0")),
            ("3", ResultType::Number, Some("3")),
            ("'3'", ResultType::JsonScalar, Some(r#""3""#)),
            ("'false'", ResultType::JsonScalar, Some(r#""false""#)),
            ("'hello'", ResultType::JsonScalar, Some(r#""hello""#)),
            ("false", ResultType::JsonScalar, Some("false")),
            ("3", ResultType::JsonScalar, Some("3")),
            ("3.0", ResultType::JsonScalar, Some("3.0")),
            ("null", ResultType::JsonScalar, None),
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
            assert_eq!(evaluate(input.into(), kind)?.as_deref(), expected);
        }
        Ok(())
    }

    #[test]
    fn only_a_missing_operand_requests_input() -> Result<(), String> {
        let input = r#"{"this":{"value":null,"replace":null}}"#;
        for expression in [
            "replace(this) * 2",
            r#"this["value"] * 2"#,
            "10 / this.value",
            "this.value > 0 ? this.value : -this.value",
            "int(string(this.value))",
            "this.value == 1 ? 2 : this.value + 5",
            "this.value ? 1 : 2",
        ] {
            Formula::compile(expression.into(), vec![], vec![], vec![])?;
            let result =
                Formula::evaluate(input.into(), ResultType::Integer, false, InputMode::Actual)
                    .value;
            assert!(
                matches!(result, Err(super::EvaluationError::MissingInput)),
                "{expression}: {result:?}"
            );
        }
        for expression in [
            "this.value == null ? 10 / 0 : this.value",
            "null == this.value ? null * 2 : this.value",
            "this.value == null ? null * 2 : this.value",
            "replace(this) == null ? 3 / 0 : replace(this)",
            "true ? null * 2 : this.value",
            "type(this.value) == null_type ? null * 2 : this.value",
        ] {
            Formula::compile(expression.into(), vec![], vec![], vec![])?;
            let result =
                Formula::evaluate(input.into(), ResultType::Integer, false, InputMode::Actual)
                    .value;
            assert!(
                matches!(result, Err(super::EvaluationError::Failure(_))),
                "{expression}: {result:?}"
            );
        }
        for expression in [
            "this.value == null ? 7 : this.value",
            "null == replace(this) ? 7 : 0",
            "type(this.value) == null_type ? 7 : 0",
            "this.value in [null] ? 7 : 0",
            "[null] == [this.value] ? 7 : 0",
        ] {
            Formula::compile(expression.into(), vec![], vec![], vec![])?;
            let value = evaluate(input.into(), ResultType::Integer)?;
            assert_eq!(value.as_deref(), Some("7"));
        }
        Ok(())
    }

    #[test]
    fn pending_properties_defer_presence_tests_and_reads() -> Result<(), String> {
        let input = r#"{"node":{"name":"x","properties":{"x":{"\u0000ardent-value":false}}}}"#;
        for expr in [
            "node.name in node.properties",
            "has(node.properties.x)",
            "node.properties[node.name]",
            "node.properties.size()",
            "node.properties == {}",
            "{} == node.properties",
            "[{}] == [node.properties]",
            "{'inner': {}} != {'inner': node.properties}",
            "node.properties in [{}]",
            "node.properties.exists(k, k == 'x')",
            "node.properties.map(k, k)",
            "node.properties.filter(k, k == 'x')",
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let result =
                Formula::evaluate(input.into(), ResultType::Scalar, false, InputMode::Actual).value;
            assert!(
                matches!(result, Err(super::EvaluationError::Failure(ref reason)) if reason == "Pending property: x"),
                "{expr}: {result:?}"
            );
        }
        let current = input.replace("false", "true");
        let selected = input.replace(r#""properties":{"#, r#""properties":{"ready":7,"#);
        for expr in [
            "node.properties.ready == 7",
            "7 == node.properties['ready']",
            "true || {} == node.properties",
            "'ready' in node.properties",
            "node.properties != null && null != node.properties",
            "node.properties != false && false != node.properties",
            "node.properties != 0 && 0 != node.properties",
            "node.properties != [] && [] != node.properties",
            "[node.properties] != [null] && [null] != [node.properties]",
            "{'inner': 1} != {'inner': node.properties}",
            "!(node.properties in [null, 1, []]) && !(null in [node.properties])",
            "[] != [node.properties]",
            "[node.properties] != []",
            "!(node.properties in [])",
            "[1, {}] != [2, node.properties]",
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let result = evaluate(selected.clone(), ResultType::Boolean);
            assert!(
                matches!(&result, Ok(Some(n)) if n == "true"),
                "{expr}: {result:?}"
            );
        }
        Formula::compile("node.properties.size()".into(), vec![], vec![], vec![])?;
        assert!(matches!(evaluate(current, ResultType::Integer), Ok(Some(n)) if n == "0"));
        Formula::compile(
            "true ? 1 : node.properties.size()".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert!(matches!(evaluate(input.into(), ResultType::Integer), Ok(Some(n)) if n == "1"));
        Ok(())
    }

    #[test]
    fn equality_uses_the_same_visible_values_as_iteration() -> Result<(), Box<dyn std::error::Error>>
    {
        for (fields, literal) in [
            ("", "{}"),
            (
                r#""score":3,"known":false,"empty":null,"#,
                "{'score':3,'known':false,'empty':null}",
            ),
        ] {
            let input = format!(
                r#"{{"node":{{"properties":{{{fields}"self":{{"\u0000ardent-value":true}},"bad":{{"\u0000ardent-value":"failed"}}}}}}}}"#
            );
            let expr = format!(
                "node.properties == {literal} && {literal} == node.properties && !(node.properties != {literal}) && node.properties.size() == size({literal})"
            );
            Formula::compile(expr, vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input, ResultType::Boolean)?.as_deref(),
                Some("true")
            );
        }
        Ok(())
    }

    #[test]
    fn iteration_skips_failed_calculations_but_keeps_invalid_stored_values()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"node":{"properties":{
            "good":42,
            "broken":{"\u0000ardent-value":"calculation failed"},
            "due":{"\u0000ardent-value":["issue.due","invalid date"]}
        }}}"#;
        for (expr, expected) in [
            ("node.properties.size()", "2"),
            ("node.properties.exists(k, k == 'broken')", "false"),
            ("'due' in node.properties", "true"),
            ("node.properties == {'good':42, 'due':null}", "false"),
            ("{'good':42, 'due':null} == node.properties", "false"),
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Scalar)?.as_deref(),
                Some(expected)
            );
        }
        for expr in ["node.properties.broken", "'broken' in node.properties"] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            let error = evaluate(input.into(), ResultType::Scalar).expect_err("failed read");
            assert!(error.contains("calculation failed"), "{error}");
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
                evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
                expected
            );
        }
        Formula::compile("children[1].properties.due".into(), vec![], vec![], vec![])?;
        let error = evaluate(input.into(), ResultType::Scalar).expect_err("ambiguous");
        assert!(error.contains("issue.due: ambiguous property"), "{error}");
        let invalid = r#"{"children":[{},{"properties":{"due":{"\u0000ardent-value":["issue.due","invalid date"]}}}]}"#;
        let error = evaluate(invalid.into(), ResultType::Scalar).expect_err("invalid");
        assert!(error.contains("issue.due: invalid date"));
        Formula::compile(
            "'due' in children[1].properties".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            evaluate(invalid.into(), ResultType::Boolean)?.as_deref(),
            Some("true")
        );

        let raw =
            r#"{"node":{"views":{"test":[{"\u0000ardent-value":["issue.due"],"due":"raw"}]}}}"#;
        Formula::compile("node.views.test[0].due".into(), vec![], vec![], vec![])?;
        assert_eq!(
            evaluate(raw.into(), ResultType::Scalar)?.ok_or("missing value")?,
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
            evaluate(
                r#"{"children":[{},{"list_position":2}]}"#.into(),
                ResultType::Scalar
            )?
            .ok_or("missing value")?,
            "3"
        );
        let error = evaluate(r#"{"children":[{},{}]}"#.into(), ResultType::Scalar)
            .expect_err("non-list node");
        assert!(error.contains("expected a list item"), "{error}");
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
            evaluate(input.into(), ResultType::Range)?.ok_or("missing value")?,
            "0..0"
        );
        Formula::compile("sourceRange(children[1])".into(), vec![], vec![], vec![])?;
        assert_eq!(evaluate(input.into(), ResultType::Range)?, None);
        Formula::compile(
            "sourceRange(children[1]) == null && sourceRange(children[0]).end == 0".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "true"
        );
        for expr in [
            "sourceRange({}) == null",
            "sourceRange({'kind':'file', 'source_range':42}) + 1",
        ] {
            Formula::compile(expr.into(), vec![], vec![], vec![])?;
            assert!(evaluate("{}".into(), ResultType::Scalar).is_err());
        }
        for invalid in [
            "'12..27'",
            "{'start':27,'end':12}",
            "{'start':12,'end':27,'extra':true}",
        ] {
            Formula::compile(invalid.into(), vec![], vec![], vec![])?;
            assert!(evaluate("{}".into(), ResultType::Range).is_err());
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
            evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "5"
        );
        Formula::compile(
            "node.views.test[0].unsigned + 1u".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "18446744073709551615"
        );
        Ok(())
    }
}
