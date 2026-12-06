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

/// A run of single-line paragraph items with the same marker can be permuted as whole lines.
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
                && lines.next().is_none_or(|tail| {
                    tail.iter()
                        .all(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
                })
                && node
                    .syntax
                    .named_child(node.syntax.named_child_count().saturating_sub(1) as u32)
                    .is_some_and(|last| last.kind() == "paragraph")
        })
}
