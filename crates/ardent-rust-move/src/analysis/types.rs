//! Check types exposed by dependencies and by expressions with no explicit type name.
use super::Model;
use hir::{Adt, GenericParam, HasVisibility, Module, Type};
use ide_db::{active_parameter::ActiveParameter, defs::Definition};
use syntax::{AstNode, Edition, ast};

#[derive(Clone, Copy)]
pub(super) enum TypeCheck {
    Dependency,
    LostAccess(Adt),
}

impl<'db> Model<'db> {
    pub(super) fn check_dependency_type(
        &self,
        def: Definition<'db>,
        scope: Module,
    ) -> Result<(), String> {
        let db = self.sema.db;
        let ty = match def {
            Definition::Function(f) => f.ty(db),
            Definition::TypeAlias(alias) => alias.ty(db),
            Definition::Const(c) => c.ty(db),
            Definition::Static(s) => s.ty(db),
            Definition::Field(field) => field.ty(db),
            _ => return Ok(()),
        };
        self.check_type(ty, scope, TypeCheck::Dependency)
    }

    pub(super) fn check_inferred_type(
        &self,
        expr: &ast::Expr,
        mode: TypeCheck,
    ) -> Result<(), String> {
        let node = expr.syntax();
        // Array lengths in signatures can lack expression inference. A literal length is always usize.
        if let ast::Expr::Literal(value) = expr
            && matches!(value.kind(), ast::LiteralKind::IntNumber(_))
            && node
                .parent()
                .and_then(ast::ConstArg::cast)
                .and_then(|arg| arg.syntax().parent())
                .is_some_and(|parent| ast::ArrayType::can_cast(parent.kind()))
        {
            return Ok(());
        }
        if let ast::Expr::PathExpr(path) = expr
            && let Some(name) = path
                .path()
                .and_then(|p| p.segment())
                .and_then(|s| s.name_ref())
            && let Some(Definition::GenericParam(GenericParam::ConstParam(p))) =
                self.reference(name.syntax())?
        {
            return self.check_type(p.ty(self.sema.db), self.module(node)?, mode);
        }
        let mut ty = self
            .sema
            .type_of_expr(expr)
            .ok_or("Cannot verify Rust type")?
            .original;
        // An argument such as &[] may only have a concrete type at the call site.
        if matches!(mode, TypeCheck::Dependency)
            && ty.contains_unknown()
            && !node.descendants().any(|n| ast::NameRef::can_cast(n.kind()))
            && let Some(parameter) = node
                .first_token()
                .and_then(|token| ActiveParameter::at_token(&self.sema, token))
        {
            ty = parameter.ty;
        }
        self.check_type(ty, self.module(node)?, mode)
    }

    fn check_type(&self, ty: Type<'db>, scope: Module, mode: TypeCheck) -> Result<(), String> {
        let db = self.sema.db;
        let mut inaccessible = None;
        let mut unresolved = ty.contains_unknown();
        let mut check = |part: Type<'db>, role| match mode {
            TypeCheck::LostAccess(item) if part.as_adt() == Some(item) => {
                inaccessible = Some((item.name(db), "inferred Rust type"));
            }
            TypeCheck::Dependency => {
                if let Some(adt) = part.as_adt()
                    && !adt.is_visible_from(db, scope)
                {
                    inaccessible = Some((adt.name(db), role));
                }
                if let Some(trait_def) = part.as_dyn_trait()
                    && !trait_def.is_visible_from(db, scope)
                {
                    inaccessible = Some((trait_def.name(db), "trait"));
                }
            }
            TypeCheck::LostAccess(_) => {}
        };
        ty.walk(db, |part| {
            // A function item's type includes its substitutions but omits its signature.
            if part.is_fn() {
                if let Some(callable) = part.as_callable(db) {
                    let result = callable.return_type();
                    unresolved |= result.contains_unknown();
                    result.walk(db, |t| check(t, "return type"));
                    for param in callable.params() {
                        unresolved |= param.ty().contains_unknown();
                        param.ty().walk(db, |t| check(t, "parameter type"));
                    }
                } else {
                    unresolved = true;
                }
            }
            check(part, "dependency type");
        });
        if let Some((name, role)) = inaccessible {
            return Err(format!(
                "Inaccessible {role} {}",
                name.display(db, Edition::Edition2024),
            ));
        }
        if unresolved {
            return Err("Cannot verify Rust type".into());
        }
        Ok(())
    }
}
