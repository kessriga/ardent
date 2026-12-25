//! Static checking only. Ardent still executes the original text in the computed guest.
use super::bindings::ardent::computed::types::{Atom, CheckedResult, DeclaredType, Usage};
use super::{PluginSignature, Scope, lookup, numbers, operations};
use cel::Env as Runtime;
use cel_core::{
    CelType as Type, CheckErrorKind, CheckResult, Env, FunctionDecl, MessageValue, OverloadDecl,
    ProtoRegistry, ProtoTypeResolver, ResolvedProtoType, SpannedExpr, StructFieldValue, Value,
};
use std::any::Any;
use std::ops::Range;
use std::sync::Arc;

mod prepare;
use crate::entities::{self, NODE};

// A rule is checked once, before it runs on either a tag or a node.
const RECEIVER: &str = "@receiver";

#[derive(Debug)]
struct Schema(Scope, Arc<entities::Catalog>);

fn expected(purpose: &Usage) -> Type {
    match purpose {
        Usage::Property(kind) | Usage::Legacy(kind) => declared(kind),
        Usage::Guard | Usage::Invariant | Usage::Precondition(_) => Type::Bool,
    }
}

fn declared(kind: &DeclaredType) -> Type {
    let item = match &kind.item {
        Atom::Entity(kind) => message(entities::type_name(*kind)),
        Atom::Integer => Type::Int,
        Atom::Boolean => Type::Bool,
        Atom::Number => numbers::declared(),
        Atom::Text => Type::String,
        Atom::Range => message("Range"),
        Atom::Plugin(name) => message(name),
        Atom::Dynamic => Type::Dyn,
    };
    if kind.is_list { Type::list(item) } else { item }
}

fn message(name: &str) -> Type {
    Type::Message(name.into())
}

impl ProtoTypeResolver for Schema {
    fn get_field_type(&self, owner: &str, key: &str) -> Option<Type> {
        Some(match (owner, key) {
            (RECEIVER, "qualified_name") => Type::String,
            (RECEIVER, _) => return self.get_field_type(NODE, key),
            ("ardent.Property" | "ardent.Tag" | "ardent.Action", "name" | "qualified_name") => {
                Type::String
            }
            ("ardent.Property" | "ardent.Tag" | "ardent.Action", "properties") => {
                Type::map(Type::String, Type::Dyn)
            }
            (NODE, "name" | "kind" | "label") => Type::String,
            (NODE, "in_section") => Type::Bool,
            (NODE, "views") => {
                Type::map(Type::String, Type::list(Type::map(Type::String, Type::Dyn)))
            }
            (NODE, "properties") => message("Properties"),
            (NODE, "list_position") | ("Range", "start" | "end") => Type::Int,
            (NODE, "source_range") => message("Range"),
            ("Properties", _) => lookup(&self.0.properties, key).map_or(Type::Dyn, declared),
            ("Args", _) => {
                let Usage::Precondition(arguments) = &self.0.purpose else {
                    return None;
                };
                declared(lookup(arguments, key)?)
            }
            ("This", "value" | "replace" | "union") => {
                let (Usage::Property(kind) | Usage::Legacy(kind)) = &self.0.purpose else {
                    return None;
                };
                if key == "union" && !kind.is_list {
                    return None;
                }
                declared(kind)
            }
            _ if self
                .0
                .providers
                .iter()
                .any(|(name, fields)| name == owner && fields.iter().any(|field| field == key)) =>
            {
                Type::String
            }
            _ => return None,
        })
    }
    fn has_message(&self, name: &str) -> bool {
        matches!(
            name,
            "ardent.Property"
                | "ardent.Tag"
                | "ardent.Action"
                | NODE
                | RECEIVER
                | "Args"
                | "Properties"
                | "This"
                | "Range"
        ) || self.0.providers.iter().any(|(id, _)| id == name)
    }
    fn is_extension(&self, _: &str, _: &str) -> bool {
        false
    }
    fn get_enum_value(&self, _: &str, _: &str) -> Option<i32> {
        None
    }
    fn resolve_qualified(&self, parts: &[&str], _: &str) -> Option<ResolvedProtoType> {
        // cel-core prefixes absolute member chains with a dot, including escaped roots.
        let name = parts.join(".");
        let name = name.trim_start_matches('.');
        // CEL asks for qualified names only after checking local bindings.
        let cel_type = if self.1.is_symbol(name) {
            Type::String
        } else if self.has_message(name) {
            message(name)
        } else {
            return None;
        };
        Some(ResolvedProtoType::Message {
            name: name.into(),
            cel_type,
        })
    }
    fn resolve_message_name(&self, name: &str, _: &str) -> Option<String> {
        self.has_message(name).then(|| name.to_owned())
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}

// Env requires the evaluation trait even when used only to check declarations.
impl ProtoRegistry for Schema {
    fn construct_message(&self, _: &str, _: &[StructFieldValue], _: bool) -> Value {
        Value::Null
    }
    fn message_field_access(&self, _: &dyn MessageValue, _: &str, _: bool, _: bool) -> Value {
        Value::Null
    }
    fn message_has_field(&self, _: &dyn MessageValue, _: &str) -> Value {
        Value::Null
    }
    fn get_extension_value(
        &self,
        _: &dyn MessageValue,
        _: &str,
        _: bool,
        _: bool,
    ) -> Option<Value> {
        None
    }
    fn has_extension(&self, _: &dyn MessageValue, _: &str) -> Option<bool> {
        None
    }
}

fn declare(env: &mut Env, name: &str, arg: Type, result: Type) {
    env.add_function(
        FunctionDecl::new(name).with_overload(OverloadDecl::function(name, vec![arg], result)),
    );
}
fn environment(
    expr: &mut SpannedExpr,
    functions: &[PluginSignature],
    operations: &[(String, String)],
    schema: Arc<Schema>,
) -> Env {
    let usage = &schema.0.purpose;
    let expected = expected(usage);
    let node = message(NODE);
    let rule = matches!(usage, Usage::Invariant | Usage::Precondition(_));
    let receivers: &[_] = if rule { &[NODE, RECEIVER] } else { &[NODE] };
    let nodes = Type::list(node.clone());
    let mut env = Env::with_standard_library()
        .with_variable("node", node.clone())
        .with_variable("entity", message(if rule { RECEIVER } else { NODE }))
        .with_variable("children", nodes.clone())
        .with_variable("descendants", nodes);
    for (kind, name) in entities::KINDS {
        declare(
            &mut env,
            name,
            Type::String,
            message(entities::type_name(kind)),
        );
    }
    let unknown = message("@unknown");
    match usage {
        Usage::Precondition(_) => {
            env.add_variable("arguments", message("Args"));
            env.add_variable("today", Type::String);
            env.add_variable("now", Type::String);
        }
        Usage::Property(_) | Usage::Legacy(_) => env.add_variable("this", message("This")),
        Usage::Guard | Usage::Invariant => {}
    }
    // Ardent allows both field syntax and string subscripts on these records.
    let inputs = match usage {
        Usage::Precondition(_) => Some("Args"),
        Usage::Property(_) | Usage::Legacy(_) => Some("This"),
        _ => None,
    };
    for owner in receivers.iter().copied().chain(inputs).chain([
        "Properties",
        "Range",
        "ardent.Property",
        "ardent.Tag",
        "ardent.Action",
    ]) {
        let record = message(owner);
        env.add_function(
            FunctionDecl::new("_[_]").with_overload(OverloadDecl::function(
                format!("index_{owner}"),
                vec![record.clone(), Type::String],
                Type::Dyn,
            )),
        );
        if owner == RECEIVER || owner.starts_with("ardent.") {
            continue;
        }
        env.add_function(
            FunctionDecl::new("@in").with_overload(OverloadDecl::function(
                format!("in_{owner}"),
                vec![Type::String, record.clone()],
                Type::Bool,
            )),
        );
        env.add_function(
            FunctionDecl::new("size")
                .with_overload(OverloadDecl::function(
                    format!("size_{owner}"),
                    vec![record.clone()],
                    Type::Int,
                ))
                .with_overload(OverloadDecl::method(
                    format!("member_size_{owner}"),
                    vec![record],
                    Type::Int,
                )),
        );
    }
    env.add_function(
        FunctionDecl::new("_[_]").with_overload(OverloadDecl::function(
            "index_unknown",
            vec![unknown.clone(), Type::Dyn],
            Type::Dyn,
        )),
    );
    let item = Type::type_param("T");
    env.add_function(
        FunctionDecl::new("only")
            .with_overload(
                OverloadDecl::method("only", vec![Type::list(item.clone())], item)
                    .with_type_params(vec!["T".to_owned()]),
            )
            .with_overload(OverloadDecl::method(
                "only_unknown",
                vec![unknown.clone()],
                Type::Dyn,
            )),
    );
    for (name, function) in operations::node_functions(functions) {
        let (_, result) = function.result();
        for owner in receivers {
            declare(&mut env, name, message(owner), result.clone());
        }
    }
    for name in operations::contributions(Some(usage)) {
        declare(&mut env, name, message("This"), expected.clone());
    }
    for (name, kind) in operations {
        declare(&mut env, name, message(kind), message(kind));
    }
    prepare::inputs(expr, &mut env);
    numbers::declare_operators(&mut env, unknown);
    env.with_proto_registry(schema)
}

fn compatible(target: &Type, actual: &Type) -> bool {
    if *actual == Type::Null {
        return false;
    }
    if *target == Type::Dyn {
        return matches!(actual, Type::Dyn | Type::String) || numeric_or_boolean(actual);
    }
    if let (Type::List(item), Type::List(value)) = (target, actual) {
        return compatible(item, value);
    }
    target.is_assignable_from(actual)
        || (*target == Type::Int && *actual == Type::UInt)
        || (target == &numbers::declared()
            && matches!(actual, Type::Int | Type::UInt | Type::Double))
}

fn numeric_or_boolean(kind: &Type) -> bool {
    matches!(kind, Type::Bool | Type::Int | Type::UInt | Type::Double)
        || kind == &numbers::declared()
}

fn legacy_scalar(target: &Type, actual: &Type) -> bool {
    (*target == Type::String && numeric_or_boolean(actual))
        || (*actual == Type::String && numeric_or_boolean(target))
}

pub(super) fn check(
    expression: &str,
    functions: &[PluginSignature],
    operations: &[(String, String)],
    scope: Option<Scope>,
    runtime: &mut Runtime,
    catalog: &Arc<entities::Catalog>,
) -> Result<Option<CheckedResult>, String> {
    let Some(mut scope) = scope else {
        return Ok(None);
    };
    let parsed = cel_core::parser::parse(expression);
    if let Some(error) = parsed.errors.first() {
        if let Err(errors) = runtime.parser().parse(expression)
            && let Some(error) = errors.errors.first()
        {
            return Err(format!(
                "line {}, column {}: {}",
                error.pos.0, error.pos.1, error.msg
            ));
        }
        return Err(diagnostic(expression, &error.span, &error.message));
    }
    let mut expr = parsed.ast.ok_or("no expression")?;
    // The host puts local aliases first. A stable sort preserves their precedence.
    let normalize = |fields: &mut Vec<(String, DeclaredType)>| {
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        fields.dedup_by(|a, b| a.0 == b.0);
    };
    normalize(&mut scope.properties);
    if let Usage::Precondition(arguments) = &mut scope.purpose {
        normalize(arguments);
    }
    let schema = Arc::new(Schema(scope, Arc::clone(catalog)));
    let env = environment(&mut expr, functions, operations, Arc::clone(&schema));
    let checked = env.check(&expr);
    check_errors(expression, &checked)?;
    let actual = checked.get_type(expr.id).cloned().unwrap_or(Type::Dyn);
    let purpose = &schema.0.purpose;
    let target = expected(purpose);
    if !(actual == Type::Dyn
        || compatible(&target, &actual)
        || (actual == Type::Null && matches!(purpose, Usage::Property(_) | Usage::Legacy(_)))
        || (matches!(purpose, Usage::Legacy(_)) && legacy_scalar(&target, &actual))
        || (target == message("Range") && matches!(actual, Type::Map(..))))
    {
        let expected = if target == Type::Dyn {
            "a scalar".to_owned()
        } else {
            label(&target)
        };
        return Err(diagnostic(
            expression,
            &expr.span,
            &format!("expected {expected}, got {}", label(&actual)),
        ));
    }
    let result = CheckedResult {
        type_name: label(&actual),
        start: u32::try_from(expr.span.start).map_err(|_| "invalid offset")?,
        end: u32::try_from(expr.span.end).map_err(|_| "invalid offset")?,
    };
    numbers::register(runtime)?;
    Ok(Some(result))
}

fn check_errors(expression: &str, checked: &CheckResult) -> Result<(), String> {
    if let Some(error) = checked.errors.first() {
        let reason = match &error.kind {
            CheckErrorKind::UndefinedField { type_name, field } if type_name == "Args" => {
                format!("unknown argument {field}")
            }
            CheckErrorKind::UndeclaredReference { name, .. } if name == "union" => {
                "union requires a list".to_owned()
            }
            CheckErrorKind::NoMatchingOverload {
                function,
                arg_types,
            } if function == "_[_]"
                && arg_types.len() == 2
                && matches!(&arg_types[0], Type::Message(_)) =>
            {
                format!("expected String key, got {}", label(&arg_types[1]))
            }
            CheckErrorKind::NoMatchingOverload { function, .. } => {
                format!("invalid argument type for {function}: {error}")
            }
            _ => error.to_string(),
        };
        return Err(diagnostic(expression, &error.span, &reason));
    }
    Ok(())
}

fn label(kind: &Type) -> String {
    match kind {
        Type::Int => "Integer".into(),
        Type::Double => "Number".into(),
        Type::Bool => "Boolean".into(),
        Type::String => "String".into(),
        Type::List(item) => format!("List<{}>", label(item)),
        _ => format!("{kind}"),
    }
}

fn diagnostic(text: &str, span: &Range<usize>, reason: &str) -> String {
    let prefix = text.get(..span.start).unwrap_or_default();
    let line = prefix.matches('\n').count() + 1;
    let column = prefix
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    let fragment = text.get(span.clone()).unwrap_or(text);
    format!("line {line}, column {column}: {reason} ({fragment})")
}

#[cfg(test)]
mod tests;
