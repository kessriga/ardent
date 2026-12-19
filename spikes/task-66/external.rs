//! Static checking only. Ardent still executes the original text in the computed guest.
use super::{PluginSignature, ScalarType};
use cel_core::{
    CelType as Type, CompileError, Env, Expr, FunctionDecl, MessageValue, OverloadDecl,
    ProtoRegistry, ProtoTypeResolver, ResolvedProtoType, SpannedExpr, StructFieldValue, Value,
};
#[cfg(feature = "nodeve")]
use nodeve as cel_core;
use std::any::Any;
use std::sync::Arc;

#[derive(Debug)]
struct Schema;

fn message(name: &str) -> Type {
    Type::Message(name.into())
}

impl ProtoTypeResolver for Schema {
    fn get_field_type(&self, owner: &str, key: &str) -> Option<Type> {
        let key = if owner == "Properties" {
            key.strip_prefix("task.").unwrap_or(key)
        } else {
            key
        };
        Some(match (owner, key) {
            ("Node", "name" | "kind" | "label") | ("Args", "property") => Type::String,
            ("Node", "in_section") => Type::Bool,
            ("Node", "views") => Type::map(Type::String, Type::Dyn),
            ("Node", "properties") => message("Properties"),
            ("Properties", "count" | "frequency") => Type::Int,
            ("Properties", "scores") => Type::list(Type::Int),
            ("Properties", "active") => Type::Bool,
            ("Properties", "name" | "system.root.name" | "key-name" | "content") => Type::String,
            ("Properties", _) => Type::Dyn,
            ("Args", "value") => Type::Dyn,
            _ => return None,
        })
    }
    fn has_message(&self, name: &str) -> bool {
        matches!(name, "Node" | "Args" | "Properties")
    }
    fn is_extension(&self, _: &str, _: &str) -> bool {
        false
    }
    fn get_enum_value(&self, _: &str, _: &str) -> Option<i32> {
        None
    }
    fn resolve_qualified(&self, parts: &[&str], _: &str) -> Option<ResolvedProtoType> {
        let name = parts.join(".");
        self.has_message(&name).then(|| ResolvedProtoType::Message {
            cel_type: message(&name),
            name,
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

// Give a literal string key to the field resolver. An index overload sees only its type.
fn selectors(expr: &mut SpannedExpr) {
    match &mut expr.node {
        Expr::Index {
            expr: object,
            index,
            optional,
        } => {
            selectors(object);
            if let Expr::String(field) = &index.node {
                expr.node = Expr::Member {
                    expr: std::mem::replace(
                        object,
                        Box::new(SpannedExpr::new(0, Expr::Null, 0..0)),
                    ),
                    field: field.clone(),
                    optional: *optional,
                };
            } else {
                selectors(index);
            }
        }
        Expr::Unary { expr, .. }
        | Expr::Member { expr, .. }
        | Expr::MemberTestOnly { expr, .. } => selectors(expr),
        Expr::Binary { left, right, .. }
        | Expr::Bind {
            init: left,
            body: right,
            ..
        } => {
            selectors(left);
            selectors(right);
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            selectors(cond);
            selectors(then_expr);
            selectors(else_expr);
        }
        Expr::Call { expr, args } => {
            selectors(expr);
            args.iter_mut().for_each(selectors);
        }
        Expr::Comprehension(c) => {
            for part in [
                &mut c.iter_range,
                &mut c.accu_init,
                &mut c.loop_condition,
                &mut c.loop_step,
                &mut c.result,
            ] {
                selectors(part);
            }
        }
        Expr::List(items) => items.iter_mut().for_each(|item| selectors(&mut item.expr)),
        Expr::Map(items) => {
            for item in items {
                selectors(&mut item.key);
                selectors(&mut item.value);
            }
        }
        Expr::Struct { fields, .. } => fields.iter_mut().for_each(|f| selectors(&mut f.value)),
        _ => {}
    }
}

pub(super) fn check(
    expression: &str,
    functions: &[PluginSignature],
    category: &str,
) -> Result<(), String> {
    let node = message("Node");
    let nodes = Type::list(node.clone());
    let mut env = Env::with_standard_library()
        .with_proto_registry(Arc::new(Schema))
        .with_variable("node", node.clone())
        .with_variable("entity", node.clone())
        .with_variable("children", nodes.clone())
        .with_variable("descendants", nodes)
        .with_variable("this", Type::Dyn)
        .with_variable("arguments", message("Args"))
        .with_variable("today", Type::String)
        .with_variable("now", Type::String);
    // Ardent allows both field syntax and string subscripts on these records.
    for owner in ["Node", "Args", "Properties"] {
        let record = message(owner);
        env.add_function(
            FunctionDecl::new("_[_]").with_overload(OverloadDecl::function(
                format!("index_{owner}"),
                vec![record.clone(), Type::String],
                Type::Dyn,
            )),
        );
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
    let item = Type::type_param("T");
    env.add_function(
        FunctionDecl::new("only").with_overload(
            OverloadDecl::method("only", vec![Type::list(item.clone())], item)
                .with_type_params(vec!["T".to_owned()]),
        ),
    );
    declare(&mut env, "listPosition", node.clone(), Type::Int);
    declare(
        &mut env,
        "sourceRange",
        node.clone(),
        Type::map(Type::String, Type::Int),
    );
    for name in ["replace", "union"] {
        declare(&mut env, name, Type::Dyn, Type::Dyn);
    }
    let date = Type::map(Type::String, Type::String);
    for name in ["nextDate", "previousDate"] {
        declare(&mut env, name, date.clone(), date.clone());
    }
    for sig in functions {
        let result = match sig.returns {
            ScalarType::Boolean => Type::Bool,
            ScalarType::Integer => Type::Int,
            ScalarType::Text => Type::String,
        };
        declare(&mut env, &sig.name, node.clone(), result);
    }
    let parsed = env.parse(expression);
    if !parsed.errors.is_empty() {
        return Err(CompileError::Parse(parsed.errors).to_string());
    }
    let mut expr = parsed.ast.ok_or("no expression")?;
    selectors(&mut expr);
    let checked = env.check(&expr);
    if !checked.errors.is_empty() {
        return Err(CompileError::Check(checked.errors).to_string());
    }
    let actual = checked.get_type(expr.id).ok_or("no result type")?;
    let expected = match category {
        "pre" | "inv" => Type::Bool,
        "text" => Type::String,
        _ => Type::Int,
    };
    if expected.is_assignable_from(actual)
        || (*actual == Type::Null && matches!(category, "text" | "int"))
    {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {actual:?}"))
    }
}
