//! Compare enclosing declarations independently of whether the function has callers.
use super::{Build, MAX_SITES, Model, Project, Site, inherent, inherent_owner};
use crate::Conflict;
use ardent_rust_project::identifiers;
use hir::{GenericDef, GenericParam, Semantics, Trait};
use ide_db::{FileId, defs::Definition};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, mem};
use syntax::{
    AstNode, SyntaxKind, SyntaxNode, TextRange, TextSize, algo,
    ast::{self, HasGenericArgs, HasGenericParams, HasName, HasTypeBounds},
};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Parameter {
    pub declaration: Site,
    pub name: String,
    pub uses: Vec<Site>,
    is_const: bool,
}

impl Parameter {
    /// Compare a resolved use with its declaration using Rust identifier equality.
    pub fn matches_use(&self, spelling: &str) -> bool {
        identifiers::same(&self.name, spelling)
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Owner {
    pub self_type: Site,
    pub parameters: Vec<Parameter>,
    pub self_uses: Vec<Site>,
    pub repeated_bounds: Vec<Site>,
    contract: Contract,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
struct Contract {
    receiver: Vec<Part>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    trait_arguments: Vec<Part>,
    bounds: BTreeSet<(Vec<Part>, Vec<Part>)>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub(crate) enum Part {
    Declaration(Site),
    Parameter(usize),
    Token(String),
    Prelude(Site, String),
}

impl Part {
    pub(crate) fn translate<E>(
        parts: &mut [Self],
        map: &impl Fn(Site) -> Result<Site, E>,
    ) -> Result<(), E> {
        for part in parts {
            if let Self::Declaration(site) | Self::Prelude(site, _) = part {
                *site = map(site.clone())?;
            }
        }
        Ok(())
    }
}

impl Contract {
    fn translate<E>(&mut self, map: &impl Fn(Site) -> Result<Site, E>) -> Result<(), E> {
        Part::translate(&mut self.receiver, map)?;
        Part::translate(&mut self.trait_arguments, map)?;
        for (mut lhs, mut rhs) in mem::take(&mut self.bounds) {
            Part::translate(&mut lhs, map)?;
            Part::translate(&mut rhs, map)?;
            self.bounds.insert((lhs, rhs));
        }
        Ok(())
    }
}

impl Owner {
    pub(super) fn check_member(&self, item: &SyntaxNode) -> Result<(), String> {
        if FunctionNames::collect(item)?.conflicts(self) {
            return Err(format!(
                "Rust member would shadow an enclosing parameter in {}",
                self.self_type.file
            ));
        }
        Ok(())
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        self.contract == other.contract
    }

    pub(crate) fn verify(
        mut self,
        after: Self,
        translate: &impl Fn(Site) -> Result<Site, Conflict>,
    ) -> Result<(), Conflict> {
        self.contract.translate(translate)?;
        for site in self
            .parameters
            .iter_mut()
            .flat_map(|p| &mut p.uses)
            .chain(&mut self.self_uses)
            .chain(&mut self.repeated_bounds)
        {
            *site = translate(site.clone())?;
        }
        if self.contract != after.contract
            || self.self_uses != after.self_uses
            || self.repeated_bounds != after.repeated_bounds
            || !self
                .parameters
                .iter()
                .map(|p| &p.uses)
                .eq(after.parameters.iter().map(|p| &p.uses))
        {
            return Err(Conflict::Resolution(
                "Move changes Rust implementation bindings".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Candidates {
    pub source: Owner,
    pub destinations: Vec<Option<Owner>>,
}

#[derive(Default)]
struct FunctionNames {
    generics: BTreeSet<String>,
    patterns: BTreeSet<String>,
}

impl FunctionNames {
    fn collect(item: &SyntaxNode) -> Result<Self, String> {
        let mut names = Self::default();
        for node in item.descendants() {
            if !ast::GenericParam::can_cast(node.kind()) && !ast::IdentPat::can_cast(node.kind()) {
                continue;
            }
            // Nested items introduce independent generic and pattern scopes.
            if node
                .ancestors()
                .find(|n| ast::Item::can_cast(n.kind()))
                .as_ref()
                != Some(item)
            {
                continue;
            }
            if let Some(param) = ast::GenericParam::cast(node.clone()) {
                let name = parameter_name(&param)?.text().to_string();
                names
                    .generics
                    .insert(identifiers::normalized(&name).collect());
            } else if let Some(name) = ast::IdentPat::cast(node).and_then(|pat| pat.name()) {
                names
                    .patterns
                    .insert(identifiers::normalized(name.text()).collect());
            }
        }
        Ok(names)
    }

    fn conflicts(&self, owner: &Owner) -> bool {
        owner.parameters.iter().any(|declaration| {
            let name = identifiers::normalized(&declaration.name).collect::<String>();
            self.generics.contains(&name) || declaration.is_const && self.patterns.contains(&name)
        })
    }
}

pub(crate) fn candidates(
    project: &Project,
    identifier: &Site,
    locations: &[Site],
) -> Result<Option<Candidates>, String> {
    let model = Model {
        project,
        sema: Semantics::new(&project.db),
    };
    let inspect = |build| -> Result<Option<Candidates>, String> {
        let file = project.id(&identifier.file, build)?;
        let (root, item, _) = model.selected(file, identifier)?;
        let Some(source) = model.owner(file, &item)? else {
            return Ok(None);
        };
        let names = FunctionNames::collect(&item)?;
        let destinations = locations
            .iter()
            .map(|location| {
                let target = model.destination(build, root, location)?;
                (source.self_type != target.self_type
                    && source.contract == target.contract
                    && !names.conflicts(&target))
                .then_some(target)
            })
            .collect();
        Ok(Some(Candidates {
            source,
            destinations,
        }))
    };
    let (mut normal, test) = match (inspect(Build::Normal)?, inspect(Build::Test)?) {
        (None, None) => return Ok(None),
        (Some(a), Some(b)) if a.source == b.source => (a, b),
        _ => return Err("Rust implementation differs in tests".into()),
    };
    for (a, b) in normal.destinations.iter_mut().zip(test.destinations) {
        if *a != b {
            *a = None;
        }
    }
    Ok(Some(normal))
}

fn parameter_name(p: &ast::GenericParam) -> Result<SyntaxNode, String> {
    match p {
        ast::GenericParam::LifetimeParam(p) => p.lifetime().map(|n| n.syntax().clone()),
        ast::GenericParam::TypeParam(p) => p.name().map(|n| n.syntax().clone()),
        ast::GenericParam::ConstParam(p) => p.name().map(|n| n.syntax().clone()),
    }
    .ok_or_else(|| "Missing generic parameter name".into())
}

impl Model<'_> {
    fn destination(&self, build: Build, root: FileId, location: &Site) -> Option<Owner> {
        let file = self.project.id(&location.file, build).ok()?;
        if self.project.root(&self.sema, file).ok()? != root {
            return None;
        }
        let tree = self.sema.parse_guess_edition(file);
        if location.start >= u32::from(tree.syntax().text_range().end()) {
            return None;
        }
        let block = tree
            .syntax()
            .token_at_offset(TextSize::from(location.start))
            .right_biased()?
            .parent_ancestors()
            .find_map(ast::Impl::cast)?;
        if block
            .assoc_item_list()?
            .r_curly_token()?
            .text_range()
            .start()
            != TextSize::from(location.start)
        {
            return None;
        }
        inherent(&block)
            .then(|| self.header(file, &block).ok().map(|(_, owner)| owner))
            .flatten()
    }

    pub(super) fn owner(&self, file: FileId, item: &SyntaxNode) -> Result<Option<Owner>, String> {
        let Some(block) = inherent_owner(item) else {
            return Ok(None);
        };
        let (order, mut owner) = self.header(file, &block)?;
        self.member_uses(file, &block, item, &order, &mut owner)?;
        Ok(Some(owner))
    }

    pub(super) fn member_uses(
        &self,
        file: FileId,
        block: &ast::Impl,
        item: &SyntaxNode,
        order: &[GenericParam],
        owner: &mut Owner,
    ) -> Result<(), String> {
        if let Some(function) = ast::Fn::cast(item.clone()) {
            owner.repeated_bounds =
                self.repeated_bounds(file, &function, order, &owner.contract)?;
        }
        let origin = self
            .sema
            .to_def(block)
            .ok_or("Missing Rust implementation")?;
        self.record_uses(file, item, order, owner, GenericDef::Impl(origin))
    }

    fn record_uses(
        &self,
        file: FileId,
        item: &SyntaxNode,
        order: &[GenericParam],
        owner: &mut Owner,
        origin: GenericDef,
    ) -> Result<(), String> {
        for node in item.descendants() {
            if let Some(name) = ast::NameRef::cast(node.clone())
                && name.text() == "Self"
            {
                let parent = match self.reference(&node)? {
                    Some(Definition::SelfType(def)) => GenericDef::Impl(def),
                    Some(Definition::GenericParam(p)) => p.parent(),
                    _ => return Err("Cannot verify Rust Self binding".into()),
                };
                if parent == origin {
                    owner.self_uses.push(self.site(file, node.text_range())?);
                }
            } else if let Some(param) = self.parameter(&node)
                && let Some(i) = order.iter().position(|p| *p == param)
            {
                owner.parameters[i]
                    .uses
                    .push(self.site(file, node.text_range())?);
            }
        }
        if owner.parameters.iter().map(|p| p.uses.len()).sum::<usize>()
            + owner.self_uses.len()
            + owner.repeated_bounds.len()
            > MAX_SITES
        {
            return Err("Excessive Rust parameter uses".into());
        }
        Ok(())
    }

    // A repeated bare prelude bound has the same lookup scope as the verified impl predicate.
    fn repeated_bounds(
        &self,
        file: FileId,
        function: &ast::Fn,
        order: &[GenericParam],
        contract: &Contract,
    ) -> Result<Vec<Site>, String> {
        let mut sites = Vec::new();
        for pred in function
            .where_clause()
            .into_iter()
            .flat_map(|c| c.predicates())
        {
            let Some(ty) = pred.ty() else { continue };
            if pred.for_binder().is_some() {
                continue;
            }
            let Ok(key) = self.parts(ty.syntax(), &mut order.to_vec()) else {
                continue;
            };
            for bound in pred.type_bound_list().into_iter().flat_map(|l| l.bounds()) {
                let range = bound.syntax().text_range();
                if let Ok(parts) = self.bound(file, bound, &mut order.to_vec())
                    && matches!(parts.as_slice(), [Part::Prelude(_, _)])
                    && contract.bounds.contains(&(key.clone(), parts))
                {
                    sites.push(self.site(file, range)?);
                }
            }
        }
        Ok(sites)
    }

    fn parameter(&self, node: &SyntaxNode) -> Option<GenericParam> {
        if let Some(lifetime) = ast::Lifetime::cast(node.clone()) {
            return self.lifetime_parameter(&lifetime);
        }
        match self.reference(node).ok()?? {
            Definition::GenericParam(p) => Some(p),
            _ => None,
        }
    }

    fn lifetime_parameter(&self, lifetime: &ast::Lifetime) -> Option<GenericParam> {
        let node = lifetime.syntax();
        if matches!(
            node.parent()?.kind(),
            SyntaxKind::LABEL
                | SyntaxKind::BREAK_EXPR
                | SyntaxKind::CONTINUE_EXPR
                | SyntaxKind::LIFETIME_PARAM
        ) {
            return None;
        }
        // rust-analyzer's lifetime lookup compares source text, so it misses equivalent raw spellings.
        let name = lifetime.text();
        let declaration = node.ancestors().find_map(|scope| {
            let params = ast::AnyHasGenericParams::cast(scope)?.generic_param_list()?;
            params.lifetime_params().find(|p| {
                p.lifetime()
                    .is_some_and(|lt| identifiers::same(lt.text(), name))
            })
        })?;
        self.sema.to_def(&declaration).map(Into::into)
    }

    fn declaration_parts(
        &self,
        p: ast::GenericParam,
        order: &mut Vec<GenericParam>,
    ) -> Result<(GenericParam, Option<ast::TypeBoundList>, Vec<Part>), String> {
        let missing = "Unresolved Rust generic parameter";
        Ok(match p {
            ast::GenericParam::TypeParam(p) => (
                self.sema.to_def(&p).ok_or(missing)?.into(),
                p.type_bound_list(),
                vec![Part::Token("type".into())],
            ),
            ast::GenericParam::LifetimeParam(p) => (
                self.sema.to_def(&p).ok_or(missing)?.into(),
                p.type_bound_list(),
                vec![Part::Token("lifetime".into())],
            ),
            ast::GenericParam::ConstParam(p) => (
                self.sema.to_def(&p).ok_or(missing)?.into(),
                None,
                self.parts(p.ty().ok_or(missing)?.syntax(), order)?,
            ),
        })
    }

    pub(super) fn header(
        &self,
        file: FileId,
        block: &ast::Impl,
    ) -> Result<(Vec<GenericParam>, Owner), String> {
        let missing = "Cannot resolve implementation";
        let ty = self
            .sema
            .to_def(block)
            .ok_or(missing)?
            .self_ty(self.sema.db);
        if (inherent(block) && ty.as_adt().is_none()) || ty.contains_unknown() {
            return Err(missing.into());
        }
        let mut order = Vec::new();
        let applied = block.self_ty().ok_or(missing)?;
        let mut contract = Contract {
            receiver: self.parts(applied.syntax(), &mut order)?,
            ..Default::default()
        };
        if let Some(trait_ty) = block.trait_() {
            let path = ast::PathType::cast(trait_ty.syntax().clone())
                .and_then(|p| p.path())
                .ok_or(missing)?;
            if let Some(args) = path.segment().and_then(|s| s.generic_arg_list()) {
                contract.trait_arguments = self.parts(args.syntax(), &mut order)?;
            }
        }
        self.enclosing(file, block, applied.syntax().text_range(), contract, order)
    }

    pub(super) fn trait_header(
        &self,
        file: FileId,
        block: &ast::Trait,
        item: Option<&SyntaxNode>,
    ) -> Result<Owner, String> {
        let params = block
            .generic_param_list()
            .into_iter()
            .flat_map(|l| l.generic_params());
        let mut order = Vec::new();
        for p in params {
            let (def, _, _) = self.declaration_parts(p, &mut Vec::new())?;
            order.push(def);
        }
        let name = block.name().ok_or("Missing Rust trait name")?;
        let (order, mut owner) = self.enclosing(
            file,
            block,
            name.syntax().text_range(),
            Contract::default(),
            order,
        )?;
        if let Some(item) = item {
            let origin = self.sema.to_def(block).ok_or("Missing Rust trait")?;
            self.record_uses(file, item, &order, &mut owner, GenericDef::Trait(origin))?;
        }
        Ok(owner)
    }

    fn enclosing(
        &self,
        file: FileId,
        block: &impl HasGenericParams,
        site: TextRange,
        mut contract: Contract,
        mut order: Vec<GenericParam>,
    ) -> Result<(Vec<GenericParam>, Owner), String> {
        let missing = "Cannot resolve enclosing Rust parameters";
        let bounds = &mut contract.bounds;
        let mut parameters = vec![None; order.len()];
        for p in block
            .generic_param_list()
            .into_iter()
            .flat_map(|l| l.generic_params())
        {
            let name = parameter_name(&p)?;
            let default = match &p {
                ast::GenericParam::TypeParam(p) => p.default_type().map(|v| v.syntax().clone()),
                ast::GenericParam::ConstParam(p) => p.default_val().map(|v| v.syntax().clone()),
                _ => None,
            };
            let (def, list, mut kind) = self.declaration_parts(p, &mut order)?;
            if let Some(default) = default {
                kind.push(Part::Token("=".into()));
                kind.extend(self.parts(&default, &mut order)?);
            }
            let index = order
                .iter()
                .position(|d| *d == def)
                .ok_or("Ambiguous generic parameter")?;
            let entry = parameters.get_mut(index).ok_or(missing)?;
            *entry = Some(Parameter {
                declaration: self.site(file, name.text_range())?,
                name: name.text().to_string(),
                uses: vec![],
                is_const: matches!(def, GenericParam::ConstParam(_)),
            });
            let key = vec![Part::Parameter(index)];
            bounds.insert((key.clone(), kind));
            for bound in list.into_iter().flat_map(|list| list.bounds()) {
                bounds.insert((key.clone(), self.bound(file, bound, &mut order)?));
            }
        }
        for pred in block
            .where_clause()
            .into_iter()
            .flat_map(|c| c.predicates())
        {
            if pred.for_binder().is_some() {
                return Err(missing.into());
            }
            let lhs = pred
                .ty()
                .map(|n| n.syntax().clone())
                .or_else(|| pred.lifetime().map(|n| n.syntax().clone()))
                .ok_or(missing)?;
            let key = self.parts(&lhs, &mut order)?;
            for bound in pred.type_bound_list().ok_or(missing)?.bounds() {
                bounds.insert((key.clone(), self.bound(file, bound, &mut order)?));
            }
        }
        if parameters.len() != order.len() {
            return Err(missing.into());
        }
        Ok((
            order,
            Owner {
                self_type: self.site(file, site)?,
                parameters: parameters
                    .into_iter()
                    .collect::<Option<_>>()
                    .ok_or(missing)?,
                self_uses: vec![],
                repeated_bounds: vec![],
                contract,
            },
        ))
    }

    fn bound(
        &self,
        file: FileId,
        bound: ast::TypeBound,
        order: &mut Vec<GenericParam>,
    ) -> Result<Vec<Part>, String> {
        let parts = self.parts(bound.syntax(), order);
        if parts.is_ok() {
            return parts;
        }
        // The worker has no sysroot. A bare prelude trait has the same lookup scope only in the same module.
        let name = bound.syntax().text().to_string();
        if !prelude_bound(&name) {
            return parts;
        }
        let scope = bound
            .syntax()
            .ancestors()
            .find_map(ast::Module::cast)
            .and_then(|m| m.name())
            .map_or_else(|| TextRange::empty(0.into()), |m| m.syntax().text_range());
        Ok(vec![Part::Prelude(self.site(file, scope)?, name)])
    }

    // A method can keep the same declaration while selecting a different impl of Base<T>.
    // Compare the resolved paths, including const arguments that inference omits.
    pub(super) fn same_supertrait_arguments(
        &self,
        source: Trait,
        target: Trait,
        dependency: Trait,
        member: &SyntaxNode,
    ) -> Result<bool, String> {
        let db = self.sema.db;
        let applied = |owner: Trait| -> Result<_, String> {
            let mut paths = BTreeSet::new();
            // The member's own where clause travels with it.
            let mut declarations = vec![(source, member.clone())];
            for parent in owner.all_supertraits(db) {
                let item = self
                    .sema
                    .source(parent)
                    .ok_or("Missing Rust supertrait")?
                    .value;
                declarations.push((parent, item.syntax().clone()));
            }
            for (parent, node) in declarations {
                let mut params = GenericDef::Trait(parent).params(db);
                for bound in self_bounds(&node) {
                    let Some(ast::Type::PathType(ty)) = bound.ty() else {
                        continue;
                    };
                    let Some(tr) = ty.path().and_then(|p| self.sema.resolve_trait(&p)) else {
                        continue;
                    };
                    if tr == dependency
                        || (tr.type_or_const_param_count(db, false) > 0
                            && tr.all_supertraits(db).contains(&dependency))
                    {
                        paths.insert(self.parts(bound.syntax(), &mut params)?);
                    }
                }
            }
            Ok(paths)
        };
        let before = applied(source)?;
        Ok(!before.is_empty() && before == applied(target)?)
    }

    // Number parameters by first occurrence in the applied type, independently of declaration order.
    fn parts(&self, node: &SyntaxNode, order: &mut Vec<GenericParam>) -> Result<Vec<Part>, String> {
        let mut result = Vec::new();
        for token in node
            .descendants_with_tokens()
            .filter_map(|t| t.into_token())
            .filter(|t| !t.kind().is_trivia())
        {
            let parent = token.parent().ok_or("Missing Rust header token")?;
            if token.text() == ","
                && ast::GenericArgList::can_cast(parent.kind())
                && algo::next_non_trivia_token(token.clone()).is_some_and(|next| next.text() == ">")
            {
                continue;
            }
            let part = if let Some(param) = self.parameter(&parent) {
                let index = order.iter().position(|p| *p == param).unwrap_or_else(|| {
                    order.push(param);
                    order.len() - 1
                });
                Part::Parameter(index)
            } else if ast::NameRef::can_cast(parent.kind()) {
                match self.reference(&parent)? {
                    Some(Definition::Adt(d)) => Part::Declaration(self.declaration(d)?),
                    Some(Definition::Trait(d)) => Part::Declaration(self.declaration(d)?),
                    Some(Definition::Const(d)) => Part::Declaration(self.declaration(d)?),
                    Some(Definition::TypeAlias(d)) => Part::Declaration(self.declaration(d)?),
                    Some(Definition::Module(_) | Definition::Crate(_)) => continue,
                    Some(Definition::BuiltinType(_) | Definition::SelfType(_)) => {
                        Part::Token(token.text().into())
                    }
                    _ => return Err("Unverified Rust implementation header".into()),
                }
            } else if token.text() == "::" {
                continue;
            } else {
                Part::Token(token.text().into())
            };
            result.push(part);
        }
        Ok(result)
    }
}

fn self_bounds(node: &SyntaxNode) -> impl Iterator<Item = ast::TypeBound> {
    let predicates = node
        .children()
        .filter_map(ast::WhereClause::cast)
        .flat_map(|clause| clause.predicates())
        .filter(|p| p.ty().is_some_and(|ty| ty.syntax().text() == "Self"))
        .filter_map(|p| p.type_bound_list());
    ast::Trait::cast(node.clone())
        .and_then(|t| t.type_bound_list())
        .into_iter()
        .chain(predicates)
        .flat_map(|list| list.bounds())
}

pub(super) fn prelude_bound(name: &str) -> bool {
    matches!(
        name,
        "Clone"
            | "Copy"
            | "Default"
            | "Sized"
            | "Send"
            | "Sync"
            | "Eq"
            | "Ord"
            | "PartialEq"
            | "PartialOrd"
    )
}
