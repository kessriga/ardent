//! Compare local bindings and import uses that ordinary reference searches omit.
use super::{Build, MAX_SITES, Model, coverage};
use crate::{Diagnostics, Site};
use hir::{
    AnyDiagnostic, AsAssocItem, InFile, ItemInNs, Module, ModuleDef, Name, PathResolution,
    UnsafeLint,
};
use ide_db::FileId;
use std::collections::{BTreeSet, HashMap};
use syntax::{
    AstNode, AstPtr, SyntaxNode, TextRange,
    ast::{self, HasName},
};

struct Import {
    module: Module,
    name: Option<Name>,
    scope: TextRange,
    site: Site,
}

type Imports = HashMap<ModuleDef, Vec<Import>>;

impl Model<'_> {
    pub(super) fn trait_diagnostics(
        &self,
        file: FileId,
        result: &mut Diagnostics,
    ) -> Result<(), String> {
        let Some(module) = self.sema.file_to_module_def(file) else {
            return Ok(());
        };
        let mut diagnostics = Vec::new();
        module.diagnostics(self.sema.db, &mut diagnostics, false);
        for diagnostic in diagnostics {
            let Some((kind, span)) = move_error(diagnostic) else {
                continue;
            };
            let source = self.sema.diagnostics_display_range_for_range(span);
            let site = self.site(source.file_id, source.range)?;
            result.errors.insert((site, Build::of(file), kind.into()));
            if result.errors.len() > MAX_SITES {
                return Err("Excessive Rust trait diagnostics".into());
            }
        }
        Ok(())
    }

    pub(super) fn diagnostics(
        &self,
        files: &[String],
        build: Build,
    ) -> Result<Diagnostics, String> {
        let mut result = Diagnostics::default();
        for path in files {
            let file = self.project.id(path, build)?;
            let mut owners = self.sema.file_to_module_defs(file);
            if owners.next().is_none() {
                continue;
            }
            if owners.next().is_some() {
                return Err(format!("Ambiguous Rust crate ownership for {path}"));
            }
            let tree = self.sema.parse_guess_edition(file);
            let root = tree.syntax();
            self.check_bindings(file, root, &mut result.shadowed)?;
            let imports = self.imports(file, root)?;
            if !imports.is_empty() {
                self.import_uses(build, root, &imports, &mut result.used_imports)?;
            }
            if result.used_imports.len() + result.shadowed.len() > MAX_SITES {
                return Err("Excessive Rust Move diagnostics".into());
            }
        }
        Ok(result)
    }

    fn check_bindings(
        &self,
        file: FileId,
        root: &SyntaxNode,
        shadowed: &mut BTreeSet<Site>,
    ) -> Result<(), String> {
        let db = self.sema.db;
        // rust-analyzer treats an illegal binding over a static as an ordinary local.
        for pattern in root.descendants().filter_map(ast::IdentPat::cast) {
            if coverage::inactive(pattern.syntax(), Build::of(file)) {
                continue;
            }
            let Some(name) = pattern.name() else { continue };
            let module = self.module(pattern.syntax())?.nearest_non_block_module(db);
            if let Some(mut items) = module.resolve_mod_path(db, [Name::new_root(name.text())])
                && items.any(|i| matches!(i, ItemInNs::Values(ModuleDef::Static(_))))
            {
                shadowed.insert(self.site(file, name.syntax().text_range())?);
            }
        }
        Ok(())
    }

    fn imports(&self, file: FileId, root: &SyntaxNode) -> Result<Imports, String> {
        let mut imports = Imports::new();
        for branch in root
            .descendants()
            .filter_map(ast::UseTree::cast)
            .filter(ast::UseTree::is_simple_path)
        {
            if coverage::inactive(branch.syntax(), Build::of(file)) {
                continue;
            }
            let Some(statement) = branch.syntax().ancestors().find_map(ast::Use::cast) else {
                continue;
            };
            let Some(path) = branch.path() else { continue };
            let Some(PathResolution::Def(target @ (ModuleDef::Module(_) | ModuleDef::Trait(_)))) =
                self.sema.resolve_path(&path)
            else {
                continue;
            };
            let Some(reference) = path.segment().and_then(|s| s.name_ref()) else {
                continue;
            };
            let name = match branch.rename() {
                Some(alias) => alias.name().map(|n| Name::new_root(n.text())),
                None => target.name(self.sema.db),
            };
            let scope = statement
                .syntax()
                .parent()
                .ok_or("Missing Rust import scope")?
                .text_range();
            let module = self
                .module(branch.syntax())?
                .nearest_non_block_module(self.sema.db);
            imports.entry(target).or_default().push(Import {
                module,
                name,
                scope,
                site: self.site(file, reference.syntax().text_range())?,
            });
        }
        Ok(imports)
    }

    fn import_uses(
        &self,
        build: Build,
        root: &SyntaxNode,
        imports: &Imports,
        used: &mut BTreeSet<Site>,
    ) -> Result<(), String> {
        let db = self.sema.db;

        for node in root.descendants() {
            let Some((target, name)) = self.import_reference(&node) else {
                continue;
            };
            let Some(candidates) = imports.get(&target) else {
                continue;
            };
            if coverage::inactive(&node, build) {
                continue;
            }
            if let Some(import) = candidates
                .iter()
                .filter(|i| {
                    i.scope.contains_range(node.text_range())
                        && (name.is_none() || i.name == name)
                        && (i.site.start != u32::from(node.text_range().start())
                            || i.site.end != u32::from(node.text_range().end()))
                })
                .min_by_key(|i| i.scope.len())
                && self.module(&node)?.nearest_non_block_module(db) == import.module
            {
                used.insert(import.site.clone());
            }
        }
        Ok(())
    }

    pub(super) fn import_reference(&self, node: &SyntaxNode) -> Option<(ModuleDef, Option<Name>)> {
        let db = self.sema.db;
        let item = if let Some(path) = ast::Path::cast(node.clone()) {
            let PathResolution::Def(def) = self.sema.resolve_path(&path)? else {
                return None;
            };
            let Some(qualifier) = path.qualifier() else {
                let name = path.segment()?.name_ref()?;
                return Some((def, Some(Name::new_root(name.text()))));
            };
            // An explicit trait path accounts for its own import. Motor::start still needs one.
            if matches!(
                self.sema.resolve_path(&qualifier),
                Some(PathResolution::Def(ModuleDef::Trait(_)))
            ) || qualifier
                .segment()
                .and_then(|s| s.type_anchor())
                .and_then(|a| a.as_token())
                .is_some()
            {
                return None;
            }
            def.as_assoc_item(db)?
        } else {
            self.sema
                .resolve_method_call(&ast::MethodCallExpr::cast(node.clone())?)?
                .as_assoc_item(db)?
        };
        Some((
            ModuleDef::Trait(item.container_or_implemented_trait(db)?),
            None,
        ))
    }
}

// Track resolution and type errors by their source locations. Ignore lints and inactive code.
fn move_error(diagnostic: AnyDiagnostic<'_>) -> Option<(&'static str, InFile<TextRange>)> {
    use AnyDiagnostic as D;
    Some(match diagnostic {
        D::TypeMismatch(d) => ("a type mismatch", d.expr_or_pat.map(AstPtr::text_range)),
        D::UnimplementedTrait(d) => (
            "an unsatisfied trait obligation",
            d.span.map(AstPtr::text_range),
        ),
        D::UnresolvedMethodCall(d) => ("an unresolved method", d.expr.map(AstPtr::text_range)),
        D::UnresolvedAssocItem(d) => (
            "an unresolved associated item",
            d.expr_or_pat.map(AstPtr::text_range),
        ),
        D::UnresolvedIdent(d) => ("an unresolved name", d.node.map(|(p, _)| p.text_range())),
        D::UnresolvedField(d) => ("an unresolved field", d.expr.map(AstPtr::text_range)),
        D::UnresolvedImport(d) => ("an unresolved import", d.decl.map(AstPtr::text_range)),
        D::UnresolvedMacroCall(d) => ("an unresolved macro", d.range),
        D::PrivateAssocItem(d) => (
            "a private associated item",
            d.expr_or_pat.map(AstPtr::text_range),
        ),
        D::PrivateField(d) => ("a private field", d.expr.map(AstPtr::text_range)),
        D::MethodCallIllegalSizedBound(d) => (
            "an invalid method receiver",
            d.call_expr.map(AstPtr::text_range),
        ),
        D::MismatchedArgCount(d) => (
            "a wrong argument count",
            d.call_expr.map(AstPtr::text_range),
        ),
        D::IncorrectGenericsLen(d) => (
            "a wrong generic argument count",
            d.generics_or_segment.map(AstPtr::text_range),
        ),
        D::GenericArgsProhibited(d) => {
            ("invalid generic arguments", d.args.map(AstPtr::text_range))
        }
        D::ExpectedFunction(d) => ("a non-callable value", d.call.map(AstPtr::text_range)),
        D::TypeMustBeKnown(d) => ("an unknown type", d.at_point.map(AstPtr::text_range)),
        D::CannotBeDereferenced(d) => ("an invalid dereference", d.expr.map(AstPtr::text_range)),
        D::MissingUnsafe(d) if d.lint == UnsafeLint::HardError => {
            ("an unsafe operation", d.node.map(AstPtr::text_range))
        }
        D::MissingLifetime(d) => (
            "a missing lifetime",
            d.generics_or_segment.map(AstPtr::text_range),
        ),
        D::IncorrectGenericsOrder(d) => (
            "misordered generic arguments",
            d.provided_arg.map(AstPtr::text_range),
        ),
        D::InvalidCast(d) => ("an invalid cast", d.expr.map(AstPtr::text_range)),
        D::CastToUnsized(d) => ("a cast to an unsized type", d.expr.map(AstPtr::text_range)),
        D::CannotIndexInto(d) => ("an invalid index operation", d.expr.map(AstPtr::text_range)),
        D::UnaryOperatorCannotBeApplied(d) => {
            ("an invalid unary operation", d.expr.map(AstPtr::text_range))
        }
        D::InvalidLhsOfAssignment(d) => ("an invalid assignment", d.lhs.map(AstPtr::text_range)),
        _ => return None,
    })
}
