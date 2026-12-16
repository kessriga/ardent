use super::{Component, actions::names};
use ardent_format_guest::{
    self as guest,
    move_parameters::{Extent, Guest, Parameter, Substitution},
};

use std::collections::BTreeSet;

#[cfg(target_arch = "wasm32")]
guest::move_parameters::export!(Component with_types_in guest::move_parameters);

impl Guest for Component {
    fn propose(
        source: Vec<u8>,
        selected: Extent,
        parameters: Vec<Parameter>,
        resolved: Vec<Extent>,
    ) -> Vec<Substitution> {
        let Ok(tree) = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), &source) else {
            return vec![];
        };
        let Ok(text) = std::str::from_utf8(&source) else {
            return vec![];
        };
        let mut uses = Vec::new();
        let sites = resolved
            .into_iter()
            .map(|e| (e.start as usize, e.end as usize))
            .collect::<BTreeSet<_>>();
        guest::highlighting::visit(&tree, |node| {
            let range = node.byte_range();
            if range.end <= selected.start as usize || range.start >= selected.end as usize {
                return false;
            }
            if matches!(
                node.kind(),
                "line_comment"
                    | "block_comment"
                    | "attribute_item"
                    | "string_literal"
                    | "raw_string_literal"
            ) {
                return false;
            }
            if matches!(node.kind(), "lifetime" | "identifier" | "type_identifier")
                && sites.contains(&(range.start, range.end))
                && let Some(binding) = parameters.iter().find(|p| {
                    text.get(p.original.start as usize..p.original.end as usize)
                        .zip(text.get(range.clone()))
                        .is_some_and(|(declaration, usage)| names::same(declaration, usage))
                })
            {
                uses.push(Substitution {
                    usage: Extent {
                        start: range.start as u32,
                        end: range.end as u32,
                    },
                    binding: *binding,
                });
                return false;
            }
            true
        });
        uses
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proposes_identifiers_in_bounds_and_code_only() {
        let src=b"impl<T> E<T> { fn duplicate(x:r#T)->T where T: B { /* T */ let _ = \"T\"; let y:T=x; let T=1; y } }";
        let resolved = std::str::from_utf8(src)
            .expect("fixture")
            .match_indices("T")
            .skip(2)
            .take(6)
            .map(|(i, _)| Extent {
                start: if src[..i].ends_with(b"r#") { i - 2 } else { i } as u32,
                end: i as u32 + 1,
            })
            .collect();
        let uses = Component::propose(
            src.to_vec(),
            Extent {
                start: 14,
                end: src.len() as u32,
            },
            vec![Parameter {
                original: Extent { start: 5, end: 6 },
                destination: Extent { start: 0, end: 4 },
            }],
            resolved,
        );
        assert_eq!(uses.len(), 4);
    }
}
