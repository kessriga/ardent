use syn::{Expr, Path, Receiver, Type, WherePredicate};

use super::valid_identifier;

/// The enclosing declaration determines whether an item needs a definition or a signature.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Form {
    Definition,
    Trait,
    Foreign,
    Tuple,
}

pub(super) fn inputs(child: &str, form: Form) -> &'static [&'static str] {
    match (child, form) {
        ("field", Form::Tuple) | ("inherent-impl", _) => &["declared-type"],
        ("parameter" | "field", _) | ("type", Form::Definition) => &["name", "declared-type"],
        ("static", Form::Foreign) | ("const", Form::Trait) => &["name", "declared-type"],
        ("const" | "static", _) => &["name", "declared-type", "initializer"],
        ("union", _) => &["name", "field-name", "declared-type"],
        ("trait-impl", _) => &["trait", "declared-type"],
        ("receiver", _) => &["receiver-form"],
        ("generic" | "where-predicate", _) => &["declaration"],
        ("extern", _) => &["abi"],
        ("attribute", _) => &["meta"],
        ("doc-comment", _) => &["content"],
        _ => &["name"],
    }
}

pub(super) fn constraint(child: &str, argument: &str) -> Option<&'static str> {
    Some(match (child, argument) {
        ("rust.fn", "name") => "One Rust identifier whose value name is available in this block",
        (_, "name" | "field-name") => "One Rust identifier available in the selected parent",
        (_, "declared-type") => "One Rust type, such as u32 or Result<u32, E>",
        (_, "initializer") => "One Rust expression",
        (_, "trait") => "One Rust trait path",
        (_, "receiver-form") => "One method receiver, such as &mut self",
        ("rust.generic", "declaration") => "One type, lifetime or const generic parameter",
        ("rust.where-predicate", "declaration") => "One Rust where predicate",
        (_, "abi") => "An ABI name without quotes, such as C",
        (_, "meta") => "The contents of a single Rust attribute",
        (_, "content") => "One line of documentation",
        _ => return None,
    })
}

pub(super) fn render(child: &str, form: Form, args: &[String]) -> Result<String, String> {
    let inputs = inputs(child, form);
    if inputs.len() != args.len() {
        return Err(format!("rust.{child} requires {}", inputs.join(", ")));
    }
    for (arg, value) in inputs.iter().zip(args) {
        let valid = match *arg {
            "name" | "field-name" => valid_identifier(value),
            "declared-type" => syn::parse_str::<Type>(value).is_ok(),
            "trait" => syn::parse_str::<Path>(value).is_ok(),
            "initializer" => syn::parse_str::<Expr>(value).is_ok(),
            "receiver-form" => syn::parse_str::<Receiver>(value).is_ok(),
            // The parsed generic determines its position and duplicate-name check during insertion.
            "declaration" if child == "generic" => true,
            "declaration" => syn::parse_str::<WherePredicate>(value).is_ok(),
            "meta" => syn::parse_str::<syn::Meta>(value).is_ok(),
            "abi" => value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "content" => !value.contains(['\r', '\n']),
            _ => false,
        };
        if !valid || value.is_empty() || value.trim() != value {
            return Err(format!("invalid {arg} for rust.{child}"));
        }
    }
    let first = &args[0];
    Ok(match child {
        "mod" | "struct" | "enum" | "trait" => format!("{child} {first} {{}}"),
        "union" => format!("union {first} {{ {}: {} }}", args[1], args[2]),
        "inherent-impl" => format!("impl {first} {{}}"),
        "trait-impl" => format!("impl {first} for {} {{}}", args[1]),
        "extern" => format!("unsafe extern \"{first}\" {{}}"),
        "fn" if form == Form::Definition => format!("fn {first}() {{}}"),
        "fn" => format!("fn {first}();"),
        "macro" => format!("macro_rules! {first} {{ () => {{}} }}"),
        "const" | "static" if args.len() == 3 => {
            format!("{child} {first}: {} = {};", args[1], args[2])
        }
        "const" | "static" => format!("{child} {first}: {};", args[1]),
        "type" if form == Form::Definition => format!("type {first} = {};", args[1]),
        "type" => format!("type {first};"),
        "field" if form == Form::Tuple => first.clone(),
        "field" | "parameter" => format!("{first}: {}", args[1]),
        "variant" | "receiver" | "generic" | "where-predicate" | "attribute" | "doc-comment" => {
            first.clone()
        }
        _ => return Err(format!("unknown Rust child {child}")),
    })
}

impl ardent_format_guest::creation_arguments::Guest for super::Component {
    fn describe(
        _source: Vec<u8>,
        _parent: Option<u32>,
        child_type: String,
        argument: String,
    ) -> Option<ardent_format_guest::creation_arguments::Metadata> {
        use ardent_format_guest::creation_arguments::{Metadata, ValueType};
        let child = child_type.strip_prefix("rust.")?;
        let description = match argument.as_str() {
            "name" => format!(
                "The name of the {}",
                match child {
                    "fn" => "function",
                    "mod" => "module",
                    "const" => "constant",
                    "type" => "type",
                    kind => kind,
                }
            ),
            "field-name" => "The name of the union’s first field".into(),
            "declared-type" if child == "union" => "The type of the union’s first field".into(),
            "declared-type" if matches!(child, "inherent-impl" | "trait-impl") => {
                "The type that receives the implementation".into()
            }
            "declared-type" => "The type written in the declaration".into(),
            "trait" => "The trait to implement".into(),
            "abi" => "The calling convention for this extern block".into(),
            "declaration" if child == "generic" => "The generic parameter declaration".into(),
            "declaration" => "The predicate to add to the where clause".into(),
            "meta" => "The contents of the attribute brackets".into(),
            "content" => "The text of the documentation comment".into(),
            "receiver-form" => "The self parameter as written in the method signature".into(),
            "initializer" => "The expression that supplies the initial value".into(),
            _ => return None,
        };
        Some(Metadata {
            description,
            value_type: ValueType::Text,
            constraint: constraint(&child_type, &argument).map(String::from),
        })
    }
}
