use cel::Program;
use cel::common::ast::{EntryExpr, Expr, IdedExpr, MapExpr, StructExpr};

// CEL reports reference names without source IDs. Recover the ID only for a rejected reference.
#[derive(Clone, Copy)]
pub(super) enum Reference<'a> {
    Call(&'a str),
    Input(&'a str),
    AbsoluteInput(&'a str),
}

impl Reference<'_> {
    pub(super) fn diagnostic(self, program: &Program, reason: &str) -> String {
        let Some(prefix) = self.prefix(program) else {
            return reason.to_owned();
        };
        super::diagnostic(prefix, reason)
    }

    fn prefix(self, program: &Program) -> Option<&str> {
        let node = self.find(program.expression())?;
        let info = program.source_info();
        let (offset, _) = info.offset_for(node.id)?;
        let prefix = info.source.get(..offset as usize)?;
        // CEL anchors calls at the opening parenthesis and inputs at the identifier.
        let (name, prefix) = match &node.expr {
            Expr::Call(call) => {
                let name = call.func_name.as_str();
                (name, before_token(prefix, name.trim_start_matches('.'))?)
            }
            Expr::Ident(name) => (name.as_str(), prefix),
            _ => return None,
        };
        if name.starts_with('.') {
            before_token(prefix, ".")
        } else {
            Some(prefix)
        }
    }

    fn find(self, node: &IdedExpr) -> Option<&IdedExpr> {
        let find = |expr| self.find(expr);
        match &node.expr {
            Expr::Ident(id) => match self {
                Self::Input(name) if id.trim_start_matches('.') == name => Some(node),
                Self::AbsoluteInput(name) if id.strip_prefix('.') == Some(name) => Some(node),
                _ => None,
            },
            Expr::Call(call) => {
                if matches!(self, Self::Call(name) if call.func_name.trim_start_matches('.') == name)
                {
                    return Some(node);
                }
                call.target
                    .as_deref()
                    .into_iter()
                    .chain(&call.args)
                    .find_map(find)
            }
            Expr::Select(select) => find(&select.operand),
            Expr::List(list) => list.elements.iter().find_map(find),
            Expr::Map(MapExpr { entries }) | Expr::Struct(StructExpr { entries, .. }) => {
                entries.iter().find_map(|entry| match &entry.expr {
                    EntryExpr::MapEntry(pair) => find(&pair.key).or_else(|| find(&pair.value)),
                    EntryExpr::StructField(field) => find(&field.value),
                })
            }
            Expr::Comprehension(c) => {
                let inside = match self {
                    Self::Input(name)
                        if c.iter_var == name || c.iter_var2.as_deref() == Some(name) =>
                    {
                        Self::AbsoluteInput(name)
                    }
                    _ => self,
                };
                [&c.iter_range, &c.accu_init, &c.result]
                    .into_iter()
                    .find_map(find)
                    .or_else(|| inside.find(&c.loop_cond))
                    .or_else(|| inside.find(&c.loop_step))
            }
            Expr::Literal(_) | Expr::Unspecified => None,
        }
    }
}

fn before_token<'a>(prefix: &'a str, token: &str) -> Option<&'a str> {
    // A trailing comment can repeat the name. Take the first match followed only by trivia.
    prefix.match_indices(token).find_map(|(start, _)| {
        let gap = &prefix[start + token.len()..];
        gap.lines()
            .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//"))
            .then_some(&prefix[..start])
    })
}
