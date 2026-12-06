use std::ops::Range;

use super::{CALL_FUEL, Runtime, RuntimeError, diagnostic, source_node_index};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-placement" });
use exports::ardent::format::sibling_placement::Extent;

impl Runtime {
    pub(crate) fn sibling_payloads(
        &mut self,
        source: &[u8],
        siblings: &[usize],
        from: usize,
        to: usize,
    ) -> Result<Option<Vec<Range<usize>>>, RuntimeError> {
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
                if i.component
                    .get_export_index(&mut i.store, None, "ardent:format/sibling-placement@0.1.0")
                    .is_none()
                {
                    return Ok(Ok(None));
                }
                let bindings = SourcePlacement::new(&mut i.store, &i.component)?;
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
            .map(|ranges| checked(source, indices.len(), ranges))
            .transpose()
    }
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
