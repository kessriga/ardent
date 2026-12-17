use ardent_format_guest::{WrittenSibling, placement_discovery::Guest};

use super::{Component, ENGINE};

impl Guest for Component {
    fn independent(source: Vec<u8>, siblings: Vec<u32>) -> Result<bool, String> {
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .with_siblings(&source, &siblings, |nodes| {
                    Some(independent(&source, &nodes))
                })
                .map(|result| result.unwrap_or(false))
                .map_err(|error| error.to_string())
        })
    }
}

#[cfg(target_arch = "wasm32")]
ardent_format_guest::placement_discovery::export!(Component with_types_in ardent_format_guest::placement_discovery);

/// A single paragraph may carry a complete list of uniformly indented child bullets.
fn independent(source: &[u8], nodes: &[WrittenSibling<'_>]) -> bool {
    let Some(first) = nodes.first() else {
        return false;
    };
    let parent = first.syntax.parent();
    let marker = source.get(first.span.start);
    if !matches!(marker, Some(b'-' | b'*' | b'+')) {
        return false;
    }
    nodes
        .windows(2)
        .all(|pair| pair[0].span.end == pair[1].span.start)
        && nodes.iter().all(|node| {
            let start = node.span.start;
            let mut lines = source[node.span.clone()].splitn(2, |&b| b == b'\n');
            let first_line = lines.next().unwrap_or_default();
            node.kind == "item"
                && node.syntax.parent() == parent
                && (start == 0 || source[start - 1] == b'\n')
                && first_line.first() == marker
                && first_line.get(1) == Some(&b' ')
                && simple_tail(node, lines.next().unwrap_or_default(), first_line[0])
        })
}

fn simple_tail(node: &WrittenSibling<'_>, tail: &[u8], marker: u8) -> bool {
    let syntax = node.syntax;
    let Some(last) = syntax.named_child(syntax.named_child_count().saturating_sub(1) as u32) else {
        return false;
    };
    if last.kind() == "paragraph" {
        return tail
            .iter()
            .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'));
    }
    if last.kind() != "list" {
        return false;
    }
    let mut count = 0;
    for line in tail.split_inclusive(|&byte| byte == b'\n') {
        if !line.starts_with(&[b' ', b' ', marker, b' ']) || line[4..].trim_ascii().is_empty() {
            return false;
        }
        count += 1;
    }
    count > 0
        && last.named_child_count() == count
        && (0..count).all(|i| {
            last.named_child(i as u32).is_some_and(|item| {
                item.kind() == "list_item"
                    && item
                        .named_child(item.named_child_count().saturating_sub(1) as u32)
                        .is_some_and(|end| end.kind() == "paragraph")
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions;

    #[test]
    fn only_complete_nested_paragraph_items_are_interchangeable() -> Result<(), String> {
        for (middle, expected) in [
            ("  - child\n", true),
            ("  - child\n  - second\n", true),
            ("  continued\n", false),
            ("  - child\n    continued\n", false),
            ("  - child\n    - deeper\n", false),
        ] {
            let text = format!("- first\n{middle}- second\n");
            let nodes = actions::scan(text.as_bytes())?;
            let indices = nodes
                .iter()
                .enumerate()
                .filter(|(_, n)| n.kind == "item" && n.parent == Some(0))
                .map(|(i, _)| i as u32)
                .collect::<Vec<_>>();
            assert_eq!(indices.len(), 2);
            assert_eq!(
                Component::independent(text.into_bytes(), indices)?,
                expected,
                "{middle}"
            );
        }
        Ok(())
    }
}
