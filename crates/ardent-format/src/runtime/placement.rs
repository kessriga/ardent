use std::ops::Range;

use crate::SiblingPayloads;

use super::{CALL_FUEL, Runtime, RuntimeError, diagnostic, source_node_index};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-placement" });
use exports::ardent::format::sibling_placement::{Extent, Placement};

impl Runtime {
    pub(crate) fn sibling_payloads(
        &mut self,
        source: &[u8],
        siblings: &[usize],
        from: usize,
        to: usize,
    ) -> Result<Option<SiblingPayloads>, RuntimeError> {
        if from >= siblings.len()
            || to >= siblings.len()
            || !siblings.windows(2).all(|p| p[0] < p[1])
        {
            return Ok(None);
        }
        let mut indices = Vec::with_capacity(siblings.len());
        for &sibling in siblings {
            let Some(index) = source_node_index(source, sibling)? else {
                return Ok(None);
            };
            indices.push(index);
        }
        let extents = self
            .call(|i| {
                // Optional bindings may be absent or have an incompatible draft signature.
                let Ok(bindings) = SourcePlacement::new(&mut i.store, &i.component) else {
                    return Ok(Ok(None));
                };
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                bindings.ardent_format_sibling_placement().call_payloads(
                    &mut i.store,
                    source,
                    &indices,
                    from as u32,
                    to as u32,
                )
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        extents
            .map(|placement| checked_placement(source, indices.len(), from, to, placement))
            .transpose()
    }
}

fn checked_placement(
    source: &[u8],
    count: usize,
    from: usize,
    to: usize,
    placement: Placement,
) -> Result<SiblingPayloads, RuntimeError> {
    let ranges = checked(source, count, placement.ranges)?;
    let separator = if let Some(parts) = placement.separator {
        let invalid = RuntimeError::Invalid("invalid sibling separator ranges");
        if from == to {
            return Err(invalid);
        }
        let adjacent = if from < to { from } else { from - 1 };
        let gap = ranges[adjacent].end..ranges[adjacent + 1].start;
        let parts = checked(source, parts.len(), parts)?;
        if parts.iter().any(|r| r.start < gap.start || r.end > gap.end) {
            return Err(invalid);
        }
        Some(
            parts
                .into_iter()
                .map(|r| r.start - gap.start..r.end - gap.start)
                .collect(),
        )
    } else {
        None
    };
    Ok(SiblingPayloads { ranges, separator })
}

fn checked(
    source: &[u8],
    count: usize,
    extents: Vec<Extent>,
) -> Result<Vec<Range<usize>>, RuntimeError> {
    let invalid = RuntimeError::Invalid("invalid sibling payload ranges");
    if count != extents.len() {
        return Err(invalid);
    }
    let mut previous_end = 0;
    let mut ranges = Vec::with_capacity(count);
    for extent in extents {
        let range = extent.start as usize..extent.end as usize;
        if range.is_empty()
            || range.start < previous_end
            || range.end > source.len()
            || [range.start, range.end]
                .into_iter()
                .any(|offset| offset > 0 && source.get(offset - 1..=offset) == Some(b"\r\n"))
        {
            return Err(invalid);
        }
        previous_end = range.end;
        ranges.push(range);
    }
    Ok(ranges)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restricts_separator_parts_to_the_gap_on_the_movers_side() {
        let src = b"A  B  C";
        let e = |start, end| Extent { start, end };
        let check = |from, to, parts| {
            checked_placement(
                src,
                3,
                from,
                to,
                Placement {
                    ranges: vec![e(0, 1), e(3, 4), e(6, 7)],
                    separator: Some(parts),
                },
            )
        };
        assert!(check(0, 2, vec![e(4, 5)]).is_err());
        assert!(check(2, 0, vec![e(1, 2)]).is_err());
        assert!(check(1, 1, vec![]).is_err());
        assert!(check(2, 0, vec![e(4, 6), e(5, 6)]).is_err());
        let checked = check(2, 0, vec![e(5, 6)]).expect("valid placement");
        let parts = checked.separator.expect("separator");
        assert_eq!(parts.as_slice(), std::slice::from_ref(&(1..2)));
    }

    #[test]
    fn rejects_missing_overlapping_and_out_of_bounds_payloads() {
        let e = |start, end| Extent { start, end };
        let src = b"A\r\nB";
        assert!(checked(src, 2, vec![e(0, 1)]).is_err());
        for pair in [
            [e(0, 3), e(1, 4)],
            [e(0, 1), e(3, 5)],
            [e(0, 2), e(3, 4)],
            [e(0, 1), e(3, 3)],
        ] {
            assert!(checked(src, 2, pair.into()).is_err());
        }
        assert_eq!(
            checked(src, 2, vec![e(0, 1), e(3, 4)]).ok(),
            Some(vec![0..1, 3..4])
        );
    }
}
