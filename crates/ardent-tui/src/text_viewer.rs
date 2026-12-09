//! Read a snapshot of a multiline value without acquiring an edit target.
use ardent_core::properties::Property;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::editor::{PropertyCursor, PropertyList};
use crate::keymap::{Action, Context};
use crate::project_dialog::review_text;
use crate::render::Paging;
use crate::{Browser, Page};

pub(super) struct TextViewer {
    pub title: String,
    pub text: String,
    pub scroll: usize,
}

impl TextViewer {
    pub fn new(title: &str, lines: impl Iterator<Item = impl AsRef<str>>) -> Self {
        Self {
            title: review_text(title),
            text: lines
                .map(|line| review_text(line.as_ref()))
                .collect::<Vec<_>>()
                .join("\n"),
            scroll: 0,
        }
    }

    fn property(property: &Property) -> Option<Self> {
        property
            .value
            .contains('\n')
            .then(|| Self::new(&property.name, property.value.lines()))
    }
}

impl Page {
    pub(super) fn property_text_viewer(&self, cursor: &PropertyCursor) -> Option<TextViewer> {
        let inspection = cursor.inspections.last();
        if inspection.is_none() && cursor.list == PropertyList::Inline {
            let (_, property) = self
                .property_rows(self.tree.selected, cursor.list)
                .nth(cursor.row)?;
            return TextViewer::property(property);
        }
        let (folds, root) = inspection.map_or((&cursor.folds, cursor.row), |entry| {
            (&entry.folds, entry.row)
        });
        let rows = self.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
        TextViewer::property(&rows.get(folds.position(&rows, root))?.property)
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
