//! Which node facts a CEL expression may inspect, before comprehension macros expand.

use cel::Env;
use cel::common::ast::{
    CallExpr, EntryExpr, Expr, IdedEntryExpr, IdedExpr, LiteralValue, operators,
};

use super::Inputs;

pub(super) fn analyze(expression: &str) -> Result<Inputs, String> {
    // The unexpanded tree distinguishes filter's predicate from its implicit copy of each matching item.
    let expr = Env::default()
        .parser()
        .parse(expression)
        .map_err(|e| e.to_string())?;
    let mut reads = Reads {
        inputs: Inputs {
            properties: false,
            views: false,
            descendants: false,
            node: false,
        },
        variables: Vec::new(),
    };
    reads.consume(&expr);
    Ok(reads.inputs)
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum Shape {
    Node,
    Nodes,
    Other,
}

struct Reads {
    inputs: Inputs,
    variables: Vec<(String, Shape)>,
}

impl Reads {
    fn consume(&mut self, expr: &IdedExpr) {
        if self.visit(expr) != Shape::Other {
            self.inputs.properties = true;
            self.inputs.views = true;
        }
    }

    fn visit(&mut self, expr: &IdedExpr) -> Shape {
        match &expr.expr {
            Expr::Ident(name) => return self.variable(name),
            Expr::Select(select) => {
                if self.visit(&select.operand) == Shape::Node {
                    self.field(Some(&select.field));
                }
            }
            Expr::Call(call) => return self.call(call),
            Expr::List(list) => list.elements.iter().for_each(|e| self.consume(e)),
            Expr::Map(map) => self.entries(&map.entries),
            Expr::Struct(value) => self.entries(&value.entries),
            Expr::Literal(_) => {}
            Expr::Unspecified | Expr::Comprehension(_) => {
                // An unknown tree shape must never let a failed input look complete.
                self.inputs = Inputs {
                    properties: true,
                    views: true,
                    descendants: true,
                    node: true,
                };
            }
        }
        Shape::Other
    }

    fn variable(&mut self, name: &str) -> Shape {
        if let Some((_, shape)) = self.variables.iter().rev().find(|(key, _)| key == name) {
            return *shape;
        }
        match name.trim_start_matches('.') {
            "node" => {
                self.inputs.node = true;
                Shape::Node
            }
            "descendants" => {
                self.inputs.descendants = true;
                Shape::Nodes
            }
            _ => Shape::Other,
        }
    }

    fn entries(&mut self, entries: &[IdedEntryExpr]) {
        for entry in entries {
            match &entry.expr {
                EntryExpr::MapEntry(entry) => {
                    self.consume(&entry.key);
                    self.consume(&entry.value);
                }
                EntryExpr::StructField(field) => self.consume(&field.value),
            }
        }
    }

    fn field(&mut self, name: Option<&str>) {
        self.inputs.properties |= name.is_none() || name == Some("properties");
        self.inputs.views |= name.is_none() || name == Some("views");
    }

    fn call(&mut self, call: &CallExpr) -> Shape {
        let args = &call.args[..];
        let target = call.target.as_deref();
        match (call.func_name.as_str(), target, args) {
            (operators::INDEX, None, [base, key]) => {
                self.consume(key);
                match self.visit(base) {
                    Shape::Nodes => return Shape::Node,
                    Shape::Node => self.field(literal_key(key)),
                    Shape::Other => {}
                }
            }
            (operators::IN, None, [key, map]) => {
                self.consume(key);
                match self.visit(map) {
                    Shape::Node => self.field(literal_key(key)),
                    Shape::Nodes => self.field(None),
                    Shape::Other => {}
                }
            }
            ("size", Some(base), []) | ("size", None, [base]) => {
                if self.visit(base) == Shape::Node {
                    self.field(None);
                }
            }
            (
                kind @ ("filter" | "map" | "exists" | "exists_one" | "existsOne" | "all"),
                Some(base),
                [
                    IdedExpr {
                        expr: Expr::Ident(var),
                        ..
                    },
                    predicates @ ..,
                    result,
                ],
            ) => return self.comprehension(kind, base, var, predicates, result),
            _ => {
                if let Some(target) = target {
                    self.consume(target);
                }
                args.iter().for_each(|arg| self.consume(arg));
            }
        }
        Shape::Other
    }

    fn comprehension(
        &mut self,
        kind: &str,
        base: &IdedExpr,
        var: &str,
        predicates: &[IdedExpr],
        result: &IdedExpr,
    ) -> Shape {
        let shape = self.visit(base);
        if shape == Shape::Node {
            self.field(None);
        }
        let element = if shape == Shape::Nodes {
            Shape::Node
        } else {
            Shape::Other
        };
        self.variables.push((var.to_owned(), element));
        predicates.iter().for_each(|p| self.consume(p));
        let produced = match kind {
            "map" => match self.visit(result) {
                Shape::Node => Shape::Nodes,
                Shape::Other => Shape::Other,
                Shape::Nodes => {
                    self.field(None);
                    Shape::Other
                }
            },
            "filter" => {
                self.consume(result);
                shape
            }
            _ => {
                self.consume(result);
                Shape::Other
            }
        };
        self.variables.pop();
        produced
    }
}

fn literal_key(expr: &IdedExpr) -> Option<&str> {
    match &expr.expr {
        Expr::Literal(LiteralValue::String(s)) => Some(s.inner()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::analyze;

    #[test]
    fn selects_inputs_without_conflating_nodes_with_views() -> Result<(), String> {
        for (source, facts) in [
            ("1 + 1", [false, false, false, false]),
            ("node.label", [false, false, false, true]),
            ("descendants[0].kind", [false, false, true, false]),
            ("descendants.size()", [false, false, true, false]),
            (
                "descendants.filter(n, has(n.properties.checked)).size()",
                [true, false, true, false],
            ),
            (
                r#"descendants.exists(n, "x" in n["views"])"#,
                [false, true, true, false],
            ),
            (
                "descendants.map(n, n).exists(n, has(n.views.x))",
                [false, true, true, false],
            ),
            ("node[node.label].size()", [true, true, false, true]),
            ("node == descendants[0]", [true, true, true, true]),
            (
                "descendants.exists(node, node.kind == 'item')",
                [false, false, true, false],
            ),
            ("[node].size()", [true, true, false, true]),
        ] {
            let inputs = analyze(source)?;
            assert_eq!(
                [
                    inputs.properties,
                    inputs.views,
                    inputs.descendants,
                    inputs.node
                ],
                facts,
                "{source}"
            );
        }
        Ok(())
    }
}
