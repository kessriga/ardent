use std::ops::Range;

use ardent_format_guest::content_edits::{ContentEdit, Guest};
use ardent_format_guest::primary_property_edits;
use tree_sitter::Node;

use super::{Component, ENGINE};

impl primary_property_edits::Guest for Component {
    fn declarations() -> Vec<primary_property_edits::Declaration> {
        [
            ("receiver", "rust.receiver.receiver-form"),
            ("body", "system.node.content"),
        ]
        .into_iter()
        .map(|(tag, property)| primary_property_edits::Declaration {
            tag: tag.into(),
            property: property.into(),
        })
        .collect()
    }
}

impl Guest for Component {
    fn discover(source: Vec<u8>) -> Result<Vec<ContentEdit>, String> {
        u32::try_from(source.len()).map_err(|_| "source exceeds offset limit")?;
        ENGINE.with(|engine| {
            engine
                .as_ref()
                .map_err(ToString::to_string)?
                .collect(&source, |node, kind, syntax, _| {
                    if kind != "body" {
                        return None;
                    }
                    let range = body_interior(syntax)?;
                    Some(ContentEdit {
                        node,
                        start: range.start as u32,
                        end: range.end as u32,
                        initial: std::str::from_utf8(&source[range]).ok()?.to_owned(),
                        multiline: true,
                    })
                })
                .map_err(|e| e.to_string())
        })
    }
}

pub(super) fn body_interior(syntax: Node<'_>) -> Option<Range<usize>> {
    if syntax.kind() != "block" {
        return None;
    }
    let left = syntax.child(0)?;
    let right = syntax.child(syntax.child_count().checked_sub(1)?)?;
    (left.kind() == "{" && right.kind() == "}").then(|| left.end_byte()..right.start_byte())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_format_guest::property_actions;

    #[test]
    fn a_written_body_offers_its_exact_interior_as_a_multiline_property() -> Result<(), String> {
        let source = b"trait T { fn f(); fn g() {  } }";
        let edits = Component::discover(source.to_vec())?;
        let [body] = edits.as_slice() else {
            return Err("expected one editable body".into());
        };
        assert_eq!(body.initial, "  ");
        assert!(body.multiline);
        let text = "\n    fn nested() {}\n";
        let replacement = <Component as property_actions::Guest>::prepare(
            source.to_vec(),
            body.node,
            "system.node.content".into(),
            text.into(),
        )?;
        assert_eq!((replacement.start, replacement.end), (body.start, body.end));
        assert_eq!(replacement.bytes, text.as_bytes());
        assert_eq!(
            &source[body.start as usize - 1..body.end as usize + 1],
            b"{  }"
        );
        Ok(())
    }
}
