//! A newly visible name can change lookup at a site outside the moved declaration.
use super::{MAX_SITES, Model, coverage};
use crate::{Build, Coverage, Dependency, Evidence, Site};
use hir::{ModuleDef, PathResolution, ScopeDef, Visibility};
use ide_db::defs::{Definition, NameClass};
use std::collections::{BTreeSet, HashMap};
use syntax::{AstNode, Edition, SyntaxNode, TextRange, algo, ast};

type Uses = BTreeSet<Dependency>;

impl<'db> Model<'db> {
    pub(super) fn impact(
        &self,
        selected: Option<(Definition<'db>, &Site)>,
        visibility: &[Site],
        build: Build,
        evidence: &mut Evidence,
    ) -> Result<(), String> {
        let mut declarations = HashMap::new();
        if let Some((def, identifier)) = selected {
            for (profile, site) in self.callers(def)? {
                if !evidence.bindings(profile).callers.insert(site) {
                    return Err("Ambiguous Rust Move reference".into());
                }
            }
            declarations.insert(def, identifier);
        }
        for target in visibility {
            let name = self.name(self.project.id(&target.file, build)?, target)?;
            let def = NameClass::classify(&self.sema, &name)
                .and_then(NameClass::defined)
                .ok_or("Cannot resolve the owner of a Rust visibility change")?;
            if declarations.contains_key(&def) {
                continue;
            }
            for (profile, usage) in self.callers(def)? {
                record(&mut evidence.bindings(profile).affected, usage, target)?;
            }
            declarations.insert(def, target);
        }
        if evidence.coverage == Coverage::Complete {
            let mut crates = Vec::new();
            for def in declarations.keys() {
                let krate = def
                    .module(self.sema.db)
                    .ok_or("Unknown Rust module")?
                    .krate(self.sema.db);
                if !crates.contains(&krate) {
                    crates.push(krate);
                    evidence.coverage = self.glob_imports(*def, &declarations, evidence)?;
                    if evidence.coverage != Coverage::Complete {
                        break;
                    }
                }
            }
        }
        Ok(())
    }

    fn glob_imports(
        &self,
        selected: Definition<'db>,
        declarations: &HashMap<Definition<'db>, &Site>,
        evidence: &mut Evidence,
    ) -> Result<Coverage, String> {
        let db = self.sema.db;
        let owner = selected.module(db).ok_or("Unknown Rust module")?;
        let mut names = declarations
            .values()
            .map(|site| {
                self.project
                    .text(self.project.id(&site.file, Build::Normal)?)?
                    .get(site.start as usize..site.end as usize)
                    .map(|name| name.trim_start_matches("r#").to_owned())
                    .ok_or_else(|| "Invalid Rust declaration range".to_string())
            })
            .collect::<Result<BTreeSet<_>, String>>()?;
        // A conditional import can alias the enclosing module without spelling the item.
        for def in declarations.keys() {
            if let Some(module) = def.module(db) {
                for segment in module.path_segments(db) {
                    let name = segment.display(db, Edition::Edition2024).to_string();
                    names.insert(name.trim_start_matches("r#").to_owned());
                }
            }
        }
        let scope = coverage::Scope {
            names,
            owners: declarations
                .values()
                .map(|site| site.file.as_str())
                .collect(),
        };
        let krate = owner.krate(db);
        let public = declarations
            .keys()
            .any(|d| d.visibility(db) == Some(Visibility::Public));
        // Transitive reverse dependencies include the declaring crate.
        for consumer in krate
            .transitive_reverse_dependencies(db)
            .filter(|&k| public || k == krate)
        {
            let target = &self.project.targets[self.project.path(consumer.root_file(db))?];
            for file in consumer
                .modules(db)
                .into_iter()
                .filter_map(|m| m.as_source_file_id(db))
            {
                let id = file.file_id(db);
                let text = self.project.text(id)?;
                let tree = self.sema.parse(file);
                let path = self.project.path(id)?;
                if let Err(reason) = self.check_coverage(path, tree.syntax(), Build::of(id), &scope)
                {
                    return Ok(Coverage::Incomplete(reason));
                }
                // Jump to possible imports without traversing every expression in dependent crates.
                for (offset, _) in text.match_indices('*') {
                    let range = TextRange::at((offset as u32).into(), 1.into());
                    let Some((branch, path)) = glob_at(tree.syntax(), range) else {
                        continue;
                    };
                    if coverage::inactive(branch.syntax(), Build::of(id)) {
                        continue;
                    }
                    let module = match self.sema.resolve_path(&path) {
                        Some(PathResolution::Def(ModuleDef::Module(module))) => module,
                        Some(_) => continue,
                        None if coverage::external_glob(&path, target) => continue,
                        None => {
                            let reason = super::at(
                                self.project.path(id)?,
                                branch.syntax(),
                                format!("cannot resolve glob import from {path}"),
                            );
                            return Ok(Coverage::Incomplete(reason));
                        }
                    };
                    let scope = self.module(branch.syntax())?;
                    for (_, entry) in module.scope(db, Some(scope)) {
                        if let ScopeDef::ModuleDef(item) = entry
                            && let Some(target) = declarations.get(&Definition::from(item))
                        {
                            let site = self.site(id, range)?;
                            record(&mut evidence.bindings(Build::of(id)).globs, site, target)?;
                        }
                    }
                }
            }
        }
        Ok(Coverage::Complete)
    }
}

pub(super) fn glob_at(root: &SyntaxNode, range: TextRange) -> Option<(ast::UseTree, ast::Path)> {
    let branch = algo::find_node_at_range::<ast::UseTree>(root, range)?;
    if branch.star_token()?.text_range() != range {
        return None;
    }
    let path = branch
        .syntax()
        .ancestors()
        .filter_map(ast::UseTree::cast)
        .find_map(|t| t.path())?;
    Some((branch, path))
}

fn record(uses: &mut Uses, usage: Site, target: &Site) -> Result<(), String> {
    uses.insert(Dependency {
        usage,
        target: target.clone(),
    });
    if uses.len() > MAX_SITES {
        return Err("Excessive Rust Move impact".into());
    }
    Ok(())
}
