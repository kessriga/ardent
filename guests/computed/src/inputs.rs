//! Which node facts a CEL expression may inspect, before comprehension macros expand.

use ardent_computed_bindings::computed::ardent::computed::types::{FactInputs, Inputs, Signature};
use cel::Env;
use cel::common::ast::{
    CallExpr, EntryExpr, Expr, IdedEntryExpr, IdedExpr, LiteralValue, SelectExpr, operators,
};

#[cfg(test)]
fn analyze(expression: &str) -> Result<Inputs, String> {
    analyze_with_functions(expression, &[], &Env::stdlib())
}

pub(super) fn analyze_with_functions(
    expression: &str,
    functions: &[Signature],
    env: &Env,
) -> Result<Inputs, String> {
    // The unexpanded tree distinguishes filter's predicate from its implicit copy of each matching item.
    let expr = Env::default()
        .parser()
        .parse(expression)
        .map_err(|e| e.to_string())?;
    let mut reads = Reads {
        env,
        inputs: Inputs {
            call_error: None,
            arguments: Vec::new(),
            all_arguments: false,
            variables: Vec::new(),
            this_fields: Some(Vec::new()),
            node: None,
            children: None,
            descendants: None,
        },
        variables: Vec::new(),
        functions,
    };
    reads.consume(&expr);
    Ok(reads.inputs)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Node,
    Children,
    Descendants,
}

#[derive(Clone, PartialEq, Eq)]
enum Shape {
    This,
    Arguments,
    Node(Scope),
    Properties(Scope),
    Views(Scope),
    List(Box<Shape>),
}

struct Reads<'a> {
    env: &'a Env,
    functions: &'a [Signature],
    inputs: Inputs,
    variables: Vec<(String, Vec<Shape>)>,
}

impl Reads<'_> {
    fn facts(&mut self, scope: Scope) -> &mut FactInputs {
        let slot = match scope {
            Scope::Node => &mut self.inputs.node,
            Scope::Children => &mut self.inputs.children,
            Scope::Descendants => &mut self.inputs.descendants,
        };
        slot.get_or_insert_with(|| FactInputs {
            name: false,
            label: false,
            list_position: false,
            source_range: false,
            node_id: false,
            properties: Some(Vec::new()),
            views: Some(Vec::new()),
        })
    }

    fn consume(&mut self, expr: &IdedExpr) {
        for shape in self.visit(expr) {
            self.whole(shape);
        }
    }

    fn whole(&mut self, shape: Shape) {
        match shape {
            Shape::This => self.inputs.this_fields = None,
            Shape::Arguments => self.inputs.all_arguments = true,
            Shape::Node(scope) => {
                let facts = self.facts(scope);
                facts.name = true;
                facts.label = true;
                facts.list_position = true;
                facts.source_range = true;
                facts.node_id = true;
                facts.properties = None;
                facts.views = None;
            }
            Shape::Properties(scope) => self.facts(scope).properties = None,
            Shape::Views(scope) => self.facts(scope).views = None,
            Shape::List(element) => self.whole(*element),
        }
    }

    fn visit(&mut self, expr: &IdedExpr) -> Vec<Shape> {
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
                self.whole(Shape::Node(Scope::Children));
                self.whole(Shape::Node(Scope::Descendants));
            }
        }
        Vec::new()
    }

    fn variable(&mut self, name: &str) -> Vec<Shape> {
        if let Some((_, shape)) = self.variables.iter().rev().find(|(key, _)| key == name) {
            return shape.clone();
        }
        let name = name.trim_start_matches('.');
        if !self.inputs.variables.iter().any(|key| key == name) {
            self.inputs.variables.push(name.to_owned());
        }
        match name {
            "this" => vec![Shape::This],
            "arguments" => vec![Shape::Arguments],
            "node" | "entity" => {
                self.facts(Scope::Node);
                vec![Shape::Node(Scope::Node)]
            }
            "children" => {
                self.facts(Scope::Children);
                vec![Shape::List(Box::new(Shape::Node(Scope::Children)))]
            }
            "descendants" => {
                self.facts(Scope::Descendants);
                vec![Shape::List(Box::new(Shape::Node(Scope::Descendants)))]
            }
            _ => Vec::new(),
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

    fn select(&mut self, select: &SelectExpr, presence_only: bool) -> Vec<Shape> {
        let base = self.visit(&select.operand);
        if presence_only {
            self.membership(base, Some(&select.field));
            Vec::new()
        } else {
            self.index(base, Some(&select.field))
        }
    }

    fn index(&mut self, bases: Vec<Shape>, key: Option<&str>) -> Vec<Shape> {
        bases
            .into_iter()
            .filter_map(|base| self.index_one(base, key))
            .collect()
    }

    fn index_one(&mut self, base: Shape, key: Option<&str>) -> Option<Shape> {
        match base {
            Shape::This => record_key(&mut self.inputs.this_fields, key),
            Shape::Arguments => match key {
                Some(key) => insert_key(&mut self.inputs.arguments, key),
                None => self.inputs.all_arguments = true,
            },
            Shape::Node(scope) => match key {
                Some("source_range") => self.facts(scope).source_range = true,
                Some("list_position") => self.facts(scope).list_position = true,
                Some("name") => self.facts(scope).name = true,
                Some("label") => self.facts(scope).label = true,
                Some("properties") => return Some(Shape::Properties(scope)),
                Some("views") => return Some(Shape::Views(scope)),
                None => self.whole(base),
                _ => {}
            },
            Shape::Properties(scope) => record_key(&mut self.facts(scope).properties, key),
            Shape::Views(scope) => record_key(&mut self.facts(scope).views, key),
            Shape::List(element) => return Some(*element),
        }
        None
    }

    fn membership(&mut self, bases: Vec<Shape>, key: Option<&str>) {
        for base in bases {
            match base {
                // A node has fixed keys. Membership inside its maps depends on a provider.
                Shape::Node(scope) => {
                    let facts = self.facts(scope);
                    facts.name |= key.is_none_or(|k| k == "name");
                    facts.label |= key.is_none_or(|k| k == "label");
                    facts.source_range |= key.is_none_or(|k| k == "source_range");
                    facts.list_position |= key.is_none_or(|k| k == "list_position");
                }
                Shape::List(_) => self.whole(base),
                _ => {
                    self.index_one(base, key);
                }
            }
        }
    }

    fn call(&mut self, call: &CallExpr) -> Vec<Shape> {
        let args = &call.args[..];
        let target = call.target.as_deref();
        match (call.func_name.as_str(), target, args) {
            (operators::CONDITIONAL, None, [condition, yes, no]) => {
                self.consume(condition);
                let mut shapes = self.visit(yes);
                for shape in self.visit(no) {
                    if !shapes.contains(&shape) {
                        shapes.push(shape);
                    }
                }
                return shapes;
            }
            (operators::INDEX, None, [base, key]) => {
                self.consume(key);
                let base = self.visit(base);
                return self.index(base, literal_key(key));
            }
            (
                name,
                Some(IdedExpr {
                    expr: Expr::Ident(namespace),
                    ..
                }),
                [node],
            ) if self.functions.iter().any(|f| {
                f.name
                    .strip_prefix(namespace.trim_start_matches('.'))
                    .and_then(|suffix| suffix.strip_prefix('.'))
                    == Some(name)
            }) =>
            {
                for shape in self.visit(node) {
                    if let Shape::Node(scope) = shape {
                        self.facts(scope).node_id = true;
                    }
                }
            }
            (name @ ("replace" | "union"), None, [property]) => {
                let base = self.visit(property);
                self.index(base, Some(name));
            }
            ("sourceRange", None, [node]) => {
                let base = self.visit(node);
                self.index(base, Some("source_range"));
            }
            ("listPosition", None, [node]) => {
                let base = self.visit(node);
                self.index(base, Some("list_position"));
            }
            ("only", Some(list), []) => {
                let base = self.visit(list);
                return self.index(base, None);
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
                for shape in self.visit(base) {
                    if matches!(
                        shape,
                        Shape::This | Shape::Arguments | Shape::Properties(_) | Shape::Views(_)
                    ) {
                        self.whole(shape);
                    }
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
            (name, _, _) => {
                // CEL operators contain punctuation and need no registered function.
                let name = name.trim_start_matches('.');
                if name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                    && self.inputs.call_error.is_none()
                {
                    let member = target.is_some();
                    let count = args.len() + usize::from(member);
                    self.inputs.call_error = match self.env.function(name) {
                        None => Some(format!("unknown function {name}")),
                        Some(decl)
                            if decl.overloads().any(|o| {
                                o.is_member_function() == member && o.arg_types().len() == count
                            }) =>
                        {
                            None
                        }
                        Some(_) => Some(format!("invalid argument count for {name}")),
                    };
                }
                if let Some(target) = target {
                    self.consume(target);
                }
                args.iter().for_each(|arg| self.consume(arg));
            }
        }
        Vec::new()
    }

    fn comprehension(
        &mut self,
        kind: &str,
        base: &IdedExpr,
        var: &str,
        predicates: &[IdedExpr],
        result: &IdedExpr,
    ) -> Vec<Shape> {
        let mut elements = Vec::new();
        for shape in self.visit(base) {
            match shape {
                Shape::List(element) => elements.push(*element),
                Shape::This | Shape::Arguments | Shape::Properties(_) | Shape::Views(_) => {
                    self.whole(shape)
                }
                Shape::Node(_) => {}
            }
        }
        self.variables.push((var.to_owned(), elements.clone()));
        predicates.iter().for_each(|p| self.consume(p));
        let produced = match kind {
            "map" => self.visit(result),
            "filter" => {
                self.consume(result);
                elements
            }
            _ => {
                self.consume(result);
                Vec::new()
            }
        };
        self.variables.pop();
        produced
            .into_iter()
            .map(|shape| Shape::List(Box::new(shape)))
            .collect()
    }
}

fn record_key(names: &mut Option<Vec<String>>, key: Option<&str>) {
    match (names.as_mut(), key) {
        (_, None) => *names = None,
        (Some(names), Some(key)) => insert_key(names, key),
        (None, Some(_)) => {}
    }
}

fn insert_key(names: &mut Vec<String>, key: &str) {
    if let Err(index) = names.binary_search_by(|name| name.as_str().cmp(key)) {
        names.insert(index, key.to_owned());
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
    #[test]
    fn property_reads_distinguish_named_and_dynamic_inputs() -> Result<(), String> {
        for (expr, names) in [
            ("this.value", Some(vec!["value".into()])),
            ("replace(this)", Some(vec!["replace".into()])),
            (
                "union(this) == this.value",
                Some(vec!["union".into(), "value".into()]),
            ),
            ("this[node.name]", None),
            ("this.size()", None),
            ("[1].map(this, this + 1)", Some(vec![])),
        ] {
            assert_eq!(super::analyze(expr)?.this_fields, names, "{expr}");
        }
        Ok(())
    }

    #[test]
    fn rule_scope_tracks_selectors_and_dynamic_arguments() -> Result<(), String> {
        let named = super::analyze(
            "children.all(c, c.name != arguments.property) && entity.properties.count > arguments.value",
        )?;
        assert_eq!(named.arguments, ["property", "value"]);
        assert!(!named.variables.iter().any(|name| name == "c"));
        assert_eq!(
            named.node.and_then(|node| node.properties),
            Some(vec!["count".into()])
        );
        assert!(!named.all_arguments);
        for text in [
            "size(arguments) == 2 && arguments.typo == 10",
            "arguments.typo == arguments[node.name]",
        ] {
            let inputs = analyze(text)?;
            assert!(inputs.all_arguments);
            assert_eq!(inputs.arguments, ["typo"]);
        }
        Ok(())
    }

    use super::{FactInputs, analyze};

    #[test]
    fn only_observed_labels_affect_rules_when_siblings_are_renumbered() -> Result<(), String> {
        for expr in [
            "node.label",
            "has(node.label)",
            "'label' in node",
            "node[arguments.key]",
            "entity",
        ] {
            assert!(
                analyze(expr)?.node.is_some_and(|facts| facts.label),
                "{expr}"
            );
        }
        assert!(
            !analyze("node.properties.checked")?
                .node
                .is_some_and(|facts| facts.label)
        );
        Ok(())
    }

    #[test]
    fn separates_provider_reads_by_origin_and_handles_dynamic_keys() -> Result<(), String> {
        type Names<'a> = Option<&'a [&'a str]>;
        type Facts<'a> = Option<(Names<'a>, Names<'a>)>;
        fn check(actual: Option<&FactInputs>, expected: Facts<'_>, expr: &str) {
            fn names(items: Option<&[String]>) -> Option<Vec<&str>> {
                items.map(|items| items.iter().map(String::as_str).collect())
            }
            let actual =
                actual.map(|f| (names(f.properties.as_deref()), names(f.views.as_deref())));
            assert_eq!(
                actual,
                expected.map(|(p, v)| (p.map(<[_]>::to_vec), v.map(<[_]>::to_vec))),
                "{expr}"
            );
        }

        let basic: Facts<'_> = Some((Some(&[]), Some(&[])));
        let properties: Facts<'_> = Some((Some(&["checked"]), Some(&[])));
        let named: Facts<'_> = Some((Some(&[]), Some(&["x"])));
        let any_view: Facts<'_> = Some((Some(&[]), None));
        let whole: Facts<'_> = Some((None, None));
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
            (
                "node.properties.flag == node.properties['x'] || 'flag' in node.properties",
                Some((Some(&["flag", "x"]), Some(&[]))),
                None,
            ),
            ("node.properties[node.label]", Some((None, Some(&[]))), None),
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
            ("'x' in (node.in_section ? node.views : {})", named, None),
            (
                "has((node.in_section ? node : descendants[0]).views.x)",
                named,
                named,
            ),
            (
                "(node.in_section ? node.views : node.properties)[node.label]",
                whole,
                None,
            ),
            (
                "(node.in_section ? descendants : []).exists(n, has(n.views.x))",
                basic,
                named,
            ),
            ("size(node.in_section ? {} : node.views)", any_view, None),
            ("node[node.label].size()", whole, None),
            ("node == descendants[0]", whole, whole),
            ("descendants.exists(node, node.kind == 'item')", None, basic),
            ("[node].size()", whole, None),
            ("has(node.views) && 'properties' in node", basic, None),
            ("size(node.views) + descendants.size()", any_view, basic),
            ("node.views[node.label].size()", any_view, None),
            (
                "node.views.x == node.views.y || has(node.views.x)",
                Some((Some(&[]), Some(&["x", "y"]))),
                None,
            ),
            (
                "has(node.views.x) && descendants.exists(n, has(n.views.y))",
                named,
                Some((Some(&[]), Some(&["y"]))),
            ),
        ] {
            let reads = analyze(source)?;
            check(reads.node.as_ref(), node, source);
            check(reads.descendants.as_ref(), descendants, source);
        }
        Ok(())
    }
}
