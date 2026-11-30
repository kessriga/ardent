//! Which node facts a CEL expression may inspect, before comprehension macros expand.

use ardent_computed_bindings::computed::ardent::computed::types::{FactInputs, Inputs};
use cel::Env;
use cel::common::ast::{
    CallExpr, EntryExpr, Expr, IdedEntryExpr, IdedExpr, LiteralValue, SelectExpr, operators,
};

pub(super) fn analyze(expression: &str) -> Result<Inputs, String> {
    // The unexpanded tree distinguishes filter's predicate from its implicit copy of each matching item.
    let expr = Env::default()
        .parser()
        .parse(expression)
        .map_err(|e| e.to_string())?;
    let mut reads = Reads {
        inputs: Inputs {
            node: None,
            descendants: None,
        },
        variables: Vec::new(),
    };
    reads.consume(&expr);
    Ok(reads.inputs)
}

#[derive(Clone, Copy)]
enum Scope {
    Node,
    Descendants,
}

#[derive(Clone)]
enum Shape {
    Node(Scope),
    Properties(Scope),
    Views(Scope),
    List(Box<Shape>),
    Other,
}

struct Reads {
    inputs: Inputs,
    variables: Vec<(String, Shape)>,
}

impl Reads {
    fn facts(&mut self, scope: Scope) -> &mut FactInputs {
        let slot = match scope {
            Scope::Node => &mut self.inputs.node,
            Scope::Descendants => &mut self.inputs.descendants,
        };
        slot.get_or_insert_with(|| FactInputs {
            properties: false,
            views: Some(Vec::new()),
        })
    }

    fn consume(&mut self, expr: &IdedExpr) {
        let shape = self.visit(expr);
        self.whole(shape);
    }

    fn whole(&mut self, shape: Shape) {
        match shape {
            Shape::Node(scope) => {
                let facts = self.facts(scope);
                facts.properties = true;
                facts.views = None;
            }
            Shape::Properties(scope) => self.facts(scope).properties = true,
            Shape::Views(scope) => self.facts(scope).views = None,
            Shape::List(element) => self.whole(*element),
            Shape::Other => {}
        }
    }

    fn visit(&mut self, expr: &IdedExpr) -> Shape {
        match &expr.expr {
            Expr::Ident(name) => return self.variable(name),
            Expr::Select(select) => return self.select(select, select.test),
            Expr::Call(call) => return self.call(call),
            Expr::List(list) => list.elements.iter().for_each(|e| self.consume(e)),
            Expr::Map(map) => self.entries(&map.entries),
            Expr::Struct(value) => self.entries(&value.entries),
            Expr::Literal(_) => {}
            Expr::Unspecified | Expr::Comprehension(_) => {
                self.whole(Shape::Node(Scope::Node));
                self.whole(Shape::Node(Scope::Descendants));
            }
        }
        Shape::Other
    }

    fn variable(&mut self, name: &str) -> Shape {
        if let Some((_, shape)) = self.variables.iter().rev().find(|(key, _)| key == name) {
            return shape.clone();
        }
        match name.trim_start_matches('.') {
            "node" => {
                self.facts(Scope::Node);
                Shape::Node(Scope::Node)
            }
            "descendants" => {
                self.facts(Scope::Descendants);
                Shape::List(Box::new(Shape::Node(Scope::Descendants)))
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

    fn select(&mut self, select: &SelectExpr, presence_only: bool) -> Shape {
        let base = self.visit(&select.operand);
        if presence_only {
            self.membership(base, Some(&select.field));
            Shape::Other
        } else {
            self.index(base, Some(&select.field))
        }
    }

    fn index(&mut self, base: Shape, key: Option<&str>) -> Shape {
        match base {
            Shape::Node(scope) => match key {
                Some("properties") => return Shape::Properties(scope),
                Some("views") => return Shape::Views(scope),
                None => self.whole(base),
                _ => {}
            },
            Shape::Views(scope) => {
                let providers = &mut self.facts(scope).views;
                match (providers.as_mut(), key) {
                    (_, None) => *providers = None,
                    (Some(names), Some(key)) => {
                        if let Err(index) = names.binary_search_by(|name| name.as_str().cmp(key)) {
                            names.insert(index, key.to_owned());
                        }
                    }
                    (None, Some(_)) => {}
                }
            }
            Shape::List(element) => return *element,
            Shape::Properties(scope) => self.facts(scope).properties = true,
            Shape::Other => {}
        }
        Shape::Other
    }

    fn membership(&mut self, base: Shape, key: Option<&str>) {
        match base {
            // The keys of a node are fixed. Only membership inside its maps depends on a provider.
            Shape::Node(_) => {}
            Shape::List(_) => self.whole(base),
            _ => {
                self.index(base, key);
            }
        }
    }

    fn call(&mut self, call: &CallExpr) -> Shape {
        let args = &call.args[..];
        let target = call.target.as_deref();
        match (call.func_name.as_str(), target, args) {
            (operators::INDEX, None, [base, key]) => {
                self.consume(key);
                let base = self.visit(base);
                return self.index(base, literal_key(key));
            }
            (operators::IN, None, [key, map]) => {
                self.consume(key);
                let base = self.visit(map);
                self.membership(base, literal_key(key));
            }
            (
                "has",
                None,
                [
                    IdedExpr {
                        expr: Expr::Select(select),
                        ..
                    },
                ],
            ) => {
                return self.select(select, true);
            }
            ("size", Some(base), []) | ("size", None, [base]) => {
                let shape = self.visit(base);
                if matches!(shape, Shape::Properties(_) | Shape::Views(_)) {
                    self.whole(shape);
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
        let element = match self.visit(base) {
            Shape::List(element) => *element,
            shape => {
                if matches!(shape, Shape::Properties(_) | Shape::Views(_)) {
                    self.whole(shape);
                }
                Shape::Other
            }
        };
        self.variables.push((var.to_owned(), element.clone()));
        predicates.iter().for_each(|p| self.consume(p));
        let produced = match kind {
            "map" => Shape::List(Box::new(self.visit(result))),
            "filter" => {
                self.consume(result);
                Shape::List(Box::new(element))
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
    use super::{FactInputs, analyze};

    #[test]
    fn separates_provider_reads_by_origin_and_handles_dynamic_keys() -> Result<(), String> {
        type Facts<'a> = Option<(bool, Option<&'a [&'a str]>)>;
        fn check(actual: Option<&FactInputs>, expected: Facts<'_>, expr: &str) {
            let actual = actual.map(|f| {
                (
                    f.properties,
                    f.views
                        .as_ref()
                        .map(|names| names.iter().map(String::as_str).collect::<Vec<_>>()),
                )
            });
            assert_eq!(
                actual,
                expected.map(|(p, v)| (p, v.map(<[_]>::to_vec))),
                "{expr}"
            );
        }

        let basic: Facts<'_> = Some((false, Some(&[])));
        let properties: Facts<'_> = Some((true, Some(&[])));
        let named: Facts<'_> = Some((false, Some(&["x"])));
        let any_view: Facts<'_> = Some((false, None));
        let whole: Facts<'_> = Some((true, None));
        for (source, node, descendants) in [
            ("1 + 1", None, None),
            ("node.label", basic, None),
            ("descendants[0].kind", None, basic),
            ("descendants.size()", None, basic),
            (
                "descendants.filter(n, has(n.properties.checked)).size()",
                None,
                properties,
            ),
            (r#"descendants.exists(n, "x" in n["views"])"#, None, named),
            (
                "descendants.map(n, n).exists(n, has(n.views.x))",
                None,
                named,
            ),
            (
                "descendants.map(n, n.views).exists(v, has(v.x))",
                None,
                named,
            ),
            ("node[node.label].size()", whole, None),
            ("node == descendants[0]", whole, whole),
            ("descendants.exists(node, node.kind == 'item')", None, basic),
            ("[node].size()", whole, None),
            ("has(node.views) && 'properties' in node", basic, None),
            ("size(node.views) + descendants.size()", any_view, basic),
            ("node.views[node.label].size()", any_view, None),
            (
                "node.views.x == node.views.y || has(node.views.x)",
                Some((false, Some(&["x", "y"]))),
                None,
            ),
            (
                "has(node.views.x) && descendants.exists(n, has(n.views.y))",
                named,
                Some((false, Some(&["y"]))),
            ),
        ] {
            let reads = analyze(source)?;
            check(reads.node.as_ref(), node, source);
            check(reads.descendants.as_ref(), descendants, source);
        }
        Ok(())
    }
}
