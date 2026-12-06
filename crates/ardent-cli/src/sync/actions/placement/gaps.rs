use std::ops::Range;

/// Move separator bytes to the opened slot and keep the remaining bytes at the removal site.
pub(super) fn retain_intervening_source(
    gaps: &mut [Vec<u8>],
    from: usize,
    to: usize,
    separator: &[Range<usize>],
) -> Option<()> {
    let first = from.min(to);
    let last = from.max(to);
    let crossed = gaps.get_mut(first + 1..=last)?;
    let source_gap = if from < to {
        crossed.first_mut()?
    } else {
        crossed.last_mut()?
    };
    let original = std::mem::take(source_gap);
    let mut retained = Vec::new();
    let mut offset = 0;
    for part in separator {
        retained.extend_from_slice(original.get(offset..part.start)?);
        source_gap.extend_from_slice(original.get(part.clone())?);
        offset = part.end;
    }
    retained.extend_from_slice(original.get(offset..)?);
    if from < to {
        crossed.rotate_left(1);
        gaps[first].extend(retained);
    } else {
        crossed.rotate_right(1);
        retained.append(&mut gaps[last + 1]);
        gaps[last + 1] = retained;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gaps(input: &[&[u8]], from: usize, to: usize, separator: &[Range<usize>]) -> Vec<Vec<u8>> {
        let mut gaps = input.iter().map(|&s| s.to_vec()).collect::<Vec<_>>();
        let mut before = gaps.concat();
        assert_eq!(
            retain_intervening_source(&mut gaps, from, to, separator),
            Some(())
        );
        let mut after = gaps.concat();
        before.sort_unstable();
        after.sort_unstable();
        assert_eq!(before, after);
        gaps
    }

    #[test]
    fn keeps_both_substantive_gaps_at_the_removal_site_on_a_distant_move() {
        let original: &[&[u8]] = &[b"", b"\nuse old;\n", b"\nuse other;\n", b""];
        assert_eq!(
            gaps(original, 0, 2, std::slice::from_ref(&(0..1))),
            [b"use old;\n".as_slice(), b"\nuse other;\n", b"\n", b""]
        );
        assert_eq!(
            gaps(original, 2, 0, std::slice::from_ref(&(11..12))),
            [b"".as_slice(), b"\n", b"\nuse old;\n", b"\nuse other;"]
        );
    }

    #[test]
    fn moves_the_comma_and_padding_around_an_intervening_comment() {
        let original: &[&[u8]] = &[b"", b", // keep\r\n ", b""];
        assert_eq!(
            gaps(original, 1, 0, &[0..1, 11..12]),
            [b"".as_slice(), b", ", b" // keep\r\n"]
        );
    }
}
