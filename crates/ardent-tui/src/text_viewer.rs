//! Read a snapshot of a text value without acquiring an edit target.
use std::cell::RefCell;

use ardent_core::properties::Property;
use ardent_core::tags;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::editor::{PropertyCursor, PropertyList};
use crate::keymap::{Action, Context};
use crate::project_dialog::review_text;
use crate::render::Paging;
use crate::render::source::RowIndex;
use crate::{Browser, Page};

pub(super) struct TextViewer {
    pub title: String,
    pub text: String,
    pub scroll: usize,
    pub index: RefCell<RowIndex>,
}

impl TextViewer {
    pub fn new<'a>(title: &str, lines: impl Iterator<Item = &'a str> + Clone) -> Self {
        let indentation = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
        let margin = lines
            .clone()
            .filter_map(|line| {
                let indent = indentation(line);
                (indent < line.len()).then_some(indent)
            })
            .min()
            .unwrap_or(0);
        Self {
            title: review_text(title),
            text: lines
                .map(|line| {
                    let indent = indentation(line);
                    let text = &line[indent..];
                    if text.is_empty() {
                        String::new()
                    } else {
                        " ".repeat(indent - margin) + &review_text(text)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n"),
            scroll: 0,
            index: RefCell::default(),
        }
    }
}

impl Page {
    pub(super) fn can_view_property(
        &self,
        position: Option<(usize, usize)>,
        property: &Property,
    ) -> bool {
        property.value.contains('\n')
            || self.property_source(position).is_some()
            || position.is_some_and(|pos| {
                self.document.declarations.get(&pos).is_some_and(|key| {
                    self.document.declaration_for_row(key) == "system.node.content"
                }) && (!property.value.is_empty() || self.document.empty_strings.contains(&pos))
            })
    }

    fn property_source(&self, position: Option<(usize, usize)>) -> Option<&[u8]> {
        let (node, row) = position?;
        if self.document.declarations.get(&(node, row))? != tags::SOURCE_RANGE {
            return None;
        }
        self.document
            .bytes
            .get(self.document.outline.nodes.get(node)?.source_range()?)
    }

    fn view_property(
        &self,
        position: Option<(usize, usize)>,
        property: &Property,
    ) -> Option<TextViewer> {
        if let Some(bytes) = self.property_source(position) {
            return Some(TextViewer {
                title: review_text(&property.name),
                text: String::from_utf8_lossy(bytes).into_owned(),
                scroll: 0,
                index: RefCell::default(),
            });
        }
        self.can_view_property(position, property)
            .then(|| TextViewer::new(&property.name, property.value.lines()))
    }

    pub(super) fn property_text_viewer(&self, cursor: &PropertyCursor) -> Option<TextViewer> {
        let inspection = cursor.inspections.last();
        if inspection.is_none() && cursor.list == PropertyList::Inline {
            let (row, property) = self
                .property_rows(self.tree.selected, cursor.list)
                .nth(cursor.row)?;
            return self.view_property(Some((self.tree.selected, row)), property);
        }
        let (folds, root) = inspection.map_or((&cursor.folds, cursor.row), |entry| {
            (&entry.folds, entry.row)
        });
        let rows = self.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
        let row = rows.get(folds.position(&rows, root))?;
        self.view_property(row.node_property, &row.property)
    }
}

impl Browser {
    pub(super) fn viewer_key(&mut self, key: KeyEvent, page: &Paging) -> bool {
        let Some(viewer) = &mut self.text_viewer else {
            return false;
        };
        if key.modifiers == KeyModifiers::NONE
            && matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
        {
            self.text_viewer = None;
            return true;
        }
        let first = page.first_row.unwrap_or(viewer.scroll);
        match self.keymap.resolve(Context::Properties, key) {
            Some(Action::Previous) => viewer.scroll = first.saturating_sub(1),
            Some(Action::Next) if page.more => viewer.scroll = first.saturating_add(1),
            Some(Action::PageUp) => viewer.scroll = first.saturating_sub(page.page_height),
            Some(Action::PageDown) if page.more => {
                viewer.scroll = first.saturating_add(page.page_height)
            }
            _ => {}
        }
        true
    }
}
