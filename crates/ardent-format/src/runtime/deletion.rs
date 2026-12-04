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
    let Some(left) = source.get(extent.start..node.start) else {
        return Err(invalid);
    };
    let horizontal = |b: &u8| matches!(b, b' ' | b'\t');
    if extent.end < node.end {
        if extent.end > node.start
            && left.iter().all(horizontal)
            && shared_tail(source, &node, &extent)
        {
            return Ok(extent);
        }
        return Err(invalid);
    }
    let Some(right) = source.get(node.end..extent.end) else {
        return Err(invalid);
    };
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

/// A scan span may include blank separator lines and the next block's continuation prefix.
fn shared_tail(source: &[u8], node: &Range<usize>, extent: &Range<usize>) -> bool {
    let Some(tail) = source.get(extent.end..node.end) else {
        return false;
    };
    let line_prefix = |offset: usize| {
        source[..offset]
            .rsplit(|&b| b == b'\n')
            .next()
            .unwrap_or_default()
    };
    let marker = |b: &u8| matches!(b, b' ' | b'\t' | b'>');
    let prefix = line_prefix(node.start);
    let quoted = prefix.iter().all(marker) && prefix.contains(&b'>');
    let blank = |line: &[u8]| {
        line.iter()
            .all(|b| matches!(b, b' ' | b'\t') || (quoted && *b == b'>'))
    };

    // Outside a blank line, only a shared line ending can separate the node from retained bytes.
    let tail = if blank(line_prefix(extent.end)) {
        tail
    } else if extent.start == node.start {
        let Some(rest) = tail
            .strip_prefix(b"\r\n")
            .or_else(|| tail.strip_prefix(b"\n"))
        else {
            return false;
        };
        rest
    } else {
        return false;
    };
    let mut lines = tail.split(|&b| b == b'\n');
    let last = lines.next_back().unwrap_or_default();
    lines.all(|line| blank(line.strip_suffix(b"\r").unwrap_or(line)))
        && (last.is_empty()
            || (last.iter().all(marker)
                && source
                    .get(node.end)
                    .is_some_and(|b| !matches!(b, b'\r' | b'\n'))))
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
    fn allows_complete_blank_lines_at_the_end_of_a_node() {
        let source = b"- item\n \t\r\n\nnext";
        assert_eq!(checked(source, 0..12, 0..7).ok(), Some(0..7));
        let quoted = b"> - one\n> - two\n>\n> end\n";
        assert_eq!(checked(quoted, 10..20, 9..17).ok(), Some(9..17));
        assert!(checked(quoted, 10..20, 8..16).is_err()); // The preceding quote marker belongs to its container.
        for tail in [b" \r\r\n".as_slice(), b" >\n", b" \n ", b"text\n"] {
            let source = [b"- item\n".as_slice(), tail].concat();
            assert!(checked(&source, 0..source.len(), 0..7).is_err());
        }
        assert!(checked(b"- item \n", 0..8, 0..6).is_err());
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
