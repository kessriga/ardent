//! Throwaway Move experiment for module-level functions and structs in the fixtures.
use crate::fixtures::{Case, File};
use hir::{HasVisibility, ModuleDef, PathResolution, Semantics};
use ide_db::{ChangeWithProcMacros, EditionedFileId, RootDatabase, defs::Definition};
use std::collections::{BTreeMap, BTreeSet};
use syntax::{
    AstNode, Edition, SyntaxNode, TextRange,
    ast::{self, HasName},
};
use test_fixture::WithFixture;

type Resolver<'db> = Semantics<'db, RootDatabase>;
type Edits = BTreeMap<usize, Vec<(TextRange, String)>>;

pub struct Session {
    db: RootDatabase,
    ids: Vec<EditionedFileId>,
}

pub struct Preview {
    pub changes: BTreeMap<usize, String>,
    pub callers: BTreeSet<(usize, usize)>,
    dependencies: Vec<(TextRange, String)>,
    pub conflicts: BTreeSet<String>,
}

fn canonical(sema: &Resolver, def: ModuleDef) -> String {
    format!(
        "crate::{}",
        def.canonical_path(sema.db, Edition::Edition2024)
            .expect("fixture item")
    )
}

fn selected(sema: &Resolver, file: EditionedFileId, name: &str) -> (SyntaxNode, ModuleDef) {
    for node in sema.parse(file).syntax().children() {
        if let Some(f) = ast::Fn::cast(node.clone())
            && f.name().is_some_and(|n| n.text() == name)
        {
            return (node, sema.to_def(&f).expect("function").into());
        }
        if let Some(s) = ast::Struct::cast(node.clone())
            && s.name().is_some_and(|n| n.text() == name)
        {
            return (node, sema.to_def(&s).expect("struct").into());
        }
    }
    unreachable!("missing fixture declaration")
}

fn paths(node: &SyntaxNode) -> impl Iterator<Item = ast::Path> {
    node.descendants()
        .filter_map(ast::Path::cast)
        .filter(|p| p.parent_path().is_none())
}

fn dependencies(sema: &Resolver, node: &SyntaxNode) -> Vec<(TextRange, String)> {
    paths(node)
        .filter_map(|path| {
            let PathResolution::Def(def) = sema.resolve_path(&path)? else {
                return None;
            };
            if matches!(def, ModuleDef::BuiltinType(_) | ModuleDef::Module(_)) {
                return None;
            }
            Some((
                path.syntax().text_range() - node.text_range().start(),
                canonical(sema, def),
            ))
        })
        .collect()
}

fn rewrite(mut text: String, mut edits: Vec<(TextRange, String)>) -> String {
    edits.sort_by_key(|(range, _)| range.start());
    for (range, value) in edits.into_iter().rev() {
        text.replace_range(std::ops::Range::<usize>::from(range), &value);
    }
    text
}

impl Session {
    pub fn new(files: &[File]) -> Self {
        let fixture = files
            .iter()
            .map(|f| format!("//- /{} edition:2024\n{}", f.path, f.text))
            .collect::<String>();
        let (db, ids) = RootDatabase::with_many_files(&fixture);
        Self { db, ids }
    }

    fn set(&mut self, files: impl Iterator<Item = (usize, String)>) {
        let mut change = ChangeWithProcMacros::default();
        for (index, text) in files {
            change.change_file(self.ids[index].file_id(&self.db), Some(text));
        }
        change.apply(&mut self.db);
    }

    pub fn preview(&mut self, case: &Case, files: &[File]) -> Preview {
        let mut plan = hir::attach_db(&self.db, || self.plan(case, files));
        self.set(plan.changes.iter().map(|(&i, text)| (i, text.clone())));
        hir::attach_db(&self.db, || self.verify(case, &mut plan));
        self.set(plan.changes.keys().map(|&i| (i, files[i].text.clone())));
        plan
    }

    fn index(&self, file: EditionedFileId) -> usize {
        self.ids
            .iter()
            .position(|id| *id == file)
            .expect("fixture file")
    }

    fn plan(&self, case: &Case, files: &[File]) -> Preview {
        let sema = Semantics::new(&self.db);
        let source = usize::from(case.selected != "main");
        let (node, def) = selected(&sema, self.ids[source], case.selected);
        let mut conflicts = BTreeSet::new();
        if files[0].path == "main.rs"
            && matches!(def, ModuleDef::Function(f) if f.is_main(&self.db))
        {
            conflicts.insert("entry point".to_owned());
        }
        let deps = dependencies(&sema, &node);
        let mut moved = node.to_string();
        if !case.omit_repair {
            moved = rewrite(moved, deps.clone());
        }
        let mut edits = Edits::new();
        edits
            .entry(source)
            .or_default()
            .push((node.text_range(), String::new()));
        for (file, refs) in Definition::from(def).usages(&sema).all() {
            let index = self.index(file);
            for reference in refs {
                let path = reference
                    .name
                    .syntax()
                    .ancestors()
                    .find_map(ast::Path::cast)
                    .expect("path usage");
                let target = format!("crate::control::{}", case.selected);
                edits
                    .entry(index)
                    .or_default()
                    .push((path.syntax().text_range(), target));
            }
        }
        edits
            .entry(2)
            .or_default()
            .push((TextRange::empty((files[2].text.len() as u32).into()), moved));
        let callers = translated_sites(&mut edits);
        let changes: BTreeMap<_, _> = edits
            .into_iter()
            .map(|(i, edits)| (i, rewrite(files[i].text.clone(), edits)))
            .collect();
        Preview {
            changes,
            callers,
            conflicts,
            dependencies: deps,
        }
    }

    fn verify(&self, case: &Case, plan: &mut Preview) {
        let conflicts = &mut plan.conflicts;
        let projected = Semantics::new(&self.db);
        let (after, new_def) = selected(&projected, self.ids[2], case.selected);
        if dependencies(&projected, &after)
            .iter()
            .map(|d| &d.1)
            .ne(plan.dependencies.iter().map(|d| &d.1))
        {
            conflicts.insert("dependency rebound".into());
        }
        let rebound = Definition::from(new_def).usages(&projected).all();
        let mut actual = BTreeSet::new();
        for (file, refs) in rebound {
            let index = self.index(file);
            for r in refs {
                actual.insert((index, usize::from(r.range.end())));
                let caller = r
                    .name
                    .syntax()
                    .ancestors()
                    .find_map(ast::Fn::cast)
                    .expect("fixture caller");
                check_access(&projected, caller.syntax(), conflicts);
            }
        }
        if actual != plan.callers {
            conflicts.insert("caller rebound".into());
        }
        check_access(&projected, &after, conflicts);
    }
}

// Compare file and identifier end offsets. Replacement paths change the start offsets.
fn translated_sites(edits: &mut Edits) -> BTreeSet<(usize, usize)> {
    let mut expected = BTreeSet::new();
    for (&index, changes) in edits {
        changes.sort_by_key(|(r, _)| r.start());
        let mut delta = 0isize;
        for (range, value) in changes {
            delta += value.len() as isize - usize::from(range.len()) as isize;
            if !range.is_empty() && !value.is_empty() {
                expected.insert((
                    index,
                    usize::from(range.end())
                        .checked_add_signed(delta)
                        .expect("translated site"),
                ));
            }
        }
    }
    expected
}

fn check_access(sema: &Resolver, tree: &SyntaxNode, conflicts: &mut BTreeSet<String>) {
    for path in paths(tree) {
        let Some(resolution) = sema.resolve_path(&path) else {
            conflicts.insert(format!("unresolved {path}"));
            continue;
        };
        let PathResolution::Def(def) = resolution else {
            continue;
        };
        if matches!(def, ModuleDef::BuiltinType(_) | ModuleDef::Module(_)) {
            continue;
        }
        let scope = sema.scope(path.syntax()).expect("fixture scope").module();
        if !def.is_visible_from(sema.db, scope) {
            conflicts.insert(format!("private {path}"));
        }
        let parent = path.syntax().parent().expect("path context");
        if let ModuleDef::Adt(adt) = def
            && let Some(s) = adt.as_struct()
            && (ast::RecordExpr::can_cast(parent.kind()) || ast::PathExpr::can_cast(parent.kind()))
        {
            for field in s.fields(sema.db) {
                if !field.is_visible_from(sema.db, scope) {
                    let name = field.name(sema.db);
                    conflicts.insert(format!(
                        "private field {path}.{}",
                        name.display(sema.db, Edition::Edition2024)
                    ));
                }
            }
        }
    }
    for call in tree.descendants().filter_map(ast::CallExpr::cast) {
        let scope = sema.scope(call.syntax()).expect("call scope").module();
        if let Some(adt) = sema
            .type_of_expr(&call.into())
            .and_then(|ty| ty.original.as_adt())
            && !adt.is_visible_from(sema.db, scope)
        {
            conflicts.insert(format!(
                "private return type {}",
                canonical(sema, adt.into())
            ));
        }
    }
}
