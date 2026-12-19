//! Use the guest's unexpanded tree for both rule inference and input discovery.
use super::{PluginSignature, ScalarType};
use cel::Env;
use cel::common::ast::{
    CallExpr, EntryExpr, Expr, IdedEntryExpr, IdedExpr, LiteralValue, operators,
};
use cel::common::types::Kind;

struct Types<'a> {
    action: Option<&'a str>,
    bindings: Vec<(&'a str, Kind)>,
    property: &'a dyn Fn(&str) -> Option<Kind>,
    function: &'a dyn Fn(&str) -> Option<Kind>,
    env: &'a Env,
}

include!("inference.rs");

// The fixture has one list declaration, scores, whose items are integers.
fn item_type(value: Kind) -> Option<Kind> {
    (value == Kind::List).then_some(Kind::Int)
}

fn property(key: &str) -> Option<Kind> {
    match key.strip_prefix("task.").unwrap_or(key) {
        "active" => Some(Kind::Boolean),
        "scores" => Some(Kind::List),
        "count" | "frequency" => Some(Kind::Int),
        "name" | "system.root.name" | "key-name" | "content" => Some(Kind::String),
        _ => None,
    }
}

pub(super) fn check(
    expr: &Expr,
    env: &Env,
    functions: &[PluginSignature],
    category: &str,
) -> Result<(), String> {
    let function = |name: &str| {
        Some(
            match functions.iter().find(|sig| sig.name == name)?.returns {
                ScalarType::Boolean => Kind::Boolean,
                ScalarType::Integer => Kind::Int,
                ScalarType::Text => Kind::String,
            },
        )
    };
    let mut types = Types {
        action: (category == "pre").then_some("set-property"),
        bindings: Vec::new(),
        property: &property,
        function: &function,
        env,
    };
    let expected = match category {
        "pre" | "inv" => Kind::Boolean,
        "text" => Kind::String,
        _ => Kind::Int,
    };
    let result = types.infer(
        expr,
        if expected == Kind::Boolean {
            expected
        } else {
            Kind::Dyn
        },
    )?;
    if matches!(result, Kind::Dyn | Kind::TypeParam)
        || result == expected
        || (result == Kind::NullType && matches!(category, "text" | "int"))
    {
        Ok(())
    } else {
        Err(format!("expected {expected:?}, got {result:?}"))
    }
}
