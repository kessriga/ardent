use ardent_format_guest::actions::{Argument, Grant, Guest, Insertion, Signature};
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

use super::{Component, ENGINE, tags};

const FUNCTION: &str = "rust.fn";

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        ["inherent-impl", "mod"]
            .into_iter()
            .map(|owner| Grant {
                owner: owner.into(),
                child_type: FUNCTION.into(),
            })
            .collect()
    }

    fn signatures(source: Vec<u8>, parent: Option<u32>) -> Result<Vec<Signature>, String> {
        Ok(with_body(&source, parent, |_| Signature {
            child_type: FUNCTION.into(),
            arguments: vec![Argument {
                name: "name".into(),
                required: true,
            }],
        })?
        .into_iter()
        .collect())
    }

    fn prepare(
        source: Vec<u8>,
        parent: Option<u32>,
        child_type: String,
        arguments: Vec<String>,
    ) -> Result<Insertion, String> {
        if child_type != FUNCTION {
            return Err(format!("unsupported child type {child_type}"));
        }
        let [name] = arguments.as_slice() else {
            return Err("rust.fn requires exactly one argument: name".into());
        };
        if !valid_identifier(name) {
            return Err("name must be one Rust function identifier".into());
        }
        with_body(&source, parent, |body| insert(body, &source, name))?
            .ok_or("creating a function requires an inherent impl or an inline module")?
    }
}

pub(super) fn valid_identifier(name: &str) -> bool {
    let spelling = name.strip_prefix("r#").unwrap_or(name);
    !spelling
        .chars()
        .any(|c| c.is_ascii() && !(c.is_ascii_alphanumeric() || c == '_'))
        && name != "gen"
        && syn::parse_str::<syn::Ident>(name).is_ok_and(|ident| ident.to_string() == name)
}

fn with_body<T>(
    source: &[u8],
    parent: Option<u32>,
    read: impl Fn(Node<'_>) -> T,
) -> Result<Option<T>, String> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    ENGINE.with(|engine| {
        let engine = engine.as_ref().map_err(ToString::to_string)?;
        let mut matches = engine
            .collect(source, |index, kind, syntax, _| {
                if index != parent
                    || !(kind == "mod"
                        || (kind == "impl" && tags::impl_type(syntax) == "inherent-impl"))
                {
                    return None;
                }
                syntax.child_by_field_name("body").map(&read)
            })
            .map_err(|error| error.to_string())?;
        Ok(matches.pop())
    })
}

fn insert(body: Node<'_>, source: &[u8], name: &str) -> Result<Insertion, String> {
    let spelling = name.strip_prefix("r#").unwrap_or(name);
    let mut cursor = body.walk();
    let mut member_indent = None;
    for member in body.named_children(&mut cursor) {
        let prefix = line_prefix(source, member.start_byte());
        if member_indent.is_none() && !prefix.is_empty() && prefix.iter().all(is_indent) {
            member_indent = Some(prefix);
        }
        let has_value_name = match member.kind() {
            "function_item" | "const_item" | "function_signature_item" | "static_item" => true,
            "struct_item" => member
                .child_by_field_name("body")
                .is_none_or(|body| body.kind() == "ordered_field_declaration_list"),
            _ => false,
        };
        if has_value_name
            && let Some(existing) = member.child_by_field_name("name")
            && let Ok(existing) = existing.utf8_text(source)
            && existing
                .strip_prefix("r#")
                .unwrap_or(existing)
                .nfc()
                .eq(spelling.nfc())
        {
            return Err(format!("name {name} is already in use in this block"));
        }
    }

    let close = body
        .end_byte()
        .checked_sub(1)
        .ok_or("missing closing brace")?;
    if source.get(close) != Some(&b'}') {
        return Err("missing closing brace".into());
    }
    let closing_prefix = line_prefix(source, close);
    let closing_on_own_line = closing_prefix.iter().all(is_indent);
    let base_indent = if closing_on_own_line {
        closing_prefix
    } else {
        let start = body.parent().ok_or("missing enclosing item")?.start_byte();
        line_prefix(source, start)
            .split(|b| !is_indent(b))
            .next()
            .unwrap_or_default()
    };
    let newline: &[u8] = match source[..close]
        .iter()
        .rposition(|b| *b == b'\n')
        .or_else(|| source.iter().position(|b| *b == b'\n'))
    {
        Some(i) if i > 0 && source[i - 1] == b'\r' => b"\r\n",
        _ => b"\n",
    };
    let offset = if closing_on_own_line {
        close - closing_prefix.len()
    } else {
        close
    };
    let mut bytes = Vec::new();
    if !closing_on_own_line {
        bytes.extend_from_slice(newline);
    }
    if let Some(indent) = member_indent {
        bytes.extend_from_slice(indent);
    } else {
        bytes.extend_from_slice(base_indent);
        bytes.extend_from_slice(if base_indent.contains(&b'\t') {
            b"\t"
        } else {
            b"    "
        });
    }
    bytes.extend_from_slice(format!("fn {name}() {{}}").as_bytes());
    bytes.extend_from_slice(newline);
    if !closing_on_own_line {
        bytes.extend_from_slice(base_indent);
    }
    Ok(Insertion {
        offset: u32::try_from(offset).map_err(|_| "source exceeds offset limit")?,
        bytes,
    })
}

fn is_indent(b: &u8) -> bool {
    matches!(*b, b' ' | b'\t')
}

fn line_prefix(source: &[u8], offset: usize) -> &[u8] {
    source[..offset]
        .rsplit(|b| *b == b'\n')
        .next()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::tags::Guest as TagGuest;

    #[test]
    fn only_a_named_function_in_the_selected_inherent_impl_is_created() -> Result<(), String> {
        let source = b"impl A {}\r\nimpl<T> B<T> {\r\n\t// retain this comment\r\n}\r\nimpl Default for B<u8> {}\r\n";
        let tags = Component::values(source.to_vec())?;
        let types: Vec<_> = tags.iter().map(|g| g.tag.as_str()).collect();
        assert_eq!(types, ["inherent-impl", "inherent-impl", "trait-impl"]);
        assert!(Component::signatures(source.to_vec(), Some(2))?.is_empty());
        let index = Some(1);
        assert_eq!(
            Component::signatures(source.to_vec(), index)?[0].arguments[0].name,
            "name"
        );
        let insertion = Component::prepare(
            source.to_vec(),
            index,
            FUNCTION.into(),
            vec!["r#type".into()],
        )?;
        assert_eq!(insertion.bytes, b"\tfn r#type() {}\r\n");
        assert_eq!(
            &source[insertion.offset as usize..],
            b"}\r\nimpl Default for B<u8> {}\r\n"
        );
        assert!(
            Component::prepare(source.to_vec(), Some(2), FUNCTION.into(), vec!["x".into()])
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn a_module_checks_value_names_in_its_own_body() {
        let source = b"mod outer { mod nested { fn local() {} } struct Pair(u8); struct Unit; struct Record { x: u8 } }";
        let create = |name: &str| {
            Component::prepare(source.to_vec(), Some(0), FUNCTION.into(), vec![name.into()])
        };
        for name in ["Pair", "Unit"] {
            assert!(create(name).is_err(), "{name}");
        }
        for name in ["local", "Record"] {
            assert!(create(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn checks_whole_identifier_arity_and_local_namespace() -> Result<(), String> {
        let source = "impl T { const r#reset: usize = 0; fn café() {} }";
        for name in [
            "reset",
            "r#reset",
            "cafe\u{301}",
            "fn",
            "gen",
            "r#self",
            "_",
            "x() {}",
            "x ",
            "",
        ] {
            assert!(
                Component::prepare(
                    source.as_bytes().into(),
                    Some(0),
                    FUNCTION.into(),
                    vec![name.into()]
                )
                .is_err(),
                "{name}"
            );
        }
        for args in [vec![], vec!["a".into(), "b".into()]] {
            assert!(
                Component::prepare(source.as_bytes().into(), Some(0), FUNCTION.into(), args)
                    .is_err()
            );
        }
        let result = Component::prepare(
            b"impl T {}".into(),
            Some(0),
            FUNCTION.into(),
            vec!["f".into()],
        )?;
        assert_eq!(result.bytes, b"\n    fn f() {}\n");
        Ok(())
    }
}
