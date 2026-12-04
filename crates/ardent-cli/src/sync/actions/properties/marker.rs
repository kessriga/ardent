use std::ops::Range;

use ardent_format::SourceRows;

pub(super) fn declared_boolean(rows: &SourceRows, key: &str) -> bool {
    rows.definitions
        .get(key)
        .is_some_and(|definition| definition.value_type == "Boolean")
}

pub(super) fn projects_requested(
    projected: &Range<usize>,
    target: &Range<usize>,
    inserted: &Range<usize>,
    requested: &str,
) -> bool {
    if projected.start < target.start || projected.end > target.end {
        return false;
    }
    match requested {
        "true" => projected == inserted,
        // Removing the marker may leave whitespace or comments before its next insertion point.
        "false" => projected.is_empty() && inserted.is_empty() && projected.start >= inserted.start,
        _ => false,
    }
}

/// A Boolean marker can add or remove a single declared keyword and its trailing separator.
pub(super) fn matches_edit(
    source: &[u8],
    range: Range<usize>,
    current: Option<&str>,
    replacement: &[u8],
    requested: &str,
    token: &str,
) -> bool {
    let Some(original) = source.get(range.clone()) else {
        return false;
    };
    // A keyword may touch whitespace or punctuation, but cannot split an identifier.
    let boundary = |c: char| c.is_whitespace() || c.is_ascii_punctuation() && c != '_';
    let left = String::from_utf8_lossy(&source[range.start.saturating_sub(4)..range.start]);
    let right =
        String::from_utf8_lossy(&source[range.end..source.len().min(range.end.saturating_add(4))]);
    let left_boundary = left.chars().next_back().is_none_or(boundary);
    let right_boundary = right.chars().next().is_none_or(boundary);
    let spells = |bytes: &[u8], value| match value {
        Some("false") => bytes.is_empty(),
        Some("true") => {
            left_boundary
                && (bytes == token.as_bytes() && right_boundary
                    || bytes.strip_suffix(b" ") == Some(token.as_bytes()))
        }
        _ => false,
    };
    (current != Some(requested) || original == replacement)
        && spells(original, current)
        && spells(replacement, Some(requested))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_complete_marker_and_its_space_can_change() {
        let remove =
            |source: &[u8], range| matches_edit(source, range, Some("true"), b"", "false", "mut");
        assert!(remove(b"(mut x", 1..5));
        assert!(remove("mut\u{2028}x".as_bytes(), 0..3));
        assert!(!remove("αmut x".as_bytes(), 2..6));
        assert!(remove(b"(mut/*keep*/x", 1..4));
        assert!(remove(b"(mut\tx", 1..4));
        assert!(!remove(b"(mut\tx", 1..5));
        assert!(!remove(b"(mut  x", 1..6));
        assert!(!remove(b"(mut/*keep*/x", 1..12));
        assert!(!remove(b"(imut x", 2..6));
        assert!(!remove(b"(mutable", 1..4));
        let insert =
            |bytes: &[u8], value| matches_edit(b"(x", 1..1, Some("false"), bytes, value, "mut");
        assert!(insert(b"mut ", "true"));
        assert!(!insert(b"mut", "true"));
        assert!(!insert(b"mut /*extra*/", "true"));
        assert!(!insert(b"mut ", "mut"));
        assert!(insert(b"", "false"));
        assert!(!matches_edit(b"(mut x", 1..1, None, b"mut ", "true", "mut"));
        assert!(!matches_edit(
            b"(mut  x",
            1..5,
            Some("true"),
            b"mut",
            "true",
            "mut"
        ));
    }

    #[test]
    fn removing_a_marker_can_move_its_next_insertion_point_within_the_same_target() {
        assert!(projects_requested(&(9..9), &(9..14), &(1..1), "false"));
        assert!(!projects_requested(&(15..15), &(9..14), &(1..1), "false"));
        assert!(!projects_requested(&(0..0), &(0..14), &(1..1), "false"));
        assert!(!projects_requested(&(2..6), &(1..14), &(1..5), "true"));
        assert!(projects_requested(&(1..5), &(1..14), &(1..5), "true"));
    }
}
