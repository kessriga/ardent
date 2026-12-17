//! Check the source declarations that can be absent from the semantic index.
use super::{Build, Model, at};
use ardent_rust_project::Target;
use ide_db::base_db::{AnchoredPath, SourceDatabase};
use std::collections::BTreeSet;
use syntax::{
    AstNode, SyntaxKind, SyntaxNode,
    ast::{self, HasAttrs, HasName},
};

#[derive(Clone)]
pub(super) struct Scope<'a> {
    pub names: BTreeSet<String>,
    pub owners: BTreeSet<&'a str>,
}

pub(super) enum Interest<'a> {
    Names(&'a Scope<'a>, &'a str),
    Implicit,
}

impl Model<'_> {
    pub(super) fn check_coverage(
        &self,
        path: &str,
        root: &SyntaxNode,
        build: Build,
        scope: &Scope<'_>,
    ) -> Result<(), String> {
        for node in root.descendants() {
            if is_source(&node) && !inactive(&node, build) {
                self.check_source(&node, Interest::Names(scope, path))
                    .map_err(|why| at(path, &node, why))?;
            }
        }
        Ok(())
    }

    pub(super) fn check_source(
        &self,
        node: &SyntaxNode,
        interest: Interest<'_>,
    ) -> Result<(), String> {
        if let Some(module) = ast::Module::cast(node.clone())
            && module.semicolon_token().is_some()
            && self
                .sema
                .to_module_def(&module)
                .and_then(|m| m.as_source_file_id(self.sema.db))
                .is_none()
        {
            if let Interest::Names(scope, path) = interest
                && node.ancestors().any(|parent| {
                    parent.children().filter_map(ast::Attr::cast).any(|attr| {
                        attr.simple_name().as_deref() == Some("cfg") && test_build(&attr).is_none()
                    })
                })
                && self.unrelated(node, path, scope)
            {
                return Ok(());
            }
            return Err(format!("cannot verify module {module}"));
        }
        if let Some(attr) = ast::Attr::cast(node.clone())
            && matches!(attr.simple_name().as_deref(), Some("cfg" | "cfg_attr"))
            && test_build(&attr).is_none()
        {
            if let Interest::Names(scope, path) = interest
                && let Some(item) = node.parent()
                && self.unrelated(&item, path, scope)
            {
                return Ok(());
            }
            return Err(format!("cannot verify conditional source {attr}"));
        }
        if let Some(call) = ast::MacroCall::cast(node.clone()) {
            if matches!(interest, Interest::Implicit) {
                return Err("Cannot verify Rust consumer inside a macro".into());
            }
            if included(&call) {
                return Err("cannot verify included Rust source".into());
            }
        }
        Ok(())
    }
}

pub(super) fn is_source(node: &SyntaxNode) -> bool {
    ast::Module::can_cast(node.kind())
        || ast::Attr::can_cast(node.kind())
        || ast::MacroCall::can_cast(node.kind())
}

fn included(call: &ast::MacroCall) -> bool {
    call.path()
        .and_then(|p| p.segment())
        .and_then(|s| s.name_ref())
        .is_some_and(|name| name.text() == "include")
}

impl Model<'_> {
    // An inactive module has no semantic references. Only rule it out when every
    // source in the branch is present and none can name or import a changed item.
    fn unrelated(&self, item: &SyntaxNode, path: &str, scope: &Scope<'_>) -> bool {
        let mut stack = vec![(path.to_owned(), item.clone(), true)];
        let mut seen = BTreeSet::new();
        while let Some((path, item, parent_affected)) = stack.pop() {
            if !seen.insert(path.clone()) {
                return false;
            }
            let affected = scope.owners.contains(path.as_str());
            for element in item.descendants_with_tokens() {
                if let Some(token) = element.as_token() {
                    if token.kind() == SyntaxKind::IDENT
                        && scope.names.contains(token.text().trim_start_matches("r#"))
                    {
                        return false;
                    }
                    continue;
                }
                let Some(node) = element.into_node() else {
                    continue;
                };
                if let Some(tree) = ast::UseTree::cast(node.clone())
                    && tree.star_token().is_some()
                    && (affected
                        || parent_affected
                            && !node.ancestors().any(|n| ast::Module::can_cast(n.kind()))
                        || tree.path().is_none_or(|p| p.to_string() != "super"))
                {
                    return false;
                }
                if ast::MacroCall::cast(node.clone()).is_some_and(|call| included(&call)) {
                    return false;
                }
                if let Some(module) = ast::Module::cast(node)
                    && module.semicolon_token().is_some()
                {
                    let Some((child, source)) = self.conditional_child(&path, &module) else {
                        return false;
                    };
                    stack.push((child, source, affected));
                }
            }
        }
        true
    }

    fn conditional_child(&self, path: &str, module: &ast::Module) -> Option<(String, SyntaxNode)> {
        let anchor = self.project.id(path, Build::Normal).ok()?;
        let resolve = |path: &str| self.sema.db.resolve_path(AnchoredPath { anchor, path });
        let filename = path.rsplit('/').next()?;
        let mut base = String::new();
        if !self.project.targets.contains_key(path) && filename != "mod.rs" {
            base.push_str(filename.strip_suffix(".rs")?);
            base.push('/');
        }
        let parents = module
            .syntax()
            .ancestors()
            .skip(1)
            .filter_map(ast::Module::cast)
            .collect::<Vec<_>>();
        for parent in parents.iter().rev() {
            if parent.attrs().any(|attr| module_override(&attr)) {
                return None;
            }
            base.push_str(parent.name()?.text().trim_start_matches("r#"));
            base.push('/');
        }
        let mut overrides = module.attrs().filter(module_override);
        let id = if let Some(attr) = overrides.next() {
            if overrides.next().is_some() || attr.simple_name()?.as_str() != "path" {
                return None;
            }
            let ast::Meta::KeyValueMeta(meta) = attr.meta()? else {
                return None;
            };
            let literal = meta.expr()?.to_string();
            let relative = literal.strip_prefix('"')?.strip_suffix('"')?;
            if relative.contains(['\\', '"']) || relative.starts_with('/') {
                return None;
            }
            if parents.is_empty() {
                resolve(relative)?
            } else {
                resolve(&format!("{base}{relative}"))?
            }
        } else {
            let name = module.name()?;
            let name = name.text();
            let name = name.trim_start_matches("r#");
            let mut candidates = [format!("{base}{name}.rs"), format!("{base}{name}/mod.rs")]
                .into_iter()
                .filter_map(|path| resolve(&path));
            let id = candidates.next()?;
            if candidates.next().is_some() {
                return None;
            }
            id
        };
        let tree = self.sema.parse_guess_edition(id);
        // Child lookup under a path override depends on the declaring module.
        if module.attrs().any(|attr| module_override(&attr))
            && tree
                .syntax()
                .descendants()
                .filter_map(ast::Module::cast)
                .any(|m| {
                    m.semicolon_token().is_some()
                        && !m
                            .attrs()
                            .any(|a| a.simple_name().as_deref() == Some("path"))
                })
        {
            return None;
        }
        Some((self.project.path(id).ok()?.into(), tree.syntax().clone()))
    }
}

fn module_override(attr: &ast::Attr) -> bool {
    matches!(attr.simple_name().as_deref(), Some("path" | "cfg_attr"))
}

// Full-file scans visit each subtree once, even in modules with thousands of siblings.
pub(super) fn active_nodes(root: &SyntaxNode, build: Build) -> impl Iterator<Item = SyntaxNode> {
    let mut walk = root.preorder();
    std::iter::from_fn(move || {
        while let Some(event) = walk.next() {
            if let syntax::WalkEvent::Enter(node) = event {
                if excluded(&node, build) {
                    walk.skip_subtree();
                } else {
                    return Some(node);
                }
            }
        }
        None
    })
}

pub(super) fn inactive(node: &SyntaxNode, build: Build) -> bool {
    node.ancestors().any(|parent| excluded(&parent, build))
}

fn excluded(node: &SyntaxNode, build: Build) -> bool {
    node.children()
        .filter_map(ast::Attr::cast)
        .filter_map(|attr| test_build(&attr))
        .any(|only| only != build)
}

fn test_build(attr: &ast::Attr) -> Option<Build> {
    if attr.simple_name().as_deref() == Some("test") {
        return Some(Build::Test);
    }
    let ast::Meta::CfgMeta(cfg) = attr.meta()? else {
        return None;
    };
    let (build, predicate) = match cfg.cfg_predicate()? {
        ast::CfgPredicate::CfgComposite(not)
            if not.keyword()?.text() == "not" && not.cfg_predicates().count() == 1 =>
        {
            (Build::Normal, not.cfg_predicates().next()?)
        }
        predicate => (Build::Test, predicate),
    };
    matches!(predicate, ast::CfgPredicate::CfgAtom(atom)
        if atom.eq_token().is_none() && atom.ident_token().is_some_and(|name| name.text() == "test")).then_some(build)
}

pub(super) fn external_crate(name: &str, target: &Target) -> bool {
    (matches!(name, "std" | "core" | "alloc") || target.external.contains(name))
        && !target
            .dependencies
            .keys()
            .chain(target.dev_dependencies.keys())
            .any(|local| local.replace('-', "_") == name)
}

// Only exempt a missing external crate or a direct import from one in the same scope.
pub(super) fn external_glob(path: &ast::Path, target: &Target) -> bool {
    let external = |name: &str| external_crate(name, target);
    let first = path.first_qualifier_or_self().to_string();
    if external(&first) {
        return true;
    }
    path.syntax()
        .ancestors()
        .flat_map(|scope| scope.children().filter_map(ast::Use::cast))
        .filter_map(|statement| statement.use_tree())
        .filter(|tree| tree.is_simple_path() && tree.rename().is_none())
        .filter_map(|tree| tree.path())
        .any(|import| {
            import
                .segment()
                .is_some_and(|segment| segment.to_string() == first)
                && external(&import.first_qualifier_or_self().to_string())
        })
}
