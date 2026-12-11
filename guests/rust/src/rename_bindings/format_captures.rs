use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::actions::names;

/// The argument containing the format template differs for writers and assertions.
fn template_index(arguments: Node<'_>, source: &[u8]) -> Option<usize> {
    if arguments.kind() != "token_tree" {
        return None;
    }
    let bang = previous_token(arguments)?;
    if bang.kind() != "!" {
        return None;
    }
    match previous_token(bang)?.utf8_text(source).ok()? {
        "format" | "format_args" | "format_args_nl" | "const_format_args" | "print" | "println"
        | "eprint" | "eprintln" | "panic" | "unreachable" | "todo" | "unimplemented" => Some(0),
        "write" | "writeln" | "assert" | "debug_assert" => Some(1),
        "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => Some(2),
        _ => None,
    }
}

fn previous_token(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(node.prev_sibling(), Node::prev_sibling).find(|node| !node.is_extra())
}

fn next_token(node: Node<'_>) -> Option<Node<'_>> {
    std::iter::successors(node.next_sibling(), Node::next_sibling).find(|node| !node.is_extra())
}

fn literal_argument(node: Node<'_>, arguments: Node<'_>, template: usize) -> bool {
    let index = arguments
        .children(&mut arguments.walk())
        .take_while(|child| *child != node)
        .filter(|child| child.kind() == ",")
        .count();
    index == template
        && previous_token(node).is_some_and(|token| matches!(token.kind(), "(" | "[" | "{" | ","))
        && next_token(node).is_some_and(|token| matches!(token.kind(), ")" | "]" | "}" | ","))
}

pub(super) fn named_argument(node: Node<'_>, source: &[u8]) -> bool {
    previous_token(node).is_some_and(|token| token.kind() == ",")
        && next_token(node).is_some_and(|token| token.kind() == "=")
        && node
            .parent()
            .and_then(|arguments| template_index(arguments, source))
            .is_some()
}

pub(super) fn unresolved(
    node: Node<'_>,
    source: &[u8],
    bindings: &[&str],
    reported: &BTreeSet<u32>,
) -> bool {
    let Some(arguments) = node.parent() else {
        return false;
    };
    let Some(template) = template_index(arguments, source) else {
        return false;
    };
    if !literal_argument(node, arguments, template) {
        return false;
    }
    let explicit: Vec<_> = std::iter::successors(node.next_sibling(), Node::next_sibling)
        .filter(|token| token.kind() == "identifier" && named_argument(*token, source))
        .filter_map(|token| token.utf8_text(source).ok())
        .collect();
    let Ok(literal) = node.utf8_text(source) else {
        return false;
    };
    let Ok(parsed) = syn::parse_str::<syn::LitStr>(literal) else {
        return false;
    };
    let template = parsed.value();
    let content_start = literal.find('"').and_then(|i| {
        literal
            .get(i + 1..)?
            .starts_with(&template)
            .then_some(node.start_byte() + i + 1)
    });
    let missing = |word: &str, offset: usize| {
        bindings.iter().any(|binding| names::same(binding, word))
            && !explicit.iter().any(|argument| names::same(argument, word))
            && !content_start.is_some_and(|start| reported.contains(&((start + offset) as u32)))
    };
    has_capture(&template, missing)
}

/// Visit the value and the named width/precision counts in each unescaped placeholder.
fn has_capture(template: &str, missing: impl Fn(&str, usize) -> bool) -> bool {
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        if let Some(after) = rest.strip_prefix('{') {
            rest = after;
            continue;
        }
        let Some((field, after)) = rest.split_once('}') else {
            return false;
        };
        let offset = template.len() - rest.len();
        let (value, spec) = field.split_once(':').unwrap_or((field, ""));
        if missing(value.trim_end(), offset) {
            return true;
        }
        let mut counts = spec;
        while let Some((prefix, tail)) = counts.split_once('$') {
            let count = prefix
                .rsplit(['.', '<', '>', '^', '+', '-', '#'])
                .next()
                .unwrap_or("")
                .trim_start_matches('0');
            let end = offset + field.len() - tail.len() - 1;
            if missing(count, end - count.len()) {
                return true;
            }
            counts = tail;
        }
        rest = after;
    }
    false
}
