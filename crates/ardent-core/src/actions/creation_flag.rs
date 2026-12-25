//! Creation flags add one escape to node paths. The value after the separator stays literal.

/// Check a potential separator while the command bar still knows its original cursor position.
pub fn accepts_separator(prefix: &str) -> bool {
    prefix
        .bytes()
        .rev()
        .take_while(|&b| b == b'\\')
        .count()
        .is_multiple_of(2)
}

/// Split a flag at the first unescaped equals sign, keeping the spelling of its name.
pub fn split(flag: &str) -> (&str, Option<&str>) {
    for (index, _) in flag.match_indices('=') {
        let name = &flag[..index];
        if accepts_separator(name) {
            return (name, Some(&flag[index + 1..]));
        }
    }
    (flag, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_path_escapes_survive_the_flag_separator() {
        assert_eq!(split(r"a\=b/name"), (r"a\=b/name", None));
        assert_eq!(split(r"a\\=b"), (r"a\\", Some("b")));
        assert_eq!(split(r"a\\\=b/name="), (r"a\\\=b/name", Some("")));
        assert_eq!(split(r"name=a\=b/c=d"), ("name", Some(r"a\=b/c=d")));
    }
}
