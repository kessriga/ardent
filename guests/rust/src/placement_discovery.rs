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

/// Independent declarations share a syntax parent and have only their usual delimiter between them.
fn independent(source: &[u8], nodes: &[WrittenSibling<'_>]) -> bool {
    let Some(first) = nodes.first() else {
        return false;
    };
    let comma_separated = matches!(
        first.kind.as_str(),
        "field" | "variant" | "parameter" | "generic" | "where-predicate"
    );
    nodes.iter().all(|node| {
        let eligible = if comma_separated {
            node.kind == first.kind
                && super::placement::ordering_rank(node) == super::placement::ordering_rank(first)
        } else {
            matches!(
                node.kind.as_str(),
                "fn" | "mod"
                    | "impl"
                    | "trait"
                    | "struct"
                    | "enum"
                    | "union"
                    | "const"
                    | "static"
                    | "type"
                    | "extern"
            )
        };
        eligible
            && node.syntax.parent() == first.syntax.parent()
            && node.span == node.syntax.byte_range()
    }) && nodes.windows(2).all(|pair| {
        let Some(gap) = source.get(pair[0].span.end..pair[1].span.start) else {
            return false;
        };
        let mut tokens = gap.iter().copied().filter(|b| !b.is_ascii_whitespace());
        if comma_separated {
            tokens.eq([b','])
        } else {
            tokens.next().is_none()
        }
    })
}
