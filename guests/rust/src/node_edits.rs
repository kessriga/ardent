use std::ops::Range;

use ardent_format_guest::node_edits::{
    Action, Declaration, Edit, Editor, Guest, PrimaryAction, Replacement,
};
use tree_sitter::Node;

use super::{Component, ENGINE};

impl ardent_format_guest::primary_property_edits::Guest for Component {
    fn declarations() -> Vec<ardent_format_guest::primary_property_edits::Declaration> {
        use ardent_format_guest::primary_property_edits::Declaration;
        vec![Declaration {
            tag: "receiver".into(),
            property: "rust.receiver.receiver-form".into(),
        }]
    }
}

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        vec![Declaration {
            tag: "body".into(),
            operation: PrimaryAction::EditContents,
            argument_editor: Editor::Multiline,
        }]
    }

    fn discover(source: Vec<u8>) -> Result<Vec<Edit>, String> {
        edits(&source)
    }

    fn prepare(
        source: Vec<u8>,
        node: u32,
        operation: Action,
        value: String,
    ) -> Result<Replacement, String> {
        let edit = edits(&source)?
            .into_iter()
            .find(|edit| edit.node == node && edit.operation == operation)
            .ok_or("this node does not support the requested edit")?;
        Ok(Replacement {
            start: edit.start,
            end: edit.end,
            bytes: value.into_bytes(),
        })
    }
}

fn edits(source: &[u8]) -> Result<Vec<Edit>, String> {
    u32::try_from(source.len()).map_err(|_| "source exceeds offset limit")?;
    ENGINE.with(|engine| {
        engine
            .as_ref()
            .map_err(ToString::to_string)?
            .collect(source, |node, kind, syntax, _| {
                let (operation, range) = editable_span(kind, syntax)?;
                Some(Edit {
                    node,
                    operation,
                    start: u32::try_from(range.start).ok()?,
                    end: u32::try_from(range.end).ok()?,
                })
            })
            .map_err(|error| error.to_string())
    })
}

fn editable_span(kind: &str, syntax: Node<'_>) -> Option<(Action, Range<usize>)> {
    match kind {
        "body" if syntax.kind() == "block" => {
            let left = syntax.child(0)?;
            let right = syntax.child(syntax.child_count().checked_sub(1)?)?;
            (left.kind() == "{" && right.kind() == "}")
                .then(|| (Action::EditContents, left.end_byte()..right.start_byte()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_written_body_offers_an_edit() -> Result<(), String> {
        let source = b"trait T { fn f(&mut self, (x, y): (u8, u8)); fn g(&self, mut var: u8, other: bool) {} }";
        let edits = Component::discover(source.to_vec())?;
        let [body] = edits.as_slice() else {
            return Err("only a written body should offer a contents edit".into());
        };
        assert_eq!(
            &source[body.start as usize - 1..body.end as usize + 1],
            b"{}"
        );
        let text = "\n        let _ = other;\n    ";
        let edit = Component::prepare(source.to_vec(), body.node, body.operation, text.into())?;
        assert_eq!(edit.bytes, text.as_bytes());
        Ok(())
    }
}
