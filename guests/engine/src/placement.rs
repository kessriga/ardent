use std::ops::Range;

wit_bindgen::generate!({ path: "../../wit", world: "source-placement", pub_export_macro: true });
pub use exports::ardent::format::sibling_placement::{Extent, Guest, Placement};

pub fn extent(range: Range<usize>) -> Extent {
    Extent {
        start: range.start as u32,
        end: range.end as u32,
    }
}

/// Keep gaps in their slots unless the move crosses unrelated source. The format identifies
/// the separator bytes on the removal side using its own syntax.
pub fn with_boundaries(
    ranges: Vec<Extent>,
    from: usize,
    to: usize,
    mut split: impl FnMut(Range<usize>) -> Option<Vec<Extent>>,
) -> Option<Placement> {
    if from >= ranges.len()
        || to >= ranges.len()
        || ranges.windows(2).any(|p| p[0].end > p[1].start)
    {
        return None;
    }
    let source_gap = if from < to {
        from
    } else {
        from.saturating_sub(1)
    };
    let mut rotate = false;
    let mut separator = Vec::new();
    for index in from.min(to)..from.max(to) {
        let gap = ranges[index].end as usize..ranges[index + 1].start as usize;
        let parts = split(gap.clone());
        rotate |= parts.is_some();
        if index == source_gap {
            separator = parts.unwrap_or_else(|| {
                if gap.is_empty() {
                    Vec::new()
                } else {
                    vec![extent(gap)]
                }
            });
        }
    }
    Some(Placement {
        ranges,
        separator: rotate.then_some(separator),
    })
}
