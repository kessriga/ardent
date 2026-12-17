//! Trait Move uses the resolved implementation set, including blocks with no written member.
mod callers;
mod signature;
use super::{Build, MAX_SITES, Model, Project, Site, coverage, module_level, owners::Owner};
use crate::{Bindings, Conflict, Dependency};
use ardent_rust_project::identifiers;
use hir::{
    AsAssocItem, AssocItem, GenericDef, HasSource, HasVisibility, Impl, Module, ModuleDef,
    ScopeDef, Semantics, Trait, Type, Visibility,
};
use ide_db::FileId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use syntax::{AstNode, Edition, SyntaxKind, SyntaxNode, algo, ast};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Implementation {
    pub block: Site,
    pub member: Option<Site>,
    pub owner: Owner,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Caller {
    pub usage: Site,
    pub site: Site,
    pub path: String,
    pub action: CallerAction,
    module_start: u32,
}

/// A replacement or removal carries the resolved name in the original import.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CallerAction {
    Qualifier,
    AddImport,
    ReplaceImport(Site),
    RemoveImport(Site),
}

impl Caller {
    /// The import whose last use disappears when the caller changes.
    pub fn original_import(&self) -> Option<&Site> {
        match &self.action {
            CallerAction::ReplaceImport(site) | CallerAction::RemoveImport(site) => Some(site),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ImportChange {
    Add,
    Replace,
}

type ImportScopes = HashMap<Module, ImportChange>;

#[derive(Default)]
struct TraitScope {
    files: BTreeSet<FileId>,
    aliases: HashMap<Trait, BTreeSet<String>>,
}

fn mentions(node: &SyntaxNode, scope: &coverage::Scope<'_>) -> bool {
    node.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .any(|t| {
            t.kind() == SyntaxKind::IDENT && scope.names.contains(t.text().trim_start_matches("r#"))
        })
}

type Pair = (Option<Implementation>, Implementation);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitMove {
    pub target: Owner,
    pub public: bool,
    /// Each destination has either an existing source block or a newly inherited default.
    pub pairs: Vec<Pair>,
    pub callers: BTreeSet<Caller>,
    /// Recheck these other names in both snapshots when an import changes.
    pub related_uses: BTreeSet<Site>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitEvidence {
    pub declaration: Owner,
    pub implementations: Vec<Implementation>,
    pub candidates: Vec<Result<TraitMove, Conflict>>,
    pub uses: BTreeSet<Site>,
    profiles: [Bindings; 2],
}

impl TraitEvidence {
    pub fn verify(
        &self,
        after: Self,
        plan: &TraitMove,
        removed_imports: impl IntoIterator<Item = Site>,
        translate: impl Fn(Site) -> Result<Site, Conflict>,
    ) -> Result<(), Conflict> {
        if translate(plan.target.self_type.clone())? != after.declaration.self_type
            || after.implementations.len() != plan.pairs.len()
        {
            return Err(Conflict::Resolution(
                "Changed Rust trait implementation set".into(),
            ));
        }
        for (old, new) in &plan.pairs {
            let block = translate(new.block.clone())?;
            let member = old
                .as_ref()
                .and_then(|i| i.member.clone())
                .map(&translate)
                .transpose()?;
            let Some(actual) = after
                .implementations
                .iter()
                .find(|i| i.block == block && i.member == member)
            else {
                return Err(Conflict::Resolution(format!(
                    "Trait member reached the wrong implementation in {}",
                    block.file
                )));
            };
            old.as_ref()
                .unwrap_or(new)
                .owner
                .clone()
                .verify(actual.owner.clone(), &translate)?;
        }
        self.declaration
            .clone()
            .verify(after.declaration, &translate)?;
        let removed = plan
            .callers
            .iter()
            .filter_map(Caller::original_import)
            .cloned()
            .chain(removed_imports)
            .collect();
        for (mut before, projected) in self.profiles.iter().cloned().zip(after.profiles) {
            before.dependencies = before
                .dependencies
                .into_iter()
                .map(|mut binding| {
                    if self.declaration.self_uses.contains(&binding.usage)
                        && binding.target == self.declaration.self_type
                    {
                        binding.target = plan.target.self_type.clone();
                    }
                    binding
                })
                .collect();
            before.verify(projected, &removed, &translate)?;
        }
        Ok(())
    }
}

struct Selection {
    owner: Trait,
    member: AssocItem,
    supertraits: Vec<Trait>,
    default: bool,
    header: Owner,
    item: SyntaxNode,
}

pub(crate) fn inspect(
    project: &Project,
    id: &Site,
    locations: &[Site],
    visibility: &[Site],
    related_uses: &BTreeSet<Site>,
) -> Result<TraitEvidence, String> {
    let model = Model {
        project,
        sema: Semantics::new(&project.db),
    };
    let (mut normal, _) = model.inspect_trait(id, locations, related_uses, Build::Normal)?;
    let (test, files) = model.inspect_trait(id, locations, related_uses, Build::Test)?;
    normal.merge_test(test, &files, &model)?;
    if !visibility.is_empty() {
        let mut impact = super::empty_evidence();
        for build in Build::ALL {
            model.impact(None, visibility, build, &mut impact)?;
        }
        impact.require_complete().map_err(|e| e.to_string())?;
        for (bindings, changes) in normal
            .profiles
            .iter_mut()
            .zip([impact.production, impact.tests])
        {
            bindings.affected.extend(changes.affected);
            bindings.globs.extend(changes.globs);
        }
    }
    Ok(normal)
}

impl TraitEvidence {
    fn merge_test(
        &mut self,
        current: Self,
        files: &BTreeSet<FileId>,
        model: &Model<'_>,
    ) -> Result<(), String> {
        // Cargo links both builds of a dependent to the ordinary library. Its test
        // library therefore sees only implementations from the defining crate.
        let local = |i: &Implementation| {
            files
                .iter()
                .any(|&f| model.project.path(f).is_ok_and(|p| p == i.block.file))
        };
        if self.declaration != current.declaration
            || !self
                .implementations
                .iter()
                .filter(|i| local(i))
                .eq(&current.implementations)
        {
            return Err("Rust trait implementations differ between builds".into());
        }
        self.uses.extend(current.uses);
        let [_, test] = current.profiles;
        self.profiles[1] = test;
        for (a, b) in self.candidates.iter_mut().zip(current.candidates) {
            match (a.as_mut(), b) {
                (Ok(x), Ok(y))
                    if x.target == y.target
                        && x.pairs.iter().filter(|(_, i)| local(i)).eq(&y.pairs) =>
                {
                    x.related_uses.extend(y.related_uses);
                    // One build can need a method import where the other only rewrites a path.
                    let mut imports = BTreeMap::<_, Caller>::new();
                    for caller in std::mem::take(&mut x.callers).into_iter().chain(y.callers) {
                        if caller.action == CallerAction::Qualifier {
                            x.callers.insert(caller);
                            continue;
                        }
                        let key = (
                            caller.site.file.clone(),
                            caller.module_start,
                            caller.path.clone(),
                        );
                        if matches!(caller.action, CallerAction::AddImport)
                            || imports.get(&key).is_none_or(|old| {
                                matches!(old.action, CallerAction::RemoveImport(_))
                            })
                        {
                            imports.insert(key, caller);
                        }
                    }
                    x.callers.extend(imports.into_values());
                }
                (_, Err(e)) => *a = Err(e),
                (Ok(_), _) => {
                    *a = Err(Conflict::Resolution(
                        "Inconsistent Rust trait pairing in tests".into(),
                    ))
                }
                _ => {}
            }
        }
        Ok(())
    }
}

impl Model<'_> {
    fn inspect_trait(
        &self,
        id: &Site,
        locations: &[Site],
        related_uses: &BTreeSet<Site>,
        build: Build,
    ) -> Result<(TraitEvidence, BTreeSet<FileId>), String> {
        let file = self.project.id(&id.file, build)?;
        let root = self.project.root(&self.sema, file)?;
        let selection = self.trait_selection(file, id)?;
        if locations.is_empty() {
            self.check_signature(&selection.item)?;
        }
        let implementations = self.implementations(&selection, selection.owner)?;
        let scope = self.trait_scope(selection.owner);
        let files = &scope.files;
        let mut uses = BTreeSet::new();
        let mut bindings = self.trait_bindings(file, &selection, &implementations, files)?;
        let refs =
            self.trait_references(files, &selection, related_uses, &mut bindings, &mut uses)?;
        let candidates = locations
            .iter()
            .map(|loc| -> Result<_, String> {
                let dest_file = self.project.id(&loc.file, build)?;
                let dest = self.destination_trait(dest_file, root, loc)?;
                self.trait_target(
                    &selection,
                    dest_file,
                    &dest,
                    &implementations,
                    &refs,
                    &scope,
                )
            })
            .map(|result| result.map_err(Conflict::Resolution))
            .collect::<Vec<_>>();
        let mut current = TraitEvidence {
            declaration: selection.header,
            implementations,
            candidates,
            uses,
            profiles: Default::default(),
        };
        current.profiles[build as usize] = bindings;
        Ok((current, scope.files))
    }

    fn trait_bindings(
        &self,
        file: FileId,
        selection: &Selection,
        implementations: &[Implementation],
        files: &BTreeSet<FileId>,
    ) -> Result<Bindings, String> {
        let mut bindings = Bindings::default();
        self.member_dependencies(
            file,
            &selection.item,
            &selection.header,
            &selection.supertraits,
            &mut bindings,
        )?;
        for imp in implementations {
            if let Some(site) = &imp.member {
                let f = self.project.id(&site.file, Build::of(file))?;
                let item = self
                    .name(f, site)?
                    .syntax()
                    .parent()
                    .ok_or("Missing Rust member")?;
                self.member_dependencies(f, &item, &imp.owner, &[], &mut bindings)?;
            }
        }
        for &file in files {
            self.trait_diagnostics(file, &mut bindings.diagnostics)?;
        }
        for profile in Build::ALL {
            let paths = files
                .iter()
                .copied()
                .filter(|f| Build::of(*f) == profile)
                .map(|file| self.project.path(file).map(str::to_owned))
                .collect::<Result<Vec<_>, _>>()?;
            let diagnostics = self.diagnostics(&paths, profile)?;
            bindings
                .diagnostics
                .used_imports
                .extend(diagnostics.used_imports);
            bindings.diagnostics.shadowed.extend(diagnostics.shadowed);
        }
        Ok(bindings)
    }

    fn destination_trait(
        &self,
        dest_file: FileId,
        root: FileId,
        loc: &Site,
    ) -> Result<ast::Trait, String> {
        if self.project.root(&self.sema, dest_file)? != root {
            return Err("Expected a trait in the same crate".into());
        }
        let tree = self.sema.parse_guess_edition(dest_file);
        tree.syntax()
            .descendants()
            .filter_map(ast::Trait::cast)
            .find(|t| {
                t.assoc_item_list()
                    .and_then(|l| l.r_curly_token())
                    .is_some_and(|tok| u32::from(tok.text_range().start()) == loc.start)
            })
            .ok_or_else(|| "Expected a trait destination".into())
    }
}

fn overlaps<'db>(model: &Model<'db>, owner: Trait, left: Impl, right: Impl) -> bool {
    let db = model.sema.db;
    // The two impls bind independent parameters. rust-analyzer treats these holes as fresh variables.
    let compatible = |a: Type<'db>, b: Type<'db>| {
        a.instantiate_with_errors()
            .could_unify_with(db, &b.instantiate_with_errors())
    };
    if !compatible(left.self_ty(db), right.self_ty(db)) {
        return false;
    }
    let Some((a, b)) = left.trait_ref(db).zip(right.trait_ref(db)) else {
        return true;
    };
    // TraitRef indexes every argument, including Self at zero and any lifetimes.
    (1..GenericDef::Trait(owner).params(db).len()).all(|i| {
        a.get_type_argument(i)
            .zip(b.get_type_argument(i))
            .is_none_or(|(x, y)| compatible(x, y))
    })
}

impl Model<'_> {
    fn trait_selection(&self, file: FileId, id: &Site) -> Result<Selection, String> {
        let name = self.name(file, id)?;
        let item = name.syntax().parent().ok_or("Missing Rust member")?;
        let syntax = item
            .parent()
            .and_then(ast::AssocItemList::cast)
            .and_then(|l| l.syntax().parent())
            .and_then(ast::Trait::cast)
            .filter(|t| module_level(t.syntax()))
            .ok_or("Select a trait declaration")?;
        let db = self.sema.db;
        let owner = self.sema.to_def(&syntax).ok_or("Unresolved Rust trait")?;
        let member = owner
            .items(db)
            .into_iter()
            .find(|m| self.member_site(*m).as_ref() == Ok(id))
            .ok_or("Unresolved Rust trait member")?;
        let default = match member {
            AssocItem::Function(f) => f.has_body(db),
            AssocItem::Const(c) => c.has_body(db),
            AssocItem::TypeAlias(t) => t.has_type(db),
        };
        Ok(Selection {
            owner,
            member,
            supertraits: self.used_supertraits(&item, owner),
            default,
            header: self.trait_header(file, &syntax, Some(&item))?,
            item,
        })
    }

    fn member_site(&self, item: AssocItem) -> Result<Site, String> {
        match item {
            AssocItem::Function(f) => self.declaration(f),
            AssocItem::Const(c) => self.declaration(c),
            AssocItem::TypeAlias(t) => self.declaration(t),
        }
    }

    fn implementations(
        &self,
        selected: &Selection,
        owner: Trait,
    ) -> Result<Vec<Implementation>, String> {
        let db = self.sema.db;
        let mut blocks = BTreeMap::new();
        let mut types = Vec::new();
        for imp in Impl::all_for_trait(db, owner) {
            let source = imp.source(db).ok_or("Missing Rust implementation source")?;
            let f = source
                .file_id
                .file_id()
                .ok_or("Generated Rust implementation")?
                .file_id(db);
            let path = self.project.path(f)?;
            let tree = self.sema.parse_guess_edition(f);
            let block = syntax::algo::find_node_at_range::<ast::Impl>(
                tree.syntax(),
                source.value.syntax().text_range(),
            )
            .ok_or("Missing Rust implementation")?;
            if !module_level(block.syntax()) || imp.is_negative(db) {
                return Err(format!("Unsupported trait implementation in {path}"));
            }
            self.project.root(&self.sema, f)?;
            let start = self.site(f, block.impl_token().ok_or("Missing impl")?.text_range())?;
            let (params, mut header) = self.header(f, &block)?;
            if !blocks.contains_key(&start) {
                if types.iter().any(|&old| overlaps(self, owner, imp, old)) {
                    return Err(format!("Overlapping Rust implementations in {path}"));
                }
                types.push(imp);
            }
            let mut member = None;
            for m in imp
                .items(db)
                .into_iter()
                .filter(|m| m.name(db) == selected.member.name(db))
            {
                if owner != selected.owner
                    || member.is_some()
                    || std::mem::discriminant(&m) != std::mem::discriminant(&selected.member)
                {
                    return Err(format!("Conflicting member in {path}"));
                }
                let site = self.member_site(m)?;
                let item = self
                    .name(f, &site)?
                    .syntax()
                    .parent()
                    .ok_or("Missing member")?;
                self.member_uses(f, &block, &item, &params, &mut header)?;
                member = Some(site);
            }
            if owner == selected.owner && member.is_none() && !selected.default {
                return Err(format!("Missing required trait member in {path}"));
            }
            let value = Implementation {
                block: start.clone(),
                owner: header,
                member,
            };
            if let Some(previous) = blocks.insert(start, value.clone())
                && previous != value
            {
                return Err(format!("Inconsistent implementation in {path}"));
            }
        }
        Ok(blocks.into_values().collect())
    }

    fn trait_scope(&self, owner: Trait) -> TraitScope {
        let db = self.sema.db;
        let mut scope = TraitScope::default();
        for krate in owner
            .module(db)
            .krate(db)
            .transitive_reverse_dependencies(db)
        {
            for module in krate.modules(db) {
                if let Some(file) = module.as_source_file_id(db) {
                    scope.files.insert(file.file_id(db));
                }
                // A disabled module can use a re-export from any active module.
                for (name, def) in module.scope(db, None) {
                    if let ScopeDef::ModuleDef(ModuleDef::Trait(tr)) = def
                        && name != tr.name(db)
                    {
                        scope
                            .aliases
                            .entry(tr)
                            .or_default()
                            .insert(name.as_str().to_owned());
                    }
                }
            }
        }
        scope
    }

    fn trait_references(
        &self,
        files: &BTreeSet<FileId>,
        selected: &Selection,
        related_uses: &BTreeSet<Site>,
        bindings: &mut Bindings,
        uses: &mut BTreeSet<Site>,
    ) -> Result<Vec<(FileId, SyntaxNode)>, String> {
        let db = self.sema.db;
        let name = selected.member.name(db).ok_or("Unnamed member")?;
        let label = name.display(db, Edition::Edition2024).to_string();
        let mut refs = Vec::new();
        for &file in files {
            let path = self.project.path(file)?;
            let tree = self.sema.parse_guess_edition(file);
            for node in coverage::active_nodes(tree.syntax(), Build::of(file)) {
                if let Some(obj) = ast::DynTraitType::cast(node.clone()) {
                    for tr in obj
                        .syntax()
                        .descendants()
                        .filter_map(ast::Path::cast)
                        .filter_map(|p| self.sema.resolve_trait(&p))
                    {
                        if (tr == selected.owner
                            || tr.all_supertraits(db).contains(&selected.owner))
                            && tr.dyn_compatibility(db).is_some()
                        {
                            return Err(super::at(
                                path,
                                &node,
                                format!("Incompatible trait object {obj}"),
                            ));
                        }
                    }
                }
                let Some(n) = ast::NameRef::cast(node.clone()) else {
                    continue;
                };
                if node.ancestors().any(|a| ast::Attr::can_cast(a.kind())) {
                    continue;
                }
                let selected_name = identifiers::same(n.text(), &label);
                if !selected_name
                    && (related_uses.is_empty()
                        || !related_uses.contains(&self.site(file, node.text_range())?))
                {
                    continue;
                }
                if let Some(call) = node.parent().and_then(ast::MethodCallExpr::cast)
                    && self.sema.resolve_method_call(&call).is_none()
                {
                    self.check_ambiguity(&call, &n, path)?;
                }
                let def = if selected_name {
                    self.reference(&node)
                        .map_err(|why| super::at(path, &node, why))?
                        .ok_or("Unresolved member")?
                } else {
                    let Ok(Some(def)) = self.reference(&node) else {
                        continue;
                    };
                    def
                };
                let Some(item) = def.as_assoc_item(db) else {
                    continue;
                };
                let usage = self.site(file, node.text_range())?;
                let target = self.member_site(item)?;
                self.access(def, self.module(&node)?, &node)?;
                bindings.affected.insert(Dependency {
                    usage: usage.clone(),
                    target,
                });
                if bindings.affected.len() > MAX_SITES {
                    return Err("Too many Rust trait uses".into());
                }
                if selected_name && item.container_or_implemented_trait(db) == Some(selected.owner)
                {
                    // Even a non-generic default can switch Self after method lookup.
                    if item == selected.member
                        && (selected.owner.type_or_const_param_count(db, false) > 0
                            || matches!(item, AssocItem::Function(f) if f.has_self_param(db)))
                    {
                        let args = self
                            .call_arguments(&n, selected.owner)
                            .map_err(|why| super::at(path, &node, why))?;
                        bindings
                            .trait_arguments
                            .insert((usage.clone(), Build::of(file), args));
                    }
                    bindings.callers.insert(usage.clone());
                    uses.insert(usage);
                    refs.push((file, node));
                }
            }
        }
        Ok(refs)
    }

    fn check_ambiguity(
        &self,
        call: &ast::MethodCallExpr,
        name: &ast::NameRef,
        path: &str,
    ) -> Result<(), String> {
        let db = self.sema.db;
        let node = name.syntax();
        let Some(scope) = self.sema.scope(node) else {
            return Ok(());
        };
        let Some(ty) = call
            .receiver()
            .and_then(|expr| self.sema.type_of_expr(&expr))
        else {
            return Ok(());
        };
        let mut traits = Vec::new();
        // A named probe returns no candidate on ambiguity. Enumerate the visible methods instead.
        ty.original
            .iterate_method_candidates(db, &scope, None, |f| {
                if identifiers::same(
                    name.text(),
                    &f.name(db).display(db, Edition::Edition2024).to_string(),
                ) && let Some(t) = f
                    .as_assoc_item(db)
                    .and_then(|a| a.container_or_implemented_trait(db))
                    && !traits.contains(&t)
                {
                    traits.push(t);
                }
                (traits.len() > 1).then_some(())
            });
        if traits.len() > 1 {
            return Err(super::at(path, node, format!("Ambiguous method {name}")));
        }
        Ok(())
    }

    fn trait_target(
        &self,
        selected: &Selection,
        dest_file: FileId,
        dest: &ast::Trait,
        sources: &[Implementation],
        refs: &[(FileId, SyntaxNode)],
        scope: &TraitScope,
    ) -> Result<TraitMove, String> {
        let db = self.sema.db;
        let owner = self
            .sema
            .to_def(dest)
            .ok_or("Unresolved destination trait")?;
        if owner == selected.owner
            || owner.is_auto(db)
            || !module_level(dest.syntax())
            || owner
                .items_with_supertraits(db)
                .iter()
                .any(|i| *i != selected.member && i.name(db) == selected.member.name(db))
        {
            return Err("Conflicting Rust trait destination".into());
        }
        let target = self.trait_header(dest_file, dest, None)?;
        if !selected.header.matches(&target) {
            return Err("Incompatible enclosing trait parameters".into());
        }
        target.check_member(&selected.item)?;
        for &dep in &selected.supertraits {
            if dep == owner && dep.type_or_const_param_count(db, false) == 0 {
                continue;
            }
            if !self.same_supertrait_arguments(selected.owner, owner, dep, &selected.item)? {
                return Err(super::at(
                    self.project.path(dest_file)?,
                    dest.syntax(),
                    format!(
                        "Move changes the supertrait binding for {}",
                        dep.name(db).display(db, Edition::Edition2024)
                    ),
                ));
            }
        }
        let mut plan = TraitMove {
            target,
            public: owner.visibility(db) == Visibility::Public
                || selected.owner.visibility(db) == Visibility::Public,
            pairs: self.pair_implementations(selected, owner, sources, Build::of(dest_file))?,
            callers: BTreeSet::new(),
            related_uses: BTreeSet::new(),
        };
        let mut imports = self.trait_callers(selected, owner, refs, &mut plan)?;
        if !imports.is_empty() {
            self.follow_globs(&scope.files, &mut imports)?;
        }
        plan.related_uses = self.trait_coverage(selected, owner, scope, &imports)?;
        Ok(plan)
    }

    fn pair_implementations(
        &self,
        selected: &Selection,
        owner: Trait,
        sources: &[Implementation],
        build: Build,
    ) -> Result<Vec<Pair>, String> {
        let mut remaining = sources.to_vec();
        let mut pairs = Vec::new();
        for target in self.implementations(selected, owner)? {
            let mut candidates = remaining
                .iter()
                .enumerate()
                .filter(|(_, s)| s.owner.matches(&target.owner));
            let index = candidates.next().map(|(i, _)| i);
            if candidates.next().is_some() {
                return Err("Ambiguous trait implementation".into());
            }
            if index.is_none() && !selected.default {
                return Err(format!(
                    "Missing required member for implementation in {}",
                    target.block.file
                ));
            }
            let source = index.map(|i| remaining.remove(i));
            if let Some(site) = source.as_ref().and_then(|s| s.member.as_ref()) {
                let file = self.project.id(&site.file, build)?;
                let item = self
                    .name(file, site)?
                    .syntax()
                    .parent()
                    .ok_or("Missing Rust member")?;
                target.owner.check_member(&item)?;
            }
            pairs.push((source, target));
        }
        if let Some(i) = remaining.first() {
            return Err(format!(
                "Missing destination implementation for {} at byte {}",
                i.block.file, i.block.start
            ));
        }
        Ok(pairs)
    }

    fn hidden_trait_call(
        &self,
        call: &ast::MacroCall,
        names: &coverage::Scope<'_>,
        change: Option<&ImportChange>,
        owner: Trait,
    ) -> bool {
        if mentions(call.syntax(), names) {
            return true;
        }
        // A generic receiver can get methods from its bounds without a lexical trait import.
        let affected = change.is_some()
            || call
                .syntax()
                .ancestors()
                .filter(|n| ast::Item::can_cast(n.kind()))
                .any(|node| {
                    node.children()
                        .any(|child| ast::GenericParamList::can_cast(child.kind()))
                })
            || self
                .sema
                .scope(call.syntax())
                .is_none_or(|scope| scope.can_use_trait_methods(owner));
        if let Some(expansion) = self.sema.expand_allowed_builtins(call) {
            return mentions(&expansion.value, names)
                || affected
                    && (expansion.err.is_some()
                        || expansion
                            .value
                            .descendants()
                            .any(|n| ast::MacroCall::can_cast(n.kind())));
        }
        // The worker has no sysroot. Plain assertion operands are visible at the call site.
        if change.is_some() && !call.path().is_some_and(|p| p.syntax().text() == "assert") {
            return true;
        }
        affected
            && call.token_tree().is_some_and(|tree| {
                tree.syntax()
                    .descendants_with_tokens()
                    .filter_map(|e| e.into_token())
                    .any(|token| {
                        token.kind() == SyntaxKind::BANG
                            && algo::previous_non_trivia_token(token.clone())
                                .is_some_and(|p| p.kind() == SyntaxKind::IDENT)
                            && algo::next_non_trivia_token(token).is_some_and(|t| {
                                matches!(
                                    t.kind(),
                                    SyntaxKind::L_PAREN | SyntaxKind::L_CURLY | SyntaxKind::L_BRACK
                                )
                            })
                    })
            })
    }

    fn external_impl(&self, file: FileId, block: &ast::Impl) -> Result<bool, String> {
        let Some(ast::Type::PathType(ty)) = block.trait_() else {
            return Ok(false);
        };
        let Some(path) = ty.path().filter(|p| p.qualifier().is_some()) else {
            return Ok(false);
        };
        let first = path.first_qualifier_or_self();
        if self.sema.resolve_path(&first).is_some() {
            return Ok(false);
        }
        let root = self.project.root(&self.sema, file)?;
        let target = &self.project.targets[self.project.path(root)?];
        Ok(coverage::external_crate(
            first.to_string().trim_start_matches("::"),
            target,
        ))
    }

    fn trait_coverage(
        &self,
        selected: &Selection,
        owner: Trait,
        project: &TraitScope,
        imports: &ImportScopes,
    ) -> Result<BTreeSet<Site>, String> {
        let db = self.sema.db;
        let member = selected.member.name(db).ok_or("Missing name")?;
        let mut scope = coverage::Scope {
            names: BTreeSet::from([member.as_str().to_owned()]),
            owners: BTreeSet::new(),
        };
        for tr in [owner, selected.owner] {
            scope.names.insert(tr.name(db).as_str().to_owned());
            if let Some(aliases) = project.aliases.get(&tr) {
                scope.names.extend(aliases.iter().cloned());
            }
        }
        let other_members = |t: Trait| {
            t.items_with_supertraits(db)
                .into_iter()
                .filter_map(|i| i.name(db))
                .filter(|n| n != &member)
                .map(|n| n.as_str().to_owned())
                .collect::<BTreeSet<_>>()
        };
        let gained = other_members(owner);
        let lost = other_members(selected.owner);
        let base = scope.clone();
        scope.names.extend(gained.iter().cloned());
        let mut replaced = scope.clone();
        replaced.names.extend(lost.iter().cloned());
        let mut related = BTreeSet::new();
        for &file in &project.files {
            let path = self.project.path(file)?;
            let tree = self.sema.parse_guess_edition(file);
            for node in coverage::active_nodes(tree.syntax(), Build::of(file)) {
                if !imports.is_empty()
                    && let Some(n) = ast::NameRef::cast(node.clone())
                    && node.parent().is_some_and(|p| {
                        ast::MethodCallExpr::can_cast(p.kind())
                            || ast::PathSegment::can_cast(p.kind())
                    })
                {
                    let name = identifiers::normalized(n.text()).collect::<String>();
                    let added = gained.contains(&name);
                    if (added || lost.contains(&name))
                        && let Some(change) =
                            imports.get(&self.module(&node)?.nearest_non_block_module(db))
                        && (added || *change == ImportChange::Replace)
                    {
                        related.insert(self.site(file, node.text_range())?);
                        if related.len() > MAX_SITES {
                            return Err("Too many Rust trait uses".into());
                        }
                    }
                }
                if coverage::is_source(&node) {
                    let change = imports.get(&self.module(&node)?.nearest_non_block_module(db));
                    let names = match change {
                        Some(ImportChange::Replace) => &replaced,
                        Some(ImportChange::Add) => &scope,
                        None => &base,
                    };
                    self.check_source(&node, coverage::Interest::Names(names, path))
                        .map_err(|why| super::at(path, &node, why))?;
                    if let Some(call) = ast::MacroCall::cast(node.clone())
                        && self.hidden_trait_call(&call, names, change, owner)
                    {
                        return Err(super::at(
                            path,
                            &node,
                            "Cannot verify trait use inside a macro".into(),
                        ));
                    }
                }
                if ast::MacroCall::can_cast(node.kind())
                    && (module_level(&node)
                        || node
                            .parent()
                            .is_some_and(|p| ast::AssocItemList::can_cast(p.kind())))
                {
                    return Err(super::at(
                        self.project.path(file)?,
                        &node,
                        "Cannot verify macro-generated Rust implementations".into(),
                    ));
                }
                if let Some(block) = ast::Impl::cast(node.clone())
                    && block.trait_().is_some()
                {
                    let t = self.sema.to_def(&block).and_then(|i| i.trait_(db));
                    if (t.is_none() && !self.external_impl(file, &block)?)
                        || ((t == Some(owner) || t == Some(selected.owner)) && !module_level(&node))
                    {
                        return Err(format!(
                            "Cannot verify Rust implementation in {}",
                            self.project.path(file)?
                        ));
                    }
                }
                if let Some(obj) = ast::DynTraitType::cast(node) {
                    for tr in obj
                        .syntax()
                        .descendants()
                        .filter_map(ast::Path::cast)
                        .filter_map(|p| self.sema.resolve_trait(&p))
                    {
                        if (tr == owner || tr.all_supertraits(db).contains(&owner))
                            && !matches!(selected.member, AssocItem::Function(_))
                        {
                            return Err(format!("Move would change trait object {obj}"));
                        }
                    }
                }
            }
        }
        Ok(related)
    }
}
