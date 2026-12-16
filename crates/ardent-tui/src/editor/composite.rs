use std::io;

use ardent_core::config::PropertyEditor;
use ardent_core::tags::ValueType;

use super::{Draft, Mode, Page, PropertyCursor, PropertyList};
use ardent_core::{actions::ArgumentEditor, properties::EditTarget};

pub(super) struct CompositeDraft {
    kind: ValueType,
    parent: Vec<String>,
    fields: Vec<String>,
    selected: usize,
}

impl Page {
    pub(super) fn source_field_cursor(
        &self,
        target: &EditTarget,
        preset: PropertyEditor,
    ) -> Option<PropertyCursor> {
        let kind = self.document.definition(&target.row_name)?.kind()?;
        let first = kind.value_fields().first()?;
        let node = self.tree.selected;
        let (&(_, row), _) = self
            .document
            .edits
            .range((node, 0)..=(node, usize::MAX))
            .find(|(_, value)| *value == target)?;
        let mut cursor = PropertyCursor {
            list: PropertyList::Modal,
            ..Default::default()
        };
        self.select_node_property(&mut cursor, row);
        cursor.folds.focus_field(first.name);
        cursor.start_draft(
            self.selected_property_draft(&cursor, preset)
                .unwrap_or_else(|| {
                    Err(io::Error::other(
                        "The selected field is no longer available.",
                    ))
                }),
        );
        Some(cursor)
    }

    pub(super) fn selected_property_draft(
        &self,
        cursor: &PropertyCursor,
        preset: PropertyEditor,
    ) -> Option<io::Result<Draft>> {
        let entry = cursor.inspections.last();
        let (root, folds) = entry.map_or((cursor.row, &cursor.folds), |e| (e.row, &e.folds));
        let rows = self.fold_rows(cursor.list, entry.map(|e| e.source()), folds);
        let row = rows.get(folds.position(&rows, root))?;
        let target = row.writable_target(self)?;
        if !row.is_value_field() {
            return Some(self.property_draft(&target, preset));
        }
        let (name, path) = row.path.split_last()?;
        let parent = rows.iter().find(|r| r.path == path)?;
        let kind = parent.composite_kind()?;
        let selected = kind.value_fields().iter().position(|f| f.name == name)?;
        Some(self.field_draft(&target, preset, kind, path, selected))
    }

    fn field_draft(
        &self,
        target: &EditTarget,
        preset: PropertyEditor,
        kind: ValueType,
        path: &[String],
        selected: usize,
    ) -> io::Result<Draft> {
        let mut draft = Draft::new(target, preset, None);
        draft.editor = ArgumentEditor::SingleLine;
        draft.choices = self.edit_choices(target)?;
        if draft.choices.is_some() {
            return Ok(draft);
        }
        let fields = if target.original.is_empty() {
            vec![String::new(); kind.value_fields().len()]
        } else if let Some(fields) = kind
            .field_values(&target.original)
            .filter(|v| v.len() == kind.value_fields().len())
        {
            fields
        } else {
            return Err(io::Error::other(format!(
                "Invalid {} value.",
                kind.type_name()
            )));
        };
        draft.text.clone_from(&fields[selected]);
        (draft.mode, draft.caret) = Mode::for_field(preset, &draft.text);
        draft.composite = Some(CompositeDraft {
            kind,
            parent: path.to_vec(),
            fields,
            selected,
        });
        Ok(draft)
    }
}

impl Draft {
    pub(super) fn next_composite_field(&mut self, preset: PropertyEditor) -> Option<String> {
        let composite = self.composite.as_mut()?;
        composite.fields[composite.selected].clone_from(&self.text);
        composite.selected = (composite.selected + 1) % composite.fields.len();
        self.text.clone_from(&composite.fields[composite.selected]);
        (self.mode, self.caret) = Mode::for_field(preset, &self.text);
        Some(
            composite.kind.value_fields()[composite.selected]
                .name
                .to_owned(),
        )
    }

    pub(crate) fn inactive_field_text(&self, path: &[String]) -> Option<&str> {
        let composite = self.composite.as_ref()?;
        let (name, parent) = path.split_last()?;
        if composite.parent != parent {
            return None;
        }
        let index = composite
            .kind
            .value_fields()
            .iter()
            .position(|field| field.name == name)?;
        (index != composite.selected).then(|| composite.fields[index].as_str())
    }

    pub(super) fn composite_value(&mut self) -> Option<Result<String, String>> {
        let composite = self.composite.as_mut()?;
        composite.fields[composite.selected].clone_from(&self.text);
        Some(composite.kind.compose_fields(&composite.fields))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Browser,
        render::{self, Paging},
        tests::{editing_document, files},
    };
    use ardent_core::tags::{PropertyDefinition, ValueType};
    use crossterm::event::KeyCode::{Backspace, Char, Down, Enter, Right, Tab};
    use std::{cell::RefCell, io, sync::Arc};

    #[test]
    fn explicit_source_actions_edit_fields_of_a_composite() -> io::Result<()> {
        use crate::{Screen, tests};
        use ardent_core::{actions::ArgumentEditor, properties::EditKind};

        let key = "source.span";
        let load = |_: &str| {
            let mut doc = editing_document("12..27")?;
            doc.declarations.insert((1, 2), key.into());
            doc.property_definitions
                .insert(key.into(), PropertyDefinition::new(ValueType::Range, false));
            let target = doc.edits.get_mut(&(1, 2)).expect("fixture writer");
            target.kind = EditKind::Source {
                revision: doc.action_revision.clone(),
                editor: ArgumentEditor::Multiline,
            };
            target.row_name = key.into();
            tests::add_edit_action(&mut doc, 1, &format!("@set-property {key}"));
            Ok(doc)
        };
        for picker in [false, true] {
            let mut browser = Browser::new(files(None));
            browser.property_editor = ardent_core::config::PropertyEditor::Vim;
            browser.enter(&load);
            browser.key(Down, 5, false, &load);
            if picker {
                let preset = browser.property_editor;
                let Screen::Outline(page) = &mut browser.opened.as_mut().expect("file").screen
                else {
                    unreachable!("fixture outline")
                };
                assert!(page.edit_source_choice(key, preset));
            } else {
                browser.key(Char('e'), 5, false, &load);
            }
            let cursor = browser.property_cursor().expect("field editor");
            assert_eq!(cursor.folds.selected, [key, "start"]);
            let draft = cursor.draft.as_ref().expect("start editor");
            assert_eq!(draft.text, "12");
            assert!(draft.multiline_name().is_none());
            let enter = if picker {
                "Enter preview"
            } else {
                "Enter save"
            };
            for (key, escape) in [
                (Char('i'), "Esc normal"),
                (crossterm::event::KeyCode::Esc, "Esc cancel"),
                (Char('d'), "Esc cancel operator"),
            ] {
                browser.key(key, 5, false, &load);
                let draft = browser
                    .property_cursor()
                    .and_then(|c| c.draft.as_ref())
                    .expect("field editor");
                let hints = draft.edit_status(120);
                assert!(
                    hints.contains(escape) && hints.contains("Tab next field"),
                    "{hints}"
                );
                if key != Char('d') || picker {
                    assert!(hints.contains(enter), "{hints}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn an_unset_range_on_a_tag_can_be_filled_from_either_field() -> io::Result<()> {
        use crate::{Document, Page, keymap::Action};
        use ardent_core::{config::Config, project_tags::TagCatalog, properties::EditKind};

        let catalog = TagCatalog {
            results: Default::default(),
            definitions: Config::from_yaml(
                "schema: 1\ntag-definitions: {review: {properties: {span: range}}}",
            )
            .map_err(io::Error::other)?
            .tag_definitions,
            revision: "fixture".into(),
        };
        let mut page = Page::new(Document::tag_catalog(
            catalog,
            Default::default(),
            Default::default(),
        ))?;
        assert!(
            page.tree
                .reveal(&page.document.outline, "Tags#project/review")
        );
        page.show_properties();
        let cursor = page.cursor.as_mut().expect("viewer");
        let entry = cursor.inspections.last_mut().expect("tag properties");
        entry.folds.selected = vec!["review.span".into()];
        page.navigate_property(Action::Unfold);
        page.navigate_property(Action::Next);
        page.navigate_property(Action::Next);
        let cursor = page.cursor.as_ref().expect("open editor");
        let row = page.selected_property_row(cursor).expect("end row");
        assert_eq!(row.property.name, "end");
        let mut draft = page
            .selected_property_draft(cursor, super::PropertyEditor::Standard)
            .expect("field")?;
        assert!(
            matches!(&draft.target.kind, EditKind::TagField { owner, local: None, .. } if owner == "review")
        );
        assert!(draft.text.is_empty());
        draft.text = "27".into();
        assert_eq!(
            draft
                .next_composite_field(super::PropertyEditor::Standard)
                .as_deref(),
            Some("start")
        );
        draft.text = "12".into();
        assert_eq!(draft.composite_value(), Some(Ok("12..27".into())));
        Ok(())
    }

    #[test]
    fn either_field_selects_a_complete_allowed_range() -> io::Result<()> {
        use ardent_core::{properties::EditKind, view::FieldValue};
        use crossterm::event::KeyCode::Up;

        let key = "review.span";
        let original = "+012..027";
        let load = |_: &str| {
            let mut doc = editing_document(original)?;
            doc.declarations.insert((1, 2), key.into());
            let mut definition = PropertyDefinition::new(ValueType::Range, false);
            definition.choices.resolve(
                ["40..50", "12..27", "1..3"]
                    .map(|pair| FieldValue::Text(pair.into()))
                    .into(),
            );
            doc.property_definitions.insert(key.into(), definition);
            Ok(doc)
        };
        for inline in [false, true] {
            for field in ["start", "end"] {
                let mut browser = Browser::new(files(None));
                browser.enter(&load);
                browser.key(Down, 5, false, &load);
                if inline {
                    browser.key(Tab, 5, false, &load);
                    browser.key(Down, 5, false, &load);
                } else {
                    browser.key(Char('p'), 5, false, &load);
                    browser.select_inspector_path(&[key], &load);
                }
                browser.key(Char('e'), 5, false, &load);
                assert!(!browser.typing());
                for key in [Right, Down] {
                    browser.key(key, 5, false, &load);
                }
                if field == "end" {
                    browser.key(Down, 5, false, &load);
                }
                if inline {
                    browser.show_key_hints = true;
                    let hints = render::snapshot(&browser, 110, 30).0.join("\n");
                    assert!(!hints.contains("> menu"), "{hints}");
                    browser.key(Char('>'), 5, false, &load);
                    assert!(browser.command_menu.is_none());
                    browser.show_key_hints = false;
                }
                browser.key(Char('e'), 5, false, &load);
                let choices = browser
                    .property_cursor()
                    .and_then(|cursor| cursor.draft.as_ref()?.value_choices())
                    .expect("range dropdown");
                assert_eq!(choices.values(), ["40..50", "12..27", "1..3"]);
                assert_eq!(choices.value(), Some("12..27"));
                assert_eq!(choices.value_for(original), Some(original));
                let visible = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(
                    visible.contains("40..50") && visible.contains("1..3"),
                    "{visible}"
                );
                browser.key(Up, 5, false, &load);
                browser.refresh(files(None), &load);
                let mut saved = None;
                browser.handle_key(
                    Enter.into(),
                    &Paging::default(),
                    &load,
                    |target, text, _| {
                        assert_eq!(target.kind, EditKind::Stored);
                        assert_eq!(target.original, original);
                        assert_eq!(target.field, "deadline");
                        saved = Some(text.to_owned());
                        let (tx, rx) = std::sync::mpsc::channel();
                        tx.send(Ok(None)).expect("live receiver");
                        Ok(rx)
                    },
                );
                assert_eq!(saved.as_deref(), Some("40..50"));
            }
        }
        Ok(())
    }

    #[test]
    fn only_fields_edit_a_range_and_both_endpoints_commit_together() -> io::Result<()> {
        for inline in [false, true] {
            for writable in [false, true] {
                let key = "review.span";
                let saved = RefCell::new("12..27".to_owned());
                let load = |_: &str| {
                    let mut doc = editing_document(&saved.borrow())?;
                    Arc::make_mut(&mut doc.properties)
                        .get_mut(&1)
                        .expect("fixture")[2]
                        .name = "span".into();
                    doc.declarations.insert((1, 2), key.into());
                    doc.property_definitions
                        .insert(key.into(), PropertyDefinition::new(ValueType::Range, true));
                    if !writable {
                        doc.edits.clear();
                    }
                    Ok(doc)
                };
                let mut browser = Browser::new(files(None));
                browser.enter(&load);
                browser.key(Down, 5, false, &load);
                if inline {
                    browser.key(Tab, 5, false, &load);
                    browser.key(Down, 5, false, &load);
                } else {
                    browser.key(Char('p'), 5, false, &load);
                    browser.select_inspector_path(&[key], &load);
                }
                browser.key(Char('e'), 5, false, &load);
                assert!(!browser.typing());
                let before = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(
                    before.contains("span: 12..27") && !before.contains("start: 12"),
                    "{before}"
                );
                browser.key(Right, 5, false, &load);
                let visible = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(
                    visible.contains("start: 12") && visible.contains("end: 27"),
                    "{visible}"
                );
                browser.key(Down, 5, false, &load);
                browser.key(Char('p'), 5, false, &load);
                let details = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(
                    details.contains("type: Integer")
                        && details.contains("property: review.span")
                        && details.contains("edit-action:"),
                    "{details}"
                );
                assert_eq!(details.contains("properties.edit"), writable, "{details}");
                browser.key(crossterm::event::KeyCode::Esc, 5, false, &load);
                browser.key(Char('e'), 5, false, &load);
                assert_eq!(browser.typing(), writable);
                if !writable {
                    continue;
                }
                for key in [Backspace, Backspace, Char('4'), Char('0'), Enter] {
                    browser.key(key, 5, false, &load);
                }
                assert!(
                    browser
                        .property_cursor()
                        .and_then(|c| c.error.as_ref())
                        .is_some_and(|e| e.contains("start"))
                );
                for key in [Tab, Backspace, Backspace, Char('5'), Char('0')] {
                    browser.key(key, 5, false, &load);
                }
                let pending = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(
                    pending.contains("start: 40") && pending.contains("end: 50"),
                    "{pending}"
                );
                browser.handle_key(
                    Enter.into(),
                    &Paging::default(),
                    &load,
                    |target, text, _| {
                        assert_eq!(target.original, "12..27");
                        *saved.borrow_mut() = text.to_owned();
                        let (tx, rx) = std::sync::mpsc::channel();
                        tx.send(Ok(None)).expect("live receiver");
                        Ok(rx)
                    },
                );
                browser.poll_save(&load);
                assert_eq!(&*saved.borrow(), "40..50");
                let after = render::snapshot(&browser, 110, 30).0.join("\n");
                assert!(after.contains("span: 40..50"), "{after}");
            }
        }
        Ok(())
    }
}
