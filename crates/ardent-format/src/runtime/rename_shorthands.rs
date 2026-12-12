use std::collections::BTreeMap;
use std::ops::Range;

use super::{CALL_FUEL, MAX_SOURCE_BYTES, Runtime, RuntimeError};
use crate::RenameAdjustment;

wasmtime::component::bindgen!({ path: "../../wit", world: "source-rename-shorthands" });
use exports::ardent::format::rename_shorthands::{Adjustment, Span};

impl Runtime {
    pub(crate) fn rename_shorthands(
        &mut self,
        source: &[u8],
        local_type: &str,
        new_name: &str,
    ) -> Result<BTreeMap<(usize, usize), RenameAdjustment>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        let entries = self.call(|i| {
            if i.component
                .get_export_index(&mut i.store, None, "ardent:format/rename-shorthands@0.1.0")
                .is_none()
            {
                return Ok(Vec::new());
            }
            let api = SourceRenameShorthands::new(&mut i.store, &i.component)?;
            i.store.set_fuel(CALL_FUEL)?;
            api.ardent_format_rename_shorthands().call_discover(
                &mut i.store,
                source,
                local_type,
                new_name,
            )
        })?;
        let mut edits = BTreeMap::new();
        for entry in entries {
            let name = range(entry.name, source.len())?;
            let edit = checked_adjustment(source, &name, entry.edit, new_name)?;
            if edits.insert((name.start, name.end), edit).is_some() {
                return Err(RuntimeError::Invalid(
                    "duplicate shorthand rename reference",
                ));
            }
        }
        Ok(edits)
    }
}

fn checked_adjustment(
    source: &[u8],
    name: &Range<usize>,
    edit: Adjustment,
    new_name: &str,
) -> Result<RenameAdjustment, RuntimeError> {
    match edit {
        Adjustment::InsertField(offset) if binding_prefix(source, offset as usize, name.start) => {
            Ok(RenameAdjustment::InsertField(offset as usize))
        }
        Adjustment::InsertValue(offset) if offset as usize == name.end => {
            Ok(RenameAdjustment::InsertValue(offset as usize))
        }
        Adjustment::Remove(pair) => {
            let erase = range(pair.erase, source.len())?;
            let retained = range(pair.retained_name, source.len())?;
            let between =
                if erase.start == name.start && binding_prefix(source, erase.end, retained.start) {
                    source.get(name.end..erase.end)
                } else if erase.end == name.end && erase.start == retained.end {
                    source.get(erase.start..name.start)
                } else {
                    None
                };
            if &source[retained.clone()] != new_name.as_bytes()
                || !whole_token(source, &retained)
                || !between.is_some_and(is_separator)
            {
                return Err(RuntimeError::Invalid(
                    "invalid shorthand rename contraction",
                ));
            }
            Ok(RenameAdjustment::Remove(erase))
        }
        _ => Err(RuntimeError::Invalid("invalid shorthand rename insertion")),
    }
}

fn range(span: Span, limit: usize) -> Result<Range<usize>, RuntimeError> {
    let range = span.start as usize..span.end as usize;
    if range.is_empty() || range.end > limit {
        return Err(RuntimeError::Invalid("invalid shorthand rename range"));
    }
    Ok(range)
}

/// A field can expand at its name, or immediately before its pattern's ref/mut modifiers.
fn binding_prefix(source: &[u8], start: usize, end: usize) -> bool {
    let Some(prefix) = source.get(start..end) else {
        return false;
    };
    if prefix.is_empty() {
        return true;
    }
    let mut remaining = prefix;
    for keyword in [b"ref", b"mut"] {
        if let Some(after) = remaining.strip_prefix(keyword) {
            let position = end - remaining.len();
            if !whole_token(source, &(position..position + keyword.len())) {
                return false;
            }
            let Some(next) = skip_trivia(after) else {
                return false;
            };
            if next.len() == after.len() {
                return false;
            }
            remaining = next;
        }
    }
    remaining.is_empty()
}

// The non-ASCII members of Unicode Pattern_White_Space accepted between Rust tokens.
const UNICODE_SPACES: [&[u8]; 5] = [
    "\u{85}".as_bytes(),
    "\u{200e}".as_bytes(),
    "\u{200f}".as_bytes(),
    "\u{2028}".as_bytes(),
    "\u{2029}".as_bytes(),
];

fn whole_token(source: &[u8], span: &Range<usize>) -> bool {
    let before = &source[..span.start];
    let after = &source[span.end..];
    let continues = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || !b.is_ascii();
    !before.ends_with(b"r#")
        && (!before.last().copied().is_some_and(continues)
            || UNICODE_SPACES.iter().any(|s| before.ends_with(s)))
        && (!after.first().copied().is_some_and(continues)
            || UNICODE_SPACES.iter().any(|s| after.starts_with(s)))
}

/// A contraction can remove only the identifier, colon and intervening trivia.
fn is_separator(bytes: &[u8]) -> bool {
    skip_trivia(bytes)
        .and_then(|after| after.strip_prefix(b":"))
        .and_then(skip_trivia)
        .is_some_and(<[u8]>::is_empty)
}

fn skip_trivia(mut bytes: &[u8]) -> Option<&[u8]> {
    while let Some((&first, rest)) = bytes.split_first() {
        bytes = match first {
            b if b.is_ascii_whitespace() => rest,
            b if !b.is_ascii() => {
                let Some(after) = UNICODE_SPACES
                    .iter()
                    .find_map(|space| bytes.strip_prefix(*space))
                else {
                    break;
                };
                after
            }
            b'/' if rest.starts_with(b"/") => {
                &rest[rest.iter().position(|byte| *byte == b'\n')? + 1..]
            }
            b'/' if rest.starts_with(b"*") => after_comment(&rest[1..])?,
            _ => break,
        };
    }
    Some(bytes)
}

fn after_comment(mut bytes: &[u8]) -> Option<&[u8]> {
    let mut depth = 1u32;
    while !bytes.is_empty() {
        if let Some(after) = bytes.strip_prefix(b"*/") {
            depth -= 1;
            if depth == 0 {
                return Some(after);
            }
            bytes = after;
        } else if let Some(after) = bytes.strip_prefix(b"/*") {
            depth += 1;
            bytes = after;
        } else {
            bytes = &bytes[1..];
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::exports::ardent::format::rename_shorthands::Contraction;
    use super::{Adjustment, Span, checked_adjustment, is_separator};
    use crate::RenameAdjustment;

    #[test]
    fn guest_insertions_can_reach_only_the_selected_pattern_modifiers() {
        for prefix in [
            "",
            "ref ",
            "mut ",
            "ref\u{200e}mut\u{2028}",
            "ref /* nested /* c */ */ mut // c\n ",
        ] {
            let source = format!("S {{ {prefix}value }}");
            let name = 4 + prefix.len()..9 + prefix.len();
            assert_eq!(
                checked_adjustment(source.as_bytes(), &name, Adjustment::InsertField(4), "new")
                    .ok(),
                Some(RenameAdjustment::InsertField(4)),
                "{prefix:?}"
            );
        }
        for (prefix, offset) in [
            ("unrelated(); ", 4),
            ("fref ", 5),
            ("r#ref ", 6),
            ("mut ref ", 4),
            ("ref ref ", 4),
            ("refmut ", 4),
            ("ref /* unfinished ", 4),
            ("mut value; ", 4),
        ] {
            let source = format!("S {{ {prefix}value }}");
            let name = 4 + prefix.len()..9 + prefix.len();
            assert!(
                checked_adjustment(
                    source.as_bytes(),
                    &name,
                    Adjustment::InsertField(offset),
                    "new"
                )
                .is_err(),
                "{prefix:?}"
            );
        }
    }

    #[test]
    fn a_contraction_must_retain_the_whole_adjacent_binding() {
        for (suffix, valid) in [
            ("value", true),
            ("ref mut value", true),
            ("ref /* c */ mut value", true),
            ("other, value", false),
            ("ref mut value2", false),
            ("mutant value", false),
        ] {
            let source = format!("old: {suffix}");
            let start = source.find("value").expect("test binding") as u32;
            let edit = Adjustment::Remove(Contraction {
                erase: Span { start: 0, end: 5 },
                retained_name: Span {
                    start,
                    end: start + 5,
                },
            });
            assert_eq!(
                checked_adjustment(source.as_bytes(), &(0..3), edit, "value").is_ok(),
                valid,
                "{source}"
            );
        }
    }

    #[test]
    fn contraction_only_removes_the_separator_between_names() {
        for separator in [":", " /* left /*nested*/ */ : // right\n"] {
            assert!(is_separator(separator.as_bytes()));
        }
        for content in [
            "",
            "::",
            "a: b",
            ":/* unclosed",
            "// no colon\n",
            ": code",
            ": // unclosed",
        ] {
            assert!(!is_separator(content.as_bytes()), "{content}");
        }
    }
}
