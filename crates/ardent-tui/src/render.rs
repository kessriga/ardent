//! Draw the directory explorer, the open outline and its source on a Ratatui frame.

mod description;
pub(super) mod dropdown;
pub(crate) use description::{description_page, description_preview};
mod formula;
mod guides;
pub(crate) use guides::{Branches, Guides};
mod pane_hints;
mod properties;
mod property_style;
pub(crate) use property_style::{compact_tag_list, list_items, list_label, reference_preview_line};
mod status;
pub(super) use properties::PropertyValue;
use property_style::PropertyStyle;
pub(super) mod source;
use source::styled_rows;

use std::borrow::Cow;

use ardent_core::properties::Property;
use ardent_core::theme::{Rgb, Theme};
use ratatui::Frame;
use ratatui::buffer::CellWidth;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, Borders, Clear, HighlightSpacing, List, ListItem, ListState, Paragraph, Wrap,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::command_menu::Menu;
use crate::editor::{Draft, PropertyCursor, PropertyList};
use crate::keymap::{Action, Context};
use crate::{Browser, Document, Focus, Page, Screen};

/// The number of wrapped rows the focused pane can page through on this frame.
#[derive(Default)]
pub(super) struct Paging {
    pub page_height: usize,
    pub width: usize,
    pub first_row: Option<usize>,
    pub more: bool,
    pub dialog_error: Option<ErrorPage>,
}

pub(super) struct ErrorPage {
    pub previous: usize,
    pub next: Option<usize>,
}

pub(super) fn draw(frame: &mut Frame<'_>, browser: &Browser) -> Paging {
    let (screen, status_paging) = status::draw(frame, frame.area(), browser);
    let [area, input] = Layout::vertical([
        Constraint::Min(0),
        Constraint::Length(u16::from(browser.bar_input().is_some())),
    ])
    .areas(screen);
    let paging = draw_layers(frame, area, input, browser, status_paging);
    if let Some(viewer) = &browser.text_viewer {
        return formula::draw_viewer(frame, area, viewer, &browser.keymap);
    }
    paging
}

fn draw_layers(
    frame: &mut Frame<'_>,
    area: Rect,
    input: Rect,
    browser: &Browser,
    status_paging: Option<Paging>,
) -> Paging {
    let mut paging = draw_panes(frame, area, browser);
    if let Some(dialog) = browser.dialog.as_ref().filter(|dialog| !dialog.minimized) {
        let mut dialog_page = dialog.draw(frame, area, browser, dialog.scroll);
        dialog_page.dialog_error =
            status_paging
                .filter(|_| dialog.problem().is_some())
                .map(|page| {
                    let start = page.first_row.unwrap_or(dialog.error_scroll);
                    ErrorPage {
                        previous: start.saturating_sub(page.page_height),
                        next: page.more.then(|| start.saturating_add(page.page_height)),
                    }
                });
        return dialog_page;
    }
    if let Some(Screen::Outline(open)) = browser.screen()
        && let Some(draft) = &open.create
        && let Some((parent, outline)) = draft.review()
    {
        return crate::project_dialog::DialogKind::Actions.draw_review(
            frame,
            area,
            parent,
            outline,
            draft.status_scroll,
            browser,
        );
    }
    if let Some(Screen::Outline(open)) = browser.screen()
        && let Some(cursor) = browser.property_cursor()
        && (cursor.list == PropertyList::Modal || !cursor.inspections.is_empty())
    {
        paging = properties::draw(frame, area, open, cursor, browser);
    }
    if let Some(cursor) = browser.property_cursor()
        && let Some(draft) = &cursor.draft
        && (draft.value_choices().is_none() || draft.editing_property_name())
    {
        if let Some(question) = draft.confirmation_question() {
            let hint = if draft.saving() {
                "Saving…"
            } else {
                "Enter confirm · Esc cancel"
            };
            let scroll = if cursor.error.is_some() {
                0
            } else {
                cursor.error_scroll
            };
            let question_page = confirmation(
                frame,
                area,
                draft.confirmation_title(),
                question,
                hint,
                scroll,
            );
            return status_paging.unwrap_or(question_page);
        }
        if let Some(name) = draft.multiline_name() {
            formula::draw(frame, area, draft, name, browser.show_key_hints);
            paging = Paging::default();
        }
        if draft.vim_insert() {
            // Both editors mark the visible caret cell after scrolling and wrapping.
            show_bar_cursor(frame, area);
        }
    }
    if let Some(Screen::Outline(open)) = browser.screen()
        && let Some(input) = open.tag_input.as_ref().filter(|input| input.deleting())
    {
        return confirmation(
            frame,
            area,
            " Confirm deletion ",
            input.label().trim_start(),
            "Enter confirm · Esc cancel",
            input.confirmation_scroll,
        );
    }
    if let Some(draft) = browser.bar_input() {
        frame.render_widget(
            Block::default().style(Style::new().bg(Color::DarkGray).fg(Color::White)),
            input,
        );
        frame.render_widget(
            crate::project_dialog::input_line(draft, ":", input.width),
            input,
        );
        browser.draw_completions(frame, area.union(input));
        show_bar_cursor(frame, input);
    }
    status_paging.unwrap_or(paging)
}

pub(crate) fn show_bar_cursor(frame: &mut Frame<'_>, area: Rect) {
    let buffer = frame.buffer_mut();
    if let Some(pos) = area
        .positions()
        .find(|&pos| buffer[pos].modifier.contains(Modifier::REVERSED))
    {
        buffer[pos].modifier.remove(Modifier::REVERSED);
        frame.set_cursor_position(pos);
    }
}

const CONFIRMATION_WIDTH: u16 = 56;

pub(super) fn confirmation_text_width(screen: Rect) -> u16 {
    let width = screen.width.min(CONFIRMATION_WIDTH);
    let borders = if screen.height >= 5 { 2 } else { 0 };
    width.saturating_sub(borders + 1)
}

pub(super) fn confirmation(
    frame: &mut Frame<'_>,
    screen: Rect,
    title: &str,
    question: &str,
    hint: &str,
    scroll: usize,
) -> Paging {
    if screen.height < 2 || screen.width < 11 {
        frame.render_widget(Paragraph::new("Resize to confirm"), screen);
        return Paging {
            more: true,
            ..Paging::default()
        };
    }
    let width = screen.width.min(CONFIRMATION_WIDTH);
    let inner_width = usize::from(confirmation_text_width(screen));
    let hint = if hint == "Enter confirm · Esc cancel" && screen.width < 26 && screen.height < 6 {
        "Enter/Esc"
    } else {
        hint
    };
    let messages = || wrapped(question, inner_width).map(Line::from);
    let hints: Vec<_> = wrapped(hint, inner_width).map(Line::from).collect();
    let height =
        (messages().take(7).count() + hints.len() + 3).min(usize::from(screen.height)) as u16;
    let area = Rect::new(
        screen.x + (screen.width - width) / 2,
        screen.y + (screen.height - height) / 2,
        width,
        height,
    );
    frame.render_widget(Clear, area);
    let body = if height >= 5 {
        pane_with_border(
            frame,
            area,
            Line::from(title),
            Style::default().fg(Color::Yellow),
        )
    } else {
        area
    };
    let body = Rect {
        x: body.x + 1,
        width: body.width - 1,
        ..body
    };
    let footer_height = (hints.len() as u16).min(body.height.saturating_sub(1));
    let [message, footer] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(footer_height)]).areas(body);
    let mut rows = messages().skip(scroll).peekable();
    let start = if scroll > 0 && rows.peek().is_none() {
        messages()
            .count()
            .saturating_sub(usize::from(message.height))
    } else {
        scroll
    };
    let mut paging = page(frame, message, messages().skip(start));
    paging.first_row = Some(start);
    if paging.more {
        frame.render_widget(Paragraph::new("PgDn: more"), footer);
    } else {
        frame.render_widget(Paragraph::new(hints), footer);
    }
    paging
}

fn draw_panes(frame: &mut Frame<'_>, area: Rect, browser: &Browser) -> Paging {
    if !browser.shows_project_explorer() {
        return document(frame, area, browser);
    }
    if area.width < 60 {
        return match browser.focus {
            Focus::Explorer => {
                explorer(frame, area, browser);
                Paging::default()
            }
            Focus::Outline | Focus::Source => document(frame, area, browser),
        };
    }
    let sidebar_width = (area.width / 3).min(36);
    let [sidebar, reader] =
        Layout::horizontal([Constraint::Length(sidebar_width), Constraint::Min(1)]).areas(area);
    explorer(frame, sidebar, browser);
    let reading = document(frame, reader, browser);
    match browser.focus {
        Focus::Explorer => Paging::default(),
        Focus::Outline | Focus::Source => reading,
    }
}

fn pane<'a>(frame: &mut Frame<'_>, area: Rect, title: impl Into<Line<'a>>, focused: bool) -> Rect {
    let style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default()
    };
    pane_with_border(frame, area, title.into(), style)
}

fn pane_with_border(frame: &mut Frame<'_>, area: Rect, title: Line<'_>, style: Style) -> Rect {
    if area.height == 0 {
        return area;
    }
    let mut label = title.style(Color::Reset);
    label.spans.insert(0, Span::styled("─", style));
    if area.height < 3 || area.width < 3 {
        if area.height == 1 {
            return area;
        }
        let [header, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        frame.render_widget(label, header);
        return body;
    }
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(style)
        .title(label);
    let body = block.inner(area);
    frame.render_widget(block, area);
    body
}

fn explorer(frame: &mut Frame<'_>, area: Rect, browser: &Browser) {
    let files = pane(frame, area, "Explorer", browser.focus == Focus::Explorer);
    let entries = browser.explorer.rows();
    let list_height = usize::from(files.height);
    let selected = browser.explorer.selected();
    let start = (selected + 1).saturating_sub(list_height);
    if entries.is_empty() {
        if browser.startup.is_none() {
            frame.render_widget("No tracked source files", files);
        }
    } else {
        let items = entries
            .iter()
            .enumerate()
            .skip(start)
            .take(list_height)
            .map(|(index, entry)| {
                let name = entry.path.rsplit('/').next().unwrap_or(&entry.path);
                let name = printable(name);
                let label = if entry.directory {
                    let marker = if browser.explorer.is_expanded(&entry.path) {
                        '▾'
                    } else {
                        '▸'
                    };
                    format!("{marker} {name}/")
                } else {
                    let failed = browser
                        .list
                        .file(&entry.path)
                        .is_some_and(|(_, error)| error.is_some());
                    let marker = if failed { "! " } else { "" };
                    format!("{marker}{name}")
                };
                let line = if browser.settings_scope.is_none()
                    && browser.open_path() == Some(&entry.path)
                {
                    Line::styled(label, Color::Cyan)
                } else if index == selected {
                    Line::styled(label, Color::Yellow)
                } else {
                    Line::from(label)
                };
                Guides::new(
                    browser.explorer.siblings(&entry.path),
                    usize::from(files.width) / 2,
                )
                .line(line, 0)
            });
        selected_list(frame, files, items, selected.saturating_sub(start));
    }
}

fn minimized_pane(frame: &mut Frame<'_>, area: Rect, label: &str) {
    frame.render_widget(
        Block::default()
            .borders(Borders::TOP)
            .title(format!("──{label}")),
        area,
    );
}

fn document(frame: &mut Frame<'_>, area: Rect, browser: &Browser) -> Paging {
    if let Some(title) = match browser.open_path() {
        Some(crate::TAG_CATALOG) => Some("Tags"),
        Some(crate::COMMAND_CATALOG) => Some("Commands"),
        _ => None,
    } {
        let body = pane(frame, area, title, browser.focus == Focus::Outline);
        let Some(Screen::Outline(open)) = browser.screen() else {
            if let Some(Screen::Unavailable { message, .. }) = browser.screen() {
                frame.render_widget(message.as_str(), body);
            }
            return Paging::default();
        };
        let body = if browser.focus == Focus::Outline {
            pane_hints::draw(frame, body, browser)
        } else {
            body
        };
        outline_rows(
            frame,
            body,
            open,
            &browser.theme.colors,
            None,
            browser.dropdown_visible_rows,
            browser.row_menu(),
        );
        return Paging::default();
    }
    let title = match browser.settings_scope {
        _ if matches!(browser.screen(), Some(Screen::Outline(page)) if page.errors.is_some()) => {
            format!(
                "Errors  {}",
                printable(browser.open_path().unwrap_or_default())
            )
        }
        Some(crate::SettingsScope::Project) => "Project Settings".to_owned(),
        Some(crate::SettingsScope::User) => "User Settings".to_owned(),
        None => browser.open_path().map_or_else(
            || "Outline".into(),
            |path| format!("Outline  {}", printable(path)),
        ),
    };
    let Some(Screen::Outline(open)) = browser.screen() else {
        let body = pane(frame, area, title.as_str(), browser.focus == Focus::Outline);
        if let Some(Screen::Unavailable { message, .. }) = browser.screen() {
            if browser.settings_scope.is_some() {
                frame.render_widget(
                    Paragraph::new(message.as_str()).wrap(Wrap { trim: false }),
                    body,
                );
            } else {
                frame.render_widget("Outline unavailable", body);
            }
            return Paging::default();
        }
        if !browser.list.files.is_empty() {
            let keys = browser.keymap.keys(Context::Explorer, Action::Open);
            let prompt = if keys.is_empty() {
                "Opening files has no key binding".to_owned()
            } else {
                format!("Select a file and press {keys}")
            };
            frame.render_widget(prompt, body);
        }
        return Paging::default();
    };
    let outline_cursor = browser.property_cursor().filter(|cursor| {
        cursor.list != PropertyList::Modal
            && cursor.inspections.is_empty()
            && browser
                .dialog
                .as_ref()
                .is_none_or(|dialog| dialog.minimized)
    });
    if area.height == 1 {
        if browser.focus == Focus::Source {
            return source_content(frame, area, open, browser);
        }
        outline_rows(
            frame,
            area,
            open,
            &browser.theme.colors,
            outline_cursor,
            browser.dropdown_visible_rows,
            browser.row_menu(),
        );
        return Paging::default();
    }
    let minimized = browser.minimized;
    let sizes = match minimized {
        Some(Focus::Outline) => [Constraint::Length(1), Constraint::Min(0)],
        Some(Focus::Source) => [Constraint::Min(0), Constraint::Length(1)],
        _ => [
            Constraint::Length(area.height.div_ceil(2)),
            Constraint::Min(0),
        ],
    };
    let [nodes, source_area] = Layout::vertical(sizes).areas(area);
    if minimized == Some(Focus::Outline) {
        minimized_pane(frame, nodes, "Outline (minimized)");
    } else {
        let body = pane(
            frame,
            nodes,
            title.as_str(),
            browser.focus == Focus::Outline,
        );
        let body = if browser.focus == Focus::Outline {
            pane_hints::draw(frame, body, browser)
        } else {
            body
        };
        outline_rows(
            frame,
            body,
            open,
            &browser.theme.colors,
            outline_cursor,
            browser.dropdown_visible_rows,
            browser.row_menu(),
        );
    }
    if minimized == Some(Focus::Source) {
        minimized_pane(frame, source_area, "Source (minimized)");
        return Paging::default();
    }
    let body = pane(frame, source_area, "Source", browser.focus == Focus::Source);
    let body = if browser.focus == Focus::Source {
        pane_hints::draw(frame, body, browser)
    } else {
        body
    };
    source_content(frame, body, open, browser)
}

fn source_content(frame: &mut Frame<'_>, body: Rect, open: &Page, browser: &Browser) -> Paging {
    source::draw(
        frame,
        body,
        open,
        &browser.theme.colors,
        browser.context() == Context::Source,
    )
}

pub(super) const PROPERTY_MARKER: char = '⚬';

enum OutlineProperty<'a> {
    Inline(usize, &'a Property, bool),
    Projected(usize, &'a crate::inspector::Row<'a>),
}

fn outline_rows(
    frame: &mut Frame<'_>,
    nodes: Rect,
    open: &Page,
    theme: &Theme,
    outline_cursor: Option<&PropertyCursor>,
    dropdown_visible_rows: u16,
    menu: Option<&Menu>,
) {
    let height = usize::from(nodes.height);
    if let Some(errors) = &open.errors {
        let tree = &errors.tree;
        let position = tree
            .visible()
            .take_while(|&row| row != tree.selected)
            .count();
        let start = position.saturating_sub(height.saturating_sub(1));
        let lines = tree.visible().skip(start).take(height).map(|row| {
            let (depth, marker) = tree.row_prefix(row);
            let entry = &errors.rows[row];
            let marker = if entry.is_property() {
                PROPERTY_MARKER
            } else {
                marker
            };
            let guides = Guides::new(
                tree.siblings(row, None),
                outline_indent(depth, nodes.width.into()),
            );
            guides.line(Line::raw(format!("{marker} {}", printable(&entry.text))), 0)
        });
        selected_list(frame, nodes, lines, position - start);
        return;
    }
    let selected = open.tree.selected;
    let inline = open
        .cursor
        .as_ref()
        .filter(|c| c.list == PropertyList::Inline);
    let projected = inline
        .map(|c| open.fold_rows(c.list, None, &c.folds))
        .unwrap_or_default();
    let focused = inline.map(|cursor| cursor.folds.position(&projected, cursor.row));
    let width = usize::from(nodes.width);
    let depth = open.tree.row_prefix(selected).0;
    let indent = outline_indent(depth, width);
    let child_indent = outline_indent(depth + 1, width);
    let field_indent =
        |levels: usize| (child_indent + 2 * levels.saturating_sub(1)).min(width.saturating_sub(4));
    let show_child = open.tree.has_visible_child(selected);
    // The projected rows sit between the selected node and its first visible child.
    let field_branches = Branches::new(
        std::iter::once(0)
            .chain(projected.iter().map(|row| row.path.len()))
            .chain(show_child.then_some(1)),
    );
    let focused_row = outline_cursor
        .and(focused)
        .and_then(|i| projected.get(i)?.node_property);
    let rows = || {
        open.tree.visible().flat_map(|index| {
            let use_projection = index == selected && inline.is_some();
            let mut properties = open
                .property_rows(index, PropertyList::Inline)
                .take(if use_projection { 0 } else { usize::MAX })
                .peekable();
            let ordinary = std::iter::from_fn(move || {
                let (i, p) = properties.next()?;
                let more = properties.peek().is_some() || open.tree.has_visible_child(index);
                Some(OutlineProperty::Inline(i, p, more))
            });
            let fields = projected
                .iter()
                .enumerate()
                .take(if use_projection { projected.len() } else { 0 })
                .map(|(i, row)| Some(OutlineProperty::Projected(i, row)));
            std::iter::once(None)
                .chain(ordinary.map(Some))
                .chain(fields)
                .map(move |p| (index, p))
        })
    };
    let line = |(index, property)| {
        let field = match property {
            Some(OutlineProperty::Projected(i, row))
                if (row.is_value_field() || row.composite_kind().is_some())
                    && let Some(cursor) = inline =>
            {
                let guides = Guides::new(
                    field_branches
                        .siblings(i + 1)
                        .chain(open.tree.siblings(index, None)),
                    field_indent(row.path.len()),
                );
                let prefix = row.prefix(&cursor.folds);
                let draft = outline_cursor.and_then(|c| c.draft.as_ref());
                let mut display = row.property.clone();
                if let Some(text) = draft.and_then(|d| d.inactive_field_text(&row.path)) {
                    display.to_mut().value = text.into();
                }
                let style = PropertyStyle::new(
                    row.writable_target(open).is_none(),
                    &prefix,
                    &display,
                    row.name_tag_color(&open.document.tag_definitions),
                    Vec::new(),
                );
                let content = property_line(
                    &prefix,
                    &display,
                    &style,
                    draft.filter(|_| Some(i) == focused),
                    width - guides.width,
                );
                return guides.line(content, 0);
            }
            Some(OutlineProperty::Projected(position, row)) => row.node_property.map(|(_, i)| {
                (
                    i,
                    row.property.as_ref(),
                    field_branches
                        .siblings(position + 1)
                        .next()
                        .unwrap_or(false),
                )
            }),
            Some(OutlineProperty::Inline(i, p, more)) => Some((i, p, more)),
            None => None,
        };
        outline_line(open, index, field, nodes.width, theme, focused_row)
    };
    let node_position = rows().take_while(|(index, _)| *index != selected).count();
    if let Some(input) = open.tag_input.as_ref().filter(|input| !input.deleting()) {
        if nodes.is_empty() {
            return;
        }
        let (position, indent) = if input.creates_in_project_group() {
            let end = open.tree.subtree_end(selected);
            (
                rows().take_while(|(index, _)| *index < end).count(),
                child_indent,
            )
        } else {
            (node_position + 1, 0)
        };
        let start = position.saturating_sub(height.saturating_sub(1));
        let guides = Guides::new(
            std::iter::once(false).chain(open.tree.siblings(selected, None)),
            indent,
        );
        let width = usize::from(nodes.width.saturating_sub(2)) - guides.width;
        let visible = rows()
            .take(position)
            .skip(start)
            .map(line)
            .chain(std::iter::once(guides.line(input.line(width), 0)))
            .chain(rows().skip(position).map(line))
            .take(height);
        selected_list(frame, nodes, visible, position - start);
        if input.renaming() {
            show_bar_cursor(
                frame,
                Rect::new(nodes.x, nodes.y + (position - start) as u16, nodes.width, 1),
            );
        }
        input.draw(
            frame,
            nodes,
            position - start,
            indent + 2,
            dropdown_visible_rows,
            &open.document.orphaned_references,
        );
        return;
    }
    if let Some(draft) = &open.create
        && draft.review().is_none()
    {
        let insertion = node_position + 1;
        let position = insertion + draft.focused_row();
        let start = position.saturating_sub(height.saturating_sub(1));
        let more = show_child
            || open
                .property_rows(selected, PropertyList::Inline)
                .next()
                .is_some();
        let guides = Guides::new(
            std::iter::once(more).chain(open.tree.siblings(selected, None)),
            child_indent,
        );
        let before = rows().take(insertion).skip(start).map(line);
        let draft_lines = draft.lines(
            &guides,
            usize::from(nodes.width).saturating_sub(2),
            &open.document.orphaned_references,
        );
        // The last span is the focused choice. Its prefix includes guides and the label.
        let column = draft_lines.get(draft.focused_row()).map_or(2, |line| {
            2 + line
                .spans
                .iter()
                .rev()
                .skip(1)
                .map(Span::width)
                .sum::<usize>()
        });
        let after = rows().skip(insertion).map(line);
        let visible = before
            .chain(
                draft_lines
                    .into_iter()
                    .skip(start.saturating_sub(insertion)),
            )
            .chain(after)
            .take(height);
        selected_list(frame, nodes, visible, position - start);
        if let Some(choices) = draft.value_choices() {
            dropdown::values(
                frame,
                nodes,
                position - start,
                column,
                choices,
                &open.document.orphaned_references,
                dropdown_visible_rows,
            );
        }
        return;
    }
    let properties = inline.map_or_else(
        || open.property_rows(selected, PropertyList::Inline).count(),
        |_| projected.len(),
    );
    let block_height = 1 + properties + usize::from(show_child);
    let (position, start) = match &open.cursor {
        Some(cursor) if cursor.list == PropertyList::Inline && properties > 0 => {
            let position = node_position + 1 + focused.unwrap_or(cursor.row);
            let show_block = node_position.saturating_sub(height.saturating_sub(block_height));
            (
                position,
                position
                    .saturating_sub(height.saturating_sub(1))
                    .max(show_block.min(position)),
            )
        }
        _ => (
            node_position,
            node_position.saturating_sub(height.saturating_sub(block_height)),
        ),
    };
    let visible = rows().skip(start).take(height).map(line);
    selected_list(frame, nodes, visible, position - start);
    if let Some(menu) = menu.filter(|_| open.cursor.is_none() || inline.is_some()) {
        menu.draw(
            frame,
            nodes,
            position - start,
            indent + 2,
            dropdown_visible_rows,
        );
    }
    if let Some(values) = outline_cursor.and_then(|cursor| cursor.draft.as_ref()?.value_choices()) {
        let column = focused
            .and_then(|i| projected.get(i))
            .map_or(indent + 4, |row| {
                let (cells, property) = if row.is_value_field() || row.composite_kind().is_some() {
                    (field_indent(row.path.len()), None)
                } else {
                    (inline_indent(indent, width), row.node_property)
                };
                value_column(&open.document, property, &row.property.name, cells)
            });
        dropdown::values(
            frame,
            nodes,
            position - start,
            column,
            values,
            &open.document.orphaned_references,
            dropdown_visible_rows,
        );
    }
}

fn outline_indent(depth: usize, width: usize) -> usize {
    depth
        .saturating_mul(2)
        .min(width / 2)
        .min(width.saturating_sub(4))
}

fn inline_indent(indent: usize, width: usize) -> usize {
    (indent + 2).min(width.saturating_sub(6))
}

fn outline_line(
    open: &Page,
    index: usize,
    property: Option<(usize, &Property, bool)>,
    width: u16,
    theme: &Theme,
    focused_row: Option<(usize, usize)>,
) -> Line<'static> {
    let (depth, marker) = open.tree.row_prefix(index);
    let draft_parent = open
        .tag_input
        .as_ref()
        .is_some_and(|input| input.creates_in_project_group())
        .then_some(open.tree.selected);
    let siblings = open.tree.siblings(index, draft_parent);
    let marker = if draft_parent == Some(index) {
        '-'
    } else {
        marker
    };
    let width = usize::from(width);
    let node_indent = outline_indent(depth, width);
    if let Some((row, property, more)) = property {
        let guides = Guides::new(
            std::iter::once(more).chain(siblings),
            inline_indent(node_indent, width),
        );
        let prefix = format!("{PROPERTY_MARKER} ");
        let focused = focused_row == Some((index, row));
        let draft = open
            .cursor
            .as_ref()
            .filter(|_| focused)
            .and_then(|cursor| cursor.draft.as_ref())
            .filter(|draft| draft.confirmation_question().is_none());
        let read_only = !open.document.edits.contains_key(&(index, row));
        let declaration = open
            .document
            .declarations
            .get(&(index, row))
            .map(|id| open.document.declaration_for_row(id));
        let template = if focused && draft.is_none() {
            open.document.property_template((index, row))
        } else {
            None
        };
        let mut display =
            property_style::display_property(property, declaration, template, &open.document, None);
        if draft.is_none() {
            property_style::display_empty_value(
                &mut display,
                &open.document,
                declaration,
                open.document.empty_strings.contains(&(index, row)),
            );
        }
        let colors = if focused
            || !display.value.contains("@[")
            || open.document.literal_string_value(declaration)
        {
            Vec::new()
        } else {
            property_style::compact_references(&mut display, &open.document.orphaned_references)
        };
        let property = &display;
        let name_tag = declaration.and_then(|key| {
            open.document
                .tag_definitions
                .property_owner_color(key, &property.name)
        });
        if let Cow::Owned(name) = property_name(&open.document, Some((index, row)), &display.name) {
            display.to_mut().name = name;
        }
        let property = &display;
        let style = PropertyStyle::new(read_only, &prefix, property, name_tag, colors);
        let content = property_line(&prefix, property, &style, draft, width - guides.width);
        return guides.line(content, 0);
    }
    let node = &open.document.outline.nodes[index];
    let label = open.document.node_label(index);
    let guides = Guides::new(siblings, node_indent);
    if index == open.tree.selected
        && let Some(cursor) = &open.cursor
        && cursor.list == PropertyList::Node
        && let Some(draft) = cursor
            .draft
            .as_ref()
            .filter(|draft| draft.multiline_name().is_none() && draft.value_choices().is_none())
    {
        let content = editable_line(
            format!("{marker} "),
            &draft.text,
            draft.caret,
            width.saturating_sub(2 + guides.width),
            |text, _| Line::raw(text),
        );
        return guides.line(content, 0);
    }
    let mut line = Line::from(vec![
        Span::raw(marker.to_string()),
        Span::styled(
            format!(" {}", printable(label)),
            theme
                .outline
                .get(&node.kind)
                .map_or_else(|| kind_color(&node.kind), rgb),
        ),
    ]);
    if let Some(tags) = open.document.tags.get(&index) {
        line.spans.extend(tags.iter().map(|name| {
            let text = format!(
                " {}",
                printable(&open.document.tag_definitions.declaration_label(name))
            );
            match open.document.tag_definitions.tag_color(name) {
                Some(color) => Span::styled(text, rgb(&color)),
                None => Span::raw(text),
            }
        }));
    }
    guides.line(line, 0)
}

fn property_name<'a>(
    doc: &Document,
    property: Option<(usize, usize)>,
    name: &'a str,
) -> Cow<'a, str> {
    if !name.is_empty()
        && property
            .and_then(|(node, row)| doc.property_definition(node, row))
            .is_some_and(|(_, definition)| definition.required)
    {
        Cow::Owned(format!("{name}*"))
    } else {
        Cow::Borrowed(name)
    }
}

fn value_column(
    doc: &Document,
    property: Option<(usize, usize)>,
    name: &str,
    indent: usize,
) -> usize {
    let name = property_name(doc, property, name);
    4 + indent + Line::from(property_text("", &name, "")).width()
}

fn property_line(
    row_prefix: &str,
    property: &Property,
    style: &PropertyStyle,
    draft: Option<&Draft>,
    width: usize,
) -> Line<'static> {
    if let Some(draft) = draft.filter(|draft| draft.multiline_name().is_none()) {
        let label = property_text(row_prefix, &property.name, "");
        if let Some(choices) = draft
            .value_choices()
            .filter(|_| !draft.editing_property_name())
        {
            let value = choices.field_label();
            return style.preview(&(label + &value), width.saturating_sub(2));
        }
        return editable_line(
            label,
            &draft.text,
            draft.caret,
            width.saturating_sub(2),
            |text, start| style.line(text, start),
        );
    }
    let name = prefix(&property.name, width);
    let text = if name.len() == property.name.len() {
        property_text(row_prefix, name, prefix(&property.value, width))
    } else {
        format!("{row_prefix}{}", printable(name))
    };
    style.preview(&text, width.saturating_sub(2))
}

fn property_text(row_prefix: &str, name: &str, value: &str) -> String {
    if name.is_empty() {
        format!("{row_prefix}{}", printable(value))
    } else {
        format!("{row_prefix}{}: {}", printable(name), printable(value))
    }
}

pub(crate) fn ellipsize(text: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if prefix(text, width) == text {
        return text.to_owned();
    }
    format!("{}…", prefix(text, width - 1))
}

// Ratatui clips single-line rows. Only format the part that can reach the window.
fn prefix(text: &str, width: usize) -> &str {
    if text.len() <= width {
        return text;
    }
    let mut cells = 0;
    for (byte, glyph) in text.grapheme_indices(true) {
        cells += if glyph.starts_with(char::is_control) {
            glyph.chars().count()
        } else {
            usize::from(glyph.cell_width())
        };
        if cells > width {
            return &text[..byte];
        }
    }
    text
}

/// Scroll the editable row horizontally so the cell under the caret stays in the pane.
pub(super) fn editable_line(
    label: String,
    text: &str,
    caret_index: usize,
    width: usize,
    style: impl FnOnce(String, usize) -> Line<'static>,
) -> Line<'static> {
    let caret_index = text.floor_char_boundary(caret_index);
    let before = label + &printable(&text[..caret_index]);
    let after = printable(&text[caret_index..]);
    let mut tail = after.graphemes(true);
    let caret = tail.next().unwrap_or(" ");
    let mut available = width.saturating_sub(usize::from(caret.cell_width()).max(1));
    let mut start = before.len();
    for (index, glyph) in before.grapheme_indices(true).rev() {
        let cells = usize::from(glyph.cell_width());
        if cells > available {
            break;
        }
        available -= cells;
        start = index;
    }
    let mut line = style(before[start..].to_owned(), start);
    line.spans
        .push(Span::styled(caret.to_owned(), Modifier::REVERSED));
    line.spans.push(Span::raw(tail.as_str().to_owned()));
    line
}

fn rgb(&Rgb(r, g, b): &Rgb) -> Color {
    Color::Rgb(r, g, b)
}

fn kind_color(kind: &str) -> Color {
    match kind {
        "heading" | "mod" | "impl" | "list" => Color::Cyan,
        "struct" | "enum" | "trait" | "union" | "type" | "table" => Color::Yellow,
        "fn" | "macro" | "code" => Color::Green,
        "variant" | "const" | "static" | "quote" => Color::Magenta,
        "file" | "extern" | "front_matter" => Color::Blue,
        "paragraph" | "item" | "field" => Color::Reset,
        _ => Color::LightBlue,
    }
}

pub(super) const LIST_CURSOR: &str = "> ";

pub(super) fn selected_list(
    frame: &mut Frame<'_>,
    area: Rect,
    items: impl Iterator<Item = impl Into<ListItem<'static>>>,
    selected: impl Into<Option<usize>>,
) {
    let list = List::new(items)
        .highlight_symbol(LIST_CURSOR)
        .highlight_spacing(HighlightSpacing::Always)
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(selected.into()),
    );
}

/// Only decode and hold the rows that reach the viewport, plus one to decide whether Page Down can advance.
pub(super) fn page(
    frame: &mut Frame<'_>,
    area: Rect,
    mut rows: impl Iterator<Item = Line<'static>>,
) -> Paging {
    let page_height = usize::from(area.height);
    let text: Vec<_> = rows.by_ref().take(page_height).collect();
    frame.render_widget(Paragraph::new(text), area);
    Paging {
        width: usize::from(area.width),
        first_row: None,
        page_height,
        more: rows.next().is_some(),
        ..Paging::default()
    }
}

pub(super) fn printable(text: &str) -> String {
    text.chars().map(display).collect()
}

#[cfg(test)]
pub(super) fn snapshot(browser: &Browser, width: u16, height: u16) -> (Vec<String>, Paging) {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("in-memory terminal");
    let mut paging = Paging::default();
    terminal
        .draw(|frame| paging = draw(frame, browser))
        .expect("in-memory render");
    let buffer = terminal.backend().buffer();
    let rows = (0..height)
        .map(|y| {
            let row: String = (0..width).map(|x| buffer[(x, y)].symbol()).collect();
            row.trim_end().to_owned()
        })
        .collect();
    (rows, paging)
}

/// Map project text to printable characters before measuring or writing it to the terminal.
fn display(ch: char) -> char {
    match ch {
        '\t' => ' ',
        c if c.is_control() => '�',
        c => c,
    }
}

pub(super) fn wrapped_page(
    text: &str,
    width: usize,
    height: usize,
    scroll: usize,
) -> (Vec<Line<'static>>, Paging) {
    source::indexed_page(&Default::default(), text, width, height, scroll)
}

pub(super) fn wrapped(text: &str, width: usize) -> impl Iterator<Item = String> + '_ {
    styled_rows(text, width, |_| Style::default()).map(|line| line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::highlight::{Category, Highlight};

    #[test]
    fn selecting_a_project_child_clears_the_previous_source() {
        use crate::tests::scanned_document;
        use ardent_core::outline::ScannedNode;
        use crossterm::event::KeyCode::{Down, Right, Up};

        let load = |file: &str| {
            let signature = "fn ping() ";
            let body = "{ work(); }";
            let source = format!("{signature}{body}");
            let function = ScannedNode {
                kind: "fn".into(),
                declared_name: false,
                label: "fn ping".into(),
                range: 0..source.len(),
                label_ranges: vec![],
                children: vec![ScannedNode {
                    kind: "body".into(),
                    declared_name: true,
                    label: "body".into(),
                    range: signature.len()..source.len(),
                    label_ranges: vec![],
                    children: vec![],
                }],
            };
            let mut document = scanned_document("rust", file, source, &[function]);
            document
                .outline
                .add_required_children(|n| {
                    if n.kind == "fn" {
                        vec!["review"]
                    } else {
                        vec![]
                    }
                })
                .map_err(std::io::Error::other)?;
            Ok(document)
        };
        let mut browser = Browser::new(crate::FileList {
            files: vec![("ping.rs".into(), None)],
            messages: vec![],
            update_notice: None,
        });
        browser.enter(&load);
        browser.key(Down, 4, false, &load);
        browser.key(Right, 4, false, &load);
        for (key, has_source) in [(Down, true), (Down, false), (Up, true)] {
            browser.key(key, 4, false, &load);
            let (rows, _) = snapshot(&browser, 90, 24);
            assert_eq!(
                rows.iter().any(|row| row.contains("work();")),
                has_source,
                "{rows:?}"
            );
        }
    }

    #[test]
    fn opening_prompt_follows_the_explorer_binding() {
        use crate::keymap::Keymap;
        use ardent_core::config::BrowserPreferences;
        let mut browser = Browser::new(crate::tests::files(None));
        for (yaml, prompt) in [
            ("o", "Select a file and press o"),
            ("[]", "Opening files has no key binding"),
        ] {
            let prefs = BrowserPreferences::from_yaml(&format!(
                "schema: 1\nbrowser: {{keymap: {{explorer: {{open: {yaml}}}}}}}"
            ))
            .expect("browser preferences");
            browser.keymap = Keymap::new(&prefs).expect("valid binding");
            let (rows, _) = snapshot(&browser, 90, 20);
            assert!(rows.iter().any(|row| row.contains(prompt)), "{rows:?}");
        }
    }

    #[test]
    fn properties_stay_indented_when_the_node_depth_reaches_the_width_limit() -> std::io::Result<()>
    {
        use crate::Document;
        use ardent_core::outline::{Outline, ScannedNode};

        let mut children = Vec::new();
        for _ in 0..12 {
            children = vec![ScannedNode {
                kind: "section".into(),
                declared_name: false,
                label: "section".into(),
                range: 0..1,
                label_ranges: vec![],
                children,
            }];
        }
        let page = Page::new(Document {
            action_revision: String::new(),
            outline: Outline::build("test", "a", b"a", &children),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            view_declarations: Default::default(),
            expressions: Default::default(),
            declaration_errors: Vec::new(),
            invariant_failures: Default::default(),
            property_errors: Default::default(),
            tag_results: Default::default(),
            local_values: Default::default(),
            empty_strings: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            properties: Default::default(),
            highlights: Default::default(),
            bytes: b"a".to_vec(),
        })?;
        let property = Property {
            name: "flag".into(),
            value: "true".into(),
            inline: true,
        };
        let theme = Theme::default();
        for width in [40, 7] {
            let branch = outline_line(&page, 10, None, width, &theme, None).to_string();
            let row = outline_line(&page, 10, Some((0, &property, false)), width, &theme, None)
                .to_string();
            let marker = branch
                .chars()
                .position(|ch| ch == '+')
                .expect("collapsed branch");
            let bullet = row
                .chars()
                .position(|ch| ch == '⚬')
                .expect("property marker");
            if width == 7 {
                assert_eq!(row, " ⚬...");
            } else {
                assert_eq!(bullet, marker + 2);
            }
            assert!(2 + bullet < usize::from(width));
        }
        Ok(())
    }

    #[test]
    fn checked_rows_stay_dim_and_writable_rows_stay_bright_in_each_property_list()
    -> std::io::Result<()> {
        use crate::tests::{editing_document, files};
        use crossterm::event::KeyCode::{Char, Down, Tab};
        use ratatui::{Terminal, backend::TestBackend};
        use std::sync::Arc;

        for value in ["false", "true"] {
            let load = |_: &str| {
                let mut doc = editing_document("Friday")?;
                let rows = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("properties");
                rows[1].value = value.into();
                assert!(!doc.edits.contains_key(&(1, 1)));
                assert!(doc.edits.contains_key(&(1, 2)));
                Ok(doc)
            };
            for mode in [Tab, Char('p')] {
                let mut browser = Browser::new(files(None));
                browser.enter(&load);
                browser.key(Down, 10, false, &load);
                browser.key(mode, 10, false, &load);
                if mode == Char('p') {
                    browser.key(Down, 10, false, &load);
                }
                let mut terminal = Terminal::new(TestBackend::new(80, 26)).expect("test terminal");
                terminal
                    .draw(|frame| {
                        draw(frame, &browser);
                    })
                    .expect("draw frame");
                let buffer = terminal.backend().buffer();
                for (text, color) in [
                    (format!("checked: {value}"), Color::DarkGray),
                    ("deadline: Friday".into(), Color::Reset),
                ] {
                    let cells = buffer
                        .content()
                        .windows(text.len())
                        .find(|cells| {
                            cells
                                .iter()
                                .flat_map(|cell| cell.symbol().bytes())
                                .eq(text.bytes())
                        })
                        .expect("rendered property name and value");
                    assert!(cells.iter().all(|cell| cell.fg == color), "{mode:?} {text}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn selected_outline_row_keeps_its_label_color_and_each_tag_color()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::tests::editing_document;
        use ratatui::{Terminal, backend::TestBackend};

        let mut document = editing_document("old")?;
        document.names.insert(1, "computed".into());
        document.tag_definitions = ardent_core::config::Config::from_yaml(
            "schema: 1\ntag-definitions: {urgent: {color: '#ff0000'}, review: {color: '#0000ff'}}",
        )?
        .tag_definitions;
        document
            .tags
            .insert(1, vec!["urgent".into(), "review".into()]);
        let mut page = Page::new(document)?;
        page.tree.navigate(Action::Right);
        let mut theme = Theme::default();
        theme.outline.insert("paragraph".into(), Rgb(1, 2, 3));
        let mut terminal = Terminal::new(TestBackend::new(40, 2))?;
        terminal.draw(|frame| outline_rows(frame, frame.area(), &page, &theme, None, 7, None))?;
        let buffer = terminal.backend().buffer();
        let line = |y| (0..40).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        assert!(!line(0).contains('#'));
        let selected = line(1);
        assert!(selected.starts_with("> └─  computed"));
        assert_eq!(buffer[(2, 1)].fg, Color::DarkGray);
        assert!(selected.trim_end().ends_with("computed #urgent #review"));
        for (text, color) in [
            ("computed", Color::Rgb(1, 2, 3)),
            ("#urgent", Color::Rgb(255, 0, 0)),
            ("#review", Color::Rgb(0, 0, 255)),
        ] {
            let (before, _) = selected.split_once(text).expect("present in selected row");
            let first = Line::from(before).width() as u16;
            for x in first..first + text.len() as u16 {
                assert_eq!(buffer[(x, 1)].fg, color);
            }
        }
        Ok(())
    }

    #[test]
    fn inline_reference_previews_follow_the_property_cursor() -> std::io::Result<()> {
        let marker = r"@[list.md#list.1/item.1]";
        let value = format!("See {marker}");
        let mut page = Page::new(crate::tests::editing_document(&value)?)?;
        page.tree.navigate(Action::Right);
        page.tree.navigate(Action::ToggleProperties);
        let (row, property) = page
            .property_rows(1, PropertyList::Inline)
            .find(|(_, p)| p.name == "deadline")
            .expect("inline deadline");
        let theme = Theme::default();
        for focus in [None, Some((1, row - 1)), Some((1, row))] {
            let line = outline_line(&page, 1, Some((row, property, false)), 80, &theme, focus);
            if focus == Some((1, row)) {
                assert!(line.to_string().ends_with(&value));
            } else {
                assert!(line.to_string().ends_with("See item.1"));
                assert!(line.spans.iter().any(|span| span.content == "item.1"
                    && span.style.fg == Some(rgb(&property_style::REFERENCE_COLOR))));
            }
        }
        Ok(())
    }

    #[test]
    fn opening_inline_properties_preserves_the_outline_label() -> std::io::Result<()> {
        use crate::tests::editing_document;

        let mut document = editing_document("Friday")?;
        document.names.insert(1, "ab界界界".into());
        let mut page = Page::new(document)?;
        page.tree.navigate(Action::Right);
        let theme = Theme::default();
        let label = outline_line(&page, 1, None, 16, &theme, None).to_string();
        assert!(label.ends_with("ab界界界"));
        page.tree.navigate(Action::ToggleProperties);
        assert!(
            page.property_rows(1, PropertyList::Inline)
                .any(|(_, p)| p.name == "deadline")
        );
        assert_eq!(
            outline_line(&page, 1, None, 16, &theme, None).to_string(),
            label
        );
        page.tree.navigate(Action::ToggleProperties);
        assert_eq!(page.property_rows(1, PropertyList::Inline).count(), 0);
        assert_eq!(
            outline_line(&page, 1, None, 16, &theme, None).to_string(),
            label
        );
        Ok(())
    }

    #[test]
    fn explorer_guides_follow_siblings_outside_the_viewport() {
        let mut browser = Browser::new(crate::FileList {
            files: vec![
                ("src/render/description.rs".into(), None),
                ("src/render/source.rs".into(), None),
                ("src/tree.rs".into(), None),
                ("z.rs".into(), Some("scan error".into())),
            ],
            messages: vec![],
            update_notice: None,
        });
        browser.explorer.reveal("src/render/source.rs");
        let rows = snapshot(&browser, 48, 12).0.join("\n");
        for expected in [
            "  ▾ src/",
            "  ├─▾ render/",
            "  │ ├─description.rs",
            "> │ └─source.rs",
            "  └─tree.rs",
            "  ! z.rs",
        ] {
            assert!(rows.contains(expected), "{rows}");
        }
        let short = snapshot(&browser, 48, 5).0.join("\n");
        assert!(
            short.contains("> │ └─source.rs") && !short.contains("tree.rs"),
            "{short}"
        );
        browser.explorer.navigate(Action::Previous);
        browser.explorer.navigate(Action::Previous);
        browser.explorer.navigate(Action::Fold);
        let folded = snapshot(&browser, 48, 12).0.join("\n");
        assert!(
            folded.contains("> ├─▸ render/") && !folded.contains("source.rs"),
            "{folded}"
        );
    }

    #[test]
    fn explorer_colors_distinguish_the_open_file_and_the_cursor()
    -> Result<(), std::convert::Infallible> {
        use crate::tests::{editing_document, files};
        use ratatui::{Terminal, backend::TestBackend};
        let mut list = files(None);
        list.files.push(("other.md".into(), None));
        let mut browser = Browser::new(list);
        browser.enter(&|_| editing_document("old"));
        browser.focus = Focus::Explorer;
        let mut terminal = Terminal::new(TestBackend::new(50, 12))?;
        for cursor_row in [1, 2] {
            terminal.draw(|frame| {
                draw(frame, &browser);
            })?;
            let buffer = terminal.backend().buffer();
            let open = &buffer[(3, 1)];
            assert_eq!(open.symbol(), "n");
            assert_eq!(open.fg, Color::Cyan);
            assert!(!open.modifier.contains(Modifier::UNDERLINED));
            assert_eq!(buffer[(1, cursor_row)].symbol(), ">");
            if cursor_row == 2 {
                assert_eq!(buffer[(3, 2)].fg, Color::Yellow);
            }
            browser.explorer.navigate(Action::Next);
        }
        Ok(())
    }

    #[test]
    fn shortcuts_follow_focus_and_the_personal_keymap_inside_the_pane() {
        use crate::keymap::Keymap;
        use crate::tests::{editing_document, files};
        use ardent_core::config::BrowserPreferences;

        let mut browser = Browser::new(files(None));
        browser.enter(&|_| editing_document("old"));
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {next: n}, source: {left: x}}}",
        )
        .expect("test bindings");
        browser.keymap = Keymap::new(&prefs).expect("valid bindings");
        assert!(!snapshot(&browser, 110, 24).0.join("\n").contains(" move"));
        browser.key(crossterm::event::KeyCode::Char('?'), 4, false, &|_| {
            editing_document("old")
        });
        for width in [42, 110] {
            for (focus, expected) in [
                (Focus::Outline, "nk move · hl fold"),
                (Focus::Source, "xjkl move"),
            ] {
                browser.focus = focus;
                let rows = snapshot(&browser, width, 24).0;
                let hints: Vec<_> = rows.iter().filter(|row| row.contains(" move")).collect();
                assert_eq!(hints.len(), 1);
                assert!(hints[0].contains(&format!("│ {expected}")) && hints[0].ends_with('│'));
            }
            browser.focus = Focus::Explorer;
            assert!(
                !snapshot(&browser, width, 24)
                    .0
                    .iter()
                    .any(|row| row.contains(" move"))
            );
        }
        browser.focus = Focus::Source;
        let (tiny, paging) = snapshot(&browser, 20, 2);
        assert!(!tiny.iter().any(|row| row.contains(" move")));
        assert_eq!(paging.page_height, 1);
    }

    #[test]
    fn minimized_panes_use_one_labeled_horizontal_line() {
        use crate::tests::{editing_document, files};
        let mut browser = Browser::new(files(None));
        browser.enter(&|_| editing_document("old"));
        for (focus, minimized, label) in [
            (Focus::Outline, Focus::Source, "Source (minimized)"),
            (Focus::Source, Focus::Outline, "Outline (minimized)"),
        ] {
            browser.focus = focus;
            browser.minimized = Some(minimized);
            for width in [48, 80] {
                let (rows, _) = snapshot(&browser, width, 20);
                let left = if width < 60 { 0 } else { width / 3 };
                let pane_width = usize::from(width - left);
                let row = if minimized == Focus::Outline { 0 } else { 18 };
                let rule: String = rows[row].chars().skip(usize::from(left)).collect();
                assert_eq!(
                    rule,
                    format!("──{label}{}", "─".repeat(pane_width - label.len() - 2))
                );
                let adjacent = if row == 0 { &rows[1] } else { &rows[17] };
                assert_eq!(
                    adjacent.chars().nth(usize::from(left)),
                    Some(if row == 0 { '┌' } else { '└' })
                );
            }
        }
    }

    #[test]
    fn border_color_follows_focus_and_one_content_row_shows_the_active_pane()
    -> Result<(), std::convert::Infallible> {
        use crate::tests::{editing_document, files};
        use ratatui::{Terminal, backend::TestBackend};
        let mut browser = Browser::new(files(None));
        browser.enter(&|_| editing_document("old"));
        let mut terminal = Terminal::new(TestBackend::new(80, 20))?;
        for focus in [Focus::Explorer, Focus::Outline, Focus::Source] {
            browser.focus = focus;
            terminal.draw(|frame| {
                draw(frame, &browser);
            })?;
            let buffer = terminal.backend().buffer();
            let mut labels = Vec::new();
            for y in 0..20 {
                for x in 0..80 {
                    if buffer[(x, y)].symbol() == "┌" {
                        let title: String = (x + 1..x + 5)
                            .map(|column| buffer[(column, y)].symbol())
                            .collect();
                        assert!(
                            matches!(title.as_str(), "─Exp" | "─Out" | "─Sou"),
                            "{title}"
                        );
                        assert_eq!(buffer[(x + 1, y)].fg, buffer[(x, y)].fg);
                        assert_eq!(buffer[(x + 2, y)].fg, Color::Reset);
                        labels.push((x, y, buffer[(x, y)].fg));
                    }
                }
            }
            assert_eq!(labels.len(), 3);
            let active: Vec<_> = labels
                .iter()
                .filter(|(_, _, color)| *color == Color::Cyan)
                .collect();
            assert_eq!(active.len(), 1);
            let (x, y, _) = *active[0];
            match focus {
                Focus::Explorer => assert_eq!((x, y), (0, 0)),
                Focus::Outline => assert!(x > 0 && y == 0),
                Focus::Source => assert!(x > 0 && y > 0),
            }
        }
        browser.minimized = Some(Focus::Outline);
        let (rows, paging) = snapshot(&browser, 24, 2);
        assert_eq!(paging.page_height, 1);
        assert!(
            paging.first_row.is_some() && !rows[0].is_empty(),
            "{rows:?}"
        );
        Ok(())
    }

    #[test]
    fn a_one_row_editor_shows_the_value_and_caret() -> Result<(), std::convert::Infallible> {
        use crate::tests::{editing_document, files};
        use crossterm::event::KeyCode::{Char, Down, Tab};
        use ratatui::{
            Terminal,
            backend::{Backend, TestBackend},
        };
        let load = |_: &str| editing_document("first");
        let mut browser = Browser::new(files(None));
        browser.property_editor = crate::PropertyEditor::Vim;
        browser.enter(&load);
        for key in [Down, Tab, Down, Char('e'), Char('i'), Char('X')] {
            browser.key(key, 4, false, &load);
        }
        for width in [45, 80] {
            let mut terminal = Terminal::new(TestBackend::new(width, 1))?;
            terminal.draw(|frame| {
                draw(frame, &browser);
            })?;
            let pos = terminal.backend_mut().get_cursor_position()?;
            let buffer = terminal.backend().buffer();
            let row: String = (0..width).map(|x| buffer[(x, 0)].symbol()).collect();
            assert!(row.contains("Xfirst"), "{row}");
            assert_eq!(buffer[pos].symbol(), "f");
            assert!(!buffer[pos].modifier.contains(Modifier::REVERSED));
        }
        Ok(())
    }

    #[test]
    fn a_four_row_terminal_keeps_one_pageable_source_row_above_the_bar() {
        use crate::{Document, FileList};
        use ardent_core::outline::Outline;
        use crossterm::event::KeyCode;

        let list = FileList {
            files: vec![("a.md".into(), None)],
            messages: vec![],
            update_notice: None,
        };
        let mut browser = Browser::new(list);
        let load = |path: &str| {
            let bytes = b"first\nsecond".to_vec();
            Ok(Document {
                action_revision: String::new(),
                hidden_empty_nodes: Default::default(),
                names: Default::default(),
                tag_entries: Default::default(),
                local_members: Default::default(),
                tags: Default::default(),
                declarations: Default::default(),
                tag_definitions: Default::default(),
                view_declarations: Default::default(),
                expressions: Default::default(),
                declaration_errors: Vec::new(),
                invariant_failures: Default::default(),
                property_errors: Default::default(),
                tag_results: Default::default(),
                local_values: Default::default(),
                empty_strings: Default::default(),
                property_definitions: Default::default(),
                value_types: Default::default(),
                reference_choices: Default::default(),
                tag_choices: None,
                property_catalog: None,
                property_uses: Default::default(),
                source_unsets: Default::default(),
                orphaned_references: Default::default(),
                diagnostics: Vec::new(),
                edits: Default::default(),
                properties: Default::default(),
                highlights: Default::default(),
                outline: Outline::build("test", path, &bytes, &[]),
                bytes,
            })
        };
        browser.enter(&load);
        let (rows, paging) = snapshot(&browser, 24, 4);
        assert!(
            rows[1].contains("> ") && rows[1].contains("a.md"),
            "{rows:?}"
        );
        assert_eq!(rows[2], "first");
        assert_eq!(rows[3], "");
        assert_eq!(paging.page_height, 1);
        assert!(paging.more);
        browser.key(KeyCode::PageDown, paging.page_height, paging.more, &load);
        assert_eq!(snapshot(&browser, 24, 4).0[2], "second");
    }

    #[test]
    fn a_two_cell_emoji_at_the_right_edge_keeps_the_following_text() {
        use crate::{Document, FileList};
        use ardent_core::outline::Outline;

        let mut browser = Browser::new(FileList {
            files: vec![("a.md".into(), None)],
            messages: vec![],
            update_notice: None,
        });
        let first_row = format!("│ ├─{}❤️", "x".repeat(32));
        let text = format!("{first_row}Z");
        browser.enter(&|path| {
            Ok(Document {
                action_revision: String::new(),
                hidden_empty_nodes: Default::default(),
                names: Default::default(),
                tag_entries: Default::default(),
                local_members: Default::default(),
                tags: Default::default(),
                declarations: Default::default(),
                tag_definitions: Default::default(),
                view_declarations: Default::default(),
                expressions: Default::default(),
                declaration_errors: Vec::new(),
                invariant_failures: Default::default(),
                property_errors: Default::default(),
                tag_results: Default::default(),
                local_values: Default::default(),
                empty_strings: Default::default(),
                property_definitions: Default::default(),
                value_types: Default::default(),
                reference_choices: Default::default(),
                tag_choices: None,
                property_catalog: None,
                property_uses: Default::default(),
                source_unsets: Default::default(),
                orphaned_references: Default::default(),
                diagnostics: Vec::new(),
                edits: Default::default(),
                properties: Default::default(),
                highlights: Default::default(),
                outline: Outline::build("test", path, text.as_bytes(), &[]),
                bytes: text.as_bytes().to_vec(),
            })
        });
        let rows = snapshot(&browser, 40, 14).0;
        assert!(
            rows.windows(2)
                .any(|pair| pair[0].contains(&first_row) && pair[1].trim_matches('│').trim() == "Z"),
            "{rows:?}"
        );
    }

    #[test]
    fn wrapped_child_styles_follow_original_bytes_across_pages()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::outline::{Outline, ScannedNode};
        use ratatui::{Terminal, backend::TestBackend};

        let mut bytes = b"skip\nA\xff\t".to_vec();
        let start = bytes.len();
        bytes.extend_from_slice("界e\u{301}xy\r\nz".as_bytes());
        let child = ScannedNode {
            kind: "heading".into(),
            declared_name: false,
            label: "H".into(),
            range: 5..bytes.len(),
            label_ranges: vec![],
            children: vec![],
        };
        let mut open = Page::new(crate::Document {
            action_revision: String::new(),
            outline: Outline::build("test", "a", &bytes, &[child]),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            view_declarations: Default::default(),
            expressions: Default::default(),
            declaration_errors: Vec::new(),
            invariant_failures: Default::default(),
            property_errors: Default::default(),
            tag_results: Default::default(),
            local_values: Default::default(),
            empty_strings: Default::default(),
            property_definitions: Default::default(),
            value_types: Default::default(),
            reference_choices: Default::default(),
            tag_choices: None,
            property_catalog: None,
            property_uses: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            properties: Default::default(),
            highlights: [Highlight {
                range: start..start + "界e\u{301}x".len(),
                category: Category::Code,
            }]
            .into(),
            bytes,
        })?;
        open.tree.navigate(Action::Right);
        let mut terminal = Terminal::new(TestBackend::new(7, 4))?;
        terminal.draw(|frame| {
            let area = frame.area();
            outline_rows(
                frame,
                Rect::new(0, 0, area.width, 2),
                &open,
                &Theme::default(),
                None,
                7,
                None,
            );
            source::draw(
                frame,
                Rect::new(0, 3, area.width, 1),
                &open,
                &Theme::default(),
                false,
            );
        })?;
        let cells = terminal.backend().buffer();
        assert_eq!(cells[(0, 1)].symbol(), ">");
        assert_eq!(cells[(4, 0)].fg, Color::Blue);
        assert_eq!(cells[(6, 1)].fg, Color::Cyan);
        assert!(cells[(6, 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(cells[(1, 3)].symbol(), "�");
        for (x, symbol, color) in [
            (0, "A", Color::Reset),
            (2, " ", Color::Reset),
            (3, "界", Color::Green),
            (5, "e\u{301}", Color::Green),
            (6, "x", Color::Green),
        ] {
            assert_eq!((cells[(x, 3)].symbol(), cells[(x, 3)].fg), (symbol, color));
        }
        // Narrow the pane so that the last colored character moves onto the next page.
        terminal.backend_mut().resize(6, 4);
        open.scroll = 1;
        terminal.draw(|frame| {
            let area = frame.area();
            outline_rows(
                frame,
                Rect::new(0, 0, area.width, 2),
                &open,
                &Theme::default(),
                None,
                7,
                None,
            );
            source::draw(
                frame,
                Rect::new(0, 3, area.width, 1),
                &open,
                &Theme::default(),
                false,
            );
        })?;
        let cells = terminal.backend().buffer();
        assert_eq!(
            (cells[(0, 3)].symbol(), cells[(0, 3)].fg),
            ("x", Color::Green)
        );
        assert_eq!(
            (cells[(1, 3)].symbol(), cells[(1, 3)].fg),
            ("y", Color::Reset)
        );
        open.scroll = 2;
        terminal.draw(|frame| {
            let area = frame.area();
            outline_rows(
                frame,
                Rect::new(0, 0, area.width, 2),
                &open,
                &Theme::default(),
                None,
                7,
                None,
            );
            source::draw(
                frame,
                Rect::new(0, 3, area.width, 1),
                &open,
                &Theme::default(),
                false,
            );
        })?;
        assert_eq!(terminal.backend().buffer()[(0, 3)].symbol(), "z");
        Ok(())
    }

    #[test]
    fn a_long_name_keeps_its_scan_error_visible_in_the_sidebar() {
        use crate::FileList;

        let browser = Browser::new(FileList {
            files: vec![("long_module_name.rs".into(), Some("syntax error".into()))],
            messages: vec![],
            update_notice: None,
        });
        let rows = snapshot(&browser, 60, 14).0;
        let sidebar = rows[1].split('│').nth(1).expect("sidebar");
        assert!(
            sidebar.contains('!') && sidebar.contains("long_module"),
            "{sidebar:?}"
        );
    }

    #[test]
    fn combining_accent_stays_on_a_substituted_tab_across_a_style_boundary() {
        let row = styled_rows("\t\u{301}x", 4, |offset| {
            if offset == 0 {
                Style::default().fg(Color::Cyan)
            } else {
                Style::default()
            }
        })
        .next()
        .expect("one row");
        assert_eq!(row.spans[0].content, " \u{301}");
        assert_eq!(row.spans[1].content, "x");
    }

    #[test]
    fn crlf_lines_wrap_without_showing_carriage_returns() {
        assert_eq!(
            wrapped("1234\r\n\r\nx\ry\nend\r", 4).collect::<Vec<_>>(),
            ["1234", "", "x�y", "end�"]
        );
    }

    #[test]
    fn wraps_long_source_and_neutralizes_terminal_controls() {
        assert_eq!(
            wrapped("界ab\n\nx\x1b[2J", 3).collect::<Vec<_>>(),
            ["界a", "b", "", "x�[", "2J"]
        );
        assert_eq!(printable("a\nb\x1bc"), "a�b�c");
        assert_eq!(wrapped("A👩‍💻B", 2).collect::<Vec<_>>(), ["A", "👩‍💻", "B"]);
        assert_eq!(wrapped("界a", 1).collect::<Vec<_>>(), ["�", "a"]);
    }
}
