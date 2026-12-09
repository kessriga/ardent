use std::collections::BTreeMap;
use std::ops::Range;

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError, diagnostic};
use crate::ContentEdit;

wasmtime::component::bindgen!({ path: "../../wit", world: "content-property-edits" });

impl Runtime {
    pub(crate) fn content_edits(
        &mut self,
        source: &[u8],
    ) -> Result<BTreeMap<usize, ContentEdit>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        let entries = self
            .call(|i| {
                if i.component
                    .get_export_index(
                        &mut i.store,
                        None,
                        "ardent:format/source-content-edits@0.1.0",
                    )
                    .is_none()
                {
                    return Ok(Ok(Vec::new()));
                }
                let bindings = ContentPropertyEdits::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                bindings
                    .ardent_format_source_content_edits()
                    .call_discover(&mut i.store, source)
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        let mut edits = BTreeMap::new();
        let mut budget = MAX_SOURCE_BYTES;
        for entry in entries {
            budget = budget
                .checked_sub(entry.initial.len())
                .ok_or(RuntimeError::Invalid(
                    "content edit text exceeds source limit",
                ))?;
            let index = usize::try_from(entry.node)
                .ok()
                .and_then(|n| n.checked_add(1))
                .ok_or(RuntimeError::Invalid("invalid editable node index"))?;
            let range = checked_range(source, entry.start, entry.end)?;
            let edit = ContentEdit {
                range,
                initial: entry.initial,
                multiline: entry.multiline,
            };
            if edits.insert(index, edit).is_some() {
                return Err(RuntimeError::Invalid("duplicate content edit"));
            }
        }
        if !edits.is_empty() && std::str::from_utf8(source).is_err() {
            check_offered_text(source, edits.values().map(|edit| &edit.range))?;
        }
        Ok(edits)
    }
}

fn check_text(bytes: &[u8]) -> Result<(), RuntimeError> {
    std::str::from_utf8(bytes)
        .map(|_| ())
        .map_err(|_| RuntimeError::Invalid("node edit text is not UTF-8"))
}

// A plugin can offer overlapping interiors. Check each covered byte at most once.
fn check_offered_text<'a>(
    source: &[u8],
    ranges: impl Iterator<Item = &'a Range<usize>>,
) -> Result<(), RuntimeError> {
    let mut ranges: Vec<_> = ranges.collect();
    ranges.sort_unstable_by_key(|range| range.start);
    let mut checked_to = 0;
    for range in ranges {
        if range.end > checked_to {
            check_text(&source[range.start.max(checked_to)..range.end])?;
            checked_to = range.end;
        }
    }
    Ok(())
}

fn checked_range(source: &[u8], start: u32, end: u32) -> Result<Range<usize>, RuntimeError> {
    let range = start as usize..end as usize;
    let boundary = |offset| {
        source
            .get(offset)
            .is_none_or(|byte: &u8| byte & 0xc0 != 0x80)
    };
    if source.get(range.clone()).is_none() || !boundary(range.start) || !boundary(range.end) {
        return Err(RuntimeError::Invalid("invalid node edit range"));
    }
    Ok(range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_bytes_only_inside_offered_text() {
        let bytes = b"a\xffbc\xfed";
        let valid = [5..6, 2..4, 2..3, 0..1, 4..4];
        assert!(check_offered_text(bytes, valid.iter()).is_ok());
        let invalid = [2..4, 3..6];
        assert!(check_offered_text(bytes, invalid.iter()).is_err());
        assert!(check_text(&bytes[0..3]).is_err());
    }

    #[test]
    fn rejects_ranges_outside_utf8_text_and_accepts_empty_interiors() {
        let bytes = "α{}".as_bytes();
        assert_eq!(checked_range(bytes, 3, 3).ok(), Some(3..3));
        for (start, end) in [(0, 1), (1, 2), (3, 2), (4, 5)] {
            assert!(checked_range(bytes, start, end).is_err());
        }
    }
}
