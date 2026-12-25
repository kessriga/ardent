//! A Number can arrive as an exact integer or a floating-point value.
use std::cmp::Ordering;

use cel::common::ast::{CallExpr, Expr, operators};
use cel::common::types::{CelDouble, CelInt, CelUInt, DYN_TYPE, Kind};
use cel::common::value::{CowVal, Val};
use cel::parser::Macro;
use cel::{Env, ExecutionError};
use cel_core::{CelType as Type, Env as Checker, FunctionDecl, OverloadDecl};

pub(super) fn declared() -> Type {
    Type::abstract_type("Number", &[])
}

const ARITHMETIC: [&str; 5] = [
    operators::MODULO,
    operators::ADD,
    operators::SUBSTRACT,
    operators::MULTIPLY,
    operators::DIVIDE,
];

pub(super) const COMPARISONS: [(&str, &str); 4] = [
    (operators::LESS, "@ardentLess"),
    (operators::LESS_EQUALS, "@ardentLessEqual"),
    (operators::GREATER, "@ardentGreater"),
    (operators::GREATER_EQUALS, "@ardentGreaterEqual"),
];

const SCALARS: [(Kind, Type); 3] = [
    (Kind::Int, Type::Int),
    (Kind::UInt, Type::UInt),
    (Kind::Double, Type::Double),
];

enum Promotion {
    Integers,
    WithDouble,
}

impl Promotion {
    fn result(self) -> Type {
        match self {
            Self::Integers => Type::Int,
            Self::WithDouble => Type::Double,
        }
    }
}

// CEL handles native operations. Negating an unsigned integer is signed zero minus that value.
fn promotion(left: Kind, right: Option<Kind>) -> Option<Promotion> {
    match (left, right) {
        (Kind::UInt, None | Some(Kind::Int)) | (Kind::Int, Some(Kind::UInt)) => {
            Some(Promotion::Integers)
        }
        (Kind::Int | Kind::UInt, Some(Kind::Double))
        | (Kind::Double, Some(Kind::Int | Kind::UInt)) => Some(Promotion::WithDouble),
        _ => None,
    }
}

fn accepts(op: &str, kind: Kind) -> bool {
    op != operators::MODULO || kind != Kind::Double
}

fn declare_binary(env: &mut Checker, op: &str, unknown: &Type) {
    let number = declared();
    let arithmetic = ARITHMETIC.contains(&op);
    let mut function = FunctionDecl::new(op);
    let mut add = |left: &Type, right: &Type, result: Type| {
        let id = format!("{op}_{}", function.overloads.len());
        function.overloads.push(OverloadDecl::function(
            id,
            vec![left.clone(), right.clone()],
            result,
        ));
    };
    let scalars = || SCALARS.into_iter().filter(|(kind, _)| accepts(op, *kind));
    for (a, left) in scalars() {
        for (b, right) in scalars() {
            let Some(pair) = promotion(a, Some(b)) else {
                continue;
            };
            let result = if arithmetic {
                pair.result()
            } else {
                Type::Bool
            };
            add(&left, &right, result);
        }
    }
    let result = if arithmetic {
        number.clone()
    } else {
        Type::Bool
    };
    add(&number, &number, result.clone());
    for (_, scalar) in scalars() {
        add(&number, &scalar, result.clone());
        add(&scalar, &number, result.clone());
    }
    // cel-core keeps the last matching result. A dynamic operand can match any scalar.
    if arithmetic {
        for (_, scalar) in scalars() {
            add(unknown, &scalar, Type::Dyn);
            add(&scalar, unknown, Type::Dyn);
        }
    }
    env.add_function(function);
}

fn declare_negation(env: &mut Checker, unknown: Type) {
    let mut negate = FunctionDecl::new(operators::NEGATE);
    for (kind, operand) in SCALARS {
        if let Some(rule) = promotion(kind, None) {
            negate = negate.with_overload(OverloadDecl::function(
                format!("negate_{operand}"),
                vec![operand],
                rule.result(),
            ));
        }
    }
    env.add_function(
        negate
            .with_overload(OverloadDecl::function(
                "negate_number",
                vec![declared()],
                declared(),
            ))
            .with_overload(OverloadDecl::function(
                "negate_unknown",
                vec![unknown],
                Type::Dyn,
            )),
    );
}

pub(super) fn declare_operators(env: &mut Checker, unknown: Type) {
    for op in ARITHMETIC.into_iter().chain(COMPARISONS.map(|(op, _)| op)) {
        declare_binary(env, op, &unknown);
    }
    declare_negation(env, unknown);
    let number = declared();
    for (op, result) in [
        ("int", Type::Int),
        ("uint", Type::UInt),
        ("double", Type::Double),
        ("string", Type::String),
    ] {
        env.add_function(FunctionDecl::new(op).with_overload(OverloadDecl::function(
            format!("{op}_number"),
            vec![number.clone()],
            result,
        )));
    }
}

// An i64 and a u64 fit in i128 even when multiplied. Narrow only the result.
fn mixed_integer(op: &str, a: i128, b: i128) -> Result<Box<dyn Val>, ExecutionError> {
    let result = match op {
        operators::ADD => a + b,
        operators::SUBSTRACT => a - b,
        operators::MULTIPLY => a * b,
        operators::MODULO => a
            .checked_rem(b)
            .ok_or_else(|| ExecutionError::function_error("Number", "remainder by zero"))?,
        operators::DIVIDE => a
            .checked_div(b)
            .ok_or_else(|| ExecutionError::function_error("Number", "division by zero"))?,
        _ => {
            return Err(ExecutionError::function_error(
                "Number",
                "invalid operation",
            ));
        }
    };
    if let Ok(n) = i64::try_from(result) {
        return Ok(Box::new(CelInt::from(n)));
    }
    let n = u64::try_from(result)
        .map_err(|_| ExecutionError::function_error("Number", "integer overflow"))?;
    Ok(Box::new(CelUInt::from(n)))
}

fn integer(value: &dyn Val) -> Option<i128> {
    value
        .downcast_ref::<CelInt>()
        .map(|n| i128::from(*n.inner()))
        .or_else(|| {
            value
                .downcast_ref::<CelUInt>()
                .map(|n| i128::from(*n.inner()))
        })
}

// A double cast to i128 saturates outside the range of every CEL integer.
// Only a tie on the integer part needs the fractional part of the double.
fn integer_order(value: i128, double: f64) -> Option<Ordering> {
    if double.is_nan() {
        return None;
    }
    match value.cmp(&(double as i128)) {
        Ordering::Equal => 0.0_f64.partial_cmp(&double.fract()),
        order => Some(order),
    }
}

pub(super) fn mixed_order(left: &dyn Val, right: &dyn Val) -> Option<Ordering> {
    match promotion(left.get_type().kind(), Some(right.get_type().kind()))? {
        Promotion::Integers => Some(integer(left)?.cmp(&integer(right)?)),
        Promotion::WithDouble => {
            if let Some(double) = right.downcast_ref::<CelDouble>() {
                integer_order(integer(left)?, *double.inner())
            } else {
                let double = left.downcast_ref::<CelDouble>()?;
                integer_order(integer(right)?, *double.inner()).map(Ordering::reverse)
            }
        }
    }
}

pub(super) fn compare(op: &str, left: &dyn Val, right: &dyn Val) -> Result<bool, ExecutionError> {
    let order = if let Some(order) = mixed_order(left, right) {
        order
    } else {
        let nan = |v: &dyn Val| v.downcast_ref::<CelDouble>().is_some_and(|d| d.is_nan());
        let numeric = |v: &dyn Val| v.downcast_ref::<CelDouble>().is_some() || integer(v).is_some();
        if (nan(left) && numeric(right)) || (nan(right) && numeric(left)) {
            return Ok(false);
        }
        let invalid = || {
            ExecutionError::no_such_overload(
                op,
                vec![
                    left.get_type().name().into(),
                    right.get_type().name().into(),
                ],
            )
        };
        left.as_comparer()
            .ok_or_else(invalid)?
            .compare(right)
            .map_err(|_| invalid())?
    };
    Ok(match op {
        operators::LESS => order.is_lt(),
        operators::LESS_EQUALS => order.is_le(),
        operators::GREATER => order.is_gt(),
        operators::GREATER_EQUALS => order.is_ge(),
        _ => false,
    })
}

fn promote(value: &dyn Val) -> Result<Option<Box<dyn Val>>, ExecutionError> {
    let Some(integer) = integer(value) else {
        return Ok(None);
    };
    let float = integer as f64;
    if float as i128 != integer {
        return Err(ExecutionError::function_error(
            "Number",
            "integer loses precision as a double",
        ));
    }
    Ok(Some(Box::new(CelDouble::from(float))))
}

fn calculate<'v>(
    op: &str,
    left: &(dyn Val + 'v),
    right: Option<&(dyn Val + 'v)>,
) -> Result<Box<dyn Val + 'v>, ExecutionError> {
    let a = left.get_type().kind();
    let Some(right) = right else {
        let invalid = || ExecutionError::no_such_overload(op, vec![left.get_type().name().into()]);
        if let Some(Promotion::Integers) = promotion(a, None) {
            let value = integer(left).ok_or_else(invalid)?;
            return mixed_integer(operators::SUBSTRACT, 0, value);
        }
        return left.as_negator().ok_or_else(invalid)?.negate();
    };
    let invalid = || {
        ExecutionError::no_such_overload(
            op,
            vec![
                left.get_type().name().into(),
                right.get_type().name().into(),
            ],
        )
    };
    let b = right.get_type().kind();
    if !accepts(op, a) || !accepts(op, b) {
        return Err(invalid());
    }
    let (l, r) = match promotion(a, Some(b)) {
        Some(Promotion::Integers) => {
            return mixed_integer(
                op,
                integer(left).ok_or_else(invalid)?,
                integer(right).ok_or_else(invalid)?,
            );
        }
        Some(Promotion::WithDouble) => (promote(left)?, promote(right)?),
        None => (None, None),
    };
    let lhs = l.as_deref().unwrap_or(left);
    let rhs = r.as_deref().unwrap_or(right);
    let result = match op {
        operators::ADD => lhs.as_adder().ok_or_else(invalid)?.add(rhs),
        operators::SUBSTRACT => lhs.as_subtractor().ok_or_else(invalid)?.sub(rhs),
        operators::MULTIPLY => lhs.as_multiplier().ok_or_else(invalid)?.mul(rhs),
        operators::MODULO => lhs.as_modder().ok_or_else(invalid)?.modulo(rhs),
        operators::DIVIDE => lhs.as_divider().ok_or_else(invalid)?.div(rhs),
        _ => return Err(invalid()),
    }?;
    Ok(result.into_owned())
}

pub(super) fn register(env: &mut Env) -> Result<(), String> {
    for op in ARITHMETIC.into_iter().chain([operators::NEGATE]) {
        let arity = if op == operators::NEGATE { 1 } else { 2 };
        let name = format!("@number{op}");
        let function = name.clone();
        env.add_macro(Macro::global(op, arity, move |helper, _, args| {
            Ok(Some(helper.next_expr(Expr::Call(CallExpr {
                func_name: function.clone(),
                args: std::mem::take(args),
                target: None,
            }))))
        }))
        .map_err(|error| error.to_string())?;
        env.add_overload_with(
            &name,
            &name,
            (0..arity).map(|_| DYN_TYPE).collect::<Vec<_>>(),
            move |args| {
                let (left, right) = match args.as_slice() {
                    [one] if arity == 1 => (one.as_ref(), None),
                    [left, right] if arity == 2 => (left.as_ref(), Some(right.as_ref())),
                    _ => return Err(ExecutionError::invalid_argument_count(arity, args.len())),
                };
                calculate(op, left, right).map(CowVal::Owned)
            },
        )
        .map_err(|error| error.to_string())?;
    }
    Ok(())
}
