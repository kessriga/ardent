use std::ops::Range;

/// Move separators into the opened slots while leaving intervening statements or blocks
/// on the same side of each stationary sibling. Every byte comes from the original gaps.
pub(super) fn retain_intervening_source(gaps: &mut [Vec<u8>], from: usize, to: usize) {
    if from == to {
        return;
    }
    let first = from.min(to);
    let last = from.max(to);
    let crossed = &mut gaps[first + 1..=last];
    if crossed.iter().all(|gap| gap.iter().all(is_separator)) {
        return;
    }
    let later = from < to;
    if later {
        crossed.rotate_left(1);
    } else {
        crossed.rotate_right(1);
    }
    let insertion = if later { last } else { first + 1 };
    if gaps[insertion].iter().all(is_separator) {
        return;
    }
    let mut retained = std::mem::take(&mut gaps[insertion]);
    let mut separator = Vec::new();
    if let Some(i) = list_comma(&retained) {
        separator.push(retained.remove(i));
    }
    let padding = if later {
        0..retained.iter().take_while(|b| is_padding(b)).count()
    } else {
        trailing_padding(&retained)
    };
    separator.extend(retained.drain(padding));
    gaps[insertion] = separator;
    if later {
        gaps[first].extend(retained);
    } else {
        retained.append(&mut gaps[last + 1]);
        gaps[last + 1] = retained;
    }
}

fn is_padding(byte: &u8) -> bool {
    byte.is_ascii_whitespace() || *byte == b'>'
}

fn is_separator(byte: &u8) -> bool {
    is_padding(byte) || *byte == b','
}

/// Include the entire Markdown continuation prefix at the insertion site.
fn trailing_padding(gap: &[u8]) -> Range<usize> {
    let start = gap
        .iter()
        .rposition(|b| !is_padding(b))
        .map_or(0, |i| i + 1);
    let tail = &gap[start..];
    let last_line = gap[..start]
        .rsplit(|&b| b == b'\n')
        .next()
        .unwrap_or_default();
    if !tail.contains(&b'>')
        && last_line.windows(2).any(|p| p == b"//")
        && let Some(lf) = tail.iter().position(|&b| b == b'\n')
    {
        // A Rust line comment would consume the following declaration or brace without its LF.
        return start + lf + 1..gap.len();
    }
    start..gap.len()
}

/// Only a comma surrounded by Rust trivia serves as a declaration-list separator.
fn list_comma(gap: &[u8]) -> Option<usize> {
    let before = skip_trivia(gap)?;
    if gap.get(before) != Some(&b',') {
        return None;
    }
    let suffix = &gap[before + 1..];
    (skip_trivia(suffix)? == suffix.len()).then_some(before)
}

fn skip_trivia(bytes: &[u8]) -> Option<usize> {
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        if rest[0].is_ascii_whitespace() {
            i += 1;
        } else if rest.starts_with(b"//") {
            i += rest.iter().position(|&b| b == b'\n').unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            i += 2;
            let mut depth = 1;
            while depth > 0 {
                let rest = bytes.get(i..).filter(|r| !r.is_empty())?;
                if rest.starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                } else if rest.starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
        } else {
            break;
        }
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gaps(input: &[&[u8]], from: usize, to: usize) -> Vec<Vec<u8>> {
        let mut gaps = input.iter().map(|&s| s.to_vec()).collect::<Vec<_>>();
        let mut before = gaps.concat();
        retain_intervening_source(&mut gaps, from, to);
        let mut after = gaps.concat();
        before.sort_unstable();
        after.sort_unstable();
        assert_eq!(before, after);
        gaps
    }

    #[test]
    fn keeps_the_quote_prefix_on_both_sides_of_a_thematic_break() {
        let original: &[&[u8]] = &[b"", b"\r\n>\r\n> ---\r\n>\r\n> ", b""];
        assert_eq!(
            gaps(original, 0, 1),
            [b"---\r\n>\r\n> ".as_slice(), b"\r\n>\r\n> ", b""]
        );
        assert_eq!(
            gaps(original, 1, 0),
            [b"".as_slice(), b"\r\n>\r\n> ", b"\r\n>\r\n> ---"]
        );
    }

    #[test]
    fn keeps_both_substantive_gaps_at_the_removal_site_on_a_distant_move() {
        let original: &[&[u8]] = &[b"", b"\nuse old;\n", b"\nuse other;\n", b""];
        assert_eq!(
            gaps(original, 0, 2),
            [b"use old;\n".as_slice(), b"\nuse other;\n", b"\n", b""]
        );
        assert_eq!(
            gaps(original, 2, 0),
            [b"".as_slice(), b"\n", b"\nuse old;\n", b"\nuse other;"]
        );
    }

    #[test]
    fn keeps_a_line_comment_terminated_after_moving_the_last_field() {
        let original: &[&[u8]] = &[b"", b", // keep\r\n ", b""];
        assert_eq!(
            gaps(original, 1, 0),
            [b"".as_slice(), b", ", b" // keep\r\n"]
        );
        assert_eq!(list_comma(b" /* /* , */ x */ , // ,\n"), Some(17));
        assert_eq!(list_comma(b"\n,keep text\n"), None);
    }
}
