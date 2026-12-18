//! Check known CEL types after the project and its format functions have loaded.
use cel::Env;
use cel::common::ast::{
    CallExpr, EntryExpr, Expr, IdedEntryExpr, IdedExpr, LiteralValue, operators,
};
use cel::common::types::Kind;

use super::{ResolvedRule, node_expression};
use crate::tags::ValueType;

impl ResolvedRule<'_> {
    pub fn validate_types(
        self,
        property: impl Fn(&str) -> Option<ValueType>,
        function: impl Fn(&str) -> Option<ValueType>,
    ) -> Result<(), String> {
        // Before macro expansion, filter retains its item type and map supplies a new one.
        let expr = Env::default()
            .parser()
            .parse(&self.rule.formula)
            .map_err(|e| e.to_string())?;
        let mut types = Types {
            action: self.action,
            bindings: Vec::new(),
            property: &property,
            env: Env::stdlib(),
            function: &function,
        };
        types.infer(&expr.expr, Kind::Boolean)?;
        Ok(())
    }
}

struct Types<'a> {
    action: Option<&'a str>,
    bindings: Vec<(&'a str, Kind)>,
    property: &'a dyn Fn(&str) -> Option<ValueType>,
    env: Env,
    function: &'a dyn Fn(&str) -> Option<ValueType>,
}

fn kind(value: ValueType) -> Kind {
    match value {
        ValueType::Boolean => Kind::Boolean,
        ValueType::Integer | ValueType::BoundedInteger(_) => Kind::Int,
        ValueType::String | ValueType::Property | ValueType::Tag | ValueType::NodePath => {
            Kind::String
        }
        k if k.item_type().is_some() => Kind::List,
        _ => Kind::Dyn,
    }
}

impl<'a> Types<'a> {
    fn binding(&self, name: &str) -> Option<Kind> {
        self.bindings
            .iter()
            .rev()
            .find_map(|&(id, kind)| (id == name).then_some(kind))
    }

    fn is_node(&self, expr: &Expr) -> bool {
        if let Expr::Ident(id) = expr
            && let Some(bound) = self.binding(id)
        {
            return bound == Kind::Map;
        }
        node_expression(expr)
    }

    fn field(&mut self, base: &'a Expr, field: &str) -> Result<Kind, String> {
        if let Expr::Map(map) = base {
            return self.entries(&map.entries, Some(field));
        }
        self.infer(base, Kind::Dyn)?;
        Ok(match base {
            Expr::Ident(id)
                if self.binding(id).is_none()
                    && id.trim_start_matches('.') == "arguments"
                    && !super::boolean_field(base, field, self.action) =>
            {
                Kind::String
            }
            expr if self.is_node(expr) => match field {
                "in_section" => Kind::Boolean,
                "name" | "label" | "kind" => Kind::String,
                "properties" | "views" => Kind::Map,
                _ => Kind::Dyn,
            },
            Expr::Select(s) if s.field == "properties" => {
                (self.property)(field).map_or(Kind::Dyn, kind)
            }
            _ => Kind::Dyn,
        })
    }

    fn entries(
        &mut self,
        entries: &'a [IdedEntryExpr],
        selected: Option<&str>,
    ) -> Result<Kind, String> {
        let mut result = Kind::Dyn;
        for entry in entries {
            match &entry.expr {
                EntryExpr::MapEntry(pair) => {
                    self.infer(&pair.key.expr, Kind::Dyn)?;
                    let value = self.infer(&pair.value.expr, Kind::Dyn)?;
                    if let Expr::Literal(LiteralValue::String(key)) = &pair.key.expr
                        && selected == Some(key.inner())
                    {
                        result = value;
                    }
                }
                EntryExpr::StructField(field) => {
                    self.infer(&field.value.expr, Kind::Dyn)?;
                }
            }
        }
        Ok(result)
    }

    fn item_kind(&mut self, expr: &'a Expr) -> Result<Kind, String> {
        if let Expr::Call(call) = expr
            && let Some((base, item)) = self.comprehension(call)?
        {
            return if base == Kind::List {
                Ok(item)
            } else {
                Err("expected a collection".into())
            };
        }
        if let Expr::List(list) = expr {
            let mut item = None;
            for element in &list.elements {
                let current = self.infer(&element.expr, Kind::Dyn)?;
                item = Some(match item {
                    Some(previous) if previous != current => Kind::Dyn,
                    _ if current == Kind::Map && !self.is_node(&element.expr) => Kind::Dyn,
                    _ => current,
                });
            }
            return Ok(item.unwrap_or(Kind::Dyn));
        }
        let base = self.infer(expr, Kind::Dyn)?;
        if !matches!(base, Kind::List | Kind::Map | Kind::Dyn | Kind::TypeParam) {
            return Err("expected a collection".into());
        }
        Ok(match expr {
            Expr::Ident(id)
                if self.binding(id).is_none()
                    && matches!(id.trim_start_matches('.'), "children" | "descendants") =>
            {
                Kind::Map
            }
            Expr::Select(s) if matches!(&s.operand.expr, Expr::Select(base) if base.field == "properties") => {
                (self.property)(&s.field)
                    .and_then(ValueType::item_type)
                    .map_or(Kind::Dyn, kind)
            }
            _ => Kind::Dyn,
        })
    }

    fn comprehension(&mut self, call: &'a CallExpr) -> Result<Option<(Kind, Kind)>, String> {
        let (
            op @ ("filter" | "map" | "all" | "exists" | "exists_one" | "existsOne"),
            Some(base),
            [
                IdedExpr {
                    expr: Expr::Ident(var),
                    ..
                },
                predicates @ ..,
                result,
            ],
        ) = (
            call.func_name.as_str(),
            call.target.as_deref(),
            call.args.as_slice(),
        )
        else {
            return Ok(None);
        };
        let item = self.item_kind(&base.expr)?;
        self.bindings.push((var, item));
        for predicate in predicates {
            self.infer(&predicate.expr, Kind::Boolean)?;
        }
        let output = if op == "map" {
            let mapped = self.infer(&result.expr, Kind::Dyn)?;
            let mapped = if mapped == Kind::Map && !self.is_node(&result.expr) {
                Kind::Dyn
            } else {
                mapped
            };
            (Kind::List, mapped)
        } else {
            self.infer(&result.expr, Kind::Boolean)?;
            if op == "filter" {
                (Kind::List, item)
            } else {
                (Kind::Boolean, Kind::Dyn)
            }
        };
        self.bindings.pop();
        Ok(Some(output))
    }

    fn infer(&mut self, expr: &'a Expr, expected: Kind) -> Result<Kind, String> {
        let result = match expr {
            Expr::Literal(v) => v.to_val().get_type().kind(),
            Expr::Ident(id) => {
                self.binding(id)
                    .unwrap_or_else(|| match id.trim_start_matches('.') {
                        "node" | "entity" | "arguments" => Kind::Map,
                        "children" | "descendants" => Kind::List,
                        "today" | "now" => Kind::String,
                        _ => Kind::Dyn,
                    })
            }
            Expr::List(list) => {
                for item in &list.elements {
                    self.infer(&item.expr, Kind::Dyn)?;
                }
                Kind::List
            }
            Expr::Map(map) => {
                self.entries(&map.entries, None)?;
                Kind::Map
            }
            Expr::Struct(value) => {
                self.entries(&value.entries, None)?;
                Kind::Struct
            }
            Expr::Select(s) => {
                let field = self.field(&s.operand.expr, &s.field)?;
                if s.test { Kind::Boolean } else { field }
            }
            Expr::Call(call) if call.func_name == operators::INDEX => {
                let base = &call.args[0].expr;
                let key = &call.args[1].expr;
                match (base, key) {
                    (_, Expr::Literal(LiteralValue::String(name))) => {
                        self.field(base, name.inner())?
                    }
                    (Expr::List(list), Expr::Literal(LiteralValue::Int(i))) => {
                        let mut result = Kind::Dyn;
                        for (index, item) in list.elements.iter().enumerate() {
                            let kind = self.infer(&item.expr, Kind::Dyn)?;
                            if usize::try_from(*i.inner()) == Ok(index) {
                                result = kind;
                            }
                        }
                        result
                    }
                    _ => {
                        self.infer(key, Kind::Dyn)?;
                        self.item_kind(base)?
                    }
                }
            }
            Expr::Call(call) if call.func_name == operators::CONDITIONAL => {
                self.infer(&call.args[0].expr, Kind::Boolean)?;
                let yes = self.infer(&call.args[1].expr, expected)?;
                let no = self.infer(&call.args[2].expr, expected)?;
                if yes == no { yes } else { Kind::Dyn }
            }
            Expr::Call(call) => self.call(call)?,
            _ => Kind::Dyn,
        };
        if expected == Kind::Boolean
            && !matches!(result, Kind::Boolean | Kind::Dyn | Kind::TypeParam)
        {
            return Err("expected a Boolean".into());
        }
        Ok(result)
    }

    fn call(&mut self, call: &'a CallExpr) -> Result<Kind, String> {
        if let Some((result, _)) = self.comprehension(call)? {
            return Ok(result);
        }
        let name = call.func_name.trim_start_matches('.');
        let target = call.target.as_deref();
        let expected = match name {
            operators::LOGICAL_AND | operators::LOGICAL_OR | operators::LOGICAL_NOT => {
                Kind::Boolean
            }
            _ => Kind::Dyn,
        };
        let args = target
            .into_iter()
            .chain(&call.args)
            .map(|arg| self.infer(&arg.expr, expected))
            .collect::<Result<Vec<_>, _>>()?;
        if name == operators::ADD
            && let [left, right] = args.as_slice()
        {
            if matches!(left, Kind::Dyn | Kind::TypeParam)
                || matches!(right, Kind::Dyn | Kind::TypeParam)
            {
                return Ok(Kind::Dyn);
            }
            if matches!(
                (left, right),
                (Kind::Timestamp, Kind::Duration) | (Kind::Duration, Kind::Timestamp)
            ) {
                return Ok(Kind::Timestamp);
            }
            if left != right
                || !matches!(
                    left,
                    Kind::Int
                        | Kind::UInt
                        | Kind::Double
                        | Kind::String
                        | Kind::List
                        | Kind::Bytes
                        | Kind::Duration
                )
            {
                return Err("invalid argument types for +".into());
            }
            return Ok(*left);
        }
        if let Some(Expr::Ident(ns)) = target.map(|t| &t.expr)
            && let Some(result) = (self.function)(&format!("{}.{name}", ns.trim_start_matches('.')))
        {
            match args.as_slice() {
                [_, Kind::Dyn] => {}
                [_, Kind::Map] if self.is_node(&call.args[0].expr) => {}
                _ => return Err(format!("{name} expects a node")),
            }
            return Ok(kind(result));
        }
        if name == "size" && args.len() == 1 {
            if !matches!(
                args[0],
                Kind::String | Kind::Bytes | Kind::Map | Kind::List | Kind::Dyn | Kind::TypeParam
            ) {
                return Err("invalid argument type for size".into());
            }
            return Ok(Kind::Int);
        }
        let Some(decl) = self.env.function(name) else {
            return Ok(Kind::Dyn);
        };
        let mut matched_count = false;
        for overload in decl.overloads().filter(|o| {
            o.is_member_function() == target.is_some() && o.arg_types().len() == args.len()
        }) {
            matched_count = true;
            if overload.arg_types().zip(&args).all(|(expected, actual)| {
                *actual == Kind::Dyn
                    || matches!(expected.kind(), Kind::Dyn | Kind::TypeParam)
                    || expected.kind() == *actual
            }) {
                return Ok(overload.result_type().kind());
            }
        }
        if matched_count {
            return Err(format!("invalid argument type for {name}"));
        }
        Ok(Kind::Dyn)
    }
}
