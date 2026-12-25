//! Preserve absolute names while cel-core checks the parsed tree.
use cel_core::{Env, Expr, SpannedExpr};

pub(super) fn inputs(expr: &mut SpannedExpr, env: &mut Env) {
    match &mut expr.node {
        Expr::RootIdent(name) => {
            let declared = env.variables().get(name).cloned();
            name.insert(0, '.');
            if let Some(ty) = declared {
                env.add_variable(name.as_str(), ty);
            }
        }
        Expr::Member { expr, .. }
        | Expr::MemberTestOnly { expr, .. }
        | Expr::Unary { expr, .. } => inputs(expr, env),
        Expr::Index { expr, index, .. } => {
            inputs(expr, env);
            inputs(index, env);
        }
        Expr::Binary { left, right, .. } => {
            inputs(left, env);
            inputs(right, env);
        }
        Expr::Ternary {
            cond,
            then_expr,
            else_expr,
        } => {
            for child in [cond, then_expr, else_expr] {
                inputs(child, env);
            }
        }
        Expr::Call { expr, args } => {
            callee(expr, env);
            for arg in args {
                inputs(arg, env);
            }
        }
        Expr::List(items) => {
            for item in items {
                inputs(&mut item.expr, env);
            }
        }
        Expr::Map(entries) => {
            for entry in entries {
                inputs(&mut entry.key, env);
                inputs(&mut entry.value, env);
            }
        }
        Expr::Comprehension(c) => {
            inputs(&mut c.iter_range, env);
            inputs(&mut c.loop_step, env);
        }
        _ => {}
    }
}

// cel-core 0.5.1 treats RootIdent as a variable even in a call. Keep the
// dot on variables but use the registered name for functions.
fn callee(expr: &mut SpannedExpr, env: &mut Env) {
    match &mut expr.node {
        Expr::RootIdent(name) => expr.node = Expr::Ident(std::mem::take(name)),
        Expr::Member {
            expr: receiver,
            field,
            ..
        } => {
            if let Expr::RootIdent(namespace) = &mut receiver.node
                && env
                    .functions()
                    .contains_key(&format!("{namespace}.{field}"))
            {
                receiver.node = Expr::Ident(std::mem::take(namespace));
            } else {
                inputs(receiver, env);
            }
        }
        _ => {}
    }
}
