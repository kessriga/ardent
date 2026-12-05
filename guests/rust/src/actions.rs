use ardent_format_guest::actions::{Argument, Grant, Guest, Insertion, Signature};
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

use super::{Component, ENGINE, parameters, tags};
use declaration::Form;

mod declaration;
mod insertion;

pub(super) fn constraint(child: &str, argument: &str) -> Option<&'static str> {
    declaration::constraint(child, argument)
}

const SCOPES: &[&str] = &["file", "mod", "body"];
const ITEMS: &[&str] = &[
    "fn",
    "mod",
    "inherent-impl",
    "trait-impl",
    "trait",
    "struct",
    "enum",
    "union",
    "const",
    "static",
    "type",
    "macro",
    "extern",
];
const ASSOCIATED: &[&str] = &["fn", "const", "type"];
const ANNOTATED: &[&str] = &[
    "file",
    "body",
    "mod",
    "inherent-impl",
    "trait-impl",
    "trait",
    "fn",
    "struct",
    "enum",
    "union",
    "const",
    "static",
    "type",
    "macro",
    "extern",
    "field",
    "variant",
    "generic",
    "parameter",
];
const LISTS: &[(&str, &[&str])] = &[
    ("struct", &["field"]),
    ("union", &["field"]),
    ("variant", &["field"]),
    ("enum", &["variant"]),
    ("params", &["parameter", "receiver"]),
    ("generic-params", &["generic"]),
    ("where", &["where-predicate"]),
];

fn pairs() -> impl Iterator<Item = (&'static str, &'static str)> {
    SCOPES
        .iter()
        .flat_map(|p| ITEMS.iter().map(move |c| (*p, *c)))
        .chain(
            ["inherent-impl", "trait"]
                .into_iter()
                .flat_map(|p| ASSOCIATED.iter().map(move |c| (p, *c))),
        )
        .chain(["fn", "static", "type"].into_iter().map(|c| ("extern", c)))
        .chain(
            LISTS
                .iter()
                .flat_map(|(p, cs)| cs.iter().map(move |c| (*p, *c))),
        )
        .chain(ANNOTATED.iter().flat_map(|p| {
            ["attribute", "doc-comment"]
                .into_iter()
                .map(move |c| (*p, c))
        }))
}

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        pairs()
            .map(|(owner, child)| Grant {
                owner: owner.into(),
                child_type: format!("rust.{child}"),
            })
            .collect()
    }

    fn signatures(source: Vec<u8>, parent: Option<u32>) -> Result<Vec<Signature>, String> {
        Ok(with_target(&source, parent, |target| {
            target
                .choices()
                .map(|child| Signature {
                    child_type: format!("rust.{child}"),
                    arguments: declaration::inputs(child, target.form())
                        .iter()
                        .map(|name| Argument {
                            name: (*name).into(),
                            required: true,
                        })
                        .collect(),
                })
                .collect()
        })?
        .unwrap_or_default())
    }

    fn prepare(
        source: Vec<u8>,
        parent: Option<u32>,
        child_type: String,
        arguments: Vec<String>,
    ) -> Result<Insertion, String> {
        let child = child_type
            .strip_prefix("rust.")
            .ok_or("unknown Rust child type")?;
        with_target(&source, parent, |target| {
            if !target.choices().any(|choice| choice == child) {
                return Err(format!("cannot create {child_type} at this location"));
            }
            let declaration = declaration::render(child, target.form(), &arguments)?;
            target.insert(&source, child, &declaration, &arguments)
        })?
        .ok_or("missing parent")?
    }
}

pub(super) fn valid_identifier(name: &str) -> bool {
    let spelling = name.strip_prefix("r#").unwrap_or(name);
    !spelling
        .chars()
        .any(|c| c.is_ascii() && !(c.is_ascii_alphanumeric() || c == '_'))
        && name != "gen"
        && syn::parse_str::<syn::Ident>(name).is_ok_and(|ident| ident == name)
}

struct Target<'a, 'tree> {
    tag: &'a str,
    syntax: Option<Node<'tree>>,
    start: usize,
}

fn with_target<T>(
    source: &[u8],
    parent: Option<u32>,
    read: impl FnOnce(Target<'_, '_>) -> T,
) -> Result<Option<T>, String> {
    ENGINE.with(|engine| {
        engine
            .as_ref()
            .map_err(ToString::to_string)?
            .with_target(source, parent, |kind, syntax, span| {
                let tag = match (kind, syntax) {
                    ("impl", Some(node)) => tags::impl_type(node),
                    _ => kind,
                };
                read(Target {
                    tag,
                    syntax,
                    start: span.start,
                })
            })
            .map_err(|err| err.to_string())
    })
}

impl<'tree> Target<'_, 'tree> {
    fn container(&self) -> Option<Node<'tree>> {
        let node = self.syntax?;
        match self.tag {
            "file" | "body" | "params" | "generic-params" | "where" => Some(node),
            _ => node.child_by_field_name("body"),
        }
    }

    fn form(&self) -> Form {
        match self.tag {
            "trait" => Form::Trait,
            "extern" => Form::Foreign,
            _ if self
                .container()
                .is_some_and(|n| n.kind() == "ordered_field_declaration_list") =>
            {
                Form::Tuple
            }
            _ => Form::Definition,
        }
    }

    fn choices(&self) -> impl Iterator<Item = &'static str> + '_ {
        pairs().filter_map(|(parent, child)| {
            if parent != self.tag {
                return None;
            }
            let eligible = match child {
                "receiver" => self.syntax.is_some_and(can_accept_receiver),
                "attribute" | "doc-comment" => self.syntax.is_some(),
                "generic" | "where-predicate" => true,
                _ => self.container().is_some(),
            };
            eligible.then_some(child)
        })
    }

    fn insert(
        &self,
        source: &[u8],
        child: &str,
        text: &str,
        args: &[String],
    ) -> Result<Insertion, String> {
        if matches!(child, "attribute" | "doc-comment") {
            return self.annotation(source, child, text);
        }
        if child == "generic" {
            return self.insert_generic(source, text);
        }
        let Some(container) = self.container() else {
            let content = match child {
                "where-predicate" => format!(" where {text} "),
                _ => return Err("missing written body".into()),
            };
            return insertion::at(self.start, content);
        };
        if declaration::inputs(child, self.form()).first() == Some(&"name") {
            check_name(container, source, child, &args[0])?;
        }
        match self.tag {
            "where" | "params" | "generic-params" | "enum" | "struct" | "union" | "variant" => {
                insertion::in_list(container, source, child, text)
            }
            "file" => insertion::end_of_file(source, text),
            "body" => insertion::in_function_body(container, source, text),
            _ => insertion::append_block(container, source, text),
        }
    }
    fn insert_generic(&self, source: &[u8], text: &str) -> Result<Insertion, String> {
        use syn::GenericParam;
        let parameter =
            syn::parse_str::<GenericParam>(text).map_err(|_| "expected one generic parameter")?;
        let (ident, prefix) = match &parameter {
            GenericParam::Lifetime(p) => (&p.lifetime.ident, "'"),
            GenericParam::Type(p) => (&p.ident, ""),
            GenericParam::Const(p) => (&p.ident, ""),
        };
        let name = ident.to_string();
        if !valid_identifier(&name) {
            return Err("invalid generic parameter name".into());
        }
        let Some(container) = self.syntax else {
            return insertion::at(self.start, format!("<{text}>"));
        };
        check_name(container, source, "generic", &format!("{prefix}{name}"))?;
        if matches!(parameter, GenericParam::Lifetime(_)) {
            insertion::prepend_list(container, text)
        } else {
            insertion::in_list(container, source, "generic", text)
        }
    }

    fn annotation(&self, source: &[u8], child: &str, text: &str) -> Result<Insertion, String> {
        let inner = matches!(self.tag, "file" | "body");
        let annotation = match (child, inner) {
            ("attribute", true) => format!("#![{text}]"),
            ("attribute", false) => format!("#[{text}]"),
            (_, true) => format!("//! {text}"),
            (_, false) => format!("/// {text}"),
        };
        let offset = match self.tag {
            "file" => self
                .syntax
                .and_then(|root| root.named_child(0))
                .filter(|first| first.kind() == "shebang")
                .map_or_else(
                    || {
                        if source.starts_with(b"\xef\xbb\xbf") {
                            3
                        } else {
                            0
                        }
                    },
                    |line| line.end_byte(),
                ),
            "body" => self
                .syntax
                .and_then(|n| n.child(0))
                .ok_or("missing opening brace")?
                .end_byte(),
            _ => self.start,
        };
        let annotation = if offset == source.len() && offset > 0 && source[offset - 1] != b'\n' {
            format!("{}{annotation}", insertion::newline(source, offset))
        } else {
            annotation
        };
        insertion::prefix_line(source, offset, &annotation)
    }
}

fn can_accept_receiver(params: Node<'_>) -> bool {
    let owner = params
        .parent()
        .and_then(|f| f.parent())
        .and_then(|list| list.parent());
    owner.is_some_and(|n| matches!(n.kind(), "impl_item" | "trait_item"))
        && !params
            .named_children(&mut params.walk())
            .any(parameters::is_receiver)
}

fn check_name(container: Node<'_>, source: &[u8], child: &str, name: &str) -> Result<(), String> {
    let in_namespace = |node: Node<'_>| match child {
        "fn" | "const" | "static" => match node.kind() {
            "function_item" | "function_signature_item" | "const_item" | "static_item" => true,
            "struct_item" => node
                .child_by_field_name("body")
                .is_none_or(|n| n.kind() == "ordered_field_declaration_list"),
            _ => false,
        },
        "mod" | "struct" | "enum" | "union" | "type" | "trait" => matches!(
            node.kind(),
            "mod_item"
                | "struct_item"
                | "enum_item"
                | "union_item"
                | "type_item"
                | "associated_type"
                | "trait_item"
        ),
        "macro" => node.kind() == "macro_definition",
        "generic" => matches!(
            node.kind(),
            "type_parameter" | "lifetime_parameter" | "const_parameter"
        ),
        "field" => node.kind() == "field_declaration",
        "variant" => node.kind() == "enum_variant",
        "parameter" => matches!(node.kind(), "parameter" | "variadic_parameter"),
        _ => false,
    };
    let spelling = name.strip_prefix("r#").unwrap_or(name);
    for member in container
        .named_children(&mut container.walk())
        .filter(|n| in_namespace(*n))
    {
        if let Some(existing) = member
            .child_by_field_name("name")
            .or_else(|| member.child_by_field_name("pattern"))
            .and_then(|n| n.utf8_text(source).ok())
            && existing
                .strip_prefix("r#")
                .unwrap_or(existing)
                .nfc()
                .eq(spelling.nfc())
        {
            return Err(format!("name {name} is already in use in this block"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod coverage;

#[cfg(test)]
const FUNCTION: &str = "rust.fn";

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
        assert!(
            !Component::signatures(source.to_vec(), Some(2))?
                .iter()
                .any(|s| s.child_type == FUNCTION)
        );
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
