use super::{Component, ENGINE};
use ardent_format_guest::relocation::{Boundary, Guest, Receipt, Selection};
use tree_sitter::Node;

const ITEMS: [&str; 6] = ["fn", "struct", "enum", "const", "static", "type"];

#[cfg(target_arch = "wasm32")]
ardent_format_guest::relocation::export!(Component with_types_in ardent_format_guest::relocation);

fn module_level(node: Node<'_>) -> bool {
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

impl Guest for Component {
    fn receipts() -> Vec<Receipt> {
        ["file", "mod"]
            .into_iter()
            .map(|name| Receipt {
                parent: name.into(),
                children: ITEMS.iter().map(|s| s.to_string()).collect(),
            })
            .collect()
    }
    fn select(source: Vec<u8>, node: u32) -> Result<Option<Selection>, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .with_siblings(&source, &[node], |items| {
                    let item = items.first()?;
                    (ITEMS.contains(&item.kind.as_str()) && module_level(item.syntax)).then(|| {
                        Selection {
                            start: item.span.start as u32,
                            end: item.span.end as u32,
                            structural: false,
                            semantic: Some("move".into()),
                        }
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
                        if module.kind() != "mod_item" || !module_level(module) {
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
    fn only_module_level_items_offer_semantic_move() -> Result<(), String> {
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
        for source in [
            "mod a {}",
            "trait T { fn f(); }",
            "impl T { fn f(){} }",
            "fn outer(){fn inner(){}}",
        ] {
            let nodes =
                ardent_format_guest::scan(super::super::plugin().as_ref(), source.as_bytes())
                    .map_err(|e| format!("{e:?}"))?;
            for (index, n) in nodes.iter().enumerate() {
                if n.kind == "mod" || (n.kind == "fn" && n.parent.is_some()) {
                    assert!(Component::select(source.as_bytes().to_vec(), index as u32)?.is_none());
                }
            }
        }
        Ok(())
    }
}
