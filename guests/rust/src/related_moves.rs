use super::{Component, relocation, semantic_move};
use ardent_format_guest::{
    self as guest,
    related_moves::{
        CallerRequest, Extent, Guest, Kind, Pair, QueryGroup, Repair, RepairRequest, Transfer,
    },
    semantic_move::{Document, Plan, Request},
};
use tree_sitter::Node;

#[cfg(target_arch = "wasm32")]
guest::related_moves::export!(Component with_types_in guest::related_moves);

fn transfer(tree: Node<'_>, target: Node<'_>, Pair { name, block }: Pair) -> Option<Transfer> {
    let id = tree.named_descendant_for_byte_range(name.start as usize, name.end as usize)?;
    let item = id.parent()?;
    if item.child_by_field_name("name")? != id
        || relocation::trait_owner(item)?.kind() != "impl_item"
    {
        return None;
    }
    let owner = target.named_descendant_for_byte_range(block.start as usize, block.end as usize)?;
    if owner.kind() != "impl_item" || !relocation::trait_block(owner) {
        return None;
    }
    Some(Transfer {
        item: Extent {
            start: item.start_byte() as u32,
            end: item.end_byte() as u32,
        },
        insertion: owner
            .child_by_field_name("body")?
            .end_byte()
            .checked_sub(1)? as u32,
    })
}

impl Guest for Component {
    fn query_batch(
        files: Vec<Document>,
        movements: Vec<Request>,
    ) -> Result<Vec<QueryGroup>, String> {
        semantic_move::query_batch(files, movements)
    }

    fn prepare_batch(
        files: Vec<Document>,
        requests: Vec<RepairRequest>,
    ) -> Result<Vec<Plan>, String> {
        semantic_move::prepare_batch(files, requests)
    }

    fn propose(source: Vec<u8>, destination: Vec<u8>, pairs: Vec<Pair>) -> Option<Vec<Transfer>> {
        let parse =
            |bytes: &[u8]| guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), bytes).ok();
        let tree = parse(&source)?;
        let other;
        let target = if source == destination {
            &tree
        } else {
            other = parse(&destination)?;
            &other
        };
        pairs
            .into_iter()
            .map(|pair| transfer(tree.root_node(), target.root_node(), pair))
            .collect()
    }

    fn callers(source: Vec<u8>, requests: Vec<CallerRequest>) -> Option<Vec<Repair>> {
        let tree = guest::parse_tree(&tree_sitter_rust::LANGUAGE.into(), &source).ok()?;
        requests
            .into_iter()
            .map(|request| repair(tree.root_node(), request))
            .collect()
    }
}

fn repair(
    tree: Node<'_>,
    CallerRequest {
        usage,
        target,
        change,
    }: CallerRequest,
) -> Option<Repair> {
    let range = usage.start as usize..usage.end as usize;
    let name = tree.named_descendant_for_byte_range(range.start, range.end)?;
    if name.byte_range() != range
        || !matches!(
            name.kind(),
            "identifier" | "field_identifier" | "type_identifier"
        )
    {
        return None;
    }
    let (range, text) = match change {
        Kind::Qualifier => {
            let parent = name.parent()?;
            if parent.child_by_field_name("name") != Some(name) {
                return None;
            }
            let mut path = parent.child_by_field_name("path")?;
            if path.kind() == "bracketed_type" {
                path = path.named_child(0)?.child_by_field_name("alias")?;
            }
            if path.kind() == "generic_type" {
                path = path.child_by_field_name("type")?;
            }
            (path.byte_range(), target)
        }
        Kind::CallerImport | Kind::RemoveImport => {
            let mut item = std::iter::successors(Some(name), |n| n.parent())
                .find(|n| relocation::module_level(*n))?;
            while let Some(prev) = item.prev_named_sibling()
                && matches!(
                    prev.kind(),
                    "attribute_item" | "line_comment" | "block_comment"
                )
                && (prev.kind() == "attribute_item" || prev.child_by_field_name("outer").is_some())
            {
                item = prev;
            }
            let range = if item.kind() == "use_declaration" {
                let path = item.child_by_field_name("argument")?;
                if !matches!(
                    path.kind(),
                    "scoped_identifier" | "identifier" | "use_as_clause"
                ) || item.named_child(0) != Some(path)
                {
                    return None;
                }
                item.byte_range()
            } else {
                item.start_byte()..item.start_byte()
            };
            if change == Kind::RemoveImport {
                if range.is_empty() {
                    return None;
                }
                (range, String::new())
            } else {
                (range, format!("use {target} as _;\n"))
            }
        }
    };
    Some(Repair {
        site: Extent {
            start: range.start as u32,
            end: range.end as u32,
        },
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposals_keep_pair_order_and_reject_a_bad_member() {
        let src = "impl A for M {fn first(){}} impl B for M {} impl A for N {fn second(){}} impl B for N {}";
        let at = |needle: &str| {
            let start = src.find(needle).expect("fixture") as u32;
            Extent {
                start,
                end: start + needle.len() as u32,
            }
        };
        let pair = |name, owner| Pair {
            name: at(name),
            block: at(owner),
        };
        let first = pair("first", "impl B for M {}");
        let second = pair("second", "impl B for N {}");
        let propose =
            |pairs| Component::propose(src.as_bytes().to_vec(), src.as_bytes().to_vec(), pairs);
        let moves = propose(vec![second, first]).expect("two valid pairs");
        assert_eq!(moves.len(), 2);
        for (movement, name, block) in [
            (&moves[0], "fn second(){}", second.block),
            (&moves[1], "fn first(){}", first.block),
        ] {
            assert_eq!(movement.item.start, at(name).start);
            assert_eq!(movement.insertion, block.end - 1);
        }
        assert!(propose(vec![first, pair("impl", "impl B for N {}")]).is_none());
    }

    #[test]
    fn only_a_private_standalone_import_can_be_replaced_or_removed() {
        for (src, change, expected) in [
            (
                "use crate::Engine;",
                Kind::CallerImport,
                Some("use crate::Control as _;\n"),
            ),
            ("use crate::Engine;", Kind::RemoveImport, Some("")),
            ("pub use crate::Engine;", Kind::CallerImport, None),
            ("pub use crate::Engine;", Kind::RemoveImport, None),
            ("use crate::{Engine, Motor};", Kind::CallerImport, None),
            ("use crate::{Engine, Motor};", Kind::RemoveImport, None),
            ("fn f() { Engine::reset(); }", Kind::RemoveImport, None),
        ] {
            let start = src.find("Engine").expect("fixture") as u32;
            let edits = Component::callers(
                src.as_bytes().to_vec(),
                vec![CallerRequest {
                    usage: Extent {
                        start,
                        end: start + 6,
                    },
                    target: "crate::Control".into(),
                    change,
                }],
            );
            assert_eq!(edits.is_some(), expected.is_some(), "{src}");
            if let Some(edits) = edits {
                assert_eq!(edits.len(), 1);
                let edit = &edits[0];
                assert_eq!((edit.site.start, edit.site.end), (0, src.len() as u32));
                assert_eq!(Some(edit.text.as_str()), expected);
            }
        }
    }
}
