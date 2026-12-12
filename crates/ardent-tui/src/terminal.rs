//! Own the terminal modes for a browser session and dispatch input to its navigation state.

use std::io::{self, IsTerminal, Write};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ardent_core::properties::EditTarget;
use crossterm::cursor::{Hide, SetCursorStyle, Show};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::keymap::Action;
use crate::render::{self, Paging};
use crate::single_file::Save;
use crate::{Browser, BrowserUpdate, Document};

/// Check that the browser can take input and draw on an interactive terminal.
/// Call this before starting project work for a terminal-only command.
///
/// # Errors
///
/// Returns an error if standard input or standard output is redirected.
pub fn require_terminal() -> io::Result<()> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "the browser requires an interactive terminal",
        ));
    }
    Ok(())
}

pub(super) fn run(
    mut browser: Browser,
    load: impl Fn(&str) -> io::Result<Document>,
    mut refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> io::Result<Option<String>>
    + Send
    + Sync
    + 'static,
) -> io::Result<()> {
    require_terminal()?;
    #[cfg(unix)]
    let mut signals = signal_hook::iterator::Signals::new({
        use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
        [SIGINT, SIGTERM, SIGHUP, SIGQUIT]
    })?;
    let mut output = io::stdout().lock();
    let mut bar = false;
    terminal::enable_raw_mode()?;
    let result: io::Result<Exit> = (|| {
        execute!(output, EnterAlternateScreen, Clear(ClearType::All), Hide)?;
        let mut sink = io::sink();
        let mut terminal = Terminal::new(CrosstermBackend::new(&mut output as &mut dyn Write))?;
        let result = event_loop(
            &mut terminal,
            &mut bar,
            &mut browser,
            &load,
            &mut refresh,
            Arc::new(save),
            &mut || {
                #[cfg(unix)]
                {
                    signals.pending().next().map(Exit::Signal)
                }
                #[cfg(not(unix))]
                {
                    None
                }
            },
        );
        // We restore the cursor below. Ratatui's Drop prints to stderr, which can also be disconnected.
        *terminal.backend_mut() = CrosstermBackend::new(&mut sink);
        result
    })();
    // Attempt both restorations even if the screen write fails. Deliver a pending signal after cleanup.
    let style = if bar {
        queue!(output, SetCursorStyle::DefaultUserShape)
    } else {
        Ok(())
    };
    let screen = execute!(output, Show, LeaveAlternateScreen);
    let input = terminal::disable_raw_mode();
    #[cfg(unix)]
    if terminal_disconnected()? {
        return Ok(());
    }
    style?;
    screen?;
    input?;
    #[cfg(unix)]
    if let Exit::Signal(signal) = result? {
        return signal_hook::low_level::emulate_default_handler(signal);
    }
    #[cfg(not(unix))]
    result?;
    Ok(())
}

enum Exit {
    Quit,
    CloseFile,
    OpenProjectFile,
    #[cfg(unix)]
    Signal(i32),
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<impl Write>>,
    bar: &mut bool,
    browser: &mut Browser,
    load: &dyn Fn(&str) -> io::Result<Document>,
    refresh: &mut dyn FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: Arc<Save>,
    interrupted: &mut dyn FnMut() -> Option<Exit>,
) -> io::Result<Exit> {
    let submit = |target: &EditTarget, draft: &str, lifetime: std::sync::Weak<()>| {
        let (tx, rx) = mpsc::channel();
        let save = Arc::clone(&save);
        let target = target.clone();
        let draft = draft.to_owned();
        thread::Builder::new()
            .name("property-save".into())
            .spawn(move || {
                let _ = tx.send(save(&target, &draft, &|| lifetime.strong_count() != 0));
            })?;
        Ok(rx)
    };
    let dispatch = |browser: &mut Browser, key: crossterm::event::KeyEvent, frame: &Paging| {
        let action = browser
            .keymap
            .resolve(browser.context(), crate::keymap::normalize_event(key));
        let exit = if browser.settings_scope.is_some()
            && browser.focus == crate::Focus::Explorer
            && action == Some(Action::Open)
        {
            Exit::OpenProjectFile
        } else if browser.is_single_file()
            && (key.code == KeyCode::Esc
                || browser.settings_scope.is_some() && action == Some(Action::BrowseSettings))
        {
            Exit::CloseFile
        } else {
            Exit::Quit
        };
        let done = browser.handle_key(key, frame, &load, submit);
        done.then_some(exit)
    };
    let mut frame = paint(terminal, bar, browser)?;
    loop {
        if let Some(exit) = interrupted() {
            return Ok(exit);
        }
        let mut queued = Vec::new();
        let update = refresh(browser.watched_path())?;
        let repaint = update.is_some() || browser.pending_file.is_some();
        if let Some(update) = update {
            queued = browser.apply(update, &load);
        }
        let mut next = browser.pending_file.take();
        while let Some(file) = next {
            let session = browser.embedded_session(file)?;
            let mut child = session.browser;
            let settings = child.settings_scope.is_some();
            let mut refresh_child = |_: Option<&str>| {
                let Some(update) = refresh(browser.watched_path())? else {
                    return Ok(None);
                };
                let child_update = match &update {
                    BrowserUpdate::Theme(theme) => Some(BrowserUpdate::Theme(theme.clone())),
                    BrowserUpdate::Startup { files, .. } | BrowserUpdate::Files(files)
                        if settings =>
                    {
                        Some(BrowserUpdate::Files(files.clone()))
                    }
                    _ => None,
                };
                queued.extend(browser.apply(update, &load));
                Ok(child_update)
            };
            let exit = event_loop(
                terminal,
                bar,
                &mut child,
                &|_| (session.reload)(),
                &mut refresh_child,
                session.save,
                interrupted,
            )?;
            if settings {
                browser.explorer = child.explorer;
            }
            browser.show_key_hints = child.show_key_hints;
            match exit {
                Exit::OpenProjectFile => {
                    browser.set_focus(crate::Focus::Explorer);
                    browser.enter(&load);
                }
                Exit::CloseFile => {}
                _ => return Ok(exit),
            }
            next = child
                .pending_file
                .take()
                .or_else(|| browser.pending_file.take());
        }
        if repaint {
            frame = paint(terminal, bar, browser)?;
        }
        let expired = browser.expire_confirmation(Instant::now());
        let command = browser.poll_command(submit);
        let saved = browser.poll_save(&load) || command;
        let dialog_updated = browser.poll_dialog(&load);
        let actions_updated = browser.poll_instance_actions();
        let properties = browser.poll_property_catalog();
        let completed = browser.poll_actions(&load);
        if !queued.is_empty() || completed.is_some() || properties.is_some() {
            frame = paint(terminal, bar, browser)?;
            for key in queued
                .into_iter()
                .chain(properties.into_iter().flatten())
                .chain(completed.into_iter().flatten())
            {
                // Replay input against the selection and editor returned by the completed operation.
                if browser
                    .dialog
                    .as_ref()
                    .is_some_and(|dialog| !dialog.minimized)
                {
                    break;
                }
                if let Some(exit) = dispatch(browser, key, &frame) {
                    return Ok(exit);
                }
                frame = paint(terminal, bar, browser)?;
            }
        } else if saved || expired || dialog_updated || actions_updated {
            frame = paint(terminal, bar, browser)?;
        }
        // A completed action can repaint only after the terminal input wait returns.
        let wait_ms = if browser.property_command.is_some()
            || browser.pending_action.is_some()
            || browser.startup.is_some()
        {
            16
        } else {
            75
        };
        #[cfg(unix)]
        if terminal_disconnected()? {
            return Ok(Exit::Quit);
        }
        let mut wait = Duration::from_millis(wait_ms);
        if let Some((_, since)) = &browser.confirmation {
            wait = wait.min(browser.message_hold.saturating_sub(since.elapsed()));
        }
        if !event::poll(wait)? {
            continue;
        }
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                #[cfg(windows)]
                let key = crate::keymap::windows_text_event(key);
                if let Some(exit) = dispatch(browser, key, &frame) {
                    return Ok(exit);
                }
                frame = paint(terminal, bar, browser)?;
            }
            Event::Resize(_, _) => {
                browser.resized();
                frame = paint(terminal, bar, browser)?;
            }
            _ => {}
        }
    }
}

fn paint(
    terminal: &mut Terminal<CrosstermBackend<impl Write>>,
    bar: &mut bool,
    browser: &Browser,
) -> io::Result<Paging> {
    let insert = browser.agent_draft_input().is_some()
        || browser.renaming_tag()
        || browser
            .property_cursor()
            .and_then(|cursor| cursor.draft.as_ref())
            .is_some_and(|draft| draft.vim_insert());
    if insert != *bar {
        let style = if insert {
            SetCursorStyle::SteadyBar
        } else {
            SetCursorStyle::DefaultUserShape
        };
        queue!(terminal.backend_mut(), style)?;
        *bar = insert;
    }
    let mut paging = Paging::default();
    terminal.draw(|frame| paging = render::draw(frame, browser))?;
    Ok(paging)
}

#[cfg(unix)]
fn terminal_disconnected() -> io::Result<bool> {
    use rustix::event::{self as unix, PollFd, PollFlags, Timespec};

    let stdin = io::stdin();
    let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
    match unix::poll(&mut fds, Some(&Timespec::default())) {
        Ok(_) => Ok(fds[0]
            .revents()
            .intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)),
        Err(rustix::io::Errno::INTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}
