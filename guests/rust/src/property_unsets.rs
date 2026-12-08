use std::ops::Range;

use ardent_format_guest::property_unsets::{Delimiters, Guest, Removal};
use tree_sitter::Node;

use super::{Component, ENGINE, properties};

impl Guest for Component {
    fn syntax() -> Vec<Delimiters> {
        [
            ("rust.vis-item.visibility", ""),
            ("rust.fn.return-type", "->"),
            ("rust.generic.bound", ":"),
            ("rust.generic.declared-type", "="),
        ]
        .into_iter()
        .map(|(property, prefix)| Delimiters {
            property: property.into(),
            prefix: prefix.into(),
            suffix: String::new(),
        })
        .collect()
    }

    fn discover(source: Vec<u8>) -> Result<Vec<Removal>, String> {
        let groups = ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .collect(&source, |index, kind, node, _| {
                    let removals = ranges(kind, node, &source);
                    (!removals.is_empty()).then_some((index, removals))
                })
                .map_err(|error| error.to_string())
        })?;
        let mut removals = Vec::new();
        for (node, ranges) in groups {
            for (property, span, value) in ranges {
                removals.push(Removal {
                    node,
                    property: property.into(),
                    start: u32::try_from(span.start).map_err(|_| "source exceeds offset limit")?,
                    value_start: u32::try_from(value.start)
                        .map_err(|_| "source exceeds offset limit")?,
                    value_end: u32::try_from(value.end)
                        .map_err(|_| "source exceeds offset limit")?,
                    end: u32::try_from(span.end).map_err(|_| "source exceeds offset limit")?,
                });
            }
        }
        Ok(removals)
    }
}

fn ranges(
    kind: &str,
    node: Node<'_>,
    source: &[u8],
) -> Vec<(&'static str, Range<usize>, Range<usize>)> {
    let mut ranges = Vec::new();
    if let Some(mut span) = properties::visibility_range(kind, node).filter(|r| !r.is_empty()) {
        let value = span.clone();
        while matches!(source.get(span.end), Some(b' ' | b'\t')) {
            span.end += 1;
        }
        ranges.push(("rust.vis-item.visibility", span, value));
    }
    if kind == "fn"
        && let Some(ty) = node.child_by_field_name("return_type")
        && let Some(span) = with_delimiter(ty.prev_sibling(), "->", ty.byte_range(), source)
    {
        ranges.push(("rust.fn.return-type", span, ty.byte_range()));
    }
    if kind == "generic" {
        if let Some(bounds) = node.child_by_field_name("bounds")
            && let Some(terms) = properties::bound_range(node)
            && let Some(span) = with_delimiter(bounds.child(0), ":", terms.clone(), source)
        {
            ranges.push(("rust.generic.bound", span, terms));
        }
        if let Some(ty) = node.child_by_field_name("default_type")
            && !has_earlier_default(node)
            && let Some(span) = with_delimiter(ty.prev_sibling(), "=", ty.byte_range(), source)
        {
            ranges.push(("rust.generic.declared-type", span, ty.byte_range()));
        }
    }
    ranges
}

fn has_earlier_default(node: Node<'_>) -> bool {
    std::iter::successors(node.prev_named_sibling(), Node::prev_named_sibling).any(|param| {
        param.child_by_field_name("default_type").is_some()
            || param.child_by_field_name("value").is_some()
    })
}

fn with_delimiter(
    delimiter: Option<Node<'_>>,
    token: &str,
    value: Range<usize>,
    source: &[u8],
) -> Option<Range<usize>> {
    let delimiter = delimiter.filter(|node| node.kind() == token)?;
    // A comment between the delimiter and the property belongs to neither.
    if !source
        .get(delimiter.end_byte()..value.start)?
        .iter()
        .all(u8::is_ascii_whitespace)
    {
        return None;
    }
    let mut start = delimiter.start_byte();
    while start > 0 && matches!(source.get(start - 1), Some(b' ' | b'\t')) {
        start -= 1;
    }
    Some(start..value.end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn discovered(source: &str) -> Vec<Removal> {
        <Component as Guest>::discover(source.as_bytes().to_vec()).expect("valid Rust outline")
    }

    fn removed_text<'a>(source: &'a str, removal: &Removal) -> &'a str {
        &source[removal.start as usize..removal.end as usize]
    }

    #[test]
    fn removes_only_written_optional_properties_and_their_punctuation() {
        let source = "pub(crate) fn café<'a: 'static, T: Copy>(t: T) -> Option<T> { None }\nstruct Pair(pub u8, u8);";
        let removals = discovered(source);
        let observed: Vec<_> = removals
            .iter()
            .map(|r| (r.property.as_str(), removed_text(source, r)))
            .collect();
        assert_eq!(
            observed,
            [
                ("rust.vis-item.visibility", "pub(crate) "),
                ("rust.fn.return-type", " -> Option<T>"),
                ("rust.generic.bound", ": 'static"),
                ("rust.generic.bound", ": Copy"),
                ("rust.vis-item.visibility", "pub "),
            ]
        );
        for removal in &removals {
            let mut edited = source.to_owned();
            edited.replace_range(removal.start as usize..removal.end as usize, "");
            assert!(syn::parse_file(&edited).is_ok(), "{edited}");
            assert!(
                discovered(&edited).iter().all(|other| {
                    other.node != removal.node || other.property != removal.property
                })
            );
        }
    }

    #[test]
    fn retains_comments_outside_values_and_required_types() {
        let source = "pub /*keep*/ fn f<T: /*bound note*/ Copy, const N: usize>(v: T) -> /*return note*/ T { v }";
        let removals = discovered(source);
        assert_eq!(removals.len(), 1);
        assert_eq!(removed_text(source, &removals[0]), "pub ");
        assert!(discovered("type A = u8; const N: usize = 0; struct S { x: u8 }").is_empty());
    }

    #[test]
    fn generic_default_removal_preserves_required_parameter_order() {
        let source = "struct S<T: Copy = u8, U = Vec<T>>(T, U);";
        let mut parser = tree_sitter::Parser::new();
        parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .expect("Rust grammar");
        let tree = parser.parse(source, None).expect("syntax tree");
        let params = tree
            .root_node()
            .named_child(0)
            .expect("struct")
            .child_by_field_name("type_parameters")
            .expect("generics");
        let t = ranges(
            "generic",
            params.named_child(0).expect("T"),
            source.as_bytes(),
        );
        assert_eq!(t.len(), 2);
        assert_eq!(t[1].0, "rust.generic.declared-type");
        assert_eq!(&source[t[1].1.clone()], " = u8");
        assert!(
            ranges(
                "generic",
                params.named_child(1).expect("U"),
                source.as_bytes()
            )
            .is_empty()
        );
    }
}
