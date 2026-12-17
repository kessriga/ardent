use super::{Component, ENGINE};
use ardent_format_guest::relocation::{Boundary, Guest, Receipt, Selection};
use tree_sitter::Node;

const ITEMS: [&str; 6] = ["fn", "struct", "enum", "const", "static", "type"];

#[cfg(target_arch = "wasm32")]
ardent_format_guest::relocation::export!(Component with_types_in ardent_format_guest::relocation);

pub(super) fn module_level(node: Node<'_>) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    match parent.kind() {
        "source_file" => true,
        "declaration_list" => parent
            .parent()
            .is_some_and(|p| p.kind() == "mod_item" && module_level(p)),
        _ => false,
    }
}

pub(super) fn inherent(node: Node<'_>) -> bool {
    node.kind() == "impl_item" && node.child_by_field_name("trait").is_none() && module_level(node)
}

pub(super) fn function_owner(item: Node<'_>) -> Option<Node<'_>> {
    if item.kind() != "function_item" {
        return None;
    }
    item.parent()?.parent().filter(|n| inherent(*n))
}

pub(super) fn trait_block(n: Node<'_>) -> bool {
    module_level(n)
        && (n.kind() == "trait_item"
            || n.kind() == "impl_item" && n.child_by_field_name("trait").is_some())
}

pub(super) fn trait_owner(item: Node<'_>) -> Option<Node<'_>> {
    if !matches!(
        item.kind(),
        "function_item"
            | "function_signature_item"
            | "const_item"
            | "associated_type"
            | "type_item"
    ) {
        return None;
    }
    item.parent()?.parent().filter(|n| trait_block(*n))
}

impl Guest for Component {
    fn receipts() -> Vec<Receipt> {
        ["file", "mod"]
            .into_iter()
            .map(|name| Receipt {
                parent: name.into(),
                children: ITEMS.iter().map(|s| s.to_string()).collect(),
            })
            .chain([Receipt {
                parent: "inherent-impl".into(),
                children: vec!["fn".into()],
            }])
            .chain(["trait", "trait-impl"].map(|parent| Receipt {
                parent: parent.into(),
                children: vec!["fn".into(), "const".into(), "type".into()],
            }))
            .collect()
    }
    fn select(source: Vec<u8>, node: u32) -> Result<Option<Selection>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .with_siblings(&source, &[node], |items| {
                    let item = items.first()?;
                    (ITEMS.contains(&item.kind.as_str())
                        && (module_level(item.syntax)
                            || function_owner(item.syntax).is_some()
                            || trait_owner(item.syntax).is_some_and(|p| p.kind() == "trait_item")))
                    .then(|| Selection {
                        start: item.span.start as u32,
                        end: item.span.end as u32,
                        structural: false,
                        semantic: Some("move".into()),
                    })
                })
                .map_err(|e| e.to_string())
        })
    }
    fn insert(
        source: Vec<u8>,
        parent: Option<u32>,
        payload: Vec<u8>,
    ) -> Result<Option<Boundary>, String> {
        let offset = if let Some(index) = parent {
            let end = ENGINE.with(|engine| {
                engine
                    .as_ref()
                    .map_err(ToString::to_string)?
                    .with_siblings(&source, &[index], |items| {
                        let module = items.first()?.syntax;
                        if !(inherent(module)
                            || trait_block(module)
                            || module.kind() == "mod_item" && module_level(module))
                        {
                            return None;
                        }
                        module
                            .child_by_field_name("body")?
                            .end_byte()
                            .checked_sub(1)
                    })
                    .map_err(|e| e.to_string())
            })?;
            let Some(end) = end else { return Ok(None) };
            end
        } else {
            source.len()
        };
        let eol = if source.windows(2).any(|s| s == b"\r\n") {
            "\r\n"
        } else {
            "\n"
        };
        let prefix = if offset == 0 || source[..offset].ends_with(b"\n") {
            ""
        } else {
            eol
        };
        Ok(Some(Boundary {
            offset: offset as u32,
            prefix: prefix.into(),
            suffix: if payload.ends_with(b"\n") {
                String::new()
            } else {
                eol.into()
            },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selects_trait_declarations_but_not_implementations() -> Result<(), String> {
        let source = b"trait Engine { fn run(&self); type Output; const MAX: u8; fn stop(){} }";
        let nodes = ardent_format_guest::scan(crate::plugin().as_ref(), source)
            .map_err(|e| format!("{e:?}"))?;
        let mut count = 0;
        for (i, n) in nodes.iter().enumerate() {
            if matches!(n.kind.as_str(), "fn" | "const" | "type") {
                let selection = Component::select(source.to_vec(), i as u32)?
                    .ok_or("missing trait selection")?;
                assert!(!selection.structural);
                count += 1;
            }
        }
        assert_eq!(count, 4);
        Ok(())
    }

    #[test]
    fn selects_module_items_and_only_inherent_functions() -> Result<(), String> {
        for body in [
            "fn f() {}",
            "struct S;",
            "enum E {}",
            "const A:i32=1;",
            "static A:i32=1;",
            "type T=u8;",
        ] {
            let source = format!("/// docs\n#[allow(dead_code)]\n{body}");
            let selection =
                Component::select(source.as_bytes().to_vec(), 0)?.ok_or("missing selection")?;
            assert!(!selection.structural);
            assert_eq!(selection.start, 0);
            assert_eq!(selection.end as usize, source.len());
        }
        let source = b"impl E {\n/// docs\n#[inline]\nfn f(&self){}\nfn new(){}\n} impl E {}";
        let nodes = ardent_format_guest::scan(crate::plugin().as_ref(), source)
            .map_err(|e| format!("{e:?}"))?;
        let mut functions = 0;
        for (index, n) in nodes.iter().enumerate() {
            if n.kind == "fn" {
                let s =
                    Component::select(source.to_vec(), index as u32)?.ok_or("missing function")?;
                if functions == 0 {
                    assert!(source[s.start as usize..].starts_with(b"/// docs"));
                }
                functions += 1;
            }
        }
        assert_eq!(functions, 2);
        let boundary = Component::insert(source.to_vec(), Some((nodes.len() - 1) as u32), vec![])?
            .ok_or("empty impl")?;
        assert_eq!(boundary.offset as usize, source.len() - 1);
        for source in [
            "mod a {}",
            "impl Trait for T { const N: u8 = 0; type Item = T; }",
            "impl Trait for T { fn f(){} }",
            "impl T { const N: usize = 0; }",
            "fn outer(){fn inner(){}}",
        ] {
            let nodes = ardent_format_guest::scan(crate::plugin().as_ref(), source.as_bytes())
                .map_err(|e| format!("{e:?}"))?;
            for (index, n) in nodes.iter().enumerate() {
                if n.kind == "mod"
                    || (matches!(n.kind.as_str(), "fn" | "const" | "type") && n.parent.is_some())
                {
                    assert!(Component::select(source.as_bytes().to_vec(), index as u32)?.is_none());
                }
            }
        }
        Ok(())
    }
}
