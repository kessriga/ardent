//! Resolve dependencies on the enclosing trait. Rustc checks implicit bounds and ownership.
use super::Model;
use hir::{AsAssocItem, GenericDef, GenericParam, Trait, Type};
use ide_db::defs::NameRefClass;
use syntax::{AstNode, SyntaxNode, ast};

impl<'db> Model<'db> {
    // Required methods have no body for rust-analyzer to infer. Ask about explicit
    // project traits on the applied types, including bounds declared in a where clause.
    fn signature_bounds(&self, item: &SyntaxNode) -> Vec<(Type<'db>, Trait)> {
        let db = self.sema.db;
        let mut bounds = Vec::new();
        for path in item.descendants().filter_map(ast::PathType::cast) {
            let Some(ty) = self.sema.resolve_type(&ast::Type::PathType(path)) else {
                continue;
            };
            let Some(adt) = ty.as_adt() else { continue };
            let params = GenericDef::Adt(adt)
                .params(db)
                .into_iter()
                .filter_map(|p| match p {
                    GenericParam::TypeParam(t) => Some(t),
                    _ => None,
                });
            for (param, arg) in params.zip(ty.type_arguments()) {
                if !arg
                    .generic_params(db)
                    .into_iter()
                    .any(|p| matches!(p, GenericParam::TypeParam(t) if t.is_implicit(db)))
                {
                    continue;
                }
                for bound in param.trait_bounds(db) {
                    bounds.push((arg.clone(), bound));
                }
            }
        }
        bounds
    }

    pub(super) fn check_signature(&self, item: &SyntaxNode) -> Result<(), String> {
        let db = self.sema.db;
        for (arg, bound) in self.signature_bounds(item) {
            if bound.type_or_const_param_count(db, false) == 0 && !arg.impls_trait(db, bound, &[]) {
                return Err("Unsatisfied Rust signature trait obligation".into());
            }
        }
        Ok(())
    }

    pub(super) fn used_supertraits(&self, item: &SyntaxNode, owner: Trait) -> Vec<Trait> {
        let db = self.sema.db;
        let is_self = |ty: &Type<'db>| {
            ty.as_type_param(db)
                .is_some_and(|p| p.parent(db) == GenericDef::Trait(owner) && p.is_implicit(db))
        };
        let mut used = Vec::new();
        for name in item.descendants().filter_map(ast::NameRef::cast) {
            let Some(NameRefClass::Definition(def, subst)) =
                NameRefClass::classify(&self.sema, &name)
            else {
                continue;
            };
            let Some(tr) = def.as_assoc_item(db).and_then(|a| a.container_trait(db)) else {
                continue;
            };
            // Only Self changes owners. Calls on another argument keep its own trait bounds.
            if let Some(args) = subst
                && let Some((_, receiver)) = args.types(db).first()
                && !receiver.contains_unknown()
                && !is_self(receiver)
            {
                continue;
            }
            used.push(tr);
        }
        for (arg, bound) in self.signature_bounds(item) {
            if is_self(&arg) {
                used.push(bound);
            }
        }
        owner
            .all_supertraits(db)
            .into_iter()
            .filter(|t| *t != owner && used.contains(t))
            .collect()
    }
}
