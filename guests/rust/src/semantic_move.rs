//! Rust module ownership and the binding questions required before a relocation.
use super::Component;
use ardent_format_guest::{
    self as guest,
    semantic_move::{Document, Fact, Guest, Plan, Query, QueryKind, Request, Span},
};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::Document as Manifest;
use tree_sitter::{Node, Tree};
mod repairs;
#[cfg(test)]
mod tests;

#[cfg(target_arch = "wasm32")]
ardent_format_guest::semantic_move::export!(Component with_types_in ardent_format_guest::semantic_move);

type Module = Vec<String>;

struct File {
    text: String,
    tree: Tree,
}
impl File {
    fn text(&self, node: Node<'_>) -> &str {
        &self.text[node.byte_range()]
    }
    fn node(&self, span: &Span) -> Result<Node<'_>, String> {
        self.tree
            .root_node()
            .named_descendant_for_byte_range(span.start as usize, span.end as usize)
            .ok_or_else(|| format!("Unknown Rust binding in {}", span.file))
    }
    fn item(&self, start: u32, end: u32) -> Result<Node<'_>, String> {
        let mut found = None;
        guest::highlighting::visit(&self.tree, |n| {
            if n.start_byte() >= start as usize
                && n.end_byte() <= end as usize
                && matches!(
                    n.kind(),
                    "function_item"
                        | "const_item"
                        | "struct_item"
                        | "enum_item"
                        | "type_item"
                        | "static_item"
                )
            {
                if found.is_none() {
                    found = Some(n.byte_range())
                }
                return false;
            }
            n.end_byte() > start as usize && n.start_byte() < end as usize
        });
        found
            .and_then(|r| {
                self.tree
                    .root_node()
                    .named_descendant_for_byte_range(r.start, r.end)
            })
            .ok_or_else(|| "No Rust declaration at the selected range".into())
    }
}

fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(Some(node), Node::parent)
}

fn name(node: Node<'_>) -> Result<Node<'_>, String> {
    node.child_by_field_name("name")
        .ok_or_else(|| "Expected a named Rust declaration".into())
}

fn span(file: &str, node: Node<'_>) -> Span {
    Span {
        file: file.into(),
        start: node.start_byte() as u32,
        end: node.end_byte() as u32,
    }
}
fn inside(outer: &Span, inner: &Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

struct Project {
    files: BTreeMap<String, File>,
    owners: BTreeMap<String, (String, Module)>,
    modules: BTreeMap<(String, Module), Span>,
    movement: Request,
}

impl Project {
    fn new(files: Vec<Document>, movement: Request) -> Result<Self, String> {
        let mut project = Self {
            files: BTreeMap::new(),
            owners: BTreeMap::new(),
            modules: BTreeMap::new(),
            movement,
        };
        let mut roots = BTreeSet::new();
        for Document { file, text } in files {
            if let Some(dir) = file.strip_suffix("Cargo.toml") {
                let manifest = Manifest::parse(text).map_err(|e| format!("{file}: {e}"))?;
                let table = manifest.as_table();
                let Some(package) = table.get("package") else {
                    continue;
                };
                if let Some(lib) = table.get("lib") {
                    let path = lib
                        .get("path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("src/lib.rs");
                    roots.insert(format!("{dir}{path}"));
                } else if package.get("autolib").and_then(|v| v.as_bool()) != Some(false) {
                    roots.insert(format!("{dir}src/lib.rs"));
                }
                if package.get("autobins").and_then(|v| v.as_bool()) != Some(false) {
                    roots.insert(format!("{dir}src/main.rs"));
                }
                if let Some(bins) = table.get("bin").and_then(|v| v.as_array_of_tables()) {
                    for bin in bins {
                        if let Some(path) = bin.get("path").and_then(|v| v.as_str()) {
                            roots.insert(format!("{dir}{path}"));
                        }
                    }
                }
            } else if file.ends_with(".rs") {
                let tree = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), text.as_bytes())
                    .map_err(|e| e.to_string())?;
                project.files.insert(file, File { text, tree });
            }
        }
        let mut stack = Vec::new();
        for file in roots {
            if project.files.contains_key(&file) {
                let dir = file
                    .rsplit_once('/')
                    .map_or(String::new(), |(dir, _)| format!("{dir}/"));
                stack.push((file.clone(), file, Module::new(), dir))
            }
        }
        while let Some((file, krate, module, dir)) = stack.pop() {
            if project
                .owners
                .insert(file.clone(), (krate.clone(), module.clone()))
                .is_some()
            {
                return Err(format!("Ambiguous Rust module ownership for {file}"));
            }
            let source = &project.files[&file];
            let mut bodies = vec![(source.tree.root_node(), module, dir)];
            while let Some((body, path, base)) = bodies.pop() {
                let mut cursor = body.walk();
                for child in body
                    .named_children(&mut cursor)
                    .filter(|n| n.kind() == "mod_item")
                {
                    let mut preceding = child.prev_named_sibling();
                    while let Some(attr) = preceding.filter(|a| {
                        matches!(
                            a.kind(),
                            "attribute_item" | "line_comment" | "block_comment"
                        )
                    }) {
                        if attr.kind() == "attribute_item" && source.text(attr).contains("path") {
                            return Err(format!(
                                "Cannot establish Rust module ownership with a path override in {file}"
                            ));
                        }
                        preceding = attr.prev_named_sibling();
                    }
                    let local = source.text(name(child)?);
                    let mut full = path.clone();
                    full.push(local.into());
                    if project
                        .modules
                        .insert((krate.clone(), full.clone()), span(&file, child))
                        .is_some()
                    {
                        return Err(format!("Duplicate Rust module {local}"));
                    }
                    let prefix = format!("{base}{local}/");
                    if let Some(inline) = child.child_by_field_name("body") {
                        bodies.push((inline, full, prefix))
                    } else {
                        let mut candidates =
                            [format!("{base}{local}.rs"), format!("{prefix}mod.rs")]
                                .into_iter()
                                .filter(|c| project.files.contains_key(c));
                        if let Some(candidate) = candidates.next() {
                            if candidates.next().is_some() {
                                return Err(format!("Ambiguous Rust module file for {local}"));
                            }
                            stack.push((candidate, krate.clone(), full, prefix))
                        }
                    }
                }
            }
        }
        let source = &project.movement.selected.file;
        let dest = &project.movement.destination.file;
        if project.owner(source)?.0 != project.owner(dest)?.0 {
            return Err("Move requires a destination in the same Rust crate".into());
        }
        let target = project.destination()?;
        if target == project.module(&project.movement.selected)? {
            return Err("Use sibling placement in the current Rust module".into());
        }
        let selected = &project.movement.selected;
        let syntax = &project.files[source];
        let item = syntax.item(selected.start, selected.end)?;
        let label = syntax.text(name(item)?);
        let destination = &project.files[dest];
        let at = project.movement.insertion as usize;
        let body = if at == destination.text.len() {
            destination.tree.root_node()
        } else {
            let leaf = destination
                .tree
                .root_node()
                .descendant_for_byte_range(at, at + 1)
                .ok_or("Missing insertion site")?;
            ancestors(leaf)
                .find(|n| n.kind() == "declaration_list")
                .ok_or("Expected inline Rust module")?
        };
        let mut cursor = body.walk();
        if body
            .named_children(&mut cursor)
            .any(|n| name(n).is_ok_and(|id| destination.text(id) == label))
        {
            return Err(format!("The destination already declares {label}"));
        }
        drop(cursor);
        Ok(project)
    }
    fn owner(&self, file: &str) -> Result<&(String, Module), String> {
        self.owners
            .get(file)
            .ok_or_else(|| format!("Cannot establish crate and module ownership of {file}"))
    }
    fn module(&self, site: &Span) -> Result<Module, String> {
        let mut parts = self.owner(&site.file)?.1.clone();
        let file = &self.files[&site.file];
        let mut inline = ancestors(file.node(site)?)
            .filter(|n| n.kind() == "mod_item")
            .map(|n| name(n).map(|id| file.text(id).to_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        inline.reverse();
        parts.extend(inline);
        Ok(parts)
    }
    fn destination(&self) -> Result<Module, String> {
        let file = &self.movement.destination.file;
        let at = self.movement.insertion;
        if at as usize == self.files[file].text.len() {
            return Ok(self.owner(file)?.1.clone());
        }
        self.module(&Span {
            file: file.clone(),
            start: at,
            end: at + 1,
        })
    }

    fn questions(&self) -> Result<Vec<Query>, String> {
        let selected = &self.movement.selected;
        let file = &self.files[&selected.file];
        let item = file.item(selected.start, selected.end)?;
        let declaration = name(item)?;
        let mut questions = vec![Query {
            kind: QueryKind::References,
            site: span(&selected.file, declaration),
        }];
        let mut ambiguous = false;
        guest::highlighting::visit(&file.tree, |node| {
            if node.end_byte() <= selected.start as usize
                || node.start_byte() >= selected.end as usize
            {
                return false;
            }
            if node.kind() == "macro_invocation"
                || node.kind() == "attribute_item" && file.text(node).contains("cfg")
            {
                ambiguous = true;
            }
            if node == declaration
                || !matches!(
                    node.kind(),
                    "identifier" | "type_identifier" | "field_identifier"
                )
            {
                return true;
            }
            let Some(parent) = node.parent() else {
                return true;
            };
            if parent.child_by_field_name("name") == Some(node)
                && matches!(parent.kind(), "field_declaration" | "enum_variant")
            {
                questions.push(Query {
                    kind: QueryKind::References,
                    site: span(&selected.file, node),
                });
            } else if !ancestors(node)
                .any(|p| matches!(p.kind(), "attribute_item" | "visibility_modifier"))
                && parent.child_by_field_name("path") != Some(node)
                && parent.child_by_field_name("pattern") != Some(node)
            {
                if parent.kind() == "field_expression"
                    && node.kind() == "field_identifier"
                    && parent
                        .parent()
                        .is_some_and(|p| p.kind() == "call_expression")
                {
                    questions.push(Query {
                        kind: QueryKind::Declaration,
                        site: span(&selected.file, node),
                    });
                }
                questions.push(Query {
                    kind: QueryKind::Definition,
                    site: span(&selected.file, node),
                });
            }
            true
        });
        if ambiguous {
            return Err(
                "Cannot verify Rust macro expansion or conditional compilation during Move".into(),
            );
        }
        Ok(questions)
    }
}

impl Guest for Component {
    fn queries(files: Vec<Document>, movement: Request) -> Result<Vec<Query>, String> {
        Project::new(files, movement)?.questions()
    }
    fn prepare(
        files: Vec<Document>,
        movement: Request,
        answers: Vec<Fact>,
    ) -> Result<Plan, String> {
        Project::new(files, movement)?.repairs(&answers)
    }
}
