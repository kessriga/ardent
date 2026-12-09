//! Own the terminal modes for a browser session and dispatch input to its navigation state.

use std::io::{self, IsTerminal, Write};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use ardent_core::properties::EditTarget;
use crossterm::cursor::{Hide, SetCursorStyle, Show};
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::render::{self, Paging};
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
    browser: Browser,
    load: impl Fn(&str) -> io::Result<Document>,
    refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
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
    let result: io::Result<Option<i32>> = (|| {
        execute!(output, EnterAlternateScreen, Clear(ClearType::All), Hide)?;
        let mut sink = io::sink();
        let mut terminal = Terminal::new(CrosstermBackend::new(&mut output as &mut dyn Write))?;
        let result = event_loop(
            &mut terminal,
            &mut bar,
            browser,
            load,
            refresh,
            save,
            || {
                #[cfg(unix)]
                {
                    signals.pending().next()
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
    if let Some(signal) = result? {
        return signal_hook::low_level::emulate_default_handler(signal);
    }
    #[cfg(not(unix))]
    result?;
    Ok(())
}

fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<impl Write>>,
    bar: &mut bool,
    mut browser: Browser,
    load: impl Fn(&str) -> io::Result<Document>,
    mut refresh: impl FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>>,
    save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> io::Result<Option<String>>
    + Send
    + Sync
    + 'static,
    mut interrupted: impl FnMut() -> Option<i32>,
) -> io::Result<Option<i32>> {
    let save = Arc::new(save);
    let mut paint = |browser: &Browser| -> io::Result<Paging> {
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
    };
    let dispatch = |browser: &mut Browser, key, frame: &Paging| {
        browser.handle_key(key, frame, &load, |target, draft, lifetime| {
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
        })
    };
    let mut frame = paint(&browser)?;
    loop {
        if let Some(signal) = interrupted() {
            return Ok(Some(signal));
        }
        let watched_path = if browser.reading_tag_choices() {
            Some(crate::TAG_CATALOG)
        } else {
            browser.open_path()
        };
        let mut queued = Vec::new();
        if let Some(update) = refresh(watched_path)? {
            queued = browser.apply(update, &load);
            frame = paint(&browser)?;
        }
        let expired = browser.expire_confirmation(Instant::now());
        let saved = browser.poll_save(&load);
        let dialog_updated = browser.poll_dialog(&load);
        let actions_updated = browser.poll_instance_actions();
        let properties = browser.poll_property_catalog();
        let completed = browser.poll_actions(&load);
        if !queued.is_empty() || completed.is_some() || properties.is_some() {
            frame = paint(&browser)?;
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
                if dispatch(&mut browser, key, &frame) {
                    return Ok(None);
                }
                frame = paint(&browser)?;
            }
        } else if saved || expired || dialog_updated || actions_updated {
            frame = paint(&browser)?;
        }
        // A completed action can repaint only after the terminal input wait returns.
        let wait_ms = if browser.pending_action.is_some() || browser.startup.is_some() {
            16
        } else {
            75
        };
        #[cfg(unix)]
        if terminal_disconnected()? {
            return Ok(None);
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
                if dispatch(&mut browser, key, &frame) {
                    return Ok(None);
                }
                frame = paint(&browser)?;
            }
            Event::Resize(_, _) => {
                browser.resized();
                frame = paint(&browser)?;
            }
            _ => {}
        }
    }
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
