use std::ops::Range;

use super::{CALL_FUEL, Runtime, RuntimeError, diagnostic, source_node_index};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-deletion" });

impl Runtime {
    pub(crate) fn deletion_extent(
        &mut self,
        source: &[u8],
        index: usize,
        node: Range<usize>,
    ) -> Result<Option<Range<usize>>, RuntimeError> {
        let Some(index) = source_node_index(source, index)? else {
            return Ok(None);
        };
        if node.is_empty() {
            return Ok(None);
        }
        let extent = self
            .call(|i| {
                if i.component
                    .get_export_index(&mut i.store, None, "ardent:format/subtree-deletion@0.1.0")
                    .is_none()
                {
                    return Ok(Ok(None));
                }
                let bindings = SourceDeletion::new(&mut i.store, &i.component)?;
                i.prepare()?;
                i.store.set_fuel(CALL_FUEL)?;
                bindings
                    .ardent_format_subtree_deletion()
                    .call_removal(&mut i.store, source, index)
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        extent
            .map(|e| checked(source, node, e.start as usize..e.end as usize))
            .transpose()
    }
}

fn checked(
    source: &[u8],
    node: Range<usize>,
    extent: Range<usize>,
) -> Result<Range<usize>, RuntimeError> {
    let invalid =
        RuntimeError::Invalid("deletion must cover the selected node and only adjacent separators");
    let splits_crlf = |offset: usize| {
        offset > 0 && source.get(offset - 1) == Some(&b'\r') && source.get(offset) == Some(&b'\n')
    };
    if extent.is_empty() || splits_crlf(extent.start) || splits_crlf(extent.end) {
        return Err(invalid);
    }
    if extent.end < node.end {
        let continuation = source.get(extent.end..node.end).and_then(|tail| {
            tail.strip_prefix(b"\r\n")
                .or_else(|| tail.strip_prefix(b"\n"))
        });
        if extent.start == node.start
            && continuation.is_some_and(|prefix| {
                prefix.iter().all(|b| matches!(b, b' ' | b'\t' | b'>'))
                    && (prefix.is_empty()
                        || source
                            .get(node.end)
                            .is_some_and(|b| !matches!(b, b'\r' | b'\n')))
            })
        {
            return Ok(extent);
        }
        return Err(invalid);
    }
    let Some(left) = source.get(extent.start..node.start) else {
        return Err(invalid);
    };
    let Some(right) = source.get(node.end..extent.end) else {
        return Err(invalid);
    };
    let horizontal = |b: &u8| matches!(b, b' ' | b'\t');
    let (left_padding, right_padding) = match (
        left.iter().position(|b| *b == b','),
        right.iter().position(|b| *b == b','),
    ) {
        (None, None) => (left, right),
        (Some(i), None) if left[i + 1..].iter().all(u8::is_ascii_whitespace) => (&left[..i], right),
        (None, Some(i)) if right[..i].iter().all(u8::is_ascii_whitespace) => {
            (left, &right[i + 1..])
        }
        _ => return Err(invalid),
    };
    let trailing = right_padding
        .strip_suffix(b"\r\n")
        .or_else(|| right_padding.strip_suffix(b"\n"))
        .unwrap_or(right_padding);
    if node.is_empty() || !left_padding.iter().all(horizontal) || !trailing.iter().all(horizontal) {
        return Err(invalid);
    }
    Ok(extent)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_expansion_to_one_adjacent_separator_and_line_padding() {
        assert_eq!(checked(b"  field,\r\n", 2..7, 0..10).ok(), Some(0..10));
        for bytes in [
            b"field,,".as_slice(),
            b"field //keep",
            b"field\n\n",
            b"field;",
        ] {
            assert!(checked(bytes, 0..5, 0..bytes.len()).is_err());
        }
        assert!(checked(b"field", 0..5, 1..5).is_err());
        assert!(checked(b"field", 0..5, 0..6).is_err());
        assert!(checked(b"field", 0..0, 0..0).is_err());
    }

    #[test]
    fn only_a_shared_line_ending_and_the_following_container_prefix_can_survive() {
        assert_eq!(checked(b"> A\n", 2..4, 2..3).ok(), Some(2..3));
        assert_eq!(checked(b"> A\r\n", 2..5, 2..3).ok(), Some(2..3));
        assert!(checked(b"> A\r\n", 2..5, 2..4).is_err());
        assert!(checked(b"> A\r\n", 2..4, 2..4).is_err());
        assert!(checked(b"> A!\n", 2..5, 2..3).is_err());
        assert!(checked(b"> A\n", 2..4, 1..3).is_err());
        assert_eq!(checked(b"> A\r\n> ## B", 2..7, 2..3).ok(), Some(2..3));
        assert!(checked(b"> A\r\n> ## B", 2..9, 2..3).is_err());
        assert!(checked(b"> A\r\n> \r\n", 2..7, 2..3).is_err());
    }
}
