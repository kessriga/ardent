use std::ops::Range;

use ardent_format_guest::deletion::{Extent, Guest};
use tree_sitter::Node;

use super::{Component, ENGINE};

impl Guest for Component {
    fn removal(source: Vec<u8>, node: u32) -> Result<Option<Extent>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .removal(&source, node, |syntax, span| {
                    Some(removal(&source, syntax, span))
                })
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(target_arch = "wasm32")]
ardent_format_guest::deletion::export!(Component with_types_in ardent_format_guest::deletion);

fn removal(source: &[u8], syntax: Node<'_>, mut span: Range<usize>) -> Range<usize> {
    // Attributes and doc comments are siblings of list entries and never own the entry's comma.
    if !matches!(
        syntax.kind(),
        "attribute_item" | "line_comment" | "block_comment"
    ) && syntax.parent().is_some_and(|parent| {
        matches!(
            parent.kind(),
            "field_declaration_list"
                | "ordered_field_declaration_list"
                | "enum_variant_list"
                | "type_parameters"
                | "parameters"
                | "where_clause"
        )
    }) {
        span = with_separator(source, syntax, span);
    }
    let indent = |b: &u8| matches!(b, b' ' | b'\t');
    if syntax.kind() == "where_predicate"
        && syntax
            .parent()
            .is_some_and(|clause| clause.end_byte() == span.end)
        && let Some(keyword) = syntax.prev_sibling().filter(|n| n.kind() == "where")
        && source[keyword.end_byte()..span.start].iter().all(indent)
    {
        return keyword.end_byte()..span.end;
    }
    let start = source[..span.start]
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let tail = span.end + source[span.end..].iter().take_while(|b| indent(b)).count();
    if source[start..span.start].iter().all(indent) {
        if source[span.clone()].ends_with(b"\n") {
            return start..span.end;
        }
        let rest = &source[tail..];
        if rest.starts_with(b"\r\n") {
            return start..tail + 2;
        }
        if rest.starts_with(b"\n") {
            return start..tail + 1;
        }
        if rest.is_empty() {
            return start..tail;
        }
    }
    if source.get(span.end.saturating_sub(1)) == Some(&b',')
        && span.start > 0
        && indent(&source[span.start - 1])
    {
        span.end = tail;
    }
    span
}

fn with_separator(source: &[u8], syntax: Node<'_>, mut span: Range<usize>) -> Range<usize> {
    if let Some(comma) = syntax
        .next_sibling()
        .filter(|sibling| sibling.kind() == ",")
        && source
            .get(span.end..comma.start_byte())
            .is_some_and(|gap| gap.iter().all(u8::is_ascii_whitespace))
    {
        span.end = comma.end_byte();
    } else if let Some(comma) = std::iter::successors(syntax.prev_sibling(), |n| n.prev_sibling())
        .find(|n| n.end_byte() <= span.start)
        .filter(|n| n.kind() == ",")
        && source[comma.end_byte()..span.start]
            .iter()
            .all(u8::is_ascii_whitespace)
    {
        span.start = comma.start_byte();
    }
    span
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::scanner::Guest as Scanner;

    fn remove(text: &str, kind: &str, occurrence: usize) -> Result<String, String> {
        let nodes = Component::scan(text.as_bytes().into()).map_err(|e| format!("{e:?}"))?;
        let (index, _) = nodes
            .iter()
            .enumerate()
            .filter(|(_, n)| n.kind == kind)
            .nth(occurrence)
            .ok_or("missing node")?;
        let extent =
            Component::removal(text.as_bytes().into(), index as u32)?.ok_or("missing extent")?;
        Ok(format!(
            "{}{}",
            &text[..extent.start as usize],
            &text[extent.end as usize..]
        ))
    }

    #[test]
    fn removes_complete_annotated_items_and_their_own_line() -> Result<(), String> {
        let text = "// Keep.\r\n/// Doc.\r\n#[inline]\r\nfn f() { g() }\r\nfn g() { f() }\r\n";
        assert_eq!(remove(text, "fn", 0)?, "// Keep.\r\nfn g() { f() }\r\n");
        for (kind, item) in [
            ("impl", "impl S { fn f() {} fn g() {} }"),
            ("struct", "struct S { x: u8 }"),
            ("mod", "mod m { fn f() {} }"),
        ] {
            assert_eq!(
                remove(
                    &format!("mod outer {{\n    {item}\n}}"),
                    kind,
                    usize::from(kind == "mod")
                )?,
                "mod outer {\n}"
            );
        }
        Ok(())
    }

    #[test]
    fn removes_a_middle_fields_separator() -> Result<(), String> {
        assert_eq!(
            remove("struct P { x: u8, y: u8, z: u8 }", "field", 1)?,
            "struct P { x: u8, z: u8 }"
        );
        assert_eq!(
            remove("struct P { x: u8, y: u8 /* keep */, z: u8 }", "field", 1)?,
            "struct P { x: u8 /* keep */, z: u8 }"
        );
        Ok(())
    }
}
