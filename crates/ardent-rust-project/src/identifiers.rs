//! Compare Rust identifiers without changing their source spelling.
use unicode_normalization::UnicodeNormalization;

/// Keep the lifetime marker while removing the optional raw prefix and composing Unicode.
pub fn normalized(name: &str) -> impl Iterator<Item = char> + '_ {
    let (marker, ident) = match name.strip_prefix('\'') {
        Some(ident) => ("'", ident),
        None => ("", name),
    };
    marker
        .chars()
        .chain(ident.strip_prefix("r#").unwrap_or(ident).nfc())
}

/// Compare two written names in the same scope.
pub fn same(left: &str, right: &str) -> bool {
    normalized(left).eq(normalized(right))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_raw_and_composed_names_within_their_namespace() {
        assert!(same("r#Cafe\u{301}", "Café"));
        assert!(same("'r#b", "'b"));
        assert!(same("'r#Cafe\u{301}", "'Café"));
        assert!(!same("'r#T", "T"));
        assert!(!same("r#Foo", "foo"));
    }
}
