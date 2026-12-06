use ardent_format_guest::{
    WrittenSibling,
    placement::{self, Extent, Guest, Placement},
};

use std::ops::Range;
use tree_sitter::Node;

use super::{Component, ENGINE, parameters};

impl Guest for Component {
    fn payloads(
        source: Vec<u8>,
        siblings: Vec<u32>,
        from: u32,
        to: u32,
    ) -> Result<Option<Placement>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .with_siblings(&source, &siblings, |nodes| {
                    payloads(&source, nodes, from as usize, to as usize)
                })
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(target_arch = "wasm32")]
ardent_format_guest::placement::export!(Component with_types_in ardent_format_guest::placement);

fn payloads(
    source: &[u8],
    nodes: Vec<WrittenSibling<'_>>,
    from: usize,
    to: usize,
) -> Option<Placement> {
    let source_node = nodes.get(from)?;
    // The interval ends at the named sibling. For a before/after placement the insertion
    // slot can be one sibling closer, and both must be in the mover's lexical scope.
    let anchor = if from == 0 {
        nodes.last()?
    } else {
        nodes.first()?
    };
    let owner = source_node.syntax.parent();
    if anchor.syntax.parent() != owner || nodes.get(to)?.syntax.parent() != owner {
        return None;
    }
    if nodes.iter().any(|n| {
        matches!(
            n.kind.as_str(),
            "generic-params" | "params" | "where" | "body"
        )
    }) {
        return None;
    }
    let from_rank = ordering_rank(source_node);
    if nodes[from.min(to)..=from.max(to)]
        .iter()
        .any(|node| ordering_rank(node) != from_rank)
    {
        return None;
    }
    let mut extents: Vec<_> = nodes
        .iter()
        .map(|node| {
            let span = &node.span;
            let bytes = &source[span.clone()];
            let body = bytes
                .strip_suffix(b"\r\n")
                .or_else(|| bytes.strip_suffix(b"\n"))
                .unwrap_or(bytes);
            Extent {
                start: span.start as u32,
                end: (span.start + body.len()) as u32,
            }
        })
        .collect();
    let mut order: Vec<_> = (0..nodes.len()).collect();
    let moved = order.remove(from);
    order.insert(to, moved);
    for (slot, &old) in order.iter().enumerate() {
        if old != slot && nodes[old].syntax.kind() == "line_comment" {
            let tail = &source[extents[slot].end as usize..];
            let line = tail.split(|&b| b == b'\n').next().unwrap_or_default();
            if line.iter().any(|b| !b.is_ascii_whitespace()) {
                // In an inline attribute slot, the moved doc comment needs its own terminating newline.
                extents[old].end = nodes[old].span.end as u32;
            }
        }
    }
    let root = std::iter::successors(Some(source_node.syntax), |n| n.parent()).last()?;
    placement::with_boundaries(extents, from, to, |gap| {
        gap_separator(source, root, gap, from < to)
    })
}

fn gap_separator(
    source: &[u8],
    root: Node<'_>,
    gap: Range<usize>,
    later: bool,
) -> Option<Vec<Extent>> {
    let bytes = &source[gap.clone()];
    let candidate = skip_trivia(source, root, gap.clone());
    let comma = (candidate < gap.end
        && source[candidate] == b','
        && skip_trivia(source, root, candidate + 1..gap.end) == gap.end)
        .then_some(candidate - gap.start);
    let substantive = |(i, b): (usize, &u8)| !b.is_ascii_whitespace() && Some(i) != comma;
    let first = bytes.iter().enumerate().position(substantive)?;
    let last = bytes.iter().enumerate().rposition(substantive)?;
    let padding = if later {
        0..first
    } else {
        let offset = gap.start + last;
        let line_comment =
            comment_at(root, offset).is_some_and(|node| node.kind() == "line_comment");
        let end = if line_comment {
            // Moving this newline away would extend the comment over the following token.
            bytes[last..]
                .iter()
                .position(|&b| b == b'\n')
                .map_or(bytes.len(), |lf| last + lf + 1)
        } else {
            last + 1
        };
        end..bytes.len()
    };
    let mut parts = Vec::new();
    if let Some(i) = comma.filter(|i| !padding.contains(i)) {
        parts.push(placement::extent(gap.start + i..gap.start + i + 1));
    }
    if !padding.is_empty() {
        parts.push(placement::extent(
            gap.start + padding.start..gap.start + padding.end,
        ));
    }
    parts.sort_unstable_by_key(|r| r.start);
    Some(parts)
}

fn comment_at(root: Node<'_>, offset: usize) -> Option<Node<'_>> {
    let token = root.descendant_for_byte_range(offset, offset + 1);
    std::iter::successors(token, |n| n.parent())
        .find(|n| matches!(n.kind(), "line_comment" | "block_comment"))
}

fn skip_trivia(source: &[u8], root: Node<'_>, range: Range<usize>) -> usize {
    let mut at = range.start;
    while at < range.end {
        if source[at].is_ascii_whitespace() {
            at += 1;
        } else if let Some(comment) = comment_at(root, at) {
            at = comment.end_byte().min(range.end);
        } else {
            break;
        }
    }
    at
}

/// Only declarations with the same ordering constraints may cross each other.
pub(super) fn ordering_rank(node: &WrittenSibling<'_>) -> u8 {
    match node.syntax.kind() {
        _ if parameters::is_receiver(node.syntax) => 0,
        "lifetime_parameter" | "inner_attribute_item" => 0,
        "line_comment" | "block_comment" if node.syntax.child_by_field_name("inner").is_some() => 0,
        "variadic_parameter" => 2,
        "type_parameter" | "const_parameter"
            if node.syntax.child_by_field_name("default_type").is_some()
                || node.syntax.child_by_field_name("value").is_some() =>
        {
            2
        }
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::scanner::Guest as Scanner;

    fn ranges(
        text: &str,
        kinds: &[&str],
        from: u32,
        to: u32,
    ) -> Result<Option<Vec<String>>, String> {
        let nodes = Component::scan(text.as_bytes().into()).map_err(|e| format!("{e:?}"))?;
        let indices = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| kinds.contains(&n.kind.as_str()))
            .map(|(i, _)| i as u32)
            .collect();
        Ok(
            Component::payloads(text.as_bytes().into(), indices, from, to)?.map(|v| {
                v.ranges
                    .into_iter()
                    .map(|r| text[r.start as usize..r.end as usize].to_owned())
                    .collect()
            }),
        )
    }

    #[test]
    fn nested_comments_keep_their_commas_and_line_ending() -> Result<(), String> {
        let text = "struct S { a:u8 /* /* , */ x */ , // see Vec<u8>\r\n b:u8 }";
        let nodes = Component::scan(text.as_bytes().into()).map_err(|e| format!("{e:?}"))?;
        let fields = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == "field")
            .map(|(i, _)| i as u32)
            .collect();
        let placement =
            Component::payloads(text.as_bytes().into(), fields, 1, 0)?.ok_or("missing move")?;
        let pieces = placement
            .separator
            .ok_or("missing separator")?
            .into_iter()
            .map(|r| &text[r.start as usize..r.end as usize])
            .collect::<Vec<_>>();
        assert_eq!(pieces, [",", " "]);
        Ok(())
    }

    #[test]
    fn keeps_delimiters_in_slots_and_attached_syntax_in_items() -> Result<(), String> {
        for (text, kinds, expected) in [
            (
                "mod m { /// doc\n#[inline]\nfn f(){} const N:u8=0; }",
                vec!["fn", "const"],
                vec!["/// doc\n#[inline]\nfn f(){}", "const N:u8=0;"],
            ),
            (
                "struct S { a:u8, #[cfg(foo)] b: bool }",
                vec!["field"],
                vec!["a:u8", "#[cfg(foo)] b: bool"],
            ),
            (
                "struct S(pub u8, bool);",
                vec!["field"],
                vec!["pub u8", "bool"],
            ),
            (
                "enum E { A { x:u8 }, B(u8), }",
                vec!["variant"],
                vec!["A { x:u8 }", "B(u8)"],
            ),
            (
                "/// doc\r\n#[inline]\r\nfn f(){}",
                vec!["attribute", "doc-comment"],
                vec!["/// doc", "#[inline]"],
            ),
        ] {
            assert_eq!(
                ranges(text, &kinds, 0, 1)?.ok_or("missing extent")?,
                expected
            );
        }
        Ok(())
    }

    #[test]
    fn line_doc_moved_into_an_inline_attribute_slot_keeps_its_newline() -> Result<(), String> {
        assert_eq!(
            ranges(
                "/// doc\r\n#[inline] fn f(){}",
                &["attribute", "doc-comment"],
                0,
                1
            )?
            .ok_or("missing extent")?,
            ["/// doc\r\n", "#[inline]"]
        );
        Ok(())
    }

    #[test]
    fn supplies_payloads_for_each_written_rust_sequence() -> Result<(), String> {
        for (text, kinds, expected) in [
            (
                "struct A; const K:u8=0;",
                &["struct", "const"][..],
                ["struct A;", "const K:u8=0;"],
            ),
            (
                "fn f(){struct A; const K:u8=0;}",
                &["struct", "const"],
                ["struct A;", "const K:u8=0;"],
            ),
            (
                "trait T{type A; const K:u8;}",
                &["type", "const"],
                ["type A;", "const K:u8;"],
            ),
            (
                "impl T for S{type A=u8; const K:u8=0;}",
                &["type", "const"],
                ["type A=u8;", "const K:u8=0;"],
            ),
            (
                "extern \"C\"{fn f(); static S:u8;}",
                &["fn", "static"],
                ["fn f();", "static S:u8;"],
            ),
            ("union U{x:u8,y:u32}", &["field"], ["x:u8", "y:u32"]),
            ("enum E{V(u16,u8)}", &["field"], ["u16", "u8"]),
            ("enum E{V{x:u8,y:u8}}", &["field"], ["x:u8", "y:u8"]),
            (
                "fn f(x:u8,mut y:u8){}",
                &["parameter"],
                ["x:u8", "mut y:u8"],
            ),
            ("fn f<'a,'b>(){}", &["generic"], ["'a", "'b"]),
            (
                "fn f<T,U>() where T:Copy, U:Sync {}",
                &["where-predicate"],
                ["T:Copy", "U:Sync"],
            ),
            (
                "mod m{//! doc\n#![allow(unused)]\n}",
                &["doc-comment", "attribute"],
                ["//! doc", "#![allow(unused)]"],
            ),
        ] {
            assert_eq!(
                ranges(text, kinds, 0, 1)?.ok_or("missing extent")?,
                expected,
                "{text}"
            );
        }
        Ok(())
    }

    #[test]
    fn rejects_outline_siblings_in_different_lexical_blocks() -> Result<(), String> {
        let text = "fn f() { {struct A;} {struct B;} }";
        assert!(ranges(text, &["struct"], 1, 0)?.is_none());
        let nested = "fn f() { struct A; {struct B;} struct C; }";
        assert!(ranges(nested, &["struct"], 0, 2)?.is_some());
        assert!(ranges(nested, &["struct"], 0, 1)?.is_none());
        Ok(())
    }

    #[test]
    fn rejects_crossing_a_receiver_or_moving_a_lifetime_after_a_type() -> Result<(), String> {
        assert!(ranges("impl S {fn f(&self,x:u8){}}", &["parameter"], 0, 1)?.is_none());
        assert!(
            ranges(
                "impl S {fn f(self: Box<Self>,x:u8){}}",
                &["parameter"],
                0,
                1
            )?
            .is_none()
        );
        assert!(ranges("fn f<'a,T>(x:&'a T){}", &["generic"], 0, 1)?.is_none());
        assert!(ranges("fn f<T,U>(){}", &["generic"], 0, 1)?.is_some());
        Ok(())
    }
}
