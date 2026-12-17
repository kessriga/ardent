//! Plan qualified paths and imports in the caller's crate.
use super::{
    Caller, CallerAction, ImportChange, ImportScopes, Model, Selection, Site, TraitMove,
    module_level,
};
use crate::analysis::{self, Build, coverage, impact};
use crate::{Bindings, Owner, Part};
use hir::{
    AsAssocItem, AssocItem, AssocItemContainer, FindPathConfig, GenericDef, GenericParam,
    GenericParamId, HirDisplay, HirWrite, Module, ModuleDef, ModuleDefId, PathResolution,
    PrefixKind, Trait, Type,
};
use ide_db::{
    FileId,
    defs::{Definition, NameRefClass},
};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt,
};
use syntax::{
    AstNode, Edition, SyntaxKind, SyntaxNode, TextRange,
    ast::{self, HasArgList, HasAttrs, HasVisibility},
};

// Rust renders the same type differently in different modules. Compare linked declarations instead.
struct TypeArgument<'a, 'db> {
    model: &'a Model<'db>,
    owner: Option<&'a Owner>,
    parts: Result<Vec<Part>, String>,
    replaced: bool,
}

impl fmt::Write for TypeArgument<'_, '_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if !self.replaced
            && let Ok(parts) = &mut self.parts
        {
            parts.push(Part::Token(text.into()));
        }
        Ok(())
    }
}

impl HirWrite for TypeArgument<'_, '_> {
    fn start_location_link_generic(&mut self, id: GenericParamId) {
        let Some(owner) = self.owner else { return };
        let parameter = match GenericParam::from(id) {
            GenericParam::TypeParam(p) if !p.is_implicit(self.model.sema.db) => p.merge(),
            GenericParam::ConstParam(p) => p.merge(),
            _ => return,
        };
        if let Ok(site) = self.model.declaration(parameter)
            && let Some(index) = owner.parameters.iter().position(|p| p.declaration == site)
            && let Ok(parts) = &mut self.parts
        {
            parts.push(Part::Parameter(index));
            self.replaced = true;
        }
    }

    fn start_location_link(&mut self, id: ModuleDefId) {
        let site = match ModuleDef::from(id) {
            ModuleDef::Adt(d) => self.model.declaration(d),
            ModuleDef::Trait(d) => self.model.declaration(d),
            ModuleDef::TypeAlias(d) => self.model.declaration(d),
            ModuleDef::Const(d) => self.model.declaration(d),
            ModuleDef::Function(d) => self.model.declaration(d),
            ModuleDef::BuiltinType(_) => return,
            _ => Err("Unsupported Rust type argument".into()),
        };
        match site {
            Ok(site) => {
                if let Ok(parts) = &mut self.parts {
                    parts.push(Part::Declaration(site));
                }
            }
            Err(error) => self.parts = Err(error),
        }
        self.replaced = true;
    }

    fn end_location_link(&mut self) {
        self.replaced = false;
    }
}

impl<'db> Model<'db> {
    fn type_argument(
        &self,
        ty: &Type<'db>,
        module: Module,
        owner: Option<&Owner>,
    ) -> Result<Vec<Part>, String> {
        let db = self.sema.db;
        let unknown = "Cannot verify Rust trait arguments";
        if ty.contains_unknown() {
            return Err(unknown.into());
        }
        ty.display_source_code(db, module.into(), false)
            .map_err(|_| unknown)?;
        let mut arg = TypeArgument {
            model: self,
            owner,
            parts: Ok(Vec::new()),
            replaced: false,
        };
        ty.display(db, module.krate(db).to_display_target(db))
            .write_to(&mut arg)
            .map_err(|_| unknown)?;
        arg.parts
    }

    // GenericSubstitution::types omits constants, including those declared by the enclosing impl.
    fn inferred_type_count(&self, def: GenericDef) -> Result<usize, String> {
        let mut count = 0;
        for param in def.params(self.sema.db) {
            match param {
                GenericParam::TypeParam(_) => count += 1,
                GenericParam::ConstParam(_) => {
                    return Err("Cannot verify Rust const arguments".into());
                }
                GenericParam::LifetimeParam(_) => {}
            }
        }
        Ok(count)
    }

    pub(super) fn member_dependencies(
        &self,
        file: FileId,
        item: &SyntaxNode,
        owner: &Owner,
        supertraits: &[Trait],
        bindings: &mut Bindings,
    ) -> Result<(), String> {
        bindings
            .dependencies
            .extend(self.dependencies(file, item, &owner.repeated_bounds)?);
        let db = self.sema.db;
        // A helper such as read(self) can keep its definition but infer a different trait argument.
        for name in item.descendants().filter_map(ast::NameRef::cast) {
            let Some(NameRefClass::Definition(Definition::Function(f), Some(subst))) =
                NameRefClass::classify(&self.sema, &name)
            else {
                continue;
            };
            let types = subst.types(db);
            let mut count = self.inferred_type_count(f.into())?;
            if let Some(item) = f.as_assoc_item(db) {
                count += match item.container(db) {
                    // same_supertrait_arguments checks the full bound on Self, including constants.
                    AssocItemContainer::Trait(t)
                        if supertraits.contains(&t)
                            && types
                                .first()
                                .and_then(|(_, ty)| ty.as_type_param(db))
                                .is_some_and(|p| p.is_implicit(db)) =>
                    {
                        1
                    }
                    AssocItemContainer::Trait(t) => self.inferred_type_count(t.into())?,
                    AssocItemContainer::Impl(i) => self.inferred_type_count(i.into())?,
                };
            }
            if types.len() < count {
                return Err("Cannot verify Rust helper arguments".into());
            }
            if types.is_empty() {
                continue;
            }
            let module = self.module(name.syntax())?;
            let args = types
                .iter()
                .map(|(_, ty)| self.type_argument(ty, module, Some(owner)))
                .collect::<Result<Vec<_>, _>>()?;
            let usage = self.site(file, name.syntax().text_range())?;
            bindings
                .trait_arguments
                .insert((usage, Build::of(file), args));
        }
        Ok(())
    }

    // The substitution starts with Self, followed by the trait's type arguments.
    pub(super) fn call_arguments(
        &self,
        name: &ast::NameRef,
        owner: Trait,
    ) -> Result<Vec<Vec<Part>>, String> {
        let db = self.sema.db;
        let unknown = "Cannot verify Rust trait arguments";
        let Some(NameRefClass::Definition(_, Some(subst))) =
            NameRefClass::classify(&self.sema, name)
        else {
            return Err(unknown.into());
        };
        let count = self.inferred_type_count(owner.into())?;
        let module = self.module(name.syntax())?;
        let types = subst.types(db);
        types
            .get(..count)
            .ok_or(unknown)?
            .iter()
            .map(|(_, ty)| self.type_argument(ty, module, None))
            .collect()
    }

    fn trait_qualifier(&self, qualifier: &ast::Path, owner: Trait) -> Option<ast::Path> {
        let path = if let Some(anchor) = qualifier.segment()?.type_anchor() {
            let after_as = anchor.as_token()?.text_range().end();
            anchor
                .syntax()
                .children()
                .filter_map(ast::PathType::cast)
                .find(|ty| ty.syntax().text_range().start() >= after_as)?
                .path()?
        } else {
            qualifier.clone()
        };
        let resolved = match self.sema.resolve_path(&path) {
            Some(PathResolution::Def(ModuleDef::Trait(t))) => t,
            _ => self.sema.resolve_trait(&path)?,
        };
        (resolved == owner).then_some(path)
    }

    fn trait_path(&self, node: &SyntaxNode, owner: Trait) -> Result<String, String> {
        let db = self.sema.db;
        let caller = self.module(node)?.nearest_non_block_module(db);
        let config = FindPathConfig {
            prefer_no_std: false,
            prefer_prelude: false,
            prefer_absolute: false,
            allow_unstable: false,
        };
        let path = caller
            .find_use_path(db, ModuleDef::Trait(owner), PrefixKind::ByCrate, config)
            .ok_or("No visible path to the destination trait")?;
        Ok(path.display(db, Edition::Edition2024).to_string())
    }

    fn check_receiver(
        &self,
        file: FileId,
        node: &SyntaxNode,
        q: &ast::Path,
        member: AssocItem,
        owner: Trait,
    ) -> Result<(), String> {
        let db = self.sema.db;
        let valid = if let Some(anchor) = q.segment().and_then(|s| s.type_anchor()) {
            let ty = anchor.ty().ok_or("Missing qualified receiver")?;
            let ty = self
                .sema
                .resolve_type(&ty)
                .or_else(|| {
                    // A type anchor in a constant initializer can lack an inferred type.
                    let ast::Type::PathType(path) = ty else {
                        return None;
                    };
                    let PathResolution::Def(ModuleDef::Adt(adt)) =
                        self.sema.resolve_path(&path.path()?)?
                    else {
                        return None;
                    };
                    let declared = adt.ty(db);
                    (!declared.contains_unknown() && declared.generic_params(db).is_empty())
                        .then_some(declared)
                })
                .ok_or("Unknown qualified receiver")?;
            ty.impls_trait(db, owner, &[])
        } else if let AssocItem::Function(function) = member
            && function.has_self_param(db)
        {
            self.check_method_receiver(node, owner)?
        } else {
            return Ok(());
        };
        if !valid {
            return Err(analysis::at(
                self.project.path(file)?,
                node,
                format!(
                    "The receiver does not implement {}",
                    owner.name(db).display(db, Edition::Edition2024)
                ),
            ));
        }
        Ok(())
    }

    fn check_method_receiver(&self, node: &SyntaxNode, owner: Trait) -> Result<bool, String> {
        let db = self.sema.db;
        let path = node
            .ancestors()
            .find_map(ast::PathExpr::cast)
            .ok_or("Missing method path")?;
        let expr = ast::Expr::PathExpr(path.clone());
        let receiver = if let Some(call) = path.syntax().parent().and_then(ast::CallExpr::cast)
            && call.expr().as_ref() == Some(&expr)
        {
            call.arg_list()
                .and_then(|args| args.args().next())
                .and_then(|a| self.sema.type_of_expr(&a))
                .map(|t| t.original)
        } else {
            // A function item used as a value gets its receiver from the surrounding expression.
            self.sema
                .type_of_expr(&expr)
                .and_then(|t| t.original.as_callable(db))
                .and_then(|f| f.params().first().map(|p| p.ty().clone()))
        }
        .ok_or("Unknown qualified receiver")?;
        Ok(!receiver.contains_unknown()
            && receiver
                .autoderef(db)
                .any(|t| t.impls_trait(db, owner, &[])))
    }

    fn dedicated_import(
        &self,
        file: FileId,
        module: &SyntaxNode,
        owner: Module,
        selected: &Selection,
        rewritten: &HashSet<(FileId, TextRange)>,
    ) -> Result<Option<(Site, Site)>, String> {
        let db = self.sema.db;
        let target = ModuleDef::Trait(selected.owner);
        let mut candidate = None;
        for statement in module.children().filter_map(ast::Use::cast) {
            if statement.visibility().is_some() || statement.attrs().next().is_some() {
                continue;
            }
            let Some(branch) = statement.use_tree().filter(ast::UseTree::is_simple_path) else {
                continue;
            };
            let Some(path) = branch.path() else { continue };
            if !matches!(self.sema.resolve_path(&path), Some(PathResolution::Def(def)) if def == target)
            {
                continue;
            }
            if candidate.is_some()
                || statement
                    .syntax()
                    .descendants_with_tokens()
                    .any(|e| e.kind() == SyntaxKind::COMMENT)
            {
                return Ok(None);
            }
            let name = path
                .segment()
                .and_then(|s| s.name_ref())
                .ok_or("Missing imported name")?;
            candidate = Some((
                self.site(file, statement.syntax().text_range())?,
                self.site(file, name.syntax().text_range())?,
            ));
        }
        let Some((site, name)) = candidate else {
            return Ok(None);
        };
        let mut used = false;
        for node in module.descendants() {
            if node.ancestors().any(|n| {
                ast::Use::can_cast(n.kind()) && u32::from(n.text_range().start()) == site.start
            }) {
                continue;
            }
            if let Some((def, _)) = self.import_reference(&node)
                && def == target
                && self.module(&node)?.nearest_non_block_module(db) == owner
            {
                used = true;
                if rewritten.contains(&(file, node.text_range())) {
                    continue;
                }
                let Some(call) = ast::MethodCallExpr::cast(node) else {
                    return Ok(None);
                };
                if self
                    .sema
                    .resolve_method_call(&call)
                    .is_none_or(|f| Some(f.name(db)) != selected.member.name(db))
                {
                    return Ok(None);
                }
            }
        }
        Ok(used.then_some((site, name)))
    }

    pub(super) fn follow_globs(
        &self,
        files: &BTreeSet<FileId>,
        imports: &mut ImportScopes,
    ) -> Result<(), String> {
        let db = self.sema.db;
        let mut consumers = HashMap::<_, Vec<_>>::new();
        for &file in files {
            let tree = self.sema.parse_guess_edition(file);
            for (offset, _) in self.project.text(file)?.match_indices('*') {
                let range = TextRange::at((offset as u32).into(), 1.into());
                let Some((branch, path)) = impact::glob_at(tree.syntax(), range) else {
                    continue;
                };
                if coverage::inactive(branch.syntax(), Build::of(file)) {
                    continue;
                }
                let source = match self.sema.resolve_path(&path) {
                    Some(PathResolution::Def(ModuleDef::Module(m))) => m,
                    Some(_) => continue,
                    None => {
                        let root = self.project.root(&self.sema, file)?;
                        if coverage::external_glob(
                            &path,
                            &self.project.targets[self.project.path(root)?],
                        ) {
                            continue;
                        }
                        return Err(format!("Cannot resolve wildcard import from {path}"));
                    }
                };
                let target = self.module(branch.syntax())?.nearest_non_block_module(db);
                consumers.entry(source).or_default().push(target);
            }
        }
        let mut pending = imports.keys().copied().collect::<Vec<_>>();
        while let Some(module) = pending.pop() {
            let change = imports[&module];
            for &target in consumers.get(&module).into_iter().flatten() {
                if imports
                    .get(&target)
                    .is_none_or(|existing| *existing < change)
                {
                    imports.insert(target, change);
                    pending.push(target);
                }
            }
        }
        Ok(())
    }

    pub(super) fn trait_callers(
        &self,
        selected: &Selection,
        owner: Trait,
        refs: &[(FileId, SyntaxNode)],
        plan: &mut TraitMove,
    ) -> Result<ImportScopes, String> {
        let caller = |file, node: &SyntaxNode, site, action| -> Result<Caller, String> {
            Ok(Caller {
                usage: self.site(file, node.text_range())?,
                site,
                path: self.trait_path(node, owner)?,
                action,
                module_start: node
                    .ancestors()
                    .find_map(ast::ItemList::cast)
                    .map_or(0, |list| list.syntax().text_range().start().into()),
            })
        };
        let mut pending = HashMap::new();
        let mut rewritten = HashSet::new();
        for (file, node) in refs {
            let path = node.ancestors().find_map(ast::Path::cast).filter(|p| {
                p.segment()
                    .and_then(|s| s.name_ref())
                    .is_some_and(|r| r.syntax() == node)
            });
            let needs_import = if let Some(path) = path
                && let Some(q) = path.qualifier()
                && let Some(p) = self.trait_qualifier(&q, selected.owner)
            {
                if p.syntax()
                    .descendants_with_tokens()
                    .any(|e| e.kind() == SyntaxKind::COMMENT)
                {
                    return Err(analysis::at(
                        self.project.path(*file)?,
                        node,
                        "Cannot replace a commented Rust trait path".into(),
                    ));
                }
                self.check_receiver(*file, node, &q, selected.member, owner)?;
                let segment = p
                    .segment()
                    .and_then(|s| s.name_ref())
                    .ok_or("Missing trait qualifier")?;
                rewritten.insert((*file, p.syntax().text_range()));
                let range = TextRange::new(
                    p.syntax().text_range().start(),
                    segment.syntax().text_range().end(),
                );
                plan.callers.insert(caller(
                    *file,
                    node,
                    self.site(*file, range)?,
                    CallerAction::Qualifier,
                )?);
                false
            } else {
                !self
                    .sema
                    .scope(node)
                    .ok_or("Unresolved trait use")?
                    .can_use_trait_methods(owner)
            };
            let key = self.module(node)?.nearest_non_block_module(self.sema.db);
            let (_, usage, insertion) = pending.entry(key).or_insert((*file, node, None));
            if needs_import && insertion.is_none() {
                let item = node
                    .ancestors()
                    .find(|n| ast::Item::can_cast(n.kind()) && module_level(n))
                    .ok_or("Missing caller module")?;
                *usage = node;
                *insertion = Some(self.site(*file, TextRange::empty(item.text_range().start()))?);
            }
        }
        let mut imported = ImportScopes::new();
        for (key, (file, node, insertion)) in pending {
            let module = node
                .ancestors()
                .find(|n| ast::SourceFile::can_cast(n.kind()) || ast::ItemList::can_cast(n.kind()))
                .ok_or("Missing caller module")?;
            let old = self.dedicated_import(file, &module, key, selected, &rewritten)?;
            let (site, action, change) = match (insertion, old) {
                (Some(_), Some((site, name))) => (
                    site,
                    CallerAction::ReplaceImport(name),
                    ImportChange::Replace,
                ),
                (None, Some((site, name))) => (
                    site,
                    CallerAction::RemoveImport(name),
                    ImportChange::Replace,
                ),
                (Some(site), None) => (site, CallerAction::AddImport, ImportChange::Add),
                (None, None) => continue,
            };
            imported.insert(key, change);
            plan.callers.insert(caller(file, node, site, action)?);
        }
        Ok(imported)
    }
}
