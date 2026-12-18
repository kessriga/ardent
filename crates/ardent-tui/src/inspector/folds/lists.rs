use std::borrow::Cow;

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{TagDefinitions, ValueType};

use super::{Contents, Document, Field, Page, PropertyCursor, PropertyList, Row, property};

pub(super) fn structured_kind(
    doc: &Document,
    declaration: Option<&str>,
    contents: &Contents,
) -> Option<ValueType> {
    let kind = match contents {
        Contents::Definition(_, DeclarationField::TagRules) => ValueType::RuleList,
        Contents::Definition(owner, DeclarationField::PropertyDefault) => {
            doc.definition(owner)?.kind()?
        }
        Contents::TagField(_, kind) | Contents::LocalValue(kind, ..) => *kind,
        Contents::ChildDefault(_, _, field) => field.kind,
        Contents::Scalar => doc.definition(declaration?)?.kind()?,
        _ => return None,
    };
    (matches!(kind, ValueType::Plugin(name) if doc.value_types.contains_key(name.as_str()))
        || kind.item_type().is_some()
        || !kind.value_fields().is_empty())
    .then_some(kind)
}

pub(super) fn ordinary_fields(
    kind: ValueType,
    value: &str,
    definitions: &TagDefinitions,
) -> Vec<Field> {
    let Some(items) = kind.list_parse(value).and_then(|v| kind.list_items(&v)) else {
        return Vec::new();
    };
    let item_kind = kind.choice_kind();
    item_fields(
        item_kind,
        items.iter().filter_map(|v| item_kind.display(v)),
        definitions,
    )
}

pub(super) fn item_fields(
    kind: ValueType,
    values: impl Iterator<Item = impl AsRef<str>>,
    definitions: &TagDefinitions,
) -> Vec<Field> {
    values
        .enumerate()
        .map(|(index, value)| {
            let value = value.as_ref();
            let (label, contents) = match kind {
                ValueType::Tag => (
                    definitions.declaration_label(value),
                    Contents::Tag(value.into()),
                ),
                ValueType::String => (
                    if value.is_empty() { "\"\"" } else { value }.into(),
                    Contents::LiteralText,
                ),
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
        if matches!(
            self.contents,
            Contents::Definition(_, DeclarationField::TagRequires)
        ) {
            return false;
        }
        self.structured_kind
            .and_then(ValueType::item_type)
            .is_some()
            || matches!(
                self.contents,
                Contents::FixedChoices(..) | Contents::List(..) | Contents::Children(_)
            )
            || self
                .declaration
                .as_deref()
                .and_then(|id| doc.definition(id))
                .is_some_and(|definition| definition.value_type.as_str().starts_with("List<"))
    }

    fn list_target(&self, page: &Page) -> Option<EditTarget> {
        if page.source_only {
            return None;
        }
        if let Contents::List(super::Items::DeclaredTags(owner, _), ids) = &self.contents {
            let doc = &page.document;
            return Some(EditTarget {
                kind: EditKind::AppendDeclaredTag {
                    owner: owner.clone(),
                    original: ids.clone(),
                },
                file: doc.outline.nodes.first()?.label.clone(),
                node: doc.outline.nodes.get(page.tree.selected)?.path.clone(),
                entry: doc.tag_definitions.declared_tags_section(owner)?.into(),
                plugin: String::new(),
                field: self.declaration.clone()?,
                row_name: self.property.name.clone(),
                original: self.property.value.clone(),
            });
        }
        let target = self
            .edit_target(&page.document)
            .cloned()
            .or_else(|| self.declaration_edit_target(&page.document, page.tree.selected))?;
        (target.kind.is_ordinary_list_writer()
            || matches!(
                &target.kind,
                EditKind::AssignedTags { .. } | EditKind::FixedChoices { .. }
            ))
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
    pub(crate) can_append: bool,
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
        let position = folds.position(&rows, root);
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
        let index = index.and_then(|i| {
            let Some(target) = target.as_ref() else {
                return Some(i);
            };
            if matches!(header.contents, Contents::LocalValue(..))
                || !matches!(
                    target.kind,
                    EditKind::TagField { .. } | EditKind::Tag { .. } | EditKind::UnsetTag { .. }
                )
            {
                return Some(i);
            }
            let definition = self.document.definition(header.declaration.as_deref()?)?;
            match self.document.tag_definitions.formula(&definition) {
                Some("union(this)") => {
                    let kind = definition.kind()?;
                    let item = kind.item_type()?;
                    let shown = kind.list_items(&kind.list_parse(&header.property.value)?)?;
                    let id = item.choice_key(shown.get(i)?)?;
                    kind.list_items(&target.kind.local_input()?)?
                        .iter()
                        .position(|v| item.choice_key(v).as_ref() == Some(&id))
                }
                Some("replace(this)") | None => Some(i),
                _ => None,
            }
        });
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
                can_append: list.target.is_some(),
                can_edit_item: list.index.is_some(),
            })
    }

    pub(crate) fn list_for_append(&self, cursor: &PropertyCursor) -> Option<EditTarget> {
        self.selected_list(cursor)?.target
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
            structured_kind: None,
            contents: Contents::Scalar,
            tag_leaf: false,
        },
    );
    Some(index)
}
