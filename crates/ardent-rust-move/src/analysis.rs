use crate::{
    Access, Coverage, Dependency, Evidence, Site,
    project::{Build, Project},
};
use ardent_rust_project::TargetKind;
use hir::{Adt, AsAssocItem, HasSource, HasVisibility, Module, Semantics, Variant};
use ide_db::{
    FileId, RootDatabase,
    defs::{Definition, NameClass, NameRefClass},
};
use std::collections::BTreeSet;
use syntax::{AstNode, Edition, SyntaxNode, TextRange, ast};

mod consumers;
mod coverage;
mod diagnostics;
mod impact;
pub(crate) mod owners;
pub(crate) mod traits;
mod types;
use types::TypeCheck;

const MAX_SITES: usize = 16384;

fn module_level(item: &SyntaxNode) -> bool {
    item.parent()
        .is_some_and(|p| ast::SourceFile::can_cast(p.kind()) || ast::ItemList::can_cast(p.kind()))
}

fn inherent(block: &ast::Impl) -> bool {
    block.trait_().is_none() && module_level(block.syntax())
}

fn inherent_owner(item: &SyntaxNode) -> Option<ast::Impl> {
    if !ast::Fn::can_cast(item.kind()) {
        return None;
    }
    let list = ast::AssocItemList::cast(item.parent()?)?;
    ast::Impl::cast(list.syntax().parent()?).filter(inherent)
}

fn at(path: &str, node: &SyntaxNode, why: String) -> String {
    format!(
        "{why} in {path} at byte {}",
        u32::from(node.text_range().start())
    )
}

fn empty_evidence() -> Evidence {
    Evidence {
        owner: None,
        coverage: Coverage::Complete,
        root: String::new(),
        access: Access::default(),
        production: Default::default(),
        tests: Default::default(),
    }
}

pub(super) fn collect(
    project: &Project,
    identifier: Site,
    previous: Option<&Access>,
    visibility: Vec<Site>,
    changed: &[String],
) -> Result<Evidence, String> {
    let model = Model {
        project,
        sema: Semantics::new(&project.db),
    };
    let mut evidence = empty_evidence();
    let changed = if changed.is_empty() {
        std::slice::from_ref(&identifier.file)
    } else {
        changed
    };
    for build in Build::ALL {
        let file = project.id(&identifier.file, build)?;
        let (root, item, def) = model.selected(file, &identifier)?;
        let owner = model.owner(file, &item)?;
        let repeated = owner
            .as_ref()
            .map_or(&[][..], |o| o.repeated_bounds.as_slice());
        let dependencies = model.dependencies(file, &item, repeated)?;
        let access = match def {
            Definition::Adt(adt) => model.type_access(adt, previous)?,
            _ => Access::default(),
        };
        let path = project.path(root)?;
        if build == Build::Normal {
            evidence.root = path.into();
            evidence.access = access;
            evidence.owner = owner;
        } else if evidence.root != path || evidence.access != access || evidence.owner != owner {
            return Err("Rust declaration has different ownership or visibility in tests".into());
        }
        let bindings = evidence.bindings(build);
        bindings.diagnostics = model.diagnostics(changed, build)?;
        bindings.dependencies = dependencies;
        model.impact(Some((def, &identifier)), &visibility, build, &mut evidence)?;
    }
    Ok(evidence)
}

struct Model<'db> {
    project: &'db Project,
    sema: Semantics<'db, RootDatabase>,
}

impl<'db> Model<'db> {
    fn selected(
        &self,
        file: FileId,
        identifier: &Site,
    ) -> Result<(FileId, SyntaxNode, Definition<'db>), String> {
        let project = self.project;
        let root = project.root(&self.sema, file)?;
        let name = self.name(file, identifier)?;
        let item = name.syntax().parent().ok_or("Missing Rust declaration")?;
        if !module_level(&item) && inherent_owner(&item).is_none() {
            return Err(
                "Rust Move requires a module-level declaration or inherent function".into(),
            );
        }
        let def = NameClass::classify(&self.sema, &name)
            .and_then(NameClass::defined)
            .ok_or("Unresolved Rust Move declaration")?;
        if !matches!(
            def,
            Definition::Function(_)
                | Definition::Adt(Adt::Struct(_) | Adt::Enum(_))
                | Definition::Const(_)
                | Definition::Static(_)
                | Definition::TypeAlias(_)
        ) {
            return Err("Unsupported Rust Move declaration".into());
        }
        if let Definition::Function(function) = def
            && project.targets[project.path(root)?].kind == TargetKind::Binary
            && (function.exported_main(&project.db)
                || module_level(&item) && function.is_main(&project.db))
        {
            return Err("Cannot move the binary entry point".into());
        }
        Ok((root, item, def))
    }

    fn name(&self, file: FileId, identifier: &Site) -> Result<ast::Name, String> {
        self.sema
            .parse_guess_edition(file)
            .syntax()
            .descendants()
            .filter_map(ast::Name::cast)
            .find(|n| {
                let r = n.syntax().text_range();
                u32::from(r.start()) == identifier.start && u32::from(r.end()) == identifier.end
            })
            .ok_or_else(|| "Rust Move could not locate the declaration".into())
    }

    fn site(&self, file: FileId, range: TextRange) -> Result<Site, String> {
        Ok(Site {
            file: self.project.path(file)?.into(),
            start: range.start().into(),
            end: range.end().into(),
        })
    }

    fn declaration<T: HasSource>(&self, def: T) -> Result<Site, String> {
        let source = def
            .source(self.sema.db)
            .ok_or("Missing Rust dependency source")?;
        let file = source
            .file_id
            .file_id()
            .ok_or("Cannot verify a generated declaration")?;
        let name = source
            .value
            .syntax()
            .children()
            .find_map(ast::Name::cast)
            .ok_or("Unnamed Rust dependency")?;
        self.site(file.file_id(self.sema.db), name.syntax().text_range())
    }

    fn module(&self, node: &SyntaxNode) -> Result<Module, String> {
        self.sema
            .scope(node)
            .map(|s| s.module())
            .ok_or("Cannot establish Rust module".into())
    }

    fn callers(&self, def: Definition<'db>) -> Result<Vec<(Build, Site)>, String> {
        let mut sites = Vec::new();
        for (file, refs) in def.usages(&self.sema).all() {
            let id = file.file_id(self.sema.db);
            for reference in refs {
                let site = self.site(id, reference.range)?;
                let node = reference
                    .name
                    .syntax()
                    .into_node()
                    .ok_or("Unsupported Rust use")?;
                if coverage::inactive(&node, Build::of(id)) {
                    continue;
                }
                let module = self.module(&node)?;
                self.access(def, module, &node)?;
                sites.push((Build::of(id), site));
                if sites.len() > MAX_SITES {
                    return Err("Ambiguous or excessive Rust Move references".into());
                }
            }
        }
        Ok(sites)
    }

    fn record(&self, record: ast::RecordExpr) -> Result<(), String> {
        let scope = self.module(record.syntax())?;
        let variant = self
            .sema
            .resolve_variant(record)
            .ok_or("Unresolved struct construction")?;
        if let Variant::Struct(s) = variant {
            for field in s.fields(self.sema.db) {
                if !field.is_visible_from(self.sema.db, scope) {
                    let name = field.name(self.sema.db);
                    return Err(format!(
                        "Cannot verify struct update access to field {}",
                        name.display(self.sema.db, Edition::Edition2024)
                    ));
                }
            }
        }
        Ok(())
    }

    fn access(
        &self,
        def: Definition<'db>,
        scope: Module,
        node: &SyntaxNode,
    ) -> Result<Option<Site>, String> {
        let db = self.sema.db;
        let target = match def {
            Definition::Function(it) => self.item(it, scope, node)?,
            Definition::SelfType(owner) => {
                if let Some(adt) = owner.self_ty(db).as_adt() {
                    self.check_constructor(adt, scope, node)?;
                }
                return Ok(None);
            }
            Definition::Adt(it) => {
                self.check_constructor(it, scope, node)?;
                self.visible(it, scope, node)?
            }
            Definition::TypeAlias(it) => self.item(it, scope, node)?,
            Definition::EnumVariant(it) => self.visible(it, scope, node)?,
            Definition::Trait(it) => self.visible(it, scope, node)?,
            Definition::Const(it) => self.item(it, scope, node)?,
            Definition::Static(it) => self.visible(it, scope, node)?,
            Definition::Field(it) => self.visible(it, scope, node)?,
            Definition::Module(_)
            | Definition::Crate(_)
            | Definition::Local(_)
            | Definition::GenericParam(_)
            | Definition::BuiltinType(_) => return Ok(None),
            _ => return Err(format!("Cannot verify Rust dependency {node}")),
        };
        Ok(Some(target))
    }

    fn check_constructor(&self, it: Adt, scope: Module, node: &SyntaxNode) -> Result<(), String> {
        let db = self.sema.db;
        if let Adt::Struct(s) = it
            && let Some(path) = node.ancestors().find_map(ast::Path::cast)
            && path.parent_path().is_none()
            && path
                .syntax()
                .parent()
                .is_some_and(|p| ast::PathExpr::can_cast(p.kind()))
            && s.fields(db).iter().any(|f| !f.is_visible_from(db, scope))
        {
            return Err(format!("Cannot access tuple constructor {node}"));
        }
        Ok(())
    }

    fn item<T: AsAssocItem + HasSource + HasVisibility + Copy>(
        &self,
        def: T,
        scope: Module,
        node: &SyntaxNode,
    ) -> Result<Site, String> {
        let db = self.sema.db;
        // A trait controls access, but the implementation identifies the call target.
        if let Some(owner) = def
            .as_assoc_item(db)
            .and_then(|item| item.container_or_implemented_trait(db))
        {
            self.visible(owner, scope, node)?;
            return self.declaration(def);
        }
        self.visible(def, scope, node)
    }

    fn visible<T: HasSource + HasVisibility>(
        &self,
        def: T,
        scope: Module,
        node: &SyntaxNode,
    ) -> Result<Site, String> {
        if !def.is_visible_from(self.sema.db, scope) {
            return Err(format!("Inaccessible Rust dependency {node}"));
        }
        self.declaration(def)
    }

    fn dependencies(
        &self,
        file: FileId,
        item: &SyntaxNode,
        repeated: &[Site],
    ) -> Result<BTreeSet<Dependency>, String> {
        let mut sites = BTreeSet::new();
        let path = self.project.path(file)?;
        let mut expressions = Vec::new();
        let nodes = item.descendants().filter(|n| {
            !n.ancestors().any(|a| {
                ast::Attr::can_cast(a.kind())
                    || ast::Visibility::can_cast(a.kind())
                    || ast::Use::can_cast(a.kind())
            })
        });
        for node in nodes {
            if let Some(record) = ast::RecordExpr::cast(node.clone()) {
                self.record(record)?;
            }
            if let Some(expr) = ast::Expr::cast(node.clone()) {
                expressions.push(expr);
            }
            if ast::NameRef::can_cast(node.kind())
                && !repeated.is_empty()
                && repeated
                    .binary_search(&self.site(file, node.text_range())?)
                    .is_ok()
            {
                continue;
            }
            let Some(def) = self.reference(&node)? else {
                continue;
            };
            let scope = self.module(&node)?;
            if let Some(target) = self.access(def, scope, &node)? {
                self.check_dependency_type(def, scope)
                    .map_err(|why| at(path, &node, why))?;
                sites.insert(Dependency {
                    usage: self.site(file, node.text_range())?,
                    target,
                });
                if sites.len() > MAX_SITES {
                    return Err("Excessive Rust Move dependencies".into());
                }
            }
        }
        for expr in expressions {
            self.check_inferred_type(&expr, TypeCheck::Dependency)
                .map_err(|why| at(path, expr.syntax(), why))?;
        }
        Ok(sites)
    }

    fn reference(&self, node: &SyntaxNode) -> Result<Option<Definition<'db>>, String> {
        if let Some(name) = ast::NameRef::cast(node.clone()) {
            return match NameRefClass::classify(&self.sema, &name) {
                Some(NameRefClass::Definition(def, _)) => Ok(Some(def)),
                Some(NameRefClass::FieldShorthand { field_ref, .. }) => {
                    Ok(Some(Definition::Field(field_ref)))
                }
                // A bare prelude bound on Self travels with the method. The worker has no sysroot.
                None if owners::prelude_bound(name.text())
                    && node
                        .ancestors()
                        .find_map(ast::TypeBound::cast)
                        .is_some_and(|b| b.syntax().text() == name.text())
                    && node
                        .ancestors()
                        .find_map(ast::WherePred::cast)
                        .and_then(|p| p.ty())
                        .is_some_and(|t| t.syntax().text() == "Self")
                    && node.ancestors().any(|a| ast::Trait::can_cast(a.kind())) =>
                {
                    Ok(None)
                }
                _ => Err(format!("Unresolved Rust dependency {name}")),
            };
        }
        if let Some(name) = ast::Name::cast(node.clone())
            && let Some(NameClass::ConstReference(def)) = NameClass::classify(&self.sema, &name)
        {
            return Ok(Some(def));
        }
        Ok(None)
    }
}
