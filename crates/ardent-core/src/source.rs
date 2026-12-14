//! Source passages shared by formula evaluation, preview and editing.
use std::borrow::Cow;

use crate::outline::Node;
use crate::tags::{TagDefinitions, TagSource};

mod body;
pub use body::BodyText;

/// Resolve a written Rust body through its format package even when the namespace was changed.
pub fn body_text(node: &Node, bytes: &[u8], definitions: &TagDefinitions) -> Option<BodyText> {
    let (namespace, kind) = node.type_tag.split_once('.')?;
    if kind != "body" || node.range.len() < 2 {
        return None;
    }
    let rust = match definitions.tag_source(&node.type_tag) {
        Some(TagSource::Format(name)) => name == "rust",
        None => namespace == "rust",
        _ => false,
    };
    if !rust {
        return None;
    }
    BodyText::from_source(bytes, node.range.start + 1..node.range.end - 1)
}

/// The unwrapped passage displayed in Source, with the surrounding source indentation removed.
pub fn content<'a>(
    node: &Node,
    bytes: &'a [u8],
    definitions: &TagDefinitions,
) -> Option<Cow<'a, str>> {
    let range = node.source_range()?;
    let passage = bytes.get(range.clone())?;
    if let Some(body) = body_text(node, bytes, definitions) {
        return Some(Cow::Owned(body.text().to_owned()));
    }
    let text = String::from_utf8_lossy(passage);
    if !text.contains('\n') {
        return Some(text);
    }
    let indent = passage_indent(bytes, range.start, passage);
    if indent == 0 {
        return Some(text);
    }
    let mut lines = text.split_inclusive('\n');
    let mut content = String::from(lines.next().unwrap_or_default());
    for line in lines {
        content.push_str(&line[leading_indent(line.as_bytes()).min(indent)..]);
    }
    Some(Cow::Owned(content))
}

pub fn passage_indent(bytes: &[u8], start: usize, passage: &[u8]) -> usize {
    if passage.is_empty() || passage.len() == bytes.len() {
        return 0;
    }
    closing_indent(passage).unwrap_or_else(|| {
        let before = bytes.get(..start).unwrap_or_default();
        leading_indent(before.rsplit(|&b| b == b'\n').next().unwrap_or_default())
    })
}

// A closing delimiter on its own line gives the base indent even if the group opens on a continuation line.
fn closing_indent(passage: &[u8]) -> Option<usize> {
    let closer = match passage.first()? {
        b'{' => b'}',
        b'[' => b']',
        b'(' => b')',
        _ => return None,
    };
    let before_closer = passage.trim_ascii_end().strip_suffix(&[closer])?;
    let newline = before_closer.iter().rposition(|&b| b == b'\n')?;
    let closing_line = &before_closer[newline + 1..];
    let indent = leading_indent(closing_line);
    (indent == closing_line.len()).then_some(indent)
}

fn leading_indent(line: &[u8]) -> usize {
    line.iter()
        .take_while(|b| matches!(b, b' ' | b'\t'))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::{Outline, ScannedNode};
    use crate::tags::FormatTag;

    #[test]
    fn only_a_rust_provider_unwraps_a_namespaced_body() {
        let bytes = b"{ work(); }";
        let node = ScannedNode {
            kind: "body".into(),
            label: "body".into(),
            declared_name: false,
            range: 0..bytes.len(),
            label_ranges: vec![],
            children: vec![],
        };
        let outline = Outline::build("syntax", "a.rs", bytes, std::slice::from_ref(&node));
        let canonical = Outline::build("rust", "a.rs", bytes, &[node]);
        let node = &outline.nodes[1];
        let mut definitions = TagDefinitions::default();
        assert_eq!(
            content(node, bytes, &definitions).as_deref(),
            Some("{ work(); }")
        );
        let foreign = FormatTag {
            format_plugin: Some("company-parser".into()),
            ..Default::default()
        };
        let other = &canonical.nodes[1];
        assert!(body_text(other, bytes, &definitions).is_some());
        definitions.extend_format_metadata([("rust.body".into(), foreign)].into());
        assert!(body_text(other, bytes, &definitions).is_none());
        let tag = FormatTag {
            format_plugin: Some("rust".into()),
            ..Default::default()
        };
        definitions.extend_format_metadata([("syntax.body".into(), tag)].into());
        assert_eq!(
            content(node, bytes, &definitions).as_deref(),
            Some("work();")
        );
    }

    #[test]
    fn closing_indent_requires_a_matching_delimiter_on_its_own_line() {
        for (passage, expected) in [
            ("(\r\n    value\r\n  )\r\n", Some(2)),
            ("{\n  }", Some(2)),
            ("[\n  }", None),
            ("(\n  value)", None),
            ("[]", None),
        ] {
            assert_eq!(
                super::closing_indent(passage.as_bytes()),
                expected,
                "{passage:?}"
            );
        }
    }
}
