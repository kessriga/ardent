//! Inspect a property declaration while retaining the cursor in its enclosing list.

use ardent_core::properties::{EditKind, Property};
use ardent_core::tags::{PropertyDefinition, TagDefinitions};

use crate::editor::{PropertyCursor, PropertyList};
use crate::render::PropertyValue;
use crate::{Document, Page};

pub(super) struct Inspection {
    pub key: String,
    pub rows: Vec<Property>,
    pub row: usize,
    pub value: PropertyValue,
}

fn metadata(definition: PropertyDefinition) -> Vec<Property> {
    [
        ("type", Some("property".to_owned())),
        ("description", definition.description),
        ("value-type", Some(definition.value_type)),
        ("visible", Some(definition.visible.to_string())),
    ]
    .into_iter()
    .filter_map(|(name, value)| {
        Some(Property {
            name: name.into(),
            value: value?,
            inline: false,
        })
    })
    .collect()
}

impl Inspection {
    fn selected_key(&self) -> Option<&'static str> {
        match self.rows.get(self.row)?.name.as_str() {
            "type" => Some("root.type"),
            "value-type" => Some("property.value-type"),
            "visible" => Some("property.visible"),
            "description" => Some("root.description"),
            _ => None,
        }
    }

    pub fn select(&mut self, row: usize) {
        let next = row.min(self.rows.len().saturating_sub(1));
        if self.row != next {
            self.row = next;
            self.value = PropertyValue::default();
        }
    }
}

impl Document {
    fn definition(&self, key: &str) -> Option<PropertyDefinition> {
        self.property_definitions
            .get(key)
            .cloned()
            .or_else(|| TagDefinitions::default().property_definition(key))
    }

    /// Return the declaration as displayed on this row. Legacy providers set visibility per row.
    pub fn property_definition(
        &self,
        node: usize,
        row: usize,
    ) -> Option<(&str, PropertyDefinition)> {
        let key = self.declarations.get(&(node, row))?;
        let property = self.properties.get(&node)?.get(row)?;
        let definition = self.definition(key).unwrap_or_else(|| {
            let kind = match self.edits.get(&(node, row)).map(|edit| &edit.kind) {
                Some(EditKind::Formula) => "Dyn",
                _ => "String",
            };
            PropertyDefinition::new(kind, property.inline)
        });
        Some((key, definition))
    }
}

impl Page {
    fn selected_declaration(&self, cursor: &PropertyCursor) -> Option<(&str, PropertyDefinition)> {
        let node = self.tree.selected;
        let (row, _) = self.property_rows(node, cursor.list).nth(cursor.row)?;
        self.document.property_definition(node, row)
    }

    fn nested_declaration(
        &self,
        inspection: &Inspection,
    ) -> Option<(&'static str, PropertyDefinition)> {
        let key = inspection.selected_key()?;
        Some((key, self.document.definition(key)?))
    }

    pub(super) fn show_properties(&mut self) {
        let Some(cursor) = &self.cursor else {
            self.cursor = Some(PropertyCursor {
                list: PropertyList::Modal,
                ..PropertyCursor::default()
            });
            return;
        };
        if cursor.error.is_some() {
            return;
        }
        let declaration = match cursor.inspections.last() {
            Some(inspection) => self.nested_declaration(inspection),
            None => self.selected_declaration(cursor),
        };
        let Some((key, definition)) = declaration else {
            return;
        };
        if cursor.inspections.iter().any(|entry| entry.key == key) {
            return;
        }
        let inspection = Inspection {
            key: key.to_owned(),
            rows: metadata(definition),
            row: 0,
            value: PropertyValue::default(),
        };
        if let Some(cursor) = &mut self.cursor {
            cursor.inspections.push(inspection);
        }
    }

    pub(super) fn restore_inspections(&self, cursor: &mut PropertyCursor) {
        if cursor.error.is_some() {
            cursor.inspections.clear();
            return;
        }
        let mut declaration = self.selected_declaration(cursor);
        let mut retained = 0;
        for inspection in &mut cursor.inspections {
            let Some((key, definition)) = declaration else {
                break;
            };
            if key != inspection.key {
                break;
            }
            let rows = metadata(definition);
            if rows != inspection.rows {
                let old = inspection.rows.get(inspection.row);
                inspection.row = old
                    .and_then(|old| rows.iter().position(|row| row.name == old.name))
                    .unwrap_or_else(|| inspection.row.min(rows.len().saturating_sub(1)));
                if rows.get(inspection.row) != old {
                    inspection.value = PropertyValue::default();
                }
                inspection.rows = rows;
            }
            retained += 1;
            declaration = self.nested_declaration(inspection);
        }
        cursor.inspections.truncate(retained);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ardent_core::config::BrowserPreferences;
    use crossterm::event::KeyCode::{BackTab, Char, Down, Esc, PageDown, PageUp};

    use super::*;
    use crate::keymap::Keymap;
    use crate::render::snapshot;
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus};

    #[test]
    fn legacy_property_visibility_belongs_to_the_selected_row() {
        let mut doc = editing_document("tomorrow").expect("test document");
        let properties = std::sync::Arc::make_mut(&mut doc.properties);
        for (node, inline) in [(0, false), (1, true)] {
            properties.insert(
                node,
                vec![Property {
                    name: "flag".into(),
                    value: node.to_string(),
                    inline,
                }],
            );
            doc.declarations
                .insert((node, 0), "probe.entry.flag".into());
        }
        for (node, expected) in [(0, false), (1, true)] {
            let (key, definition) = doc.property_definition(node, 0).expect("legacy property");
            assert_eq!(key, "probe.entry.flag");
            assert_eq!(definition, PropertyDefinition::new("String", expected));
        }
    }

    #[test]
    fn inspect_from_either_list_and_return_to_the_selected_row() {
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {show_properties: o}}}",
        )
        .expect("valid bindings");
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations.insert((1, 2), "task.deadline".into());
            doc.property_definitions.insert(
                "task.deadline".into(),
                PropertyDefinition {
                    value_type: "String".into(),
                    visible: true,
                    description: Some("When the task is due.".into()),
                },
            );
            Ok(doc)
        };
        for (start, row) in [(Char('o'), 2), (Char('e'), 1)] {
            let mut browser = Browser::new(files(None));
            browser.keymap = Keymap::new(&prefs).expect("valid bindings");
            browser.enter(&load);
            let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
            press(&mut browser, Down);
            press(&mut browser, start);
            for _ in 0..row {
                press(&mut browser, Down);
            }
            let before = snapshot(&browser, 70, 18).0;
            if start == Char('o') {
                assert!(before.iter().any(|line| line.contains("└passage─")));
            }
            press(&mut browser, Char('o'));
            let inspected = snapshot(&browser, 70, 18).0.join("\n");
            assert!(inspected.contains("└passage › deadline─"));
            let mut below = inspected.as_str();
            for text in [
                "task.deadline",
                "type: property",
                "When the task is due.",
                "value-type: String",
                "visible: true",
            ] {
                below = below
                    .split_once(text)
                    .expect("metadata in inheritance order")
                    .1;
            }
            press(&mut browser, Down);
            press(&mut browser, Down);
            press(&mut browser, Char('o'));
            let nested = snapshot(&browser, 70, 18).0.join("\n");
            assert!(nested.contains("property.value-type"));
            assert!(nested.contains("└passage › deadline › value-type─"));
            let narrow = snapshot(&browser, 20, 12).0.join("\n");
            let footer = narrow
                .lines()
                .find(|line| line.contains("└3 …"))
                .expect("depth on bottom border");
            assert!(footer.contains("value-type┘"));
            press(&mut browser, Down);
            press(&mut browser, Down);
            press(&mut browser, Char('o'));
            press(&mut browser, Char('e'));
            press(&mut browser, BackTab);
            assert_eq!(browser.focus, Focus::Outline);
            assert!(!browser.typing());
            press(&mut browser, Esc);
            assert!(
                snapshot(&browser, 70, 18)
                    .0
                    .join("\n")
                    .contains("> ⚬ value-type: String")
            );
            press(&mut browser, Esc);
            assert_eq!(snapshot(&browser, 70, 18).0, before);
            press(&mut browser, Char('e'));
            assert!(browser.typing());
        }
    }

    #[test]
    fn a_long_description_can_be_paged_and_inspected_as_a_declaration() {
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations
                .insert((1, 1), "markdown.checkbox.checked".into());
            doc.property_definitions.insert(
                "markdown.checkbox.checked".into(),
                PropertyDefinition {
                    description: Some(format!("{}END", "long description ".repeat(60))),
                    ..PropertyDefinition::new("Boolean", true)
                },
            );
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('e'), Char('p'), Down] {
            browser.key(key, 0, false, &load);
        }
        let screen = |browser: &Browser| snapshot(browser, 40, 8);
        let (first, mut page) = screen(&browser);
        assert!(page.more);
        for _ in 0..20 {
            if !page.more {
                break;
            }
            browser.key(PageDown, page.page_height, page.more, &load);
            page = screen(&browser).1;
        }
        let last = screen(&browser).0;
        assert!(!page.more && last.join("\n").contains("END"), "{last:?}");
        browser.key(Char('p'), 0, false, &load);
        assert!(screen(&browser).0.join("\n").contains("root.description"));
        browser.key(Esc, 0, false, &load);
        assert_eq!(screen(&browser).0, last);
        for _ in 0..20 {
            browser.key(PageUp, page.page_height, false, &load);
        }
        assert_eq!(screen(&browser).0, first);
    }

    #[test]
    fn refresh_updates_metadata_and_closes_an_inspector_whose_row_disappeared() {
        let state = Cell::new(0);
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            if state.get() < 2 {
                let mut definition = PropertyDefinition::new("Boolean", true);
                if state.get() == 0 {
                    definition.description = Some("Checked?".into());
                }
                doc.declarations
                    .insert((1, 1), "markdown.checkbox.checked".into());
                doc.property_definitions
                    .insert("markdown.checkbox.checked".into(), definition);
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('e'), Char('p'), Down, Char('p')] {
            browser.key(key, 5, false, &load);
        }
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("root.description")
        );
        state.set(1);
        browser.refresh(files(None), &load);
        let screen = snapshot(&browser, 70, 18).0.join("\n");
        assert!(
            screen.contains("markdown.checkbox.checked")
                && screen.contains("> ⚬ value-type: Boolean"),
            "{screen}"
        );
        state.set(0);
        browser.refresh(files(None), &load);
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("> ⚬ value-type: Boolean")
        );
        state.set(2);
        browser.refresh(files(None), &load);
        let cursor = browser.property_cursor().expect("underlying inline cursor");
        assert!(cursor.inspections.is_empty());
        assert!(
            cursor
                .error
                .as_deref()
                .is_some_and(|e| e.contains("no longer available"))
        );
    }
}
