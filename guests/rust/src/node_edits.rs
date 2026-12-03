use std::ops::Range;

use ardent_format_guest::node_edits::{Action, Declaration, Edit, Editor, Guest, Replacement};
use tree_sitter::Node;

use super::{Component, ENGINE, actions};

impl Guest for Component {
    fn declarations() -> Vec<Declaration> {
        vec![
            Declaration {
                tag: "parameter".into(),
                operation: Action::SetName,
                argument_editor: Editor::SingleLine,
            },
            Declaration {
                tag: "body".into(),
                operation: Action::EditContents,
                argument_editor: Editor::Multiline,
            },
        ]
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
        if operation == Action::SetName && !actions::valid_identifier(&value) {
            return Err("name must be one Rust parameter identifier".into());
        }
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
        "parameter" if syntax.kind() == "parameter" => {
            let pattern = syntax.child_by_field_name("pattern")?;
            (pattern.kind() == "identifier").then(|| (Action::SetName, pattern.byte_range()))
        }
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
    fn only_a_simple_parameter_name_or_a_written_body_is_editable() -> Result<(), String> {
        let source = b"trait T { fn f(&mut self, (x, y): (u8, u8)); fn g(&self, mut var: u8, other: bool) {} }";
        let edits = Component::discover(source.to_vec())?;
        let spans: Vec<_> = edits
            .iter()
            .map(|edit| {
                (
                    edit.operation,
                    &source[edit.start as usize..edit.end as usize],
                )
            })
            .collect();
        assert_eq!(
            spans,
            [
                (Action::SetName, b"var".as_slice()),
                (Action::SetName, b"other".as_slice()),
                (Action::EditContents, b"".as_slice())
            ]
        );
        let name = &edits[0];
        let body = &edits[2];
        assert_eq!(
            &source[body.start as usize - 1..body.end as usize + 1],
            b"{}"
        );
        assert!(
            Component::prepare(
                source.to_vec(),
                name.node,
                name.operation,
                "mut other".into()
            )
            .is_err()
        );
        assert!(Component::prepare(source.to_vec(), name.node, body.operation, "".into()).is_err());
        let edit =
            Component::prepare(source.to_vec(), name.node, name.operation, "r#match".into())?;
        assert_eq!(edit.bytes, b"r#match");
        let text = "\n        let _ = other;\n    ";
        let edit = Component::prepare(source.to_vec(), body.node, body.operation, text.into())?;
        assert_eq!(edit.bytes, text.as_bytes());
        Ok(())
    }
}
