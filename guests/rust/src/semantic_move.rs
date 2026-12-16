//! Rust module ownership and the binding questions required before a relocation.
use super::{Component, relocation};
use ardent_format_guest::{
    self as guest,
    semantic_move::{Document, Fact, Guest, Plan, Query, QueryKind, Request, Span},
};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::{Node, Tree};
mod modules;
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
    fn attribute_name(&self, node: Node<'_>) -> Option<&str> {
        let attr = node
            .named_children(&mut node.walk())
            .find(|n| n.kind() == "attribute")?;
        let key = attr
            .named_children(&mut attr.walk())
            .find(|n| !n.is_extra())?;
        Some(self.text(key))
    }
    fn node(&self, span: &Span) -> Result<Node<'_>, String> {
        self.tree
            .root_node()
            .named_descendant_for_byte_range(span.start as usize, span.end as usize)
            .ok_or_else(|| format!("Unknown Rust binding in {}", span.file))
    }
    fn check_syntax(&self, node: Node<'_>) -> Result<(), &'static str> {
        if node.kind() == "macro_invocation"
            || matches!(node.kind(), "attribute_item" | "inner_attribute_item")
                && !matches!(
                    self.attribute_name(node),
                    Some(
                        "doc"
                            | "allow"
                            | "warn"
                            | "deny"
                            | "forbid"
                            | "expect"
                            | "deprecated"
                            | "inline"
                            | "cold"
                            | "must_use"
                            | "repr"
                            | "non_exhaustive"
                            | "track_caller"
                            | "should_panic"
                            | "ignore"
                            | "test"
                    )
                )
        {
            return Err(
                "Cannot verify Rust macro expansion or conditional compilation during Move",
            );
        }
        if matches!(
            node.kind(),
            "shorthand_field_identifier" | "base_field_initializer" | "shorthand_field_initializer"
        ) || node.kind() == "tuple_struct_pattern"
            || node.kind() == "field_expression"
                && node
                    .child_by_field_name("field")
                    .is_some_and(|field| field.kind() == "integer_literal")
        {
            return Err("Cannot verify Rust field access through an implicit or positional field");
        }
        Ok(())
    }

    fn binding_queries(
        &self,
        node: Node<'_>,
        parent: Node<'_>,
        path: &str,
        questions: &mut Vec<Query>,
    ) {
        if parent.child_by_field_name("name") == Some(node)
            && matches!(parent.kind(), "field_declaration" | "enum_variant")
        {
            questions.push(Query {
                kind: QueryKind::References,
                site: span(path, node),
            });
        } else if !ancestors(node)
            .any(|p| matches!(p.kind(), "attribute_item" | "visibility_modifier"))
            && parent.child_by_field_name("path") != Some(node)
        {
            if parent.kind() == "field_expression"
                && node.kind() == "field_identifier"
                && parent
                    .parent()
                    .is_some_and(|p| p.kind() == "call_expression")
            {
                questions.push(Query {
                    kind: QueryKind::Declaration,
                    site: span(path, node),
                });
            }
            if node.kind() != "field_identifier"
                && repairs::source_import(self, node, self.text(node)).is_some()
            {
                questions.push(Query {
                    kind: QueryKind::DependencyReferences,
                    site: span(path, node),
                });
            }
            questions.push(Query {
                kind: QueryKind::Definition,
                site: span(path, node),
            });
        }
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
    binaries: BTreeSet<String>,
    overridden: BTreeMap<String, String>,
    owners: BTreeMap<String, (String, Module)>,
    modules: BTreeMap<(String, Module), Span>,
    movement: Request,
}

impl Project {
    fn new(files: Vec<Document>, movement: Request) -> Result<Self, String> {
        let project = Self::load(files, movement)?;
        project.check_destination()?;
        Ok(project)
    }
    fn load(files: Vec<Document>, movement: Request) -> Result<Self, String> {
        let mut project = Self {
            files: BTreeMap::new(),
            binaries: BTreeSet::new(),
            overridden: BTreeMap::new(),
            owners: BTreeMap::new(),
            modules: BTreeMap::new(),
            movement,
        };
        project.load_modules(files)?;
        Ok(project)
    }
    fn questions(&self) -> Result<Vec<Query>, String> {
        let selected = &self.movement.selected;
        let file = &self.files[&selected.file];
        let item = file.item(selected.start, selected.end)?;
        let declaration = name(item)?;
        let inherent = relocation::function_owner(item).is_some();
        let mut questions = vec![Query {
            kind: QueryKind::References,
            site: span(&selected.file, declaration),
        }];
        let mut conflict = None;
        guest::highlighting::visit(&file.tree, |node| {
            if node.end_byte() <= selected.start as usize
                || node.start_byte() >= selected.end as usize
            {
                return false;
            }
            if let Err(why) = file.check_syntax(node) {
                conflict = Some(why);
                return false;
            }
            if node == declaration
                || inherent && node.parent().is_some_and(|p| p.kind() == "lifetime")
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
            file.binding_queries(node, parent, &selected.file, &mut questions);
            true
        });
        if let Some(reason) = conflict {
            return Err(reason.into());
        }
        Ok(questions)
    }
}

impl Guest for Component {
    fn eligible(files: Vec<Document>, movements: Vec<Request>) -> Result<Vec<bool>, String> {
        let Some(first) = movements.first() else {
            return Ok(vec![]);
        };
        let mut project = Project::load(files, first.clone())?;
        project.owner(&first.selected.file)?;
        project.questions()?;
        Ok(movements
            .into_iter()
            .map(|movement| {
                let selected = &project.movement.selected;
                if selected.file != movement.selected.file
                    || selected.start != movement.selected.start
                    || selected.end != movement.selected.end
                {
                    return false;
                }
                project.movement = movement;
                project.check_destination().is_ok()
            })
            .collect())
    }

    fn queries(files: Vec<Document>, movement: Request) -> Result<Vec<Query>, String> {
        let project = Project::new(files, movement)?;
        let mut queries = project.questions()?;
        if project.same_module()? {
            queries.retain(|q| q.kind != QueryKind::DependencyReferences);
        }
        Ok(queries)
    }
    fn prepare(
        files: Vec<Document>,
        movement: Request,
        answers: Vec<Fact>,
    ) -> Result<Plan, String> {
        Project::new(files, movement)?.repairs(&answers)
    }
}
