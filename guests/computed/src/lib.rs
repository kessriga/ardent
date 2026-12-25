//! A single compiled CEL formula evaluated within the host's Wasmtime store.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use ardent_computed_bindings::computed as bindings;
use bindings::Guest;
use bindings::ardent::computed::{
    functions,
    types::{
        CheckedResult, Evaluation, EvaluationError, ResultType, Scalar, ScalarType, Scope,
        Signature as PluginSignature, Usage,
    },
};
use cel::common::decls::Signature;
use cel::common::types::{CelBool, CelInt, CelNull, CelString, LIST_TYPE, MAP_TYPE};
use cel::common::value::CowVal;
use cel::objects::KeyRef;
use cel::{Context, Env, ExecutionError, Program, RuntimeOptions, Value};
use serde_json::Value as Json;

mod check;
mod entities;
mod numbers;
mod operations;
mod properties;
mod values;

pub struct Formula;

#[cfg(target_arch = "wasm32")]
bindings::export!(Formula with_types_in bindings);

struct Compiled {
    env: Arc<Env>,
    program: Program,
    is_rule: bool,
    catalog: Arc<entities::Catalog>,
}

thread_local! {
    static PROGRAM: RefCell<Option<Compiled>> = const { RefCell::new(None) };
}

fn environment(
    functions: &[PluginSignature],
    usage: Option<&Usage>,
    operations: Vec<(String, String)>,
) -> Result<(Env, Vec<String>), String> {
    let mut env = Env::stdlib().with_optional_support(false);
    env.set_options(RuntimeOptions::default().with_max_iterations(100_000));
    env.add_member_overload("only", "list.only()", LIST_TYPE, vec![], only)
        .map_err(|e| e.to_string())?;
    operations::register(&mut env, functions, usage)?;
    let conflicts = values::register(&mut env, operations)?;
    Ok((env, conflicts))
}

fn invoke<'b, 'v>(name: &str, args: Vec<CowVal<'b, 'v>>) -> Result<CowVal<'b, 'v>, ExecutionError> {
    let [node] = args.as_slice() else {
        return Err(ExecutionError::invalid_argument_count(1, args.len()));
    };
    let index = properties::node_id(node.as_ref())
        .ok_or_else(|| ExecutionError::function_error(name, "expected an outline node"))?;
    match functions::invoke(name, index).map_err(|e| ExecutionError::function_error(name, e))? {
        Scalar::Boolean(value) => Ok(CowVal::owned(CelBool::from(value))),
        Scalar::Integer(value) => Ok(CowVal::owned(CelInt::from(value))),
        Scalar::Text(value) => Ok(CowVal::owned(CelString::from(value))),
    }
}

fn lookup<'a, T>(fields: &'a [(String, T)], name: &str) -> Option<&'a T> {
    let index = fields
        .binary_search_by(|(key, _)| key.as_str().cmp(name))
        .ok()?;
    Some(&fields[index].1)
}

impl Guest for Formula {
    fn compile(
        expression: String,
        functions: Vec<PluginSignature>,
        operations: Vec<(String, String)>,
        effects: Vec<String>,
        schema: Option<Scope>,
    ) -> Result<Option<CheckedResult>, String> {
        PROGRAM.with_borrow_mut(|slot| {
            *slot = None;
            let (mut env, conflicts) = environment(
                &functions,
                schema.as_ref().map(|s| &s.purpose),
                operations.clone(),
            )?;
            let is_rule = schema.as_ref().is_some_and(|scope| {
                matches!(scope.purpose, Usage::Invariant | Usage::Precondition(_))
            });
            let mut schema = schema;
            let catalog = Arc::new(entities::Catalog::from_scope(schema.as_mut()));
            catalog.register(&mut env)?;
            let checked = check::check(
                &expression,
                &functions,
                &operations,
                schema,
                &mut env,
                &catalog,
            )?;
            properties::register_comparisons(&mut env)?;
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
            *slot = Some(Compiled {
                env,
                program,
                is_rule,
                catalog,
            });
            Ok(checked)
        })
    }

    fn evaluate(input: String, expected: ResultType) -> Evaluation {
        PROGRAM.with_borrow(|slot| {
            let maps = Arc::new(properties::MapReads {
                is_rule: slot.as_ref().is_some_and(|compiled| compiled.is_rule),
                failure: Default::default(),
                contribution: Default::default(),
            });
            let value = slot
                .as_ref()
                .ok_or_else(|| EvaluationError::Failure("no compiled formula".into()))
                .and_then(|compiled| run(compiled, &input, &maps, expected));
            Evaluation {
                value,
                read_contribution: maps.contribution.get().is_some(),
            }
        })
    }
}

fn run(
    compiled: &Compiled,
    input: &str,
    maps: &Arc<properties::MapReads>,
    expected: ResultType,
) -> Result<Option<String>, EvaluationError> {
    let mut variables: HashMap<String, Json> =
        serde_json::from_str(input).map_err(|err| EvaluationError::Failure(err.to_string()))?;
    compiled
        .catalog
        .bind_declarations(variables.remove("\0ardent-declarations"))
        .map_err(EvaluationError::Failure)?;
    let index = variables
        .remove("\0ardent-node")
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| EvaluationError::Failure(e.to_string()))?;
    let resolver = properties::Environment::new(&compiled.catalog, maps, index);
    let mut context = Context::with_env(Arc::clone(&compiled.env));
    context.set_variable_resolver(&resolver);
    let alias = !variables.contains_key("entity");
    for (name, value) in variables {
        let input = resolver
            .inputs
            .variable(&name, value, &compiled.catalog)
            .map_err(|e| EvaluationError::Failure(e.to_string()))?;
        if alias && name == "node" {
            context.add_variable_as_val("entity", input.clone_as_boxed());
        }
        context.add_variable_as_val(name, input);
    }
    let result = compiled.program.execute(&context);
    if let Some(error) = maps.failure.get() {
        return Err(evaluation_error(error.clone()));
    }
    result_text(result.map_err(evaluation_error)?, expected)
}

fn evaluation_error(error: ExecutionError) -> EvaluationError {
    match error {
        ExecutionError::UndeclaredReference(ref name)
            if matches!(
                name.trim_start_matches('.'),
                "node" | "entity" | "children" | "descendants"
            ) =>
        {
            EvaluationError::MissingNodeInput(error.to_string())
        }
        ExecutionError::IterationBudgetExceeded { .. } => EvaluationError::ExecutionLimit,
        ExecutionError::FunctionError { function, message }
            if function == properties::DEPENDENCY =>
        {
            serde_json::from_str(&message)
                .map(EvaluationError::Dependency)
                .unwrap_or_else(|error| EvaluationError::Failure(error.to_string()))
        }
        ExecutionError::FunctionError { function, message } if function == properties::PENDING => {
            EvaluationError::PendingProperty(message)
        }
        ExecutionError::FunctionError { function, .. }
            if function == properties::PENDING_ARGUMENT =>
        {
            EvaluationError::MissingInput
        }
        error if properties::needs_input(&error) => EvaluationError::MissingInput,
        error => EvaluationError::Failure(error.to_string()),
    }
}

fn result_text(value: Value, expected: ResultType) -> Result<Option<String>, EvaluationError> {
    if value == Value::Null || properties::absent(&value) {
        return Ok(None);
    }
    let mismatch = match expected {
        ResultType::Integer if !matches!(value, Value::Int(_) | Value::UInt(_)) => Some("Integer"),
        ResultType::Number
            if !matches!(value, Value::Int(_) | Value::UInt(_) | Value::Float(_)) =>
        {
            Some("Number")
        }
        ResultType::Boolean if !matches!(value, Value::Bool(_)) => Some("Boolean"),
        ResultType::Text if !matches!(value, Value::String(_)) => Some("String"),
        _ => None,
    };
    if let Some(kind) = mismatch {
        return Err(EvaluationError::Failure(format!(
            "expected {kind}, got {}",
            value.type_of()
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
    fn standalone(
        text: String,
        functions: Vec<super::PluginSignature>,
        operations: Vec<(String, String)>,
        effects: Vec<String>,
    ) -> Result<Option<super::CheckedResult>, String> {
        <super::Formula as super::Guest>::compile(text, functions, operations, effects, None)
    }

    use super::{EvaluationError, Formula, Guest, ResultType};

    fn evaluate(input: String, kind: ResultType) -> Result<Option<String>, String> {
        Formula::evaluate(input, kind)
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
            (".node.name", true),
            (".entity.properties.score", true),
            (".children.size()", true),
            (".descendants.size()", true),
            (".other", false),
        ] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate("{}".into(), ResultType::Scalar);
            assert_eq!(
                matches!(result.value, Err(EvaluationError::MissingNodeInput(_))),
                missing,
                "{expr}"
            );
        }
        Ok(())
    }

    #[test]
    fn record_only_executed_contribution_reads() -> Result<(), String> {
        let input = r#"{"node":{"properties":{"score":7}},"this":{"value":null,"replace":null}}"#;
        for (expr, read) in [
            ("true ? null : this.value", false),
            ("this.value == null ? null : node.properties.score", true),
            ("replace(this)", true),
            ("this['value']", true),
            ("[this.value, null][1]", true),
            ("this == {'value':null,'replace':null} ? null : 1", true),
            ("this in [{'value':null,'replace':null}] ? null : 1", true),
            ("size(this) == 2 ? null : this.value", false),
        ] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate(input.into(), ResultType::Integer);
            assert_eq!(result.read_contribution, read, "{expr}");
            assert!(
                matches!(result.value, Ok(None)),
                "{expr}: {:?}",
                result.value
            );
        }
        let input = input.replace(r#""value":null"#, r#""value":4"#);
        standalone(
            "this.value == null ? null : node.properties.score".into(),
            vec![],
            vec![],
            vec![],
        )?;
        let result = Formula::evaluate(input, ResultType::Integer);
        assert_eq!(
            result.value.map_err(|e| format!("{e:?}"))?.as_deref(),
            Some("7")
        );
        Ok(())
    }

    #[test]
    fn an_empty_union_is_a_read() -> Result<(), String> {
        standalone("union(this)".into(), vec![], vec![], vec![])?;
        let result = Formula::evaluate(r#"{"this":{"union":[]}}"#.into(), ResultType::Items);
        assert!(result.read_contribution);
        assert_eq!(
            result.value.map_err(|e| format!("{e:?}"))?.as_deref(),
            Some("[]")
        );
        Ok(())
    }

    #[test]
    fn provider_index_is_not_a_cel_map_entry() -> Result<(), String> {
        let input = r#"{"node":{"name":"A","node_id":4},"children":[{"name":"B","node_id":9}]}"#;
        for expr in [
            "type(node) == ardent.Node",
            "node.name == 'A'",
            "children.all(c, c.name == 'B')",
        ] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Boolean)?.as_deref(),
                Some("true"),
                "{expr}"
            );
        }
        standalone("node['node_' + 'id']".into(), vec![], vec![], vec![])?;
        assert!(evaluate(input.into(), ResultType::Integer).is_err());
        Ok(())
    }

    #[test]
    fn node_comparisons_ignore_fields_and_keep_distinct_siblings() -> Result<(), String> {
        let input = r#"{"node":{"name":"Root"},
            "children":[{"node_id":1,"name":"A"},{"node_id":2,"name":"A"}],
            "descendants":[{"node_id":1,"name":"A","properties":{"content":"text"}}]}"#;
        for expr in [
            "node == entity",
            "children[0] != children[1]",
            "children[0] == descendants[0] && descendants[0] in children",
            "[children[0]] == descendants && !(children[1] in descendants)",
            "children[0].properties != descendants[0].properties",
        ] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Boolean)?.as_deref(),
                Some("true"),
                "{expr}"
            );
        }
        Ok(())
    }

    #[test]
    fn node_rules_share_one_receiver() -> Result<(), Box<dyn std::error::Error>> {
        standalone("node.name == entity.name".into(), vec![], vec![], vec![])?;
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
            standalone(expr.into(), vec![], vec![], vec![])?;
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
            standalone(expression.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate(input.into(), ResultType::Integer).value;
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
            standalone(expression.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate(input.into(), ResultType::Integer).value;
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
            standalone(expression.into(), vec![], vec![], vec![])?;
            let value = evaluate(input.into(), ResultType::Integer)?;
            assert_eq!(value.as_deref(), Some("7"));
        }
        Ok(())
    }

    #[test]
    fn dependency_errors_keep_their_cause_only_when_the_read_fails_the_formula()
    -> Result<(), String> {
        let input = r#"{"node":{"properties":{"x":{"\u0000ardent-value":{"dependency":["bad: value\nsource",["self.x","task.y"]]}}}}}"#;
        for expr in ["node.properties.x", "'x' in node.properties"] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate(input.into(), ResultType::Scalar).value;
            assert!(
                matches!(&result,
                    Err(super::EvaluationError::Dependency((cause, path)))
                        if cause == "bad: value\nsource" && path == &["self.x", "task.y"]
                ),
                "{expr}: {result:?}"
            );
        }
        for expr in [
            "node.properties.x || true",
            "true || node.properties.x",
            "size(node.properties) == 0",
        ] {
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Boolean)?.as_deref(),
                Some("true")
            );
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
            "node.properties.x || true",
            "node.properties.x && false",
            "has(node.properties.x) || true",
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
            standalone(expr.into(), vec![], vec![], vec![])?;
            let result = Formula::evaluate(input.into(), ResultType::Scalar).value;
            assert!(
                matches!(result, Err(super::EvaluationError::PendingProperty(ref key)) if key == "x"),
                "{expr}: {result:?}"
            );
        }
        let current = input.replace("false", "true");
        let selected = input.replace(r#""properties":{"#, r#""properties":{"ready":7,"#);
        for expr in [
            "node.properties.ready == 7",
            "7 == node.properties['ready']",
            "true || node.properties.x",
            "!(false && node.properties.x)",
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
            standalone(expr.into(), vec![], vec![], vec![])?;
            let result = evaluate(selected.clone(), ResultType::Boolean);
            assert!(
                matches!(&result, Ok(Some(n)) if n == "true"),
                "{expr}: {result:?}"
            );
        }
        standalone("node.properties.size()".into(), vec![], vec![], vec![])?;
        assert!(matches!(evaluate(current, ResultType::Integer), Ok(Some(n)) if n == "0"));
        standalone(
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
            standalone(expr, vec![], vec![], vec![])?;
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
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Scalar)?.as_deref(),
                Some(expected)
            );
        }
        for expr in ["node.properties.broken", "'broken' in node.properties"] {
            standalone(expr.into(), vec![], vec![], vec![])?;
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
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert_eq!(
                evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
                expected
            );
        }
        standalone("children[1].properties.due".into(), vec![], vec![], vec![])?;
        assert!(matches!(
            Formula::evaluate(input.into(), ResultType::Scalar).value,
            Err(super::EvaluationError::Dependency((cause, path))) if cause == "ambiguous property" && path == ["issue.due"]
        ));
        let invalid = r#"{"children":[{},{"properties":{"due":{"\u0000ardent-value":["issue.due","invalid date"]}}}]}"#;
        assert!(matches!(
            Formula::evaluate(invalid.into(), ResultType::Scalar).value,
            Err(super::EvaluationError::Dependency((cause, path))) if cause == "invalid date" && path == ["issue.due"]
        ));
        standalone(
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
        standalone("node.views.test[0].due".into(), vec![], vec![], vec![])?;
        assert_eq!(
            evaluate(raw.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "raw"
        );
        Ok(())
    }

    #[test]
    fn standalone_calls_use_the_runtime_environment() -> Result<(), String> {
        standalone(
            "badFunction(arguments.value) == 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert!(evaluate(r#"{"arguments":{"value":1}}"#.into(), ResultType::Boolean).is_err());
        Ok(())
    }

    #[test]
    fn conflicting_operations_only_affect_formulas_using_them() -> Result<(), String> {
        let ops = vec![("size".into(), "test.Type".into())];
        let error = standalone("size(children)".into(), vec![], ops.clone(), vec![])
            .expect_err("collision");
        assert!(
            error.contains("conflicts with CEL function size"),
            "{error}"
        );
        standalone("true".into(), vec![], ops, vec![])?;
        Ok(())
    }

    #[test]
    fn list_position_reads_only_the_requested_nodes_position()
    -> Result<(), Box<dyn std::error::Error>> {
        standalone(
            "listPosition(children[1]) + 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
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
        standalone("sourceRange(children[0])".into(), vec![], vec![], vec![])?;
        assert_eq!(
            evaluate(input.into(), ResultType::Range)?.ok_or("missing value")?,
            "0..0"
        );
        standalone("sourceRange(children[1])".into(), vec![], vec![], vec![])?;
        assert_eq!(evaluate(input.into(), ResultType::Range)?, None);
        standalone(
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
            standalone(expr.into(), vec![], vec![], vec![])?;
            assert!(evaluate("{}".into(), ResultType::Scalar).is_err());
        }
        for invalid in [
            "'12..27'",
            "{'start':27,'end':12}",
            "{'start':12,'end':27,'extra':true}",
        ] {
            standalone(invalid.into(), vec![], vec![], vec![])?;
            assert!(evaluate("{}".into(), ResultType::Range).is_err());
        }
        Ok(())
    }

    #[test]
    fn stored_integers_support_signed_and_unsigned_arithmetic()
    -> Result<(), Box<dyn std::error::Error>> {
        let input = r#"{"node":{"views":{"test":[{"signed":4,"unsigned":18446744073709551614}]}}}"#;
        standalone(
            "node.views.test[0].signed + 1".into(),
            vec![],
            vec![],
            vec![],
        )?;
        assert_eq!(
            evaluate(input.into(), ResultType::Scalar)?.ok_or("missing value")?,
            "5"
        );
        standalone(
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
