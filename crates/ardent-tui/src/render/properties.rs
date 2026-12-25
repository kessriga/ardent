//! Display every property of the selected node in its document order.

use std::borrow::Cow;
use std::cell::RefCell;

use ardent_core::properties::{EditKind, Property};
use ardent_core::tags::RequiredValueError;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Clear;

use super::property_style::{PropertyStyle, compact_references, tag_label};
use super::source::{self, RowIndex};

mod controls;
#[cfg(test)]
mod tag_color_tests;
use super::{Paging, pane_with_border, printable, property_line, property_text, selected_list};
use crate::Browser;
use crate::Page;
use crate::editor::PropertyCursor;
use crate::inspector::InspectionSubject;

pub(super) fn draw(
    frame: &mut Frame<'_>,
    screen: Rect,
    open: &Page,
    cursor: &PropertyCursor,
    browser: &Browser,
) -> Paging {
    let width = screen.width.saturating_sub(screen.width / 6).min(90);
    let height = screen.height.saturating_sub(screen.height / 4);
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let node = open.tree.selected;
    let inspection = cursor.inspections.last();
    let (title, root, value, folds) = match inspection {
        Some(entry) => (entry.title.as_str(), entry.row, &entry.value, &entry.folds),
        None => (
            open.document.node_label(node),
            cursor.row,
            &cursor.value,
            &cursor.folds,
        ),
    };
    let mut rows = open.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
    let selected = if let Some(fields) = cursor
        .draft
        .as_ref()
        .and_then(|draft| draft.declaration_rows())
    {
        let (heading, label) = match inspection.map(|entry| &entry.subject) {
            Some(InspectionSubject::Tag(id)) => (format!("@group/#{id}"), format!("#{id}")),
            _ => ("@group/entity".into(), title.to_string()),
        };
        crate::inspector::append_declaration_rows(&mut rows, heading, label, fields);
        rows.len() - 1
    } else if let Some(index) = cursor
        .draft
        .as_ref()
        .and_then(|draft| draft.append_path.as_deref())
        .and_then(|parent| crate::inspector::append_list_draft_row(&mut rows, parent))
    {
        index
    } else {
        folds.position(&rows, root)
    };
    let body = {
        let tag =
            inspection.and_then(|entry| entry.title_tag_color(&open.document.tag_definitions));
        let border = match cursor.draft.as_ref().map(|draft| draft.kind()) {
            Some(
                EditKind::Declaration { field, .. } | EditKind::LocalDeclaration { field, .. },
            ) if field.is_property() => Color::Yellow,
            Some(
                EditKind::Declaration { .. }
                | EditKind::ChildDefault { .. }
                | EditKind::TagField { .. },
            ) => Color::LightBlue,
            _ => match inspection.map(|entry| &entry.subject) {
                Some(InspectionSubject::Property { .. } | InspectionSubject::Reference(_)) => {
                    Color::Yellow
                }
                Some(InspectionSubject::Tag(_) | InspectionSubject::Child { .. }) => {
                    Color::LightBlue
                }
                Some(InspectionSubject::Action { .. } | InspectionSubject::Argument(_)) => {
                    Color::Magenta
                }
                None | Some(InspectionSubject::Node(_)) => Color::Cyan,
            },
        };
        let mut title = tag_label(&format!("{title} properties"), tag);
        if let Some(entry) = inspection {
            let marker: String = match &entry.subject {
                InspectionSubject::Node(_)
                | InspectionSubject::Action { .. }
                | InspectionSubject::Argument(_)
                | InspectionSubject::Reference(_) => String::new(),
                InspectionSubject::Property { .. } => "⁘".into(),
                InspectionSubject::Tag(id) | InspectionSubject::Child { owner: id, .. } => {
                    open.document.tag_definitions.declaration_marker(id).into()
                }
            };
            let style = title
                .spans
                .first()
                .map(|span| span.style)
                .unwrap_or_default();
            title.spans.insert(0, Span::styled(marker, style));
        }
        pane_with_border(frame, area, title, border.into())
    };
    let writable = |index: usize| rows[index].writable_target(open).is_some();
    let mut body = if browser.show_key_hints {
        controls::draw(
            frame,
            body,
            cursor,
            &browser.keymap,
            controls::RowActions {
                list: open.list_controls(&rows, selected),
                can_add_property: open.can_add_property(cursor),
                can_run_command: inspection.is_none()
                    && !browser.is_single_file()
                    && !open.document.is_declaration_catalog()
                    && rows
                        .get(selected)
                        .is_some_and(|row| row.node_property.is_some()),
                can_delete_property: !open.source_only
                    && rows.get(selected).is_some_and(|row| {
                        row.deletable_property(&open.document, inspection).is_some()
                    }),
                can_view_text: rows
                    .get(selected)
                    .is_some_and(|r| open.can_view_property(r.node_property, &r.property)),
                can_edit: rows.get(selected).is_some_and(|row| {
                    if open.source_only || row.is_value_field() {
                        row.writable_target(open).is_some()
                    } else {
                        row.action_enabled_node().is_some()
                    }
                }),
            },
        )
    } else {
        body
    };
    let property = match inspection {
        Some(entry) if matches!(entry.subject, InspectionSubject::Property { .. }) => {
            entry.node_property
        }
        None => rows.get(selected).and_then(|row| row.node_property),
        _ => None,
    };
    if body.width > 0
        && let Some(error) = property.and_then(|slot| open.document.property_errors.get(&slot))
    {
        body = draw_failure(frame, body, error);
    }
    let inset = u16::from(body.width > 1);
    let mut list = Rect::new(body.x, body.y, body.width - inset, body.height);
    let mut paging = Paging::default();
    if list.height > 2
        && let Some(row) = rows.get(selected)
        && let Some((color, label)) = row.color_preview(
            &open.document,
            cursor.draft.as_ref().map(|draft| draft.text.as_str()),
        )
    {
        list.height -= 1;
        let sample = Line::from(vec![
            Span::raw("Preview "),
            Span::styled(format!("■ {}", printable(&label)), super::rgb(&color)),
        ]);
        frame.render_widget(sample, Rect::new(list.x, list.bottom(), list.width, 1));
    }
    let height = usize::from(list.height);
    let start = (selected + 1).saturating_sub(height);
    if rows.is_empty() {
        frame.render_widget("No properties", list);
    } else {
        let branches =
            super::Branches::new(rows.iter().map(|row| row.path.len().saturating_sub(1)));
        // Leave room for the cursor, a wide character and the paging ellipsis.
        let guides_for = |index| branches.guides(index, usize::from(list.width.saturating_sub(7)));
        let items = rows
            .iter()
            .enumerate()
            .skip(start)
            .take(height)
            .map(|(index, row)| {
                if let Some(label) = &row.section {
                    let label = label
                        .strip_prefix('#')
                        .map(|id| open.document.tag_definitions.declaration_label(id))
                        .unwrap_or_else(|| label.clone());
                    let rule = "┄".repeat(usize::from(list.width));
                    let suffix = if folds.group_folded(&row.path) {
                        "..."
                    } else {
                        ""
                    };
                    return Line::styled(
                        format!("┄ {}{suffix} {rule}", printable(&label)),
                        Style::default().fg(Color::DarkGray),
                    );
                }
                let draft = cursor.draft.as_ref().filter(|draft| {
                    index == selected
                        && draft.confirmation_question().is_none()
                        && (!matches!(draft.kind(), EditKind::ActionEnabled { .. })
                            || row.action_enabled_node().is_some())
                });
                let read_only = draft.is_none() && !writable(index);
                let template = if index == selected && draft.is_none() {
                    row.property_template(&open.document)
                } else {
                    None
                };
                let mut display = row.display_property(&open.document, template);
                if let Some(text) = cursor
                    .draft
                    .as_ref()
                    .and_then(|d| d.inactive_field_text(&row.path))
                {
                    display.to_mut().value = text.into();
                }
                let source_content = row.declaration.as_deref() == Some("system.node.content");
                if draft.is_none()
                    && template.is_none()
                    && (source_content || read_only)
                    && display.value.contains('\n')
                {
                    let count = display.value.lines().count();
                    display.to_mut().value = if source_content && count == 1 {
                        display.value.lines().next().unwrap_or_default().into()
                    } else {
                        format!("({count} {})", if count == 1 { "line" } else { "lines" })
                    };
                }
                if draft.is_none() {
                    if let Some(label) = row.list_preview(&open.document.tag_definitions) {
                        display.to_mut().value = label;
                    }
                    super::property_style::display_empty_value(
                        &mut display,
                        &open.document,
                        row.declaration.as_deref(),
                        row.supplied_empty_string(&open.document),
                    );
                }
                let reference_colors = if index == selected
                    || !display.value.contains("@[")
                    || row.literal_string_value(&open.document)
                {
                    Vec::new()
                } else {
                    compact_references(&mut display, &open.document.orphaned_references)
                };
                if let Cow::Owned(name) =
                    super::property_name(&open.document, row.node_property, &display.name)
                {
                    display.to_mut().name = name;
                }
                let property = &display;
                let prefix = row.prefix(folds);
                let value_tags = if !reference_colors.is_empty() {
                    reference_colors
                } else if draft.is_none() {
                    row.value_tag_colors(&open.document, &property.value)
                } else {
                    Vec::new()
                };
                let style = PropertyStyle::new(
                    read_only,
                    &prefix,
                    property,
                    row.name_tag_color(&open.document.tag_definitions),
                    value_tags,
                );
                let guides = guides_for(index);
                let width = usize::from(list.width) - guides.width;
                let cells = width.saturating_sub(2);
                let line = if draft.is_none()
                    && let Some(description) = row.description().filter(|text| !text.is_empty())
                {
                    let label = property_text(&prefix, &property.name, &property.value);
                    if index == selected {
                        style.description_preview(&label, description, cells)
                    } else {
                        style.with_description_preview(
                            &label,
                            description,
                            cells,
                            &open.document.orphaned_references,
                        )
                    }
                } else if index == selected
                    && draft.is_none()
                    && !row.is_list_summary()
                    && row.path_expanded(folds) != Some(false)
                {
                    let (text, page) = value.page(&prefix, property, &style, cells);
                    paging = page;
                    text
                } else {
                    property_line(&prefix, property, &style, draft, width)
                };
                guides.line(line, 0)
            });
        selected_list(frame, list, items, selected.saturating_sub(start));
        if let Some(menu) = browser.row_menu() {
            menu.draw(
                frame,
                list,
                selected.saturating_sub(start),
                2,
                browser.dropdown_visible_rows,
            );
        }
        if !list.is_empty()
            && let Some(choices) = cursor
                .draft
                .as_ref()
                .and_then(|draft| draft.value_choices())
        {
            let anchor = selected.saturating_sub(start);
            let row = &rows[selected];
            let column = super::value_column(
                &open.document,
                row.node_property,
                &row.property.name,
                guides_for(selected).width,
            );
            super::dropdown::values(
                frame,
                list,
                anchor,
                column,
                choices,
                &open.document.orphaned_references,
                browser.dropdown_visible_rows,
            );
        }
    }
    paging
}

fn draw_failure(frame: &mut Frame<'_>, mut body: Rect, error: &RequiredValueError) -> Rect {
    let (cause, path) = match error {
        RequiredValueError::Dependency(failure) => {
            (Cow::Borrowed(failure.cause.as_str()), Some(failure.via()))
        }
        other => (Cow::Owned(other.to_string()), None),
    };
    // Reserve room for the path even when the cause includes a multiline formula excerpt.
    let width = usize::from(body.width);
    let available = usize::from(body.height.saturating_sub(1));
    let cause_rows = if path.is_some() && available == 2 {
        1
    } else {
        2
    };
    let lines = super::wrapped(&cause, width).take(cause_rows).chain(
        path.iter()
            .flat_map(|text| super::wrapped(text, width).take(2)),
    );
    for text in lines.take(available) {
        frame.render_widget(
            Line::styled(text, Style::default().fg(Color::LightRed)),
            Rect::new(body.x, body.y, body.width, 1),
        );
        body.y += 1;
        body.height -= 1;
    }
    body
}

#[derive(Default)]
pub(crate) struct PropertyValue {
    pub scroll: usize,
    rendered: RefCell<RenderedValue>,
}

#[derive(Default)]
struct RenderedValue {
    prefix: String,
    text: String,
    index: RefCell<RowIndex>,
}

impl PropertyValue {
    /// Preserve the reading position on refresh while the selected property's text stays the same.
    pub(crate) fn refresh_text(&mut self, prefix: &str, property: &Property) {
        let rendered = self.rendered.get_mut();
        if !rendered.text.is_empty()
            && rendered.text != property_text(prefix, &property.name, &property.value)
        {
            *self = Self::default();
        }
    }

    fn page(
        &self,
        prefix: &str,
        property: &Property,
        style: &PropertyStyle,
        width: usize,
    ) -> (Line<'static>, Paging) {
        let mut rendered = self.rendered.borrow_mut();
        if rendered.text.is_empty() || rendered.prefix != prefix {
            *rendered = RenderedValue {
                prefix: prefix.into(),
                text: property_text(prefix, &property.name, &property.value),
                index: RefCell::default(),
            };
        }
        let text = &rendered.text;
        if super::prefix(text, width) == text || width <= 3 {
            return (style.preview(text, width), Paging::default());
        }
        let page_width = width - 3;
        let mut start = self.scroll;
        let mut pages = source::visible_rows(&rendered.index, text, page_width, start);
        let row = match pages.next() {
            Some(row) => row,
            None => {
                // A wider terminal can put the saved offset past the last page.
                let all = source::visible_rows(&rendered.index, text, page_width, 0).enumerate();
                let Some((last, row)) = all.last() else {
                    return (Line::default(), Paging::default());
                };
                start = last;
                row
            }
        };
        let remaining = &text[row.start..];
        let more = super::prefix(remaining, width) != remaining;
        let line = if more {
            let mut line = row.styled(&mut |offset| style.at(offset));
            line.spans.push(Span::raw("..."));
            line
        } else {
            style.line(remaining.into(), row.start)
        };
        (
            line,
            Paging {
                width,
                page_height: 1,
                more,
                first_row: Some(start),
                ..Paging::default()
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::property_style::display_property;
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::sync::{Arc, mpsc};

    use crate::value_choices::ValueChoices;
    use ardent_core::actions::ArgumentEditor;
    use ardent_core::config::BrowserPreferences;
    use ardent_core::properties::{EditKind, Property};
    use ardent_core::tags::ValueType;
    use crossterm::event::KeyCode::{Char, Down, Enter, Esc, PageDown, PageUp, Tab, Up};
    use ratatui::{Terminal, backend::TestBackend, style::Modifier};

    use super::*;
    use crate::keymap::Keymap;
    use crate::render::{draw, snapshot};
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus, Screen};

    #[test]
    fn multiline_cause_leaves_space_for_the_path_and_a_property_row()
    -> Result<(), Box<dyn std::error::Error>> {
        let error = RequiredValueError::Invalid("bad result\nline one\nline two".into())
            .through("review.first")
            .into();
        for (height, path_row) in [(3, 1), (4, 2)] {
            let mut terminal = Terminal::new(TestBackend::new(32, height))?;
            terminal.draw(|frame| {
                let remaining = draw_failure(frame, frame.area(), &error);
                assert_eq!(remaining.height, 1);
            })?;
            let buffer = terminal.backend().buffer();
            let row = |y| (0..32).map(|x| buffer[(x, y)].symbol()).collect::<String>();
            assert_eq!(row(0).trim_end(), "bad result");
            assert_eq!(row(path_row).trim_end(), "via review.first");
        }
        Ok(())
    }

    #[test]
    fn empty_lists_and_special_values_have_distinct_dropdown_labels()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut terminal = Terminal::new(TestBackend::new(28, 6))?;
        terminal.draw(|frame| {
            super::super::dropdown::values(
                frame,
                frame.area(),
                0,
                0,
                &ValueChoices::from_values(ValueType::String, vec![], ""),
                &Default::default(),
                7,
            )
        })?;
        let cells = terminal.backend().buffer().content();
        let text: String = cells.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains("No allowed values"));
        assert!(
            !cells
                .iter()
                .any(|cell| cell.modifier.contains(Modifier::REVERSED))
        );
        let choices = ["", "(empty)", "two\nlines"].map(String::from);
        terminal.draw(|frame| {
            super::super::dropdown::values(
                frame,
                frame.area(),
                0,
                0,
                &ValueChoices::from_values(ValueType::String, choices.to_vec(), "(empty)"),
                &Default::default(),
                7,
            )
        })?;
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(text.contains(r#""(empty)""#));
        assert!(text.contains(r#""two\nlines""#));
        let cells = terminal.backend().buffer();
        let normal = cells[(0, 1)].bg;
        let selected = cells[(0, 2)].bg;
        assert_ne!(normal, Color::Reset);
        assert_ne!(selected, normal);
        assert_eq!(cells[(0, 2)].symbol(), " ");
        assert_eq!(cells[(1, 2)].symbol(), "\"");
        assert_eq!(cells[(13, 2)].bg, selected);
        assert_eq!(cells[(13, 2)].symbol(), " ");
        assert_eq!(cells[(14, 2)].bg, Color::Reset);
        Ok(())
    }

    #[test]
    fn reference_choices_reveal_only_the_highlighted_address()
    -> Result<(), std::convert::Infallible> {
        let choices = [r"@[people.md#Ada]", r"@[other.md#A\/B\]]"].map(String::from);
        let mut terminal = Terminal::new(TestBackend::new(40, 4))?;
        let pink = super::super::rgb(&super::super::property_style::REFERENCE_COLOR);
        for selected in 0..2 {
            terminal.draw(|frame| {
                super::super::dropdown::values(
                    frame,
                    frame.area(),
                    0,
                    0,
                    &ValueChoices::from_values(
                        ValueType::Reference,
                        choices.to_vec(),
                        &choices[selected],
                    ),
                    &Default::default(),
                    7,
                )
            })?;
            let buffer = terminal.backend().buffer();
            for (index, short) in ["Ada", "A/B]"].into_iter().enumerate() {
                let row = index as u16 + 1;
                let text: String = (0..40).map(|x| buffer[(x, row)].symbol()).collect();
                if index == selected {
                    assert_eq!(text.trim(), choices[index]);
                } else {
                    assert_eq!(text.trim(), short);
                    assert!((1..=short.len() as u16).all(|x| buffer[(x, row)].fg == pink));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn constrained_property_editors_show_the_current_value_and_follow_selection() {
        use ardent_core::tags::{PropertyChoices, PropertyDefinition};
        use ardent_core::view::FieldValue;

        let declaration = "demo.deadline";
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            doc.declarations.insert((1, 2), declaration.into());
            doc.property_definitions.insert(
                declaration.into(),
                PropertyDefinition {
                    choices: PropertyChoices::fixed(
                        ["", "Friday", "Monday"]
                            .map(|v| FieldValue::Text(v.into()))
                            .into(),
                    ),
                    ..PropertyDefinition::new("String", true)
                },
            );
            let target = doc.edits.get_mut(&(1, 2)).expect("deadline target");
            target.row_name = declaration.into();
            target.kind = EditKind::Source {
                editor: ArgumentEditor::SingleLine,
                revision: doc.action_revision.clone(),
            };
            crate::tests::add_edit_action(&mut doc, 1, &format!("@set-property {declaration}"));
            Ok(doc)
        };
        for keys in [
            vec![Char('e')],
            vec![Tab, Down, Char('e')],
            vec![Char('p'), Char('e')],
            vec![],
        ] {
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            browser.key(Down, 6, false, &load);
            if keys.is_empty() {
                let preset = browser.property_editor;
                let Screen::Outline(page) = &mut browser.opened.as_mut().expect("file").screen
                else {
                    unreachable!();
                };
                assert!(page.edit_source_choice(declaration, preset));
            } else {
                for key in &keys {
                    browser.key(*key, 6, false, &load);
                    if *key == Char('p') {
                        browser.select_inspector_path(&[declaration], &load);
                    }
                }
            }
            let screen = snapshot(&browser, 76, 30).0.join("\n");
            for label in ["Friday", "(empty)", "Monday"] {
                assert!(screen.contains(label), "{keys:?}: {screen}");
            }
            browser.key(Down, 6, false, &load);
            let narrow = snapshot(&browser, 14, 14).0.join("\n");
            assert!(narrow.contains("Monday"), "{keys:?}: {narrow}");
            browser.key(Esc, 6, false, &load);
            assert!(!browser.typing());
            let Screen::Outline(page) = browser.screen().expect("outline") else {
                unreachable!()
            };
            assert_eq!(page.document.properties[&1][2].value, "Friday");
        }
    }

    #[test]
    fn required_choices_align_with_the_value_in_both_property_views() {
        use ardent_core::tags::PropertyDefinition;

        let load = |_: &str| {
            let mut doc = editing_document("true")?;
            doc.declarations.insert((1, 2), "demo.flag".into());
            let mut flag = PropertyDefinition::new("Boolean", true);
            flag.required = true;
            doc.property_definitions.insert("demo.flag".into(), flag);
            Ok(doc)
        };
        for view in [Tab, Char('p')] {
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            for key in [Down, view] {
                browser.key(key, 6, false, &load);
            }
            browser.select_inspector_path(&["demo.flag"], &load);
            browser.key(Char('e'), 6, false, &load);
            for width in [54, 140] {
                let (rows, _) = snapshot(&browser, width, 24);
                let columns: Vec<_> = rows
                    .iter()
                    .filter_map(|line| line.split_once("true"))
                    .map(|(prefix, _)| Line::from(prefix).width())
                    .collect();
                assert!(
                    rows.iter().any(|line| line.contains("deadline*: true")),
                    "{rows:?}"
                );
                assert_eq!(columns.len(), 2, "{rows:?}");
                assert_eq!(columns[0], columns[1], "{rows:?}");
            }
        }
    }

    #[test]
    fn unfocused_string_list_rows_and_items_preserve_literal_reference_markers() {
        let marker = "@[notes.md#item.2]";
        let load = |_: &str| {
            let mut doc = editing_document(r#"["@[notes.md#item.2]"]"#)?;
            doc.declarations.insert((1, 2), "demo.words".into());
            doc.property_definitions.insert(
                "demo.words".into(),
                ardent_core::tags::PropertyDefinition::new("List<String>", true),
            );
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        browser.key(Down, 6, false, &load);
        browser.key(Tab, 6, false, &load);
        assert!(snapshot(&browser, 140, 50).0.join("\n").contains(marker));
        browser.key(Esc, 6, false, &load);
        browser.key(Char('p'), 6, false, &load);
        browser.select_inspector_path(&["demo.words"], &load);
        browser.key(Char('l'), 6, false, &load);
        for key in [Down, Up] {
            browser.key(key, 6, false, &load);
            let frame = snapshot(&browser, 140, 50).0.join("\n");
            assert!(frame.matches(marker).count() >= 2, "{frame}");
        }
        let line = super::super::dropdown::choice_line(
            &ValueChoices::from_values(ValueType::String, vec![], ""),
            marker,
            false,
            &Default::default(),
        );
        assert_eq!(line.to_string(), marker);
    }

    #[test]
    fn unset_restricted_property_only_shows_choices_while_editing() {
        use ardent_core::{
            tags::{PropertyChoices, PropertyDefinition},
            view::FieldValue,
        };

        let load = |_: &str| {
            let mut doc = editing_document("")?;
            doc.declarations.insert((1, 2), "demo.deadline".into());
            doc.property_definitions.insert(
                "demo.deadline".into(),
                PropertyDefinition {
                    choices: PropertyChoices::fixed(vec![FieldValue::Text("Friday".into())]),
                    ..PropertyDefinition::new("String", true)
                },
            );
            Ok(doc)
        };
        for key in [Tab, Char('p')] {
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            browser.key(Down, 6, false, &load);
            browser.key(key, 6, false, &load);
            if key == Tab {
                browser.key(Down, 6, false, &load);
            } else {
                browser.select_inspector_path(&["demo.deadline"], &load);
            }
            let screen = snapshot(&browser, 100, 40).0.join("\n");
            assert!(screen.contains("deadline:"), "{screen}");
            assert!(!screen.contains("Friday"), "{screen}");
            browser.key(Char('e'), 6, false, &load);
            assert!(snapshot(&browser, 100, 40).0.join("\n").contains("Friday"));
        }
    }

    #[test]
    fn selected_and_unselected_properties_share_a_single_line_preview() {
        let value = PropertyValue::default();
        let property = Property {
            name: "tags".into(),
            value: "#one #two #three #four #five #six".into(),
            inline: false,
        };
        for marker in ["  ▸ ", "  ▾ ", "  ⚬ "] {
            let expected = format!("{marker}tags: {}", property.value);
            let line = property_line(marker, &property, &PropertyStyle::default(), None, 60);
            assert_eq!(line.to_string(), expected);
            let (wide, _) = value.page(marker, &property, &PropertyStyle::default(), 60);
            assert_eq!(wide.to_string(), expected);
            let (narrow, page) = value.page(marker, &property, &PropertyStyle::default(), 12);
            assert!(page.more);
            let line = property_line(marker, &property, &PropertyStyle::default(), None, 14);
            assert_eq!(narrow, line);
            assert_eq!(line.to_string(), format!("{marker}tags:..."));
        }
    }

    #[test]
    fn refresh_preserves_scroll_only_while_the_rendered_value_matches() {
        let mut value = PropertyValue::default();
        let mut property = Property {
            name: "description".into(),
            value: "A long description. ".repeat(100),
            inline: false,
        };
        let prefix = "⚬ ";
        let _ = value.page(prefix, &property, &PropertyStyle::default(), 25);
        value.scroll = 40;
        value.refresh_text(prefix, &property);
        assert_eq!(value.scroll, 40);
        property.value = "This updated description fits on two rows.".into();
        value.refresh_text(prefix, &property);
        assert_eq!(value.scroll, 0);
        let (page, _) = value.page(prefix, &property, &PropertyStyle::default(), 25);
        assert!(page.to_string().starts_with("⚬ description: This"));
    }

    #[test]
    fn refreshing_a_type_preserves_its_displayed_page() -> std::io::Result<()> {
        let doc = editing_document("tomorrow")?;
        let mut value = PropertyValue::default();
        let mut property = Property {
            name: "base".into(),
            value: "very-long-format-tag".repeat(12),
            inline: false,
        };
        let key = Some("system.root.base");
        let (_, page) = value.page(
            "▸ ",
            &display_property(&property, key, None, &doc, None),
            &PropertyStyle::default(),
            12,
        );
        assert!(page.more);
        value.scroll = 3;
        value.refresh_text("▸ ", &display_property(&property, key, None, &doc, None));
        assert_eq!(value.scroll, 3);
        property.value.push('x');
        value.refresh_text("▸ ", &display_property(&property, key, None, &doc, None));
        assert_eq!(value.scroll, 0);
        Ok(())
    }

    #[test]
    fn tag_fields_mark_action_values_and_leave_literal_strings_alone() -> std::io::Result<()> {
        let mut doc = editing_document("tomorrow")?;
        doc.tag_definitions = ardent_core::config::Config::from_yaml(
            "schema: 1\ntag-definitions:\n  base: {base: system.action}\n  publish: {tags: [base]}\n  plain: {}\n  holder: {properties: {one: tag, many: list<tag>, literal: string}}\n",
        ).map_err(std::io::Error::other)?.tag_definitions;
        for (key, source, expected) in [
            ("holder.one", "publish", "@publish"),
            ("holder.one", "plain", "plain"),
            ("holder.many", r#"["plain","publish"]"#, "[plain, @publish]"),
            ("holder.literal", "publish", "publish"),
        ] {
            let property = Property {
                name: "value".into(),
                value: source.into(),
                inline: false,
            };
            assert_eq!(
                display_property(&property, Some(key), None, &doc, None).value,
                expected
            );
            assert_eq!(property.value, source);
        }
        Ok(())
    }

    #[test]
    fn the_action_tag_displays_its_type_and_opens_its_declaration_directly() {
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let fields = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node");
            fields[0].name = "base".into();
            fields[0].value = "system.action".into();
            doc.declarations.insert((1, 0), "system.root.base".into());
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |browser: &mut Browser, key| browser.key(key, 0, false, &load);
        for key in [Down, Char('p'), Char('t')] {
            press(&mut browser, key);
        }
        let screen = |browser: &Browser| snapshot(browser, 120, 55).0.join("\n");
        assert!(screen(&browser).contains("@system.action properties"));
        assert!(screen(&browser).contains("base: #system.tag"));
        assert!(!screen(&browser).contains("properties:"));
        browser.select_inspector_path(&["system.root.base"], &load);
        press(&mut browser, Char('p'));
        let display = screen(&browser);
        assert!(
            display.contains("⁘system.root.base properties") && display.contains("type: Tag"),
            "{display}"
        );
    }

    #[test]
    fn scrolling_and_closing_the_list_preserve_the_underlying_panes() {
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            Arc::make_mut(&mut doc.properties).insert(
                0,
                vec![Property {
                    name: "base".into(),
                    value: "markdown.file".into(),
                    inline: false,
                }],
            );
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node");
            rows.extend((0..20).map(|n| Property {
                name: format!("extra-{n}"),
                value: "value".into(),
                inline: false,
            }));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let key = |browser: &mut Browser, key| browser.key(key, 3, true, &load);
        key(&mut browser, Char('p'));
        key(&mut browser, Char('e'));
        assert!(!browser.typing());
        assert!(
            snapshot(&browser, 60, 14)
                .0
                .join("\n")
                .contains("> ⚬ base: markdown.file")
        );
        key(&mut browser, Esc);
        key(&mut browser, Down);
        key(&mut browser, PageDown);
        for inline_open in [false, true] {
            if inline_open {
                key(&mut browser, Tab);
                key(&mut browser, Esc);
            }
            let before = snapshot(&browser, 60, 14).0;
            key(&mut browser, Char('p'));
            assert!(
                snapshot(&browser, 60, 14)
                    .0
                    .join("\n")
                    .contains("> ⚬ hidden:")
            );
            key(&mut browser, Up);
            assert_eq!(browser.focus, Focus::Outline);
            for _ in 0..25 {
                key(&mut browser, Char('j'));
            }
            for (w, h) in [(60, 14), (28, 7)] {
                assert!(
                    snapshot(&browser, w, h)
                        .0
                        .join("\n")
                        .contains("> ⚬ extra-19: value")
                );
            }
            key(&mut browser, Char('k'));
            key(&mut browser, PageDown);
            assert!(
                snapshot(&browser, 60, 14)
                    .0
                    .join("\n")
                    .contains("> ⚬ extra-18: value")
            );
            key(&mut browser, Esc);
            assert_eq!(snapshot(&browser, 60, 14).0, before);
            assert!(
                matches!(browser.screen(), Some(Screen::Outline(p)) if p.tree.properties_open(1) == inline_open)
            );
        }
    }

    #[test]
    fn nested_values_keep_paging_when_outer_guides_no_longer_fit() {
        let load = |_: &str| {
            let mut doc = editing_document("")?;
            doc.tag_definitions.extend_format_metadata(
                [("rust.fn".into(), ardent_core::tags::FormatTag::default())].into(),
            );
            let base = &mut Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node")[0];
            base.name = "base".into();
            base.value = "rust.fn".into();
            doc.declarations.insert((1, 0), "system.root.base".into());
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p'), Char('l'), Down, Char('l')] {
            browser.key(key, 5, false, &load);
        }
        browser.select_inspector_path(
            &[
                "system.root.base",
                "system.root.base",
                "system.root.description",
            ],
            &load,
        );
        for width in [13, 14, 15] {
            let (initial, page) = snapshot(&browser, width, 24);
            assert!(page.more && page.width >= 5, "{initial:?}");
            browser.key(PageDown, page.page_height, page.more, &load);
            let (next, page) = snapshot(&browser, width, 24);
            assert_ne!(next, initial);
            browser.key(PageUp, page.page_height, page.more, &load);
            assert_eq!(snapshot(&browser, width, 24).0, initial);
        }
    }

    #[test]
    fn a_long_read_only_property_pages_on_one_row_without_moving_selection() {
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let row = &mut Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node")[0];
            row.name = format!("name{}", "長".repeat(20));
            row.value = format!("value{}SUFFIX", "👩‍💻".repeat(27));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p')] {
            browser.key(key, 0, false, &load);
        }
        let wide = snapshot(&browser, 160, 30).0.join("\n");
        assert!(!wide.contains("SUFFIX") && wide.contains("..."), "{wide}");
        assert!(wide.contains("👩‍💻"));
        let screen = |browser: &Browser| snapshot(browser, 40, 6);
        let (initial, first_page) = screen(&browser);
        assert!(initial.join("\n").contains("> ⚬ name"));
        assert!(first_page.more);
        let page = |browser: &mut Browser, key, viewport: &Paging| {
            browser.key(key, viewport.page_height, viewport.more, &load);
        };
        let mut viewport = first_page;
        let mut pages = 0;
        while viewport.more {
            assert!(pages < 10);
            page(&mut browser, PageDown, &viewport);
            viewport = screen(&browser).1;
            pages += 1;
        }
        let (last, _) = screen(&browser);
        assert!(last.join("\n").contains("SUFFIX"), "{last:?}");
        for _ in 0..pages {
            page(&mut browser, PageUp, &viewport);
        }
        assert_eq!(screen(&browser).0, initial);
        let viewport = screen(&browser).1;
        page(&mut browser, PageDown, &viewport);
        for key in [Down, Up] {
            browser.key(key, 0, false, &load);
        }
        assert_eq!(screen(&browser).0, initial);
    }

    #[test]
    fn view_a_read_only_multiline_property_and_return_to_its_row() {
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let row = &mut Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node")[0];
            row.name = "notes".into();
            row.value = format!("{}last line", "a line\n".repeat(20));
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p')] {
            browser.key(key, 0, false, &load);
        }
        let screen = |b: &Browser| snapshot(b, 80, 24);
        let before = screen(&browser).0;
        assert!(before.join("\n").contains("> ⚬ notes: (21 lines)"));
        browser.key(Char('v'), 0, false, &load);
        assert!(screen(&browser).0.join("\n").contains("View notes"));
        for _ in 0..30 {
            let page = screen(&browser).1;
            if !page.more {
                break;
            }
            browser.key(Down, page.page_height, page.more, &load);
        }
        assert!(screen(&browser).0.join("\n").contains("last line"));
        browser.key(PageUp, 5, false, &load);
        assert!(!screen(&browser).0.join("\n").contains("last line"));
        for key in [Char('e'), Enter, Esc] {
            browser.key(key, 0, false, &load);
        }
        assert_eq!(screen(&browser).0, before);
    }

    #[test]
    fn view_source_range_opens_only_the_selected_nodes_exact_passage() {
        use ardent_core::tags::SOURCE_RANGE;
        for passage in ["- [x] Café", "  {\r\n\t    café();\r\n  }\r\n", ""] {
            let load = |_: &str| {
                let mut doc = editing_document("")?;
                let prefix = "🐚 ";
                doc.bytes = format!("{prefix}{passage} after").into_bytes();
                let end = prefix.len() + passage.len();
                doc.outline.nodes[1].range = prefix.len()..end;
                let fields = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("fields");
                for (i, key) in [SOURCE_RANGE, "custom.source-range"]
                    .into_iter()
                    .enumerate()
                {
                    doc.declarations.insert((1, i), key.into());
                    fields[i].name = "source-range".into();
                    fields[i].value = format!("{}..{end}", prefix.len());
                }
                Ok(doc)
            };
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            for key in [Down, Char('p'), Char('v')] {
                browser.key(key, 0, false, &load);
            }
            assert_eq!(
                browser.text_viewer.as_ref().expect("raw viewer").text,
                passage
            );
            for key in [Esc, Down, Char('v')] {
                browser.key(key, 0, false, &load);
            }
            assert!(browser.text_viewer.is_none());
        }
    }

    #[test]
    fn view_source_range_skips_an_unwritten_slot() -> io::Result<()> {
        use ardent_core::tags::{FormatTag, SOURCE_RANGE};

        let load = |_: &str| {
            let mut doc = editing_document("")?;
            let node = &mut doc.outline.nodes[1];
            node.range = 2..2;
            node.type_tag = "rust.where".into();
            doc.tag_definitions.extend_format_metadata(
                [(
                    node.type_tag.clone(),
                    FormatTag {
                        empty_spelling: Some("where".into()),
                        ..Default::default()
                    },
                )]
                .into(),
            );
            doc.declarations.insert((1, 0), SOURCE_RANGE.into());
            let field = &mut Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("fields")[0];
            field.name = "source-range".into();
            field.value.clear();
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let Some(Screen::Outline(open)) = browser.screen() else {
            return Err(io::Error::other("expected an open document"));
        };
        let row = &open.document.properties[&1][0];
        assert!(!open.can_view_property(Some((1, 0)), row));
        Ok(())
    }

    #[test]
    fn source_content_shows_one_row_and_opens_the_full_value() {
        for (value, expected, viewed) in [
            ("first", "first", "first"),
            ("first\n", "first", "first"),
            (
                "    if ready {\n\n        call();\n    }",
                "(4 lines)",
                "if ready {\n\n    call();\n}",
            ),
        ] {
            let load = |_: &str| {
                let mut doc = editing_document(value)?;
                doc.declarations
                    .insert((1, 2), "system.node.content".into());
                Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("node")[2]
                    .name = "content".into();
                Ok(doc)
            };
            let mut browser = Browser::new(files(None));
            browser.show_key_hints = true;
            browser.enter(&load);
            for key in [Down, Char('p'), Down, Down] {
                browser.key(key, 0, false, &load);
            }
            let screen = |b: &Browser| snapshot(b, 96, 24).0.join("\n");
            let before = screen(&browser);
            assert!(before.contains(&format!("> ⚬ content: {expected}")));
            assert!(before.contains("v view"));
            browser.key(Char('v'), 0, false, &load);
            let viewer = browser.text_viewer.as_ref().expect("content viewer");
            assert_eq!(viewer.title, "content");
            assert_eq!(viewer.text, viewed);
            browser.key(Esc, 0, false, &load);
            assert_eq!(screen(&browser), before);
        }
    }

    #[test]
    fn refresh_keeps_a_read_only_row_and_shows_its_changed_value() {
        let version = Cell::new(0);
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node");
            rows[0].name = "base".into();
            rows[0].value = if version.get() == 2 {
                "updated".into()
            } else {
                "0123456789".repeat(400)
            };
            if version.get() == 1 {
                rows[0].inline = true;
                rows.swap(0, 1);
            }
            // A writable row from another entry can have the same display name.
            rows[2].name = "base".into();
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p')] {
            browser.key(key, 0, false, &load);
        }
        let screen = |browser: &Browser| snapshot(browser, 40, 6);
        for _ in 0..34 {
            let (_, page) = screen(&browser);
            assert!(page.more);
            browser.key(PageDown, page.page_height, page.more, &load);
        }
        let (before, _) = screen(&browser);
        version.set(1);
        browser.refresh(files(None), &load);
        assert_eq!(browser.property_cursor().expect("modal").row, 1);
        let selected = |rows: Vec<String>| {
            rows.into_iter()
                .find(|row| row.contains("│> ") && row.contains("..."))
                .expect("selected property")
        };
        assert_eq!(selected(screen(&browser).0), selected(before));
        version.set(2);
        browser.refresh(files(None), &load);
        assert!(screen(&browser).0.join("\n").contains("> ⚬ base: updated"));
        assert!(!screen(&browser).1.more);
    }

    #[test]
    fn a_read_only_declaration_stays_selected_when_its_label_changes() {
        let collision = Cell::new(false);
        let load = |_: &str| {
            let mut doc = editing_document("Friday")?;
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node");
            let hidden_index = usize::from(collision.get());
            doc.declarations
                .insert((1, hidden_index), "system.root.description".into());
            doc.declarations.insert((1, 2), "system.root.name".into());
            let checked = &mut rows[1];
            if collision.get() {
                checked.name = "checkbox.checked".into();
                rows.swap(0, 1);
                doc.declarations
                    .insert((1, 0), "markdown.checkbox.checked".into());
            } else {
                doc.declarations
                    .insert((1, 1), "markdown.checkbox.checked".into());
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p')] {
            browser.key(key, 0, false, &load);
        }
        browser.select_inspector_path(&["markdown.checkbox.checked"], &load);
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("> ⚬ checked: false")
        );
        collision.set(true);
        browser.refresh(files(None), &load);
        let screen = snapshot(&browser, 70, 18).0.join("\n");
        assert!(screen.contains("> ⚬ checkbox.checked: false"), "{screen}");
    }

    #[test]
    fn hidden_targets_use_their_own_editor_and_return_to_the_modal() -> io::Result<()> {
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {show_properties: v}, properties: {next: n, edit: x, unset_value: z}}}",
        ).expect("test bindings");
        let multiline = EditKind::Source {
            revision: editing_document("123")?.action_revision,
            editor: ArgumentEditor::Multiline,
        };
        for kind in [EditKind::Stored, multiline.clone()] {
            let value = RefCell::new(String::from("123"));
            let load = |_: &str| {
                let mut doc = editing_document(&value.borrow())?;
                let rows = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("node");
                rows[1].name = "deadline".into();
                rows[2].inline = false;
                doc.edits.get_mut(&(1, 2)).expect("writable row").kind = kind.clone();
                Ok(doc)
            };
            let mut browser = Browser::new(files(None));
            browser.keymap = Keymap::new(&prefs).expect("valid bindings");
            browser.enter(&load);
            let key = |browser: &mut Browser, key| browser.key(key, 4, false, &load);
            for code in [Down, Char('v'), Char('n'), Char('x')] {
                key(&mut browser, code);
            }
            assert!(!browser.typing());
            let footer = snapshot(&browser, 110, 30).0.join("\n");
            assert!(footer.contains("│> "), "{footer}");
            assert!(!footer.contains("q/Esc close"));
            key(&mut browser, Char('?'));
            let footer = snapshot(&browser, 110, 30).0.join("\n");
            assert!(footer.contains("│ nk move · hl fold · v property · t tag"));
            assert!(
                footer.contains("Tab group") && footer.contains("Shift+Tab all groups"),
                "{footer}"
            );
            assert!(footer.contains("q/Esc close"));
            assert!(!footer.contains("x edit"));
            key(&mut browser, Char('n'));
            key(&mut browser, Char('x'));
            assert!(browser.typing());
            let mut terminal = Terminal::new(TestBackend::new(74, 18)).expect("test terminal");
            terminal
                .draw(|frame| {
                    draw(frame, &browser);
                })
                .expect("test frame");
            assert!(
                terminal
                    .backend()
                    .buffer()
                    .content()
                    .iter()
                    .any(|c| c.modifier.contains(Modifier::REVERSED))
            );
            let screen = snapshot(&browser, 74, 18).0.join("\n");
            assert!(screen.contains("123"));
            assert_eq!(screen.contains("┌─ deadline "), kind == multiline);
            if kind != multiline {
                assert!(screen.contains("Enter save | Esc cancel"), "{screen}");
                assert!(!screen.contains("q/Esc close"), "{screen}");
                assert!(screen.contains("> ⚬ deadline: 123"), "{screen}");
            }

            key(&mut browser, Char('4'));
            key(&mut browser, Enter);
            for (width, height) in [(100, 30), (80, 4)] {
                let rows = snapshot(&browser, width, height).0;
                assert!(
                    rows.last()
                        .expect("message bar")
                        .contains("no save callback")
                );
                let rejected = rows.join("\n");
                assert_eq!(
                    rejected.matches("no save callback").count(),
                    1,
                    "{rejected}"
                );
                assert!(rejected.contains("1234"), "{rejected}");
            }
            assert!(browser.typing());
            browser.handle_key(
                Enter.into(),
                &Paging::default(),
                &load,
                |target, text, _| {
                    assert_eq!(
                        (&target.kind, target.entry.as_str(), target.field.as_str()),
                        (&kind, "abc", "deadline")
                    );
                    text.clone_into(&mut value.borrow_mut());
                    let (tx, rx) = mpsc::channel();
                    tx.send(Ok(None)).expect("pending save");
                    Ok(rx)
                },
            );
            assert!(browser.poll_save(&load));
            assert!(
                snapshot(&browser, 74, 18)
                    .0
                    .join("\n")
                    .contains("> ⚬ deadline: 1234")
            );
            key(&mut browser, Char('x'));
            key(&mut browser, Char('5'));
            key(&mut browser, Esc);
            assert!(!browser.typing());
            assert_eq!(value.borrow().as_str(), "1234");
            assert_eq!(browser.property_cursor().expect("modal").row, 2);

            key(&mut browser, Char('x'));
            browser.refresh(files(None), &|path| {
                let mut doc = load(path)?;
                doc.edits.clear();
                Ok(doc)
            });
            assert!(!browser.typing());
            assert!(
                snapshot(&browser, 74, 18)
                    .0
                    .join("\n")
                    .contains("selected field is no longer available")
            );
        }
        Ok(())
    }
}
