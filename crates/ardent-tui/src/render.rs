//! Draw the directory explorer, the open outline and its source on a Ratatui frame.

mod description;
pub(crate) use description::{description_page, description_preview};
mod formula;
mod pane_hints;
mod properties;
mod property_style;
mod status;
pub(super) use properties::PropertyValue;
use property_style::PropertyStyle;
pub(super) mod source;
use source::styled_rows;

use ardent_core::properties::Property;
use ardent_core::theme::{Rgb, Theme};
use ratatui::Frame;
use ratatui::buffer::CellWidth;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph};
use unicode_segmentation::UnicodeSegmentation;

use crate::editor::{Draft, PropertyList};
use crate::keymap::{Action, Context};
use crate::{Browser, Focus, Page, Screen};

/// The number of wrapped rows the focused pane can page through on this frame.
#[derive(Default)]
pub(super) struct Paging {
    pub page_height: usize,
    pub width: usize,
    pub first_row: Option<usize>,
    pub more: bool,
}

pub(super) fn draw(frame: &mut Frame<'_>, browser: &Browser) -> Paging {
    if let Some(dialog) = browser.dialog.as_ref().filter(|dialog| !dialog.minimized) {
        let area = frame.area();
        draw_panes(frame, area, browser);
        return dialog.draw(frame, area, browser);
    }
    let (area, status_paging) = status::draw(frame, browser);
    let mut paging = draw_panes(frame, area, browser);
    if let Some(Screen::Outline(open)) = browser.screen()
        && let Some(cursor) = browser.property_cursor()
        && (cursor.list == PropertyList::Modal || !cursor.inspections.is_empty())
    {
        paging = properties::draw(frame, area, open, cursor, browser);
    }
    if let Some(cursor) = browser.property_cursor()
        && let Some(draft) = &cursor.draft
        && draft.value_choices().is_none()
    {
        if let Some(name) = draft.multiline_name() {
            paging = formula::draw(frame, area, draft, name, cursor, browser.show_key_hints);
        }
        if draft.vim_insert() {
            // Both editors mark the visible caret cell after scrolling and wrapping.
            let buffer = frame.buffer_mut();
            if let Some(pos) = area
                .positions()
                .find(|&pos| buffer[pos].modifier.contains(Modifier::REVERSED))
            {
                buffer[pos].modifier.remove(Modifier::REVERSED);
                frame.set_cursor_position(pos);
            }
        }
    }
    status_paging.unwrap_or(paging)
}

fn draw_panes(frame: &mut Frame<'_>, area: Rect, browser: &Browser) -> Paging {
    let diagnostic = browser
        .list
        .update_notice
        .as_deref()
        .filter(|notice| notice.len() > usize::from(area.width) || area.height < 7);
    if area.width < 60 {
        return match browser.focus {
            Focus::Explorer => explorer(frame, area, browser, diagnostic),
            Focus::Outline | Focus::Source => document(frame, area, browser),
        };
    }
    let sidebar_width = (area.width / 3).min(36);
    let [sidebar, reader] =
        Layout::horizontal([Constraint::Length(sidebar_width), Constraint::Min(1)]).areas(area);
    let messages = explorer(frame, sidebar, browser, diagnostic);
    let reading = document(frame, reader, browser);
    match browser.focus {
        Focus::Explorer => messages,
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

fn explorer(frame: &mut Frame<'_>, area: Rect, browser: &Browser, notice: Option<&str>) -> Paging {
    let area = pane(frame, area, "Explorer", browser.focus == Focus::Explorer);
    let entries = browser.explorer.rows();
    let list_height = entries.len().max(1).min(usize::from(area.height));
    let list_height = if browser.messages().next().is_none() && notice.is_none() {
        list_height
    } else {
        // Keep at least one row for messages, even when the explorer fills the pane.
        list_height.min(usize::from(area.height.saturating_sub(1)))
    };
    let [files, messages] =
        Layout::vertical([Constraint::Length(list_height as u16), Constraint::Min(0)]).areas(area);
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
                let indent = " ".repeat(
                    entry
                        .depth
                        .saturating_mul(2)
                        .min(usize::from(files.width) / 2),
                );
                let name = printable(name);
                let label = if entry.directory {
                    let marker = if browser.explorer.is_expanded(&entry.path) {
                        '▾'
                    } else {
                        '▸'
                    };
                    format!("{indent}{marker} {name}/")
                } else {
                    let failed = browser
                        .list
                        .file(&entry.path)
                        .is_some_and(|(_, error)| error.is_some());
                    let marker = if failed { "! " } else { "" };
                    format!("{indent}{marker}{name}")
                };
                if browser.open_path() == Some(&entry.path) {
                    Line::styled(label, Color::Cyan)
                } else if index == selected {
                    Line::styled(label, Color::Yellow)
                } else {
                    Line::from(label)
                }
            });
        selected_list(frame, files, items, selected.saturating_sub(start));
    }
    let diagnostics = notice
        .into_iter()
        .chain(browser.messages())
        .flat_map(|msg| wrapped(msg, messages.width.into()));
    page(
        frame,
        messages,
        diagnostics.skip(browser.diagnostic_scroll).map(Line::from),
    )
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
    let title = browser.open_path().map_or_else(
        || "Outline".to_owned(),
        |path| format!("Outline  {}", printable(path)),
    );
    let Some(Screen::Outline(open)) = browser.screen() else {
        let body = pane(frame, area, title.as_str(), browser.focus == Focus::Outline);
        if let Some(Screen::Unavailable {
            message, scroll, ..
        }) = browser.screen()
        {
            let body = if browser.focus == Focus::Outline {
                pane_hints::draw(frame, body, browser)
            } else {
                body
            };
            return page(
                frame,
                body,
                wrapped(message, body.width.into())
                    .skip(*scroll)
                    .map(Line::from),
            );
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
    let choices = browser
        .property_cursor()
        .filter(|cursor| cursor.list != PropertyList::Modal && cursor.inspections.is_empty())
        .and_then(|cursor| cursor.draft.as_ref()?.value_choices());
    if area.height == 1 {
        if browser.focus == Focus::Source {
            return source_content(frame, area, open, browser);
        }
        outline_rows(frame, area, open, &browser.theme.colors, choices);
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
        outline_rows(frame, body, open, &browser.theme.colors, choices);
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

fn modal_errors(
    frame: &mut Frame<'_>,
    body: Rect,
    error: Option<&str>,
    scroll: usize,
) -> (Rect, Paging) {
    let Some(error) = error else {
        return (body, Paging::default());
    };
    let height = wrapped(error, body.width.into())
        .take(usize::from((body.height / 2).max(1)))
        .count();
    let [editor, errors] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(height as u16)]).areas(body);
    let paging = page(
        frame,
        errors,
        wrapped(error, errors.width.into())
            .skip(scroll)
            .map(|line| Line::styled(line, Color::Red)),
    );
    (editor, paging)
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

fn outline_rows(
    frame: &mut Frame<'_>,
    nodes: Rect,
    open: &Page,
    theme: &Theme,
    property_choices: Option<(&[String], usize)>,
) {
    let rows = || {
        open.tree.visible().flat_map(|index| {
            std::iter::once((index, None)).chain(
                open.property_rows(index, PropertyList::Inline)
                    .map(move |property| (index, Some(property))),
            )
        })
    };
    let selected = open.tree.selected;
    let node_position = rows().take_while(|(index, _)| *index != selected).count();
    let height = usize::from(nodes.height);
    let choices = open.create.as_ref().and_then(|draft| draft.type_choices());
    if let Some(draft) = &open.create
        && choices.is_none()
    {
        let insertion = node_position + 1;
        let position = insertion + draft.focused_row();
        let start = position.saturating_sub(height.saturating_sub(1));
        let indent = (2 * (open.tree.row_prefix(selected).0 + 1)).min(usize::from(nodes.width) / 2);
        let line = |(index, property)| outline_line(open, index, property, nodes.width, theme);
        let before = rows().take(insertion).skip(start).map(line);
        let draft_lines = draft.lines(indent, usize::from(nodes.width).saturating_sub(2));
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
            value_menu(frame, nodes, position - start, indent + 2, choices);
        }
        return;
    }
    let properties = open.property_rows(selected, PropertyList::Inline).count();
    let show_child = open.tree.has_visible_child(selected);
    let block_height = 1 + properties + usize::from(show_child);
    let (position, start) = match &open.cursor {
        Some(cursor)
            if choices.is_none() && cursor.list == PropertyList::Inline && properties > 0 =>
        {
            let position = node_position + 1 + cursor.row;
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
    let visible = rows()
        .skip(start)
        .take(height)
        .map(|(index, property)| outline_line(open, index, property, nodes.width, theme));
    selected_list(frame, nodes, visible, position - start);
    let indent = 2 * (open.tree.row_prefix(selected).0 + 1);
    if let Some((types, chosen)) = choices {
        choice_menu(
            frame,
            nodes,
            position - start,
            indent,
            "Child type",
            types.iter().map(|kind| printable(&kind.child_type)),
            Some(chosen),
        );
    } else if let Some(values) = property_choices {
        value_menu(frame, nodes, position - start, indent, values);
    }
}

fn value_menu(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    indent: usize,
    (values, chosen): (&[String], usize),
) {
    let labels = values
        .iter()
        .map(|value| match value.as_str() {
            "" => "(empty)".to_owned(),
            text if text == "(empty)"
                || text.trim() != text
                || !text.escape_debug().eq(text.chars()) =>
            {
                format!("{text:?}")
            }
            text => text.to_owned(),
        })
        .chain(values.is_empty().then(|| "No allowed values".to_owned()));
    choice_menu(
        frame,
        pane,
        row,
        indent,
        "Allowed values",
        labels,
        (!values.is_empty()).then_some(chosen),
    );
}

fn choice_menu(
    frame: &mut Frame<'_>,
    pane: Rect,
    row: usize,
    indent: usize,
    title: &str,
    labels: impl Iterator<Item = String>,
    chosen: Option<usize>,
) {
    if pane.is_empty() {
        return;
    }
    let labels: Vec<_> = labels.map(Line::from).collect();
    let width = labels
        .iter()
        .map(Line::width)
        .max()
        .unwrap_or(0)
        .saturating_add(5)
        .max(title.len() + 3)
        .min(usize::from(pane.width)) as u16;
    let x = pane.x
        + indent
            .saturating_add(2)
            .min(usize::from(pane.width - width)) as u16;
    let anchor = row.min(usize::from(pane.height - 1)) as u16;
    let below = pane.height - anchor - 1;
    let wanted = labels.len().min(8) as u16 + 2;
    let open_below = below >= wanted || below >= anchor;
    let space = if open_below { below } else { anchor };
    let height = wanted.min(space.max(1));
    let y = if open_below {
        pane.y + (anchor + 1).min(pane.height - 1)
    } else {
        pane.y + anchor - height
    };
    let area = Rect::new(x, y, width, height);
    frame.render_widget(Clear, area);
    let mut content = if height > 2 && usize::from(width) >= title.len() + 2 {
        pane_with_border(frame, area, title.into(), Style::default())
    } else {
        area
    };
    content.width -= u16::from(content.width > 3);
    let list = List::new(labels)
        .highlight_symbol(if content.width > 2 { "> " } else { "" })
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    frame.render_stateful_widget(
        list,
        content,
        &mut ListState::default().with_selected(chosen),
    );
}

fn outline_line(
    open: &Page,
    index: usize,
    property: Option<(usize, &Property)>,
    width: u16,
    theme: &Theme,
) -> Line<'static> {
    let (depth, marker) = open.tree.row_prefix(index);
    let width = usize::from(width);
    // The list reserves two cells for selection. Keep room for the property bullet.
    let max_indent = width.saturating_sub(3);
    let node_indent = depth
        .saturating_mul(2)
        .min(width / 2)
        .min(max_indent.saturating_sub(1));
    if let Some((row, property)) = property {
        let prefix = format!(
            "{}{PROPERTY_MARKER} ",
            " ".repeat((node_indent + 2).min(max_indent))
        );
        let cursor = open
            .cursor
            .as_ref()
            .filter(|c| c.list == PropertyList::Inline);
        let draft = cursor.and_then(|cursor| {
            let draft = cursor.draft.as_ref()?;
            (index == open.tree.selected
                && open
                    .property_rows(index, PropertyList::Inline)
                    .nth(cursor.row)?
                    .0
                    == row)
                .then_some(draft)
        });
        let read_only = !open.document.edits.contains_key(&(index, row));
        let declaration = open.document.declarations.get(&(index, row));
        let property = &property_style::display_property(property, declaration.map(String::as_str));
        let name_tag = declaration.and_then(|key| {
            open.document
                .tag_definitions
                .property_owner_color(key, &property.name)
        });
        let style = PropertyStyle::new(read_only, &prefix, property, name_tag, vec![]);
        if declaration.is_some_and(|id| id == "root.description") && draft.is_none() {
            return style.description_preview(
                &format!("{prefix}{}", printable(&property.name)),
                &property.value,
                width.saturating_sub(2),
            );
        }
        return property_line(&prefix, property, &style, draft, width);
    }
    let node = &open.document.outline.nodes[index];
    let label = open.document.names.get(&index).unwrap_or(&node.label);
    let indent = " ".repeat(node_indent);
    if index == open.tree.selected
        && let Some(cursor) = &open.cursor
        && cursor.list == PropertyList::Node
        && let Some(draft) = cursor
            .draft
            .as_ref()
            .filter(|draft| draft.multiline_name().is_none() && draft.value_choices().is_none())
    {
        return editable_line(
            format!("{indent}{marker} "),
            &draft.text,
            draft.caret,
            width.saturating_sub(2),
            |text, _| Line::raw(text),
        );
    }
    let mut line = Line::from(vec![
        Span::raw(format!("{indent}{marker}")),
        Span::styled(
            format!(" {}", printable(label)),
            theme
                .outline
                .get(&node.kind)
                .map_or_else(|| kind_color(&node.kind), rgb),
        ),
    ]);
    if let Some(tags) = open.document.tags.get(&index) {
        line.spans.extend(
            tags.iter()
                .map(|(name, color)| Span::styled(format!(" #{}", printable(name)), rgb(color))),
        );
    }
    line
}

fn property_line(
    row_prefix: &str,
    property: &Property,
    style: &PropertyStyle,
    draft: Option<&Draft>,
    width: usize,
) -> Line<'static> {
    if let Some(draft) = draft.filter(|draft| draft.multiline_name().is_none()) {
        let label = if property.name.is_empty() {
            row_prefix.to_owned()
        } else {
            format!("{row_prefix}{}: ", printable(&property.name))
        };
        if draft.value_choices().is_some() {
            return style.line(label + &printable(&draft.text), 0);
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
    style.line(text, 0)
}

fn property_text(row_prefix: &str, name: &str, value: &str) -> String {
    if name.is_empty() {
        format!("{row_prefix}{}", printable(value))
    } else {
        format!("{row_prefix}{}: {}", printable(name), printable(value))
    }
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

pub(super) fn selected_list(
    frame: &mut Frame<'_>,
    area: Rect,
    items: impl Iterator<Item = impl Into<ListItem<'static>>>,
    selected: usize,
) {
    let list = List::new(items)
        .highlight_symbol("> ")
        .highlight_style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_stateful_widget(
        list,
        area,
        &mut ListState::default().with_selected(Some(selected)),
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
            node_edits: Default::default(),
            action_revision: String::new(),
            outline: Outline::build("test", "a", b"a", &children),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            property_definitions: Default::default(),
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
        for (width, extra_indent) in [(40, 2), (7, 1)] {
            let branch = outline_line(&page, 10, None, width, &theme).to_string();
            let row = outline_line(&page, 10, Some((0, &property)), width, &theme).to_string();
            let marker = branch.find('+').expect("collapsed branch");
            let bullet = row.find('⚬').expect("property marker");
            assert_eq!(bullet, marker + extra_indent);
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
        document.tags.insert(
            1,
            vec![
                ("urgent".into(), Rgb(255, 0, 0)),
                ("review".into(), Rgb(0, 0, 255)),
            ],
        );
        let mut page = Page::new(document)?;
        page.tree.navigate(Action::Right);
        let mut theme = Theme::default();
        theme.outline.insert("paragraph".into(), Rgb(1, 2, 3));
        let mut terminal = Terminal::new(TestBackend::new(40, 2))?;
        terminal.draw(|frame| outline_rows(frame, frame.area(), &page, &theme, None))?;
        let buffer = terminal.backend().buffer();
        let line = |y| (0..40).map(|x| buffer[(x, y)].symbol()).collect::<String>();
        assert!(!line(0).contains('#'));
        let selected = line(1);
        assert!(selected.starts_with('>'));
        assert!(selected.trim_end().ends_with("computed #urgent #review"));
        for (text, color) in [
            ("computed", Color::Rgb(1, 2, 3)),
            ("#urgent", Color::Rgb(255, 0, 0)),
            ("#review", Color::Rgb(0, 0, 255)),
        ] {
            let first = selected.find(text).expect("present in selected row") as u16;
            for x in first..first + text.len() as u16 {
                assert_eq!(buffer[(x, 1)].fg, color);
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
        let label = outline_line(&page, 1, None, 16, &theme).to_string();
        assert!(label.ends_with("ab界界界"));
        page.tree.navigate(Action::ToggleProperties);
        assert!(
            page.property_rows(1, PropertyList::Inline)
                .any(|(_, p)| p.name == "deadline")
        );
        assert_eq!(outline_line(&page, 1, None, 16, &theme).to_string(), label);
        page.tree.navigate(Action::ToggleProperties);
        assert_eq!(page.property_rows(1, PropertyList::Inline).count(), 0);
        assert_eq!(outline_line(&page, 1, None, 16, &theme).to_string(), label);
        Ok(())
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
                node_edits: Default::default(),
                action_revision: String::new(),
                hidden_empty_nodes: Default::default(),
                names: Default::default(),
                tags: Default::default(),
                declarations: Default::default(),
                tag_definitions: Default::default(),
                property_definitions: Default::default(),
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
        let first_row = format!("{}❤️", "x".repeat(36));
        let text = format!("{first_row}Z");
        browser.enter(&|path| {
            Ok(Document {
                node_edits: Default::default(),
                action_revision: String::new(),
                hidden_empty_nodes: Default::default(),
                names: Default::default(),
                tags: Default::default(),
                declarations: Default::default(),
                tag_definitions: Default::default(),
                property_definitions: Default::default(),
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
            node_edits: Default::default(),
            action_revision: String::new(),
            outline: Outline::build("test", "a", &bytes, &[child]),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            tag_definitions: Default::default(),
            property_definitions: Default::default(),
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
