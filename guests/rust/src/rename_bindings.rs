use std::collections::BTreeSet;

use ardent_format_guest::{self as guest, rename_bindings::Guest};
use tree_sitter::Node;

use super::{Component, actions::names};

mod format_captures;

impl Guest for Component {
    fn check(
        source: Vec<u8>,
        identifier_start: u32,
        new_name: String,
        references: Vec<u32>,
    ) -> Result<(), String> {
        let tree = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), &source)
            .map_err(|error| error.to_string())?;
        let start = identifier_start as usize;
        if start >= source.len() {
            return Err("Cannot locate the selected parameter binding".into());
        }
        let identifier = tree
            .root_node()
            .named_descendant_for_byte_range(start, start + 1)
            .filter(|node| node.start_byte() == start && node.kind() == "identifier")
            .ok_or("Cannot locate the selected parameter binding")?;
        let parameter = std::iter::successors(identifier.parent(), Node::parent)
            .find(|node| matches!(node.kind(), "parameter" | "variadic_parameter"))
            .ok_or("Cannot locate the parameter")?;
        names::check_parameter_rename(parameter, &source, &new_name)?;
        let Some(body) = parameter
            .parent()
            .and_then(|parameters| parameters.parent())
            .and_then(|owner| owner.child_by_field_name("body"))
        else {
            return Ok(());
        };
        let old = identifier
            .utf8_text(&source)
            .map_err(|error| error.to_string())?;

        if names::same(old, &new_name) {
            return Ok(());
        }
        let bindings = [old, new_name.as_str()];
        let references: BTreeSet<_> = references.into_iter().collect();
        let mut conflict = None;
        guest::highlighting::visit(&tree, |node| {
            if conflict.is_some()
                || node.end_byte() <= body.start_byte()
                || node.start_byte() >= body.end_byte()
            {
                return false;
            }
            // Nested items cannot capture this function's parameter.
            if node.start_byte() >= body.start_byte()
                && matches!(
                    node.kind(),
                    "function_item"
                        | "impl_item"
                        | "mod_item"
                        | "trait_item"
                        | "const_item"
                        | "static_item"
                )
            {
                return false;
            }
            let suspect = match node.kind() {
                "identifier" if !references.contains(&(node.start_byte() as u32)) => {
                    node.utf8_text(&source)
                        .is_ok_and(|word| bindings.iter().any(|binding| names::same(binding, word)))
                        && bare_name(node)
                        && !format_captures::named_argument(node, &source)
                }
                "string_literal" | "raw_string_literal" => {
                    format_captures::unresolved(node, &source, &bindings, &references)
                }
                _ => false,
            };
            if suspect && in_macro_expansion(node) {
                conflict = Some(node.start_position());
            }
            true
        });
        if let Some(position) = conflict {
            return Err(format!(
                "Cannot verify a local macro's use of the parameter name at {}:{}",
                position.row + 1,
                position.column + 1
            ));
        }
        Ok(())
    }
}

fn bare_name(node: Node<'_>) -> bool {
    !node
        .prev_sibling()
        .is_some_and(|token| matches!(token.kind(), "." | "::" | "'"))
        && !node
            .next_sibling()
            .is_some_and(|token| matches!(token.kind(), ":" | "::" | "!"))
}

fn in_macro_expansion(node: Node<'_>) -> bool {
    std::iter::successors(node.parent(), Node::parent)
        .find(|ancestor| ancestor.kind() == "macro_rule")
        .and_then(|rule| rule.child_by_field_name("right"))
        .is_some_and(|expansion| {
            expansion.start_byte() <= node.start_byte() && node.end_byte() <= expansion.end_byte()
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(body: &str, name: &str, new: &str) -> Result<(), String> {
        let source = format!(
            "fn demo({name}: usize) {{ macro_rules! text {{ () => {{{body}}} }} text!(); }}"
        );
        Component::check(source.into_bytes(), 8, new.into(), vec![8])
    }

    #[test]
    fn recognizes_implicit_format_captures_in_macro_expansions() {
        for expression in [
            r#"format!("{n}")"#,
            r##"std::format!(r#"{n}"#)"##,
            r#"format_args!("{other:>0n$.1}", other = 1.0)"#,
            r#"::std::format!("{:.*} {:.n$}", 2, 1.0, 1.0)"#,
            r#"write!(&mut dst, "{:n$}", "")"#,
            r#"assert_eq!(1, 2, "{n}")"#,
            r#"std::println!("\u{7b}n}")"#,
        ] {
            assert!(
                check(expression, "n", "v").is_err_and(|e| e.contains("local macro")),
                "{expression}"
            );
        }
        assert!(check("format!(\"{e\u{301}}\")", "é", "v").is_err());
    }

    #[test]
    fn leaves_plain_strings_escaped_braces_and_explicit_format_arguments_alone() {
        for expression in [
            r#"let s = "{n}"; /* format!("{n}") */ s"#,
            r#"format!("{{n}}")"#,
            r#"format!("{}", "{n}")"#,
            r#"format!("{n:>n$}", n = 2)"#,
            r#"format!("{item:>n0$}", item = 2, n0 = 3)"#,
            r#"some_macro!("{n}")"#,
        ] {
            assert!(check(expression, "n", "v").is_ok(), "{expression}");
        }
        assert!(check("()", "n", "r#n").is_ok());
    }
}
