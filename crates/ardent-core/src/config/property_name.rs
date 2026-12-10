/// Whether a name can identify a single property within its owner.
pub fn valid_property_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_alphabetic() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_and_invalid_property_names() {
        for name in ["checked", "task_count", "_due", "Count2", "total-checked"] {
            assert!(valid_property_name(name), "{name}");
        }
        for name in ["", "9count", "-count", "two counts", "count.total", "café"] {
            assert!(!valid_property_name(name), "{name}");
        }
    }
}
