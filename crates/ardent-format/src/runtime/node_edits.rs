use std::collections::BTreeMap;
use std::ops::Range;

use ardent_core::actions::{
    ArgumentEditor, NodeAction, NodeEditDeclaration, NodeEditRange, PrimaryAction,
};
use ardent_core::tags::FormatTag;

use super::{
    CALL_FUEL, Instance, MAX_SOURCE_BYTES, Runtime, RuntimeError, diagnostic, source_node_index,
};

wasmtime::component::bindgen!({ path: "../../wit", world: "source-node-edits" });
use exports::ardent::format::node_edits::{Action, Editor, PrimaryAction as GuestPrimaryAction};

impl From<Action> for NodeAction {
    fn from(action: Action) -> Self {
        match action {
            Action::EditContents => Self::SetContents,
        }
    }
}

impl From<NodeAction> for Action {
    fn from(action: NodeAction) -> Self {
        match action {
            NodeAction::SetContents => Self::EditContents,
        }
    }
}

impl Instance {
    fn node_edit_bindings(&mut self) -> wasmtime::Result<Option<SourceNodeEdits>> {
        if self
            .component
            .get_export_index(&mut self.store, None, "ardent:format/node-edits@0.1.0")
            .is_none()
        {
            return Ok(None);
        }
        let bindings = SourceNodeEdits::new(&mut self.store, &self.component)?;
        self.prepare()?;
        self.store.set_fuel(CALL_FUEL)?;
        Ok(Some(bindings))
    }
}

impl Runtime {
    pub(super) fn add_node_edits(
        &mut self,
        format: &str,
        tags: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), RuntimeError> {
        let declarations = self.call(|i| match i.node_edit_bindings()? {
            Some(bindings) => bindings
                .ardent_format_node_edits()
                .call_declarations(&mut i.store),
            None => Ok(Vec::new()),
        })?;
        for entry in declarations {
            let edit = NodeEditDeclaration {
                action: match entry.operation {
                    GuestPrimaryAction::SetNameProperty => {
                        PrimaryAction::SetProperty("system.root.name".into())
                    }
                    GuestPrimaryAction::EditContents => PrimaryAction::SetContents,
                },
                editor: match entry.argument_editor {
                    Editor::SingleLine => ArgumentEditor::SingleLine,
                    Editor::Multiline => ArgumentEditor::Multiline,
                },
            };
            install_primary_edit(tags, &format!("{format}.{}", entry.tag), edit)?;
        }
        Ok(())
    }

    pub(crate) fn node_edits(
        &mut self,
        source: &[u8],
    ) -> Result<BTreeMap<usize, NodeEditRange>, RuntimeError> {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("source exceeds action input limit"));
        }
        let entries = self
            .call(|i| match i.node_edit_bindings()? {
                Some(bindings) => bindings
                    .ardent_format_node_edits()
                    .call_discover(&mut i.store, source),
                None => Ok(Ok(Vec::new())),
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        let mut edits = BTreeMap::new();
        for entry in entries {
            let index = usize::try_from(entry.node)
                .ok()
                .and_then(|index| index.checked_add(1))
                .ok_or(RuntimeError::Invalid("invalid editable node index"))?;
            let range = checked_range(source, entry.start, entry.end)?;
            if edits
                .insert(
                    index,
                    NodeEditRange {
                        action: entry.operation.into(),
                        range,
                    },
                )
                .is_some()
            {
                return Err(RuntimeError::Invalid("duplicate editable node"));
            }
        }
        if !edits.is_empty() && std::str::from_utf8(source).is_err() {
            check_offered_text(source, edits.values().map(|edit| &edit.range))?;
        }
        Ok(edits)
    }

    pub(crate) fn prepare_node_edit(
        &mut self,
        source: &[u8],
        owner: usize,
        action: NodeAction,
        value: &str,
    ) -> Result<(Range<usize>, Vec<u8>), RuntimeError> {
        let index = source_node_index(source, owner)?.ok_or(RuntimeError::Invalid(
            "file root has no editable source node",
        ))?;
        if value.len() > MAX_SOURCE_BYTES {
            return Err(RuntimeError::Invalid("node edit exceeds source limit"));
        }
        let edit = self
            .call(|i| match i.node_edit_bindings()? {
                Some(bindings) => bindings.ardent_format_node_edits().call_prepare(
                    &mut i.store,
                    source,
                    index,
                    action.into(),
                    value,
                ),
                None => Ok(Err("format does not support node edits".into())),
            })?
            .map_err(|error| RuntimeError::Action(diagnostic::summary(error)))?;
        let range = checked_range(source, edit.start, edit.end)?;
        check_text(&source[range.clone()])?;
        if (source.len() - range.len()).saturating_add(edit.bytes.len()) > MAX_SOURCE_BYTES
            || edit.bytes != value.as_bytes()
        {
            return Err(RuntimeError::Invalid("unexpected node edit replacement"));
        }
        Ok((range, edit.bytes))
    }
}

pub(super) fn install_primary_edit(
    tags: &mut BTreeMap<String, FormatTag>,
    owner: &str,
    edit: NodeEditDeclaration,
) -> Result<(), RuntimeError> {
    let tag = tags.get_mut(owner).ok_or(RuntimeError::Invalid(
        "node edit declared on an unknown tag",
    ))?;
    if !tag.is_node {
        return Err(RuntimeError::Invalid(
            "a format mixin cannot declare a primary node edit",
        ));
    }
    if tag.edit_action.is_some() {
        return Err(RuntimeError::Invalid("duplicate default node edit"));
    }
    tag.edit_action = Some(edit);
    Ok(())
}

fn check_text(bytes: &[u8]) -> Result<(), RuntimeError> {
    std::str::from_utf8(bytes)
        .map(|_| ())
        .map_err(|_| RuntimeError::Invalid("node edit text is not UTF-8"))
}

// A plugin can offer overlapping interiors. Check each covered byte at most once.
fn check_offered_text<'a>(
    source: &[u8],
    ranges: impl Iterator<Item = &'a Range<usize>>,
) -> Result<(), RuntimeError> {
    let mut ranges: Vec<_> = ranges.collect();
    ranges.sort_unstable_by_key(|range| range.start);
    let mut checked_to = 0;
    for range in ranges {
        if range.end > checked_to {
            check_text(&source[range.start.max(checked_to)..range.end])?;
            checked_to = range.end;
        }
    }
    Ok(())
}

fn checked_range(source: &[u8], start: u32, end: u32) -> Result<Range<usize>, RuntimeError> {
    let range = start as usize..end as usize;
    let boundary = |offset| {
        source
            .get(offset)
            .is_none_or(|byte: &u8| byte & 0xc0 != 0x80)
    };
    if source.get(range.clone()).is_none() || !boundary(range.start) || !boundary(range.end) {
        return Err(RuntimeError::Invalid("invalid node edit range"));
    }
    Ok(range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_bytes_only_inside_offered_text() {
        let bytes = b"a\xffbc\xfed";
        let valid = [5..6, 2..4, 2..3, 0..1, 4..4];
        assert!(check_offered_text(bytes, valid.iter()).is_ok());
        let invalid = [2..4, 3..6];
        assert!(check_offered_text(bytes, invalid.iter()).is_err());
        assert!(check_text(&bytes[0..3]).is_err());
    }

    #[test]
    fn rejects_ranges_outside_utf8_text_and_accepts_empty_interiors() {
        let bytes = "α{}".as_bytes();
        assert_eq!(checked_range(bytes, 3, 3).ok(), Some(3..3));
        for (start, end) in [(0, 1), (1, 2), (3, 2), (4, 5)] {
            assert!(checked_range(bytes, start, end).is_err());
        }
    }
}
