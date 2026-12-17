//! Choose a command without moving the underlying outline or property cursor.
use std::io;
#[cfg(test)]
use std::time::Duration;
use std::time::Instant;

use ardent_core::actions::ActionParameter;
use ardent_core::commands::{Command, CommandError, Target};
use ardent_core::tags::ValueType;
use ardent_execution::Job;
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use crate::keymap::Context;
use crate::render::{dropdown, editable_line, ellipsize, printable};
use crate::value_choices::{self, ValueChoices};
use crate::{Browser, Screen};

pub(super) enum Menu {
    Loading(Job<io::Result<Vec<Command>>>, String),
    Ready {
        commands: Vec<Command>,
        choices: Box<ValueChoices>,
    },
}

impl Menu {
    pub(super) fn names(commands: &[Command]) -> ValueChoices {
        let labels = commands
            .iter()
            .map(|cmd| format!("{} {}", cmd.title(), cmd.id()))
            .collect();
        ValueChoices::from_values(ValueType::String, labels, "")
    }

    fn ready(commands: Vec<Command>) -> Self {
        Self::Ready {
            choices: Box::new(Self::names(&commands)),
            commands,
        }
    }

    pub fn status(&self, width: usize) -> Line<'static> {
        let (prefix, query, hint) = match self {
            Self::Loading(_, query) => ("Loading commands… ", query.as_str(), " · Esc cancel"),
            Self::Ready { choices, .. } => (
                "Filter: ",
                choices.query(),
                " · Ctrl+j/Ctrl+k or ↓/↑ choose · Enter run · Esc cancel",
            ),
        };
        let mut line = editable_line(prefix.into(), query, query.len(), width, |s, _| {
            Line::raw(s)
        });
        if line.width() + Line::raw(hint).width() <= width {
            line.push_span(hint);
        }
        line
    }

    pub fn draw(&self, frame: &mut Frame<'_>, area: Rect, row: usize, column: usize, limit: u16) {
        let Self::Ready { commands, choices } = self else {
            return;
        };
        let empty = choices.selected_value_index().is_none();
        let rows: Vec<_> = choices
            .matching_indices()
            .map(|index| {
                let cmd = &commands[index];
                (printable(cmd.title()), cmd.id().to_string())
            })
            .collect();
        let pane_width = usize::from(area.width);
        let width = if pane_width > 2 {
            pane_width - 2
        } else {
            pane_width
        };
        let labels = command_lines(rows, width).chain(empty.then(|| Line::raw("No matches")));
        dropdown::draw(
            frame,
            area,
            row,
            column,
            labels,
            choices.selected().filter(|_| !empty),
            limit,
        );
    }
}

fn command_lines(rows: Vec<(String, String)>, width: usize) -> impl Iterator<Item = Line<'static>> {
    let longest_title = rows
        .iter()
        .map(|(title, _)| Span::raw(title.as_str()).width())
        .max()
        .unwrap_or_default();
    let longest_id = rows
        .iter()
        .map(|(_, id)| id.len())
        .max()
        .unwrap_or_default();
    let title_width =
        longest_title.min(width.saturating_sub(longest_id + 2).max(width.div_ceil(2)));
    let id_column = (title_width + 2).min(width);
    rows.into_iter().map(move |(title, id)| {
        let title = Span::raw(ellipsize(&title, title_width));
        let gap = " ".repeat(id_column.saturating_sub(title.width()));
        let id = Span::styled(
            ellipsize(&id, width - id_column),
            Style::new().add_modifier(Modifier::DIM),
        );
        Line::from(vec![title, Span::raw(gap), id])
    })
}

pub(super) fn text_key(event: KeyEvent) -> Option<KeyCode> {
    if event.kind == KeyEventKind::Release
        || (event.kind == KeyEventKind::Repeat && event.code == KeyCode::Enter)
    {
        return None;
    }
    let modifiers = event.modifiers - KeyModifiers::SHIFT;
    let altgr = modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
        && matches!(event.code, KeyCode::Char(c) if !c.is_control());
    (modifiers.is_empty() || altgr).then_some(event.code)
}

pub(super) fn menu_key(event: KeyEvent) -> Option<KeyCode> {
    if event.kind == KeyEventKind::Release {
        return None;
    }
    value_choices::navigation_key(event).or_else(|| text_key(event))
}

pub(super) fn validate_arguments(
    parameters: &[ActionParameter],
    values: &[String],
) -> Result<(), CommandError> {
    if values.len() > parameters.len() {
        return Err(CommandError::Arguments("Too many command arguments".into()));
    }
    for (parameter, value) in parameters.iter().zip(values) {
        if parameter
            .value_type
            .parse_allowed(value, parameter.allowed_values.as_deref())
            .is_none()
        {
            return Err(CommandError::Arguments(format!(
                "Invalid value for {}",
                parameter.name
            )));
        }
    }
    Ok(())
}

impl Browser {
    pub(super) fn open_command_menu(&mut self) {
        if self.is_single_file() {
            return;
        }
        let Some(Screen::Outline(page)) = self.screen() else {
            return;
        };
        if page.document.is_declaration_catalog()
            || page.create.is_some()
            || page.tag_input.is_some()
        {
            return;
        }
        if self.bar.is_none() {
            self.closed_draft_message = None;
        }
        self.confirmation = None;
        if let Some((doc, (node, row))) = self.command_row() {
            self.show_commands(doc.property_commands(node, row), "property");
        } else if self.context() == Context::Outline
            && self.pending_action.is_none()
            && let Some(host) = self.actions.clone()
            && let Some(Screen::Outline(page)) = self.screen()
            && let Some(selection) = page.document.node_commands(page.tree.selected)
        {
            let node = page.document.outline.nodes[page.tree.selected].path.clone();
            let revision = page.document.action_revision.clone();
            match ardent_execution::spawn(move || {
                let available =
                    ardent_execution::acquire(&*host)?
                        .available(&node, &revision, &|| !ardent_execution::cancelled())?;
                Ok(selection.discover(available))
            }) {
                Ok(job) => self.command_menu = Some(Menu::Loading(job, String::new())),
                Err(error) => self.closed_draft_message = Some(error.to_string()),
            }
        }
    }

    fn show_commands(&mut self, commands: Vec<Command>, target: &str) {
        if commands.is_empty() && !self.in_command_line() {
            self.confirmation = Some((
                format!("No commands available for this {target}"),
                Instant::now(),
            ));
        } else {
            self.command_menu = Some(Menu::ready(commands));
        }
    }

    pub(super) fn poll_menu(&mut self) -> bool {
        let Some(Menu::Loading(job, query)) = self
            .command_menu
            .take_if(|menu| matches!(menu, Menu::Loading(job, _) if job.is_finished()))
        else {
            return false;
        };
        match job.join().and_then(|result| result) {
            Ok(mut commands) => {
                if self
                    .open_path()
                    .is_some_and(|path| self.refresh_failures.contains_key(path))
                {
                    commands.retain(|cmd| !matches!(cmd.target(), Target::Create { .. }));
                }
                self.show_commands(commands, "node");
                self.update_completions();
                if !query.is_empty()
                    && let Some(Menu::Ready { choices, .. }) = &mut self.command_menu
                {
                    choices.set_query(&query);
                }
            }
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
        true
    }

    pub(super) fn dismiss_menu(&mut self) {
        if let Some(Menu::Loading(job, _)) = self.command_menu.take() {
            job.cancel();
        }
    }

    pub(super) fn menu_input(&mut self, event: KeyEvent) -> bool {
        let Some(menu) = &mut self.command_menu else {
            return false;
        };
        let Some(key) = menu_key(event) else {
            return true;
        };
        if key == KeyCode::Esc {
            self.dismiss_menu();
        } else if let Menu::Loading(_, query) = menu {
            match key {
                KeyCode::Char(c) if !c.is_control() => query.push(c),
                KeyCode::Backspace => {
                    query.pop();
                }
                _ => {}
            }
        } else if let Menu::Ready { commands, choices } = menu {
            if key == KeyCode::Enter {
                if let Some(index) = choices.selected_value_index() {
                    let command = commands.remove(index);
                    self.command_menu = None;
                    if let Err(error) = self.invoke_command(command, &[]) {
                        self.closed_draft_message = Some(error.to_string());
                    }
                }
            } else {
                choices.navigate(key);
            }
        }
        true
    }

    pub(super) fn invoke_command(
        &mut self,
        command: Command,
        values: &[String],
    ) -> Result<(), CommandError> {
        self.closed_draft_message = None;
        match command.target() {
            Target::Property { .. } => self.run_property_command(command, values),
            Target::Create { .. } => self.create_from_menu(command, values),
            Target::Workspace(_) => self.workspace_from_menu(command, values),
        }
    }
}

#[cfg(test)]
impl Browser {
    pub(crate) fn wait_for_menu(&mut self) {
        let start = Instant::now();
        while matches!(self.command_menu, Some(Menu::Loading(..))) {
            assert!(start.elapsed() < Duration::from_secs(5));
            self.poll_menu();
            std::thread::yield_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Paging, snapshot};
    use crate::tests::{editing_document, files};
    use ardent_core::actions::{ActionId, AvailableActions, WorkspaceActionOffer};
    use ardent_core::tags::FormatTag;
    use crossterm::event::KeyCode::{Backspace, Char, Down, Enter, Esc, Up};
    use std::error::Error;
    use std::sync::Arc;
    use std::sync::mpsc;

    fn commands() -> io::Result<Vec<Command>> {
        named_commands(["demo.first", "demo.second", "demo.third", "demo.last"])
    }

    fn named_commands<const N: usize>(ids: [&str; N]) -> io::Result<Vec<Command>> {
        let mut doc = editing_document("tomorrow")?;
        let node = &doc.outline.nodes[1];
        doc.tag_definitions.extend_format_metadata(
            [(
                node.type_tag.clone(),
                FormatTag {
                    commands: ids
                        .iter()
                        .map(|id| (id.to_string(), "Run job".into()))
                        .collect(),
                    ..Default::default()
                },
            )]
            .into(),
        );
        let available = AvailableActions {
            node_path: node.path.clone(),
            revision: doc.action_revision.clone(),
            workspace: ids
                .into_iter()
                .map(|id| WorkspaceActionOffer {
                    destination_effects: Default::default(),
                    id: ActionId::Workspace(id.into()),
                    node_path: node.path.clone(),
                    granted_by: vec![node.type_tag.clone()],
                    arguments: vec![],
                    result: String::new(),
                    enabled: true,
                })
                .collect(),
            ..Default::default()
        };
        Ok(doc.node_commands(1).expect("node").discover(available))
    }

    #[test]
    fn ambiguous_short_name_keeps_both_qualified_choices_visible() -> io::Result<()> {
        let mut browser = Browser::new(files(None));
        let load = |_: &str| editing_document("tomorrow");
        browser.enter(&load);
        for c in ":>".chars() {
            browser.key(Char(c), 5, false, &load);
        }
        browser.command_menu = Some(Menu::ready(named_commands([
            "alpha.rename",
            "beta.rename",
        ])?));
        for c in "rename".chars() {
            browser.key(Char(c), 5, false, &load);
        }
        browser.key(Enter, 5, false, &load);
        let message = browser.closed_draft_message.as_deref().expect("ambiguity");
        assert!(
            message.contains("alpha.rename") && message.contains("beta.rename"),
            "{message}"
        );
        assert_eq!(browser.bar_input().expect("draft").values[0], ">rename");
        assert_eq!(
            snapshot(&browser, 110, 20)
                .0
                .join("\n")
                .matches("Ambiguous command")
                .count(),
            1
        );
        Ok(())
    }

    #[test]
    fn filter_and_scroll_duplicate_titles_without_moving_the_outline() -> io::Result<()> {
        let mut browser = Browser::new(files(None));
        let load = |_: &str| editing_document("tomorrow");
        browser.enter(&load);
        browser.key(Down, 5, false, &load);
        browser.dropdown_visible_rows = 2;
        let before = snapshot(&browser, 110, 30).0;
        browser.command_menu = Some(Menu::ready(commands()?));
        let selected = |b: &Browser| {
            let Some(Menu::Ready { commands, choices }) = &b.command_menu else {
                return None;
            };
            Some(commands[choices.selected_value_index()?].id().to_string())
        };
        for key in "JOB".chars() {
            browser.key(Char(key), 5, false, &load);
        }
        let visible = snapshot(&browser, 110, 30).0.join("\n");
        assert_eq!(visible.matches("Run job").count(), 2, "{visible}");
        for (key, expected) in [
            (
                KeyEvent::new(Char('j'), KeyModifiers::CONTROL),
                ">demo.last",
            ),
            (Down.into(), ">demo.second"),
            (Down.into(), ">demo.third"),
            (
                KeyEvent::new(Char('k'), KeyModifiers::CONTROL),
                ">demo.second",
            ),
            (Up.into(), ">demo.last"),
        ] {
            browser.handle_key(key, &Paging::default(), &load, |_, _, _| {
                Err(io::Error::other("unexpected save"))
            });
            assert_eq!(selected(&browser).as_deref(), Some(expected));
            assert!(snapshot(&browser, 90, 14).0.join("\n").contains(expected));
        }
        for key in [Char('j'), Char('k'), Enter] {
            browser.key(key, 5, false, &load);
        }
        assert!(
            snapshot(&browser, 110, 30)
                .0
                .join("\n")
                .contains("No matches")
        );
        for _ in 0..5 {
            browser.key(Backspace, 5, false, &load);
        }
        for key in "demo.th".chars() {
            browser.key(Char(key), 5, false, &load);
        }
        assert_eq!(selected(&browser).as_deref(), Some(">demo.third"));
        browser.key(Esc, 5, false, &load);
        assert_eq!(snapshot(&browser, 110, 30).0, before);
        Ok(())
    }

    #[test]
    fn narrow_filter_shows_the_typing_position_and_accepts_altgr() -> io::Result<()> {
        let mut browser = Browser::new(files(None));
        browser.enter(&|_| editing_document("tomorrow"));
        browser.command_menu = Some(Menu::ready(commands()?));
        for ch in "long search for demo.third".chars() {
            assert!(browser.menu_input(Char(ch).into()));
        }
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        assert!(browser.menu_input(KeyEvent::new(Char('@'), altgr)));
        let narrow = snapshot(&browser, 20, 8).0.join("\n");
        assert!(narrow.contains("demo.third@"), "{narrow}");
        assert!(!narrow.contains("PgUp"));
        let wide = snapshot(&browser, 110, 30).0.join("\n");
        assert!(
            wide.contains("Filter: long search for demo.third@"),
            "{wide}"
        );
        assert!(wide.contains("Ctrl+j/Ctrl+k"));
        Ok(())
    }

    #[test]
    fn command_names_start_in_the_same_column_even_with_wide_titles() {
        let rows = vec![
            ("次の日".into(), ">demo.next".into()),
            ("Previous date".into(), ">demo.previous".into()),
        ];
        let wide: Vec<_> = command_lines(rows.clone(), 40)
            .map(|row| row.to_string())
            .collect();
        assert_eq!(
            wide,
            ["次の日         >demo.next", "Previous date  >demo.previous"]
        );
        let narrow: Vec<_> = command_lines(rows, 16).map(|row| row.to_string()).collect();
        assert_eq!(narrow, ["次の日    >demo…", "Previou…  >demo…"]);
    }

    #[test]
    fn dropdown_opens_above_the_last_row() -> Result<(), Box<dyn Error>> {
        use ratatui::{Terminal, backend::TestBackend};
        let menu = Menu::ready(commands()?);
        let mut terminal = Terminal::new(TestBackend::new(40, 3))?;
        terminal.draw(|frame| menu.draw(frame, frame.area(), 2, 1, 2))?;
        let cells = terminal.backend().buffer();
        assert_eq!(cells[(1, 0)].symbol(), "R");
        assert_eq!(cells[(1, 1)].symbol(), "R");
        assert_eq!(cells[(1, 2)].symbol(), " ");
        assert_eq!(cells[(10, 0)].symbol(), ">");
        assert_eq!(cells[(10, 1)].symbol(), ">");
        assert!(cells[(10, 0)].modifier.contains(Modifier::DIM));
        Ok(())
    }

    #[test]
    fn stale_menu_and_late_errors_never_replace_a_new_menu() -> io::Result<()> {
        let mut browser = Browser::new(files(None));
        let load = |_: &str| editing_document("tomorrow");
        browser.enter(&load);
        let (send, receive) = mpsc::channel();
        browser.command_menu = Some(Menu::Loading(
            ardent_execution::spawn(move || {
                let _ = receive.recv_timeout(Duration::from_secs(3));
                Err(io::Error::other("obsolete"))
            })?,
            String::new(),
        ));
        assert!(
            snapshot(&browser, 100, 20)
                .0
                .join("\n")
                .contains("Loading commands")
        );
        browser.key(Esc, 5, false, &load);
        assert!(browser.command_menu.is_none());
        browser.command_menu = Some(Menu::ready(commands()?));
        send.send(()).expect("release lookup");
        assert!(!browser.poll_menu());
        assert!(browser.command_menu.is_some());
        browser.refresh(files(None), &|_| editing_document("changed"));
        assert!(browser.command_menu.is_none());
        browser.command_menu = Some(Menu::Loading(
            ardent_execution::spawn(|| Err(io::Error::other("lookup failed")))?,
            String::new(),
        ));
        browser.wait_for_menu();
        assert!(
            snapshot(&browser, 100, 20)
                .0
                .join("\n")
                .contains("lookup failed")
        );
        browser.inspect_source = Some(Arc::new(|_, _| Ok(Default::default())));
        browser.key(Char('>'), 5, false, &load);
        assert!(browser.command_menu.is_none());
        Ok(())
    }
}
