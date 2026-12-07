use std::borrow::Cow;

use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::ValueType;
use ardent_core::view::FieldValue;

use super::{Contents, Document, Field, Page, PropertyCursor, PropertyList, Row, property};

pub(super) struct OrdinaryList {
    kind: ValueType,
    choices: Vec<FieldValue>,
}

impl OrdinaryList {
    pub(super) fn for_row(
        doc: &Document,
        declaration: Option<&str>,
        contents: &Contents,
        value: &str,
    ) -> Option<Self> {
        let definition = declaration.and_then(|key| doc.definition(key));
        let kind = match contents {
            Contents::TagField(_, kind) => *kind,
            Contents::ChildDefault(_, _, field) => field.kind,
            Contents::Scalar => definition.as_ref()?.kind()?,
            _ => return None,
        };
        kind.item_type()?;
        let choices = definition
            .filter(|_| matches!(value, "" | "[]"))
            .and_then(|d| d.allowed_values)
            .unwrap_or_default();
        Some(Self { kind, choices })
    }

    pub(super) fn expandable(&self, value: &str) -> bool {
        !self.choices.is_empty() || !matches!(value, "" | "[]")
    }

    pub(super) fn fields(&self, value: &str) -> Vec<Field> {
        let item_kind = self.kind.choice_kind();
        if !self.choices.is_empty() {
            return self
                .choices
                .iter()
                .filter_map(|v| item_kind.display(v))
                .enumerate()
                .map(|(index, text)| {
                    let text = if item_kind == ValueType::String && text.is_empty() {
                        "\"\"".into()
                    } else {
                        text
                    };
                    (
                        format!("@choice/{index}"),
                        property("allowed value", text),
                        None,
                        Contents::Scalar,
                    )
                })
                .collect();
        }
        let Some(items) = self
            .kind
            .list_parse(value)
            .and_then(|v| self.kind.list_items(&v))
        else {
            return Vec::new();
        };
        item_fields(item_kind, items.iter().filter_map(|v| item_kind.display(v)))
    }
}

pub(super) fn item_fields(
    kind: ValueType,
    values: impl Iterator<Item = impl AsRef<str>>,
) -> Vec<Field> {
    values
        .enumerate()
        .map(|(index, value)| {
            let value = value.as_ref();
            let (label, contents) = match kind {
                ValueType::Tag => (format!("#{value}"), Contents::Tag(value.into())),
                ValueType::String if value.is_empty() => ("\"\"".into(), Contents::Scalar),
                _ => (value.into(), Contents::Scalar),
            };
            (
                format!("@item/{index}"),
                property("", label),
                None,
                contents,
            )
        })
        .collect()
}

impl Row<'_> {
    fn list_header(&self, doc: &Document) -> bool {
        self.ordinary_list.is_some()
            || matches!(
                self.contents,
                Contents::FixedChoices(..) | Contents::List(..) | Contents::Children(_)
            )
            || self
                .declaration
                .as_deref()
                .and_then(|id| doc.definition(id))
                .is_some_and(|definition| definition.value_type.starts_with("List<"))
    }

    fn list_target(&self, page: &Page) -> Option<EditTarget> {
        let target = self
            .edit_target(&page.document)
            .cloned()
            .or_else(|| self.declaration_edit_target(&page.document, page.tree.selected))?;
        matches!(
            &target.kind,
            EditKind::AssignedTags { .. }
                | EditKind::FixedChoices { .. }
                | EditKind::TagField { .. }
                | EditKind::Tag { .. }
                | EditKind::UnsetTag { .. }
                | EditKind::ChildDefault { .. }
        )
        .then_some(target)
    }
}

struct SelectedList {
    path: Vec<String>,
    target: Option<EditTarget>,
    direct: bool,
    index: Option<usize>,
}

#[derive(Default)]
pub(crate) struct ListControls {
    pub(crate) can_append: Option<bool>,
    pub(crate) can_edit_item: bool,
}

impl Page {
    fn selected_list(&self, cursor: &PropertyCursor) -> Option<SelectedList> {
        if cursor.list == PropertyList::Node {
            return None;
        }
        let inspection = cursor.inspections.last();
        let (root, folds) = inspection.map_or((cursor.row, &cursor.folds), |entry| {
            (entry.row, &entry.folds)
        });
        let rows = self.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
        let position = if cursor.list == PropertyList::Inline && inspection.is_none() {
            cursor.row
        } else {
            folds.position(&rows, root)
        };
        self.enclosing_list(&rows, position)
    }

    fn enclosing_list(&self, rows: &[Row<'_>], position: usize) -> Option<SelectedList> {
        let row = rows.get(position)?;
        let header = rows[..=position].iter().rev().find(|candidate| {
            row.path.starts_with(&candidate.path) && candidate.list_header(&self.document)
        })?;
        let relative = &row.path[header.path.len()..];
        let target = header.list_target(self);
        let index = match (relative, target.as_ref().map(|t| &t.kind)) {
            ([id], Some(EditKind::AssignedTags { original, .. })) => {
                original.iter().position(|tag| tag == id)
            }
            ([id], Some(_)) => id.strip_prefix("@item/").and_then(|i| i.parse().ok()),
            _ => None,
        };
        Some(SelectedList {
            path: header.path.clone(),
            target,
            direct: relative.len() <= 1,
            index,
        })
    }

    pub(crate) fn list_controls(&self, rows: &[Row<'_>], selected: usize) -> ListControls {
        self.enclosing_list(rows, selected)
            .map_or_else(ListControls::default, |list| ListControls {
                can_append: Some(list.target.is_some()),
                can_edit_item: list.index.is_some(),
            })
    }

    pub(crate) fn list_for_append(&self, cursor: &PropertyCursor) -> Option<Option<EditTarget>> {
        Some(self.selected_list(cursor)?.target)
    }

    pub(crate) fn list_row(
        &self,
        cursor: &PropertyCursor,
    ) -> Option<(Option<EditTarget>, Option<usize>)> {
        let list = self.selected_list(cursor)?;
        list.direct.then_some((list.target, list.index))
    }

    pub(crate) fn open_list_for_insert(&self, cursor: &mut PropertyCursor) -> Option<Vec<String>> {
        if cursor.list == PropertyList::Inline && cursor.inspections.is_empty() {
            return None;
        }
        let list = self.selected_list(cursor)?;
        list.target?;
        let folds = cursor
            .inspections
            .last_mut()
            .map_or(&mut cursor.folds, |entry| &mut entry.folds);
        folds.opened.insert(list.path.clone());
        Some(list.path)
    }
}

pub(crate) fn append_list_draft_row(rows: &mut Vec<Row<'_>>, parent: &[String]) -> Option<usize> {
    let header = rows.iter().position(|row| row.path == parent)?;
    let index = header
        + 1
        + rows[header + 1..]
            .iter()
            .take_while(|row| row.path.starts_with(parent))
            .count();
    let mut path = parent.to_vec();
    path.push("@new-list-item".into());
    rows.insert(
        index,
        Row {
            root: rows[header].root,
            path,
            property: Cow::Owned(property("", String::new())),
            section: None,
            declaration: None,
            node_property: None,
            ordinary_list: None,
            contents: Contents::Scalar,
            tag_leaf: false,
        },
    );
    Some(index)
}
