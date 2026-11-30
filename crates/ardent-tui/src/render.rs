//! Draw the directory explorer, the open outline and its source on a Ratatui frame.

pub(super) mod source;
use source::styled_rows;

use ardent_core::properties::Property;
use ardent_core::theme::{Rgb, Theme};
use ratatui::Frame;
use ratatui::buffer::CellWidth;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListState, Paragraph};
use unicode_segmentation::UnicodeSegmentation;

use crate::keymap::{Action, Context};
use crate::{Browser, Focus, Page, Screen};

/// The number of wrapped rows the focused pane can page through on this frame.
#[derive(Default)]
pub(super) struct Paging {
    pub page_height: usize,
    pub width: usize,
    pub source_top: Option<usize>,
    pub more: bool,
}

pub(super) fn draw(frame: &mut Frame<'_>, browser: &Browser) -> Paging {
    let area = frame.area();
    let (status, diagnostic) = match browser.list.update_notice.as_deref() {
        Some(text) if text.len() <= usize::from(area.width) && area.height >= 8 => {
            (Some(text), None)
        }
        notice => (None, notice),
    };
    let hints = key_hints(browser, diagnostic.is_some());
    let mut footer = footer(&hints, area.width.into(), area.height.into());
    if let Some(text) = status {
        footer.insert(0, text.to_owned());
    }
    let [content, help] =
        Layout::vertical([Constraint::Min(0), Constraint::Length(footer.len() as u16)]).areas(area);
    frame.render_widget(Paragraph::new(footer.join("\n")), help);

    if area.width < 60 {
        return match browser.focus {
            Focus::Explorer => explorer(frame, content, browser, diagnostic),
            Focus::Outline | Focus::Source => document(frame, content, browser),
        };
    }
    let sidebar_width = (area.width / 3).min(36);
    let [sidebar, reader] =
        Layout::horizontal([Constraint::Length(sidebar_width), Constraint::Min(1)]).areas(content);
    let messages = explorer(frame, sidebar, browser, diagnostic);
    let reading = document(frame, reader, browser);
    match browser.focus {
        Focus::Explorer => messages,
        Focus::Outline | Focus::Source => reading,
    }
}

#[derive(Debug)]
pub(super) enum Hint {
    Shortcut(String, &'static str),
    Status(&'static str),
}

impl std::fmt::Display for Hint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Shortcut(keys, label) => write!(f, "{keys} {label}"),
            Self::Status(text) => f.write_str(text),
        }
    }
}

pub(super) fn key_hints(browser: &Browser, has_notice: bool) -> Vec<Hint> {
    use Action::*;
    let context = browser.context();
    let source_error = matches!(browser.screen(), Some(Screen::Outline(page))
        if page.cursor.as_ref().is_some_and(|cursor| cursor.error.is_some()));
    let mut keys = Vec::new();
    let mut hint = |action, label| {
        let binding = browser.keymap.keys(context, action);
        if !binding.is_empty() {
            keys.push(Hint::Shortcut(binding, label));
        }
    };
    match context {
        Context::Explorer => {
            hint(Open, "open");
            hint(Previous, "up");
            hint(Next, "down");
            hint(Left, "collapse/parent");
            hint(Right, "expand/child");
            hint(Fold, "fold");
            hint(Unfold, "unfold");
            hint(ToggleBranch, "toggle fold");
            hint(CollapseAll, "fold all");
            if browser.opened.is_some() {
                hint(FocusLastRight, "document");
            }
            if has_notice || browser.messages().next().is_some() {
                hint(PageUp, "earlier messages");
                hint(PageDown, "messages");
            }
        }
        Context::Outline if matches!(browser.screen(), Some(Screen::Outline(_))) => {
            hint(Next, "down");
            hint(NextSibling, "next sibling");
            hint(PreviousSibling, "previous sibling");
            hint(Parent, "parent");
            hint(Previous, "up");
            hint(Left, "collapse/parent");
            hint(Right, "expand/child");
            if browser.minimized != Some(Focus::Source) {
                hint(PageUp, "page up");
                hint(PageDown, "page down");
            }
            hint(FirstChild, "child");
            hint(Fold, "fold");
            hint(Unfold, "unfold");
            hint(ToggleBranch, "toggle fold");
            hint(CollapseAll, "fold all");
            hint(ToggleProperties, "properties");
            hint(Edit, "edit");
            hint(FocusSource, "source");
            hint(MinimizeNeighbor, "resize");
        }
        Context::Outline => {
            hint(PageUp, "page up");
            hint(PageDown, "error");
        }
        Context::Source => {
            if !source_error {
                hint(Next, "row down");
                hint(Previous, "row up");
                hint(Left, "left");
                hint(Right, "right");
                hint(HalfPageUp, "half page up");
                hint(HalfPageDown, "half page down");
            }
            hint(PageUp, "page up");
            hint(PageDown, "page down");
            hint(FocusOutline, "outline");
            hint(MinimizeNeighbor, "resize");
        }
        Context::Properties => {
            hint(Next, "next row");
            hint(Previous, "previous row");
            hint(MinimizeNeighbor, "resize");
            if let Some(Screen::Outline(page)) = browser.screen()
                && page
                    .cursor
                    .as_ref()
                    .is_some_and(|cursor| page.row_target(cursor.row).is_some())
            {
                hint(Edit, "edit value");
            }
            hint(FocusSource, "source");
        }
        Context::Editor => hint(FocusSource, "source"),
    }
    if matches!(context, Context::Editor | Context::Properties) && source_error {
        hint(PageUp, "page up");
        hint(PageDown, "error");
    } else if context == Context::Properties && browser.minimized != Some(Focus::Source) {
        hint(PageUp, "page up");
        hint(PageDown, "page down");
    }
    if browser.opened.is_some() {
        if browser.focus != Focus::Explorer {
            hint(FocusExplorer, "explorer");
        }
        hint(SwitchFocus, "panes");
    }
    if let Some(cursor) = browser.property_cursor() {
        if let Some(draft) = &cursor.draft {
            let status = if draft.saving() {
                "Saving…"
            } else {
                match draft.mode_label() {
                    Some("INSERT") => "INSERT   Esc normal",
                    Some(_) => "NORMAL   i insert   Esc cancel",
                    None => "Esc cancel",
                }
            };
            keys.insert(0, Hint::Status(status));
            keys.push(Hint::Shortcut("Enter".into(), "save"));
            keys.push(Hint::Shortcut("Ctrl-C".into(), "quit"));
            return keys;
        }
        keys.push(Hint::Shortcut("Esc".into(), "outline"));
    } else if browser.opened.is_some() {
        keys.push(Hint::Shortcut("Esc".into(), "close"));
    }
    keys.push(Hint::Shortcut("q".into(), "quit"));
    keys
}

fn pane(frame: &mut Frame<'_>, area: Rect, title: &str, focused: bool) -> Rect {
    if area.height == 0 {
        return area;
    }
    let style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default()
    };
    let label = if focused {
        format!("> {title}")
    } else {
        title.to_owned()
    };
    if area.height < 3 || area.width < 3 {
        if area.height == 1 {
            return area;
        }
        let [header, body] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        frame.render_widget(Line::styled(label, style), header);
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
        frame.render_widget("No tracked source files", files);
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
    frame.render_widget(Block::bordered().title(label), area);
}

fn document(frame: &mut Frame<'_>, area: Rect, browser: &Browser) -> Paging {
    let title = browser.open_path().map_or_else(
        || "Outline".to_owned(),
        |path| format!("Outline  {}", printable(path)),
    );
    let Some(Screen::Outline(open)) = browser.screen() else {
        let body = pane(frame, area, &title, browser.focus == Focus::Outline);
        if let Some(Screen::Unavailable {
            message, scroll, ..
        }) = browser.screen()
        {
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
    if area.height == 1 {
        if browser.focus == Focus::Source {
            return source_content(frame, area, open, browser);
        }
        outline_rows(frame, area, open, &browser.theme.colors);
        return Paging::default();
    }
    // A rejected draft shows its reason in Source even if the reader had minimized it.
    let minimized = browser.minimized.filter(|pane| {
        *pane != Focus::Source
            || !open
                .cursor
                .as_ref()
                .is_some_and(|cursor| cursor.error.is_some())
    });
    let frame_height = 2.min(area.height.saturating_sub(1));
    let sizes = match minimized {
        Some(Focus::Outline) => [Constraint::Length(frame_height), Constraint::Min(0)],
        Some(Focus::Source) => [Constraint::Min(0), Constraint::Length(frame_height)],
        _ => [
            Constraint::Length(area.height.div_ceil(2)),
            Constraint::Min(0),
        ],
    };
    let [nodes, source_area] = Layout::vertical(sizes).areas(area);
    if minimized == Some(Focus::Outline) {
        minimized_pane(frame, nodes, "Outline (minimized)");
    } else {
        let nodes = pane(frame, nodes, &title, browser.focus == Focus::Outline);
        outline_rows(frame, nodes, open, &browser.theme.colors);
    }
    if minimized == Some(Focus::Source) {
        minimized_pane(frame, source_area, "Source (minimized)");
        return Paging::default();
    }
    let body = pane(frame, source_area, "Source", browser.focus == Focus::Source);
    source_content(frame, body, open, browser)
}

fn source_content(frame: &mut Frame<'_>, body: Rect, open: &Page, browser: &Browser) -> Paging {
    if let Some(cursor) = &open.cursor
        && let Some(error) = &cursor.error
    {
        return page(
            frame,
            body,
            wrapped(error, body.width.into())
                .skip(cursor.error_scroll)
                .map(Line::from),
        );
    }
    source::draw(
        frame,
        body,
        open,
        &browser.theme.colors,
        browser.focus == Focus::Source,
    )
}

fn outline_rows(frame: &mut Frame<'_>, nodes: Rect, open: &Page, theme: &Theme) {
    let rows = || {
        open.tree.visible().flat_map(|index| {
            std::iter::once((index, None)).chain(
                open.visible_properties(index)
                    .map(move |property| (index, Some(property))),
            )
        })
    };
    let selected = open.tree.selected;
    let node_position = rows().take_while(|(index, _)| *index != selected).count();
    let height = usize::from(nodes.height);
    let properties = open.visible_properties(selected).count();
    let show_child = open.tree.has_visible_child(selected);
    let block_height = 1 + properties + usize::from(show_child);
    let (position, start) = match &open.cursor {
        Some(cursor) if properties > 0 => {
            let position = node_position + 1 + cursor.row;
            (position, position.saturating_sub(height.saturating_sub(1)))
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
        let indent = " ".repeat((node_indent + 2).min(max_indent));
        let label = format!("{indent}⚬ {}: ", printable(&property.name));
        if let Some(cursor) = &open.cursor {
            let target = open.document.edits.get(&(index, row));
            if let Some(draft) = &cursor.draft
                && index == open.tree.selected
                && open
                    .visible_properties(index)
                    .nth(cursor.row)
                    .is_some_and(|(selected, _)| selected == row)
            {
                return draft_line(label, draft, width.saturating_sub(2));
            }
            if target.is_none() {
                return Line::styled(
                    format!("{label}{}", printable(&property.value)),
                    Color::DarkGray,
                );
            }
        }
        return Line::raw(format!("{label}{}", printable(&property.value)));
    }
    let node = &open.document.outline.nodes[index];
    let indent = " ".repeat(node_indent);
    Line::from(vec![
        Span::raw(format!("{indent}{marker}")),
        Span::styled(
            format!(" {}", printable(&node.label)),
            theme
                .outline
                .get(&node.kind)
                .map_or_else(|| kind_color(&node.kind), rgb),
        ),
    ])
}

/// Scroll the editable row horizontally so the cell under the caret stays in the pane.
fn draft_line(label: String, draft: &crate::editor::Draft, width: usize) -> Line<'static> {
    let before = label + &printable(&draft.text[..draft.caret]);
    let after = printable(&draft.text[draft.caret..]);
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
    Line::from(vec![
        Span::raw(before[start..].to_owned()),
        Span::styled(caret.to_owned(), Modifier::REVERSED),
        Span::raw(tail.as_str().to_owned()),
    ])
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

fn selected_list(
    frame: &mut Frame<'_>,
    area: Rect,
    items: impl Iterator<Item = Line<'static>>,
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
fn page(
    frame: &mut Frame<'_>,
    area: Rect,
    mut rows: impl Iterator<Item = Line<'static>>,
) -> Paging {
    let page_height = usize::from(area.height);
    let text: Vec<_> = rows.by_ref().take(page_height).collect();
    frame.render_widget(Paragraph::new(text), area);
    Paging {
        width: usize::from(area.width),
        source_top: None,
        page_height,
        more: rows.next().is_some(),
    }
}

fn printable(text: &str) -> String {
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

/// Keep key/action pairs together where they fit and leave room for the selected content.
fn footer(keys: &[Hint], width: usize, height: usize) -> Vec<String> {
    // A short terminal still needs a heading, a selected node and a source row.
    let max_rows = (height / 5).clamp(1, 3).min(height);
    if max_rows == 1
        && let Some(Hint::Status(text)) = keys.first()
    {
        return wrapped(text, width).take(1).collect();
    }
    let mut rows = Vec::new();
    let mut row = String::new();
    for hint in keys {
        let key = hint.to_string();
        if !row.is_empty()
            && usize::from(row.cell_width()) + 3 + usize::from(key.cell_width()) > width
        {
            rows.extend(wrapped(&row, width));
            row.clear();
        }
        if !row.is_empty() {
            row.push_str("   ");
        }
        row.push_str(&key);
    }
    rows.extend(wrapped(&row, width));
    if rows.len() > max_rows {
        let (full, short) = if let Some((first, rest)) = keys.split_first()
            && max_rows > 1
            && let text = first.to_string()
            && usize::from(text.cell_width()) <= width
        {
            (Some(text), rest)
        } else {
            (None, keys)
        };
        let compact = short
            .iter()
            .rev()
            .filter_map(|hint| match hint {
                Hint::Shortcut(keys, _) => Some(keys.as_str()),
                Hint::Status(_) => None,
            })
            .collect::<Vec<_>>()
            .join(" ");
        return full
            .into_iter()
            .chain(wrapped(&compact, width))
            .take(max_rows)
            .collect();
    }
    rows
}

/// Map project text to printable characters before measuring or writing it to the terminal.
fn display(ch: char) -> char {
    match ch {
        '\t' => ' ',
        c if c.is_control() => '�',
        c => c,
    }
}

fn wrapped(text: &str, width: usize) -> impl Iterator<Item = String> + '_ {
    styled_rows(text, width, |_| Style::default()).map(|line| line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::highlight::{Category, Highlight};

    #[test]
    fn compact_footer_shows_only_bound_keys_for_multiword_actions() {
        let hints = [
            Hint::Shortcut("z".into(), "fold all"),
            Hint::Shortcut("Ctrl+d".into(), "half page"),
        ];
        assert_eq!(footer(&hints, 12, 4), ["Ctrl+d z"]);
    }

    #[test]
    fn wide_footer_shows_remapped_navigation_in_each_context() {
        use crate::keymap::Keymap;
        use ardent_core::config::BrowserPreferences;
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {explorer: {next: n}, outline: {previous_sibling: p}, source: {left: x}, focus: {source: F2}}}"
        ).expect("browser preferences");
        let mut browser = Browser::new(crate::tests::files(None));
        browser.keymap = Keymap::new(&prefs).expect("valid bindings");
        let shows = |browser: &Browser, label: &str| {
            snapshot(browser, 190, 30)
                .0
                .iter()
                .any(|row| row.contains(label))
        };
        assert!(shows(&browser, "n down"));
        let load = |_: &str| crate::tests::editing_document("read");
        browser.enter(&load);
        assert!(shows(&browser, "p previous sibling"));
        browser.focus = Focus::Source;
        assert!(shows(&browser, "x left"));
        browser.focus = Focus::Outline;
        use crossterm::event::KeyCode::{Char, Down};
        for key in [Down, Char('e'), Down, Char('e')] {
            browser.key(key, 4, false, &load);
        }
        assert!(shows(&browser, "F2 source"));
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
                label: "section".into(),
                range: 0..1,
                label_ranges: vec![],
                children,
            }];
        }
        let page = Page::new(Document {
            outline: Outline::build("a", b"a", &children),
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
    fn minimized_panes_show_adjacent_top_and_bottom_borders() {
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
                let title = format!("┌{label}");
                let row = rows
                    .iter()
                    .position(|row| row.contains(&title))
                    .expect("minimized title");
                let left = rows[row]
                    .split(&title)
                    .next()
                    .expect("prefix")
                    .chars()
                    .count();
                assert!(rows[row].ends_with('┐'));
                let bottom: String = rows[row + 1].chars().skip(left).collect();
                assert_eq!(
                    bottom,
                    format!("└{}┘", "─".repeat(usize::from(width) - left - 2))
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
            paging.source_top.is_some() && !rows[0].is_empty(),
            "{rows:?}"
        );
        Ok(())
    }

    #[test]
    fn a_four_row_terminal_keeps_the_selection_source_paging_and_focus_keys() {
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
                edits: Default::default(),
                properties: Default::default(),
                highlights: Default::default(),
                outline: Outline::build(path, &bytes, &[]),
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
        assert!(rows[3].contains('q') && rows[3].contains("Tab"));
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
                edits: Default::default(),
                properties: Default::default(),
                highlights: Default::default(),
                outline: Outline::build(path, text.as_bytes(), &[]),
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
            label: "H".into(),
            range: 5..bytes.len(),
            label_ranges: vec![],
            children: vec![],
        };
        let mut open = Page::new(crate::Document {
            outline: Outline::build("a", &bytes, &[child]),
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
