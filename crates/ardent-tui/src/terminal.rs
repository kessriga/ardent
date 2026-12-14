//! Own the terminal modes for a browser session and dispatch input to its navigation state.

use ardent_execution as execution;
use futures_util::StreamExt;
use std::cell::RefCell;
use std::fmt;
use std::io::{self, IsTerminal, Write};
use std::sync::{Arc, Weak, mpsc};
use std::task::Poll;
use std::time::{Duration, Instant};

use ardent_core::properties::EditTarget;
use crossterm::cursor::{Hide, SetCursorStyle, Show};
use crossterm::event::{Event, EventStream, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen};
use crossterm::{execute, queue};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;

use crate::keymap::Action;
use crate::render::{self, Paging};
use crate::single_file::{EmbeddedFile, Save, SettingsFile};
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
    crate::writes::run(move || {
        execution::session()?;
        let input = RefCell::new(execution::wait(async { Input::new() })??);
        let mut output = io::stdout().lock();
        let mut bar = false;
        terminal::enable_raw_mode()?;
        let result: io::Result<Exit> = (|| {
            execute!(output, EnterAlternateScreen, Clear(ClearType::All), Hide)?;
            let mut sink = io::sink();
            let terminal = RefCell::new(Terminal::new(CrosstermBackend::new(
                &mut output as &mut dyn Write,
            ))?);
            let redraw = |keys: &[KeyEvent]| {
                terminal
                    .borrow_mut()
                    .draw(|frame| draw_lookup(frame, keys))?;
                Ok(())
            };
            let result = INPUT.set((&input, &redraw), || {
                TerminalSession {
                    terminal: &terminal,
                    bar: &mut bar,
                    input: &input,
                }
                .event_loop(&mut browser, &load, &mut refresh, Arc::new(save))
            });
            // We restore the cursor below. Ratatui's Drop prints to stderr, which can also be disconnected.
            *terminal.into_inner().backend_mut() = CrosstermBackend::new(&mut sink);
            result
        })();
        browser.dismiss_menu();
        execution::stop_waiting();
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
            execution::session()?
                .after_shutdown(move || signal_hook::low_level::emulate_default_handler(signal));
        }
        #[cfg(not(unix))]
        result?;
        Ok(())
    })
}

pub(super) enum Exit {
    Quit,
    CloseFile,
    OpenProjectFile,
    #[cfg(unix)]
    Signal(i32),
}

type Redraw<'a> = dyn Fn(&[KeyEvent]) -> io::Result<()> + 'a;
scoped_tls_hkt::scoped_thread_local!(static INPUT: for<'a> (&'a RefCell<Input>, &'a Redraw<'a>));

/// A picker needs its choices before it can interpret navigation or commit a selection.
pub(super) fn lookup<T: Send + 'static>(
    read: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> io::Result<T> {
    if !INPUT.is_set() {
        return read();
    }
    let job = execution::spawn(read)?;
    INPUT.with(|(input, redraw)| {
        let mut input = input.borrow_mut();
        let mut keys = Vec::new();
        let started = Instant::now();
        let mut visible = false;
        while !job.is_finished() {
            #[cfg(unix)]
            if terminal_disconnected()? {
                input.exit = Some(Exit::Quit);
            }
            if input.exit.is_some() {
                job.cancel();
                return Err(io::ErrorKind::Interrupted.into());
            }
            let delay = Duration::from_millis(100).saturating_sub(started.elapsed());
            let event = execution::wait(input.next((!visible).then_some(delay)))??;
            match event {
                Err(exit) => input.exit = Some(exit),
                Ok(Some(Event::Key(key))) if interrupt(key) => input.exit = Some(Exit::Quit),
                Ok(Some(Event::Key(key))) if key.code == KeyCode::Esc => {
                    job.cancel();
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Lookup cancelled",
                    ));
                }
                Ok(Some(Event::Key(key))) => {
                    queue_lookup_key(&mut keys, key);
                    visible = true;
                }
                Ok(Some(Event::Resize(..))) => {
                    input.resized = true;
                    visible = true;
                }
                _ if !visible && started.elapsed() >= Duration::from_millis(100) => visible = true,
                _ => continue,
            }
            if visible && !job.is_finished() {
                redraw(&keys)?;
            }
        }
        let value = job.join()??;
        input.early.extend(keys);
        Ok(value)
    })
}

fn queue_lookup_key(keys: &mut Vec<KeyEvent>, key: KeyEvent) {
    if key.code == KeyCode::Backspace
        && key.modifiers.is_empty()
        && keys.last().is_some_and(|last| {
            matches!(last.code, KeyCode::Char(_))
                && (last.modifiers - KeyModifiers::SHIFT).is_empty()
        })
    {
        keys.pop();
    } else {
        keys.push(key);
    }
}

fn draw_lookup(frame: &mut ratatui::Frame<'_>, keys: &[KeyEvent]) {
    let mut message = String::from("Loading choices…");
    if !keys.is_empty() {
        message.push_str("\nQueued input: ");
        for key in keys {
            match key.code {
                KeyCode::Char(c) if !c.is_control() => message.push(c),
                code => message.push_str(&format!("<{code}>")),
            }
        }
    }
    render::confirmation(
        frame,
        frame.area(),
        " Choices ",
        &message,
        "Esc cancel · Ctrl+C quit",
        0,
    );
}

fn input_event(event: Event) -> Option<Event> {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Release => None,
        #[cfg(windows)]
        Event::Key(key) => Some(Event::Key(crate::keymap::windows_text_event(key))),
        event => Some(event),
    }
}

struct Input {
    events: EventStream,
    early: Vec<KeyEvent>,
    resized: bool,
    exit: Option<Exit>,
    #[cfg(unix)]
    signals: Vec<(i32, tokio::signal::unix::Signal)>,
}

impl Input {
    fn new() -> io::Result<Self> {
        #[cfg(unix)]
        let signals = {
            use signal_hook::consts::{SIGHUP, SIGINT, SIGQUIT, SIGTERM};
            use tokio::signal::unix::{SignalKind, signal};
            [SIGINT, SIGHUP, SIGQUIT, SIGTERM]
                .into_iter()
                .map(|n| Ok((n, signal(SignalKind::from_raw(n))?)))
                .collect::<io::Result<_>>()?
        };
        Ok(Self {
            events: EventStream::new(),
            early: Vec::new(),
            resized: false,
            exit: None,
            #[cfg(unix)]
            signals,
        })
    }

    async fn next(
        &mut self,
        deadline: Option<Duration>,
    ) -> io::Result<Result<Option<Event>, Exit>> {
        let interrupt = std::future::poll_fn(|cx| {
            #[cfg(unix)]
            for (number, signal) in &mut self.signals {
                if signal.poll_recv(cx).is_ready() {
                    return Poll::Ready(Exit::Signal(*number));
                }
            }
            #[cfg(not(unix))]
            let _ = cx;
            Poll::Pending
        });
        // Some terminals close without delivering a final input event.
        let watchdog = Duration::from_millis(250);
        tokio::select! {
            biased;
            exit = interrupt => Ok(Err(exit)),
            event = self.events.next() => match event {
                Some(event) => event.map(|event| Ok(input_event(event))),
                None => Ok(Err(Exit::Quit))
            },
            _ = execution::changed() => Ok(Ok(None)),
            _ = tokio::time::sleep(deadline.unwrap_or(watchdog).min(watchdog)) => Ok(Ok(None)),
        }
    }
}

pub(super) type Loader = dyn Fn(&str) -> io::Result<Document> + Send + Sync;

#[derive(Debug)]
struct Loading;

impl fmt::Display for Loading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Loading…")
    }
}

impl std::error::Error for Loading {}

pub(super) fn loading(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|cause| cause.is::<Loading>())
}

struct Opening {
    path: String,
    job: execution::Job<io::Result<Document>>,
    keys: Vec<KeyEvent>,
}

#[derive(Default)]
struct Documents {
    file: Option<Opening>,
    catalog: Option<Opening>,
}

impl Documents {
    fn open(&mut self, path: &str, load: Arc<Loader>) -> io::Result<Document> {
        let slot = if path == crate::TAG_CATALOG {
            &mut self.catalog
        } else {
            &mut self.file
        };
        let mut keys = Vec::new();
        if let Some(old) = slot.take() {
            old.job.cancel();
            if old.path == path {
                keys = old.keys;
            }
        }
        let target = path.to_owned();
        *slot = Some(Opening {
            path: path.to_owned(),
            keys,
            job: execution::spawn(move || {
                if execution::cancelled() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                load(&target)
            })?,
        });
        Err(io::Error::new(io::ErrorKind::WouldBlock, Loading))
    }

    fn complete(&mut self, browser: &mut Browser) -> Option<Vec<KeyEvent>> {
        if let Some(old) = self
            .file
            .take_if(|open| Some(open.path.as_str()) != browser.open_path())
        {
            old.job.cancel();
        }
        if browser.watched_path() != Some(crate::TAG_CATALOG)
            && let Some(old) = self.catalog.take()
        {
            old.job.cancel();
        }
        // Revalidate the assignment against the reloaded source before replaying catalog input.
        let slot = if self.file.is_some() {
            &mut self.file
        } else {
            &mut self.catalog
        };
        let pending = slot.take_if(|open| open.job.is_finished())?;
        let result = RefCell::new(Some(pending.job.join().and_then(|r| r)));
        let ready = |_: &str| {
            result
                .borrow_mut()
                .take()
                .ok_or_else(|| io::Error::other("Document already received"))?
        };
        if pending.path == crate::TAG_CATALOG {
            return Some(browser.tag_catalog_ready(&ready));
        }
        let file = browser.opened.take()?;
        browser.reload(file, None, &ready);
        Some(
            if browser.focus == crate::Focus::Outline
                && matches!(browser.screen(), Some(crate::Screen::Outline(page)) if page.saved_selection.is_none())
            {
                pending.keys
            } else {
                Vec::new()
            },
        )
    }
}

impl Drop for Documents {
    fn drop(&mut self) {
        for open in self.file.iter().chain(&self.catalog) {
            open.job.cancel();
        }
    }
}

fn submit(
    save: &Arc<Save>,
    target: &EditTarget,
    draft: &str,
    lifetime: Weak<()>,
) -> io::Result<mpsc::Receiver<io::Result<Option<String>>>> {
    let (tx, rx) = mpsc::channel();
    let save = Arc::clone(save);
    let target = target.clone();
    let draft = draft.to_owned();
    ardent_execution::spawn(move || {
        let _ = tx.send(save(&target, &draft, &|| lifetime.strong_count() != 0));
    })?;
    Ok(rx)
}

fn close_key(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Esc | KeyCode::Char('q'))
        && (key.modifiers - KeyModifiers::SHIFT).is_empty()
}

fn interrupt(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

fn dispatch(
    browser: &mut Browser,
    key: KeyEvent,
    frame: &Paging,
    documents: &RefCell<Documents>,
    load: &impl Fn(&str) -> io::Result<Document>,
    save: &Arc<Save>,
) -> Option<Exit> {
    if let Some(pending) = browser.pending_tag.as_mut() {
        if interrupt(key) {
            return Some(Exit::Quit);
        }
        pending.keys.push(key);
        return None;
    }
    let action = browser
        .keymap
        .resolve(browser.context(), crate::keymap::normalize_event(key));
    if !interrupt(key) && browser.queue_settings_key(key, action) {
        return None;
    }
    let restoring = match browser.screen() {
        Some(crate::Screen::Outline(page)) => page.saved_selection.as_ref(),
        _ => None,
    };
    if browser.focus == crate::Focus::Outline
        && browser.pending_catalog.is_none()
        && (restoring.is_some()
            || matches!(browser.screen(), Some(crate::Screen::Unavailable { .. })))
        && !matches!(action, Some(Action::FocusExplorer | Action::SwitchFocus))
        && !interrupt(key)
        && let Some(open) = &mut documents.borrow_mut().file
        && (!open.keys.is_empty()
            // A close key belongs to the property list that the reload will restore.
            || restoring.is_some_and(|saved| saved.property.is_some())
            || (!close_key(key) && action != Some(Action::BrowseSettings)))
    {
        open.keys.push(key);
        return None;
    }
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
    let focus = browser.focus;
    let done = browser.handle_key(key, frame, load, |target, text, lifetime| {
        submit(save, target, text, lifetime)
    });
    if focus != browser.focus
        && let Some(open) = &mut documents.borrow_mut().file
    {
        open.keys.clear();
    }
    done.then_some(exit)
}

type Refresh<'a> = dyn FnMut(Option<&str>) -> io::Result<Option<BrowserUpdate>> + 'a;

fn poll_documents(
    browser: &mut Browser,
    documents: &RefCell<Documents>,
    load: &impl Fn(&str) -> io::Result<Document>,
    refresh: &mut Refresh<'_>,
    queued: &mut Vec<KeyEvent>,
) -> io::Result<bool> {
    let tag = browser.poll_tag(load);
    let tag_ready = tag.is_some();
    queued.extend(tag.into_iter().flatten());
    let settings_ready = browser.settings_ready();
    if settings_ready && browser.pending_file.is_some() && browser.settings_scope.is_some() {
        return Ok(true);
    }
    // Keep the initiating page until the tag operation returns its draft or write outcome.
    let update = if browser.pending_tag.is_none() {
        refresh(browser.watched_path())?
    } else {
        None
    };
    if let Some(BrowserUpdate::Files(files) | BrowserUpdate::Startup { files, .. }) = &update
        && let Some(path) = browser.open_path()
        && files.file(path).is_some_and(|(_, error)| error.is_some())
        && let Some(open) = documents.borrow_mut().file.take()
    {
        open.job.cancel();
    }
    let mut repaint =
        tag_ready || settings_ready || update.is_some() || browser.pending_file.is_some();
    if let Some(update) = update {
        queued.extend(browser.apply(update, load));
    }
    // A rejected replacement cannot deliver a completion for the original catalog request.
    if browser.pending_catalog.is_some()
        && browser.loader.is_some()
        && documents.borrow().catalog.is_none()
    {
        browser.pending_catalog = None;
    }
    if browser.pending_tag.is_none()
        && let Some(keys) = documents.borrow_mut().complete(browser)
    {
        repaint = true;
        queued.extend(keys);
    }
    Ok(repaint)
}

fn poll_editors(
    browser: &mut Browser,
    load: &impl Fn(&str) -> io::Result<Document>,
    save: &Arc<Save>,
    queued: &mut Vec<KeyEvent>,
) -> bool {
    let menu_updated = browser.poll_menu();
    let expired = browser.expire_confirmation(Instant::now());
    let command =
        browser.poll_command(|target, text, lifetime| submit(save, target, text, lifetime));
    let saved = browser.poll_save(load) || command;
    let dialog_updated = browser.poll_dialog(load);
    let actions_updated = browser.poll_instance_actions();
    let properties = browser.poll_property_catalog();
    let completed = browser.poll_actions(load);
    let changed = completed.is_some() || properties.is_some();
    queued.extend(properties.into_iter().flatten());
    queued.extend(completed.into_iter().flatten());
    menu_updated || saved || expired || dialog_updated || actions_updated || changed
}

pub(super) fn replay(
    browser: &mut Browser,
    queued: Vec<KeyEvent>,
    mut handle: impl FnMut(&mut Browser, KeyEvent) -> io::Result<Option<Exit>>,
) -> io::Result<Option<Exit>> {
    for (index, key) in queued.into_iter().enumerate() {
        // An approval needs fresh input after the reader sees its effects.
        if browser
            .property_cursor()
            .is_some_and(|cursor| cursor.confirming_change())
            || matches!(browser.screen(), Some(crate::Screen::Outline(page))
                if page.tag_input.as_ref().is_some_and(|input| input.deleting()))
            || browser
                .dialog
                .as_ref()
                .is_some_and(|dialog| !dialog.minimized && (index == 0 || !dialog.prompting()))
        {
            break;
        }
        if let Some(exit) = handle(browser, key)? {
            return Ok(Some(exit));
        }
    }
    Ok(None)
}

struct TerminalSession<'a, W: Write> {
    terminal: &'a RefCell<Terminal<CrosstermBackend<W>>>,
    bar: &'a mut bool,
    input: &'a RefCell<Input>,
}

impl<W: Write> TerminalSession<'_, W> {
    fn load_initial_file(
        &mut self,
        browser: &mut Browser,
        save: &mut Arc<Save>,
    ) -> io::Result<Option<Exit>> {
        let input = self.input;
        if let Some(job) = browser.opening_file.take() {
            let mut queued = Vec::new();
            browser.closed_draft_message = Some("Loading…".into());
            self.paint(browser)?;
            while !job.is_finished() {
                #[cfg(unix)]
                if terminal_disconnected()? {
                    job.cancel();
                    return Ok(Some(Exit::Quit));
                }
                match execution::wait(input.borrow_mut().next(None))?? {
                    Err(exit) => {
                        job.cancel();
                        return Ok(Some(exit));
                    }
                    Ok(Some(Event::Key(key))) => {
                        if interrupt(key) || close_key(key) {
                            job.cancel();
                            return Ok(Some(Exit::Quit));
                        }
                        queued.push(key);
                    }
                    Ok(Some(Event::Resize(..))) => {
                        self.paint(browser)?;
                    }
                    _ => {}
                }
            }
            let file = job.join()??;
            browser.closed_draft_message = None;
            browser.open_single_document(file.document, file.inspect)?;
            browser.loader = Some(Arc::new(move |_| (file.reload)()));
            *save = file.save;
            input.borrow_mut().early = queued;
        }
        Ok(None)
    }

    fn embedded_files(
        &mut self,
        browser: &mut Browser,
        load: &impl Fn(&str) -> io::Result<Document>,
        refresh: &mut Refresh<'_>,
        queued: &mut Vec<KeyEvent>,
    ) -> io::Result<Option<Exit>> {
        let mut next = browser.pending_file.take();
        while let Some(mut file) = next {
            if let EmbeddedFile::Settings(_, SettingsFile::File(_), keys) = &mut file {
                self.input.borrow_mut().early.append(keys);
            }
            let session = browser.embedded_session(file)?;
            let mut child = session.browser;
            let reload = session.reload;
            child.loader = Some(Arc::new(move |_| reload()));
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
                queued.extend(browser.apply(update, load));
                Ok(child_update)
            };
            let exit = self.event_loop(
                &mut child,
                &|_| Err(io::Error::other("Missing file loader")),
                &mut refresh_child,
                session.save,
            )?;
            if settings {
                browser.explorer = child.explorer;
            }
            browser.show_key_hints = child.show_key_hints;
            match exit {
                Exit::OpenProjectFile => {
                    browser.set_focus(crate::Focus::Explorer);
                    browser.enter(load);
                }
                Exit::CloseFile => {}
                _ => return Ok(Some(exit)),
            }
            next = child
                .pending_file
                .take()
                .or_else(|| browser.pending_file.take());
        }
        Ok(None)
    }

    fn event_loop(
        &mut self,
        browser: &mut Browser,
        load: &dyn Fn(&str) -> io::Result<Document>,
        refresh: &mut Refresh<'_>,
        mut save: Arc<Save>,
    ) -> io::Result<Exit> {
        let input = self.input;
        if let Some(exit) = self.load_initial_file(browser, &mut save)? {
            return Ok(exit);
        }
        let documents = RefCell::new(Documents::default());
        let loader = browser.loader.clone();
        let load = |path: &str| match &loader {
            Some(loader) => documents.borrow_mut().open(path, loader.clone()),
            None => load(path),
        };
        let mut frame = self.paint(browser)?;
        loop {
            if let Some(exit) = input.borrow_mut().exit.take() {
                return Ok(exit);
            }
            let mut queued = std::mem::take(&mut input.borrow_mut().early);
            let repaint = poll_documents(browser, &documents, &load, refresh, &mut queued)?;
            if browser.settings_scope.is_some()
                && matches!(browser.pending_file, Some(EmbeddedFile::Settings(..)))
            {
                return Ok(Exit::CloseFile);
            }
            if let Some(exit) = self.embedded_files(browser, &load, refresh, &mut queued)? {
                return Ok(exit);
            }
            let changed = poll_editors(browser, &load, &save, &mut queued);
            let resized = std::mem::take(&mut input.borrow_mut().resized);
            if resized {
                browser.resized();
            }
            if repaint || resized || changed || !queued.is_empty() {
                frame = self.paint(browser)?;
            }
            let mut handle = |browser: &mut Browser, key| {
                let exit = dispatch(browser, key, &frame, &documents, &load, &save);
                if exit.is_none() {
                    frame = self.paint(browser)?;
                }
                Ok(exit)
            };
            if let Some(exit) = replay(browser, queued, &mut handle)? {
                return Ok(exit);
            }
            if repaint
                || browser.pending_file.is_some()
                || input.borrow().resized
                || !input.borrow().early.is_empty()
                || input.borrow().exit.is_some()
            {
                continue;
            }
            #[cfg(unix)]
            if terminal_disconnected()? {
                return Ok(Exit::Quit);
            }
            let deadline = browser
                .confirmation
                .as_ref()
                .map(|(_, since)| browser.message_hold.saturating_sub(since.elapsed()));
            let event = match execution::wait(input.borrow_mut().next(deadline))?? {
                Ok(Some(event)) => event,
                Ok(None) => continue,
                Err(exit) => return Ok(exit),
            };
            match event {
                Event::Key(key) => {
                    if let Some(exit) = handle(browser, key)? {
                        return Ok(exit);
                    }
                }
                Event::Resize(_, _) => {
                    browser.resized();
                    frame = self.paint(browser)?;
                }
                _ => {}
            }
        }
    }

    fn paint(&mut self, browser: &Browser) -> io::Result<Paging> {
        let mut terminal = self.terminal.borrow_mut();
        let insert = browser.agent_draft_input().is_some()
            || browser.renaming_tag()
            || browser
                .property_cursor()
                .and_then(|cursor| cursor.draft.as_ref())
                .is_some_and(|draft| draft.vim_insert());
        if insert != *self.bar {
            let style = if insert {
                SetCursorStyle::SteadyBar
            } else {
                SetCursorStyle::DefaultUserShape
            };
            queue!(terminal.backend_mut(), style)?;
            *self.bar = insert;
        }
        let mut paging = Paging::default();
        terminal.draw(|frame| paging = render::draw(frame, browser))?;
        Ok(paging)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Screen,
        tests::{files, scanned_document},
    };

    #[test]
    fn pending_lookup_shows_edited_input_after_resize() -> Result<(), std::convert::Infallible> {
        use ratatui::backend::TestBackend;

        let mut terminal = Terminal::new(TestBackend::new(80, 20))?;
        let mut keys = Vec::new();
        terminal.draw(|frame| draw_lookup(frame, &keys))?;
        for key in [
            KeyCode::Char('a'),
            KeyCode::Char('b'),
            KeyCode::Backspace,
            KeyCode::Char('c'),
        ] {
            queue_lookup_key(&mut keys, key.into());
        }
        terminal.backend_mut().resize(40, 10);
        terminal.draw(|frame| draw_lookup(frame, &keys))?;
        let view = terminal.backend().to_string();
        assert!(
            view.contains("Queued input: ac") && view.contains("Esc cancel"),
            "{view}"
        );
        assert_eq!(keys.len(), 2);
        Ok(())
    }

    #[test]
    fn release_events_never_reach_live_or_buffered_input() {
        let mut key = KeyEvent::from(KeyCode::Char('q'));
        key.kind = KeyEventKind::Release;
        assert!(input_event(Event::Key(key)).is_none());
        key.kind = KeyEventKind::Repeat;
        assert_eq!(input_event(Event::Key(key)), Some(Event::Key(key)));
    }

    #[test]
    fn refresh_during_tag_lookup_revalidates_the_page_and_replays_input_once() {
        use crate::tag_outline::tests as tags;
        let (mut browser, saved) = tags::browser();
        let docs = RefCell::new(Documents::default());
        let load = |path: &str| docs.borrow_mut().open(path, Arc::new(tags::load));
        for key in "t#reviewer".chars() {
            browser.key(KeyCode::Char(key), 25, false, &load);
        }
        browser.key(KeyCode::Enter, 25, false, &load);
        assert!(browser.reading_tag_choices());
        browser.apply(BrowserUpdate::Files(files(None)), &load);
        let start = Instant::now();
        while browser.reading_tag_choices() {
            let keys = docs.borrow_mut().complete(&mut browser);
            for key in keys.into_iter().flatten() {
                browser.key(key.code, 25, false, &tags::load);
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
        assert_eq!(*saved.lock().expect("writes"), ["assign reviewer"]);
        assert!(docs.borrow_mut().complete(&mut browser).is_none());
    }

    #[test]
    fn leaving_the_loading_outline_discards_its_keys_even_if_focus_returns() {
        let docs = RefCell::new(Documents::default());
        let load = |path: &str| {
            docs.borrow_mut().open(
                path,
                Arc::new(|name| Ok(scanned_document("markdown", name, String::new(), &[]))),
            )
        };
        let save: Arc<Save> = Arc::new(|_, _, _| Err(io::Error::other("unexpected save")));
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [KeyCode::Char('j'), KeyCode::BackTab, KeyCode::BackTab] {
            dispatch(
                &mut browser,
                key.into(),
                &Paging::default(),
                &docs,
                &load,
                &save,
            );
        }
        assert_eq!(browser.focus, crate::Focus::Outline);
        assert!(docs.borrow().file.as_ref().expect("open").keys.is_empty());
    }

    #[test]
    fn keys_after_settings_cannot_edit_the_previous_document() {
        use crate::tests::editing_document;
        let mut browser = Browser::new(files(None));
        let load = |_: &str| editing_document("original");
        browser.enter(&load);
        browser.open_settings = Some(Arc::new(|_| Ok(SettingsFile::Missing("settings".into()))));
        let docs = RefCell::new(Documents::default());
        let save: Arc<Save> = Arc::new(|_, _, _| Err(io::Error::other("unexpected save")));
        let keys = "SjeX".chars().map(KeyCode::Char).chain([KeyCode::Enter]);
        for key in keys {
            assert!(
                dispatch(
                    &mut browser,
                    key.into(),
                    &Paging::default(),
                    &docs,
                    &load,
                    &save
                )
                .is_none()
            );
        }
        assert!(browser.opening_settings.is_some());
        assert!(browser.property_cursor().is_none());
        assert!(matches!(browser.screen(), Some(Screen::Outline(page)) if page.tree.selected == 0));
        assert!(
            dispatch(
                &mut browser,
                KeyCode::Esc.into(),
                &Paging::default(),
                &docs,
                &load,
                &save
            )
            .is_none()
        );
        assert!(browser.opening_settings.is_none());
        assert!(!browser.settings_ready());
    }

    #[test]
    fn closing_a_property_after_save_waits_for_the_restored_cursor() {
        use crate::tests::editing_document;
        use KeyCode::{Char, Down, Enter, Tab};

        let mut browser = Browser::new(files(None));
        let initial = |_: &str| editing_document("old");
        browser.enter(&initial);
        for key in [Down, Tab, Down, Char('e')] {
            browser.key(key, 4, false, &initial);
        }
        browser.handle_key(
            Enter.into(),
            &Paging::default(),
            &initial,
            |target, _, _| {
                let (sender, receiver) = mpsc::channel();
                sender
                    .send(Ok(Some(target.node.clone())))
                    .expect("receiver");
                Ok(receiver)
            },
        );
        let docs = RefCell::new(Documents::default());
        let load = |path: &str| {
            docs.borrow_mut().open(
                path,
                Arc::new(|_| {
                    let mut doc = editing_document("new")?;
                    doc.declarations.insert((1, 2), "deadline".into());
                    Ok(doc)
                }),
            )
        };
        assert!(browser.poll_save(&load));
        let save: Arc<Save> = Arc::new(|_, _, _| Err(io::Error::other("unexpected save")));
        let close = KeyEvent::from(Char('q'));
        assert!(dispatch(&mut browser, close, &Paging::default(), &docs, &load, &save).is_none());
        let start = Instant::now();
        let keys = loop {
            if let Some(keys) = docs.borrow_mut().complete(&mut browser) {
                break keys;
            }
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        };
        assert_eq!(keys, [close]);
        assert!(browser.property_cursor().is_some());
        assert!(dispatch(&mut browser, close, &Paging::default(), &docs, &load, &save).is_none());
        assert!(browser.property_cursor().is_none());
    }

    #[test]
    fn completed_would_block_is_a_visible_load_failure() {
        let docs = RefCell::new(Documents::default());
        let mut browser = Browser::new(files(None));
        browser.enter(&|path| {
            docs.borrow_mut().open(
                path,
                Arc::new(|_| Err(io::Error::new(io::ErrorKind::WouldBlock, "source busy"))),
            )
        });
        let start = Instant::now();
        while docs.borrow_mut().complete(&mut browser).is_none() {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::yield_now();
        }
        assert!(
            matches!(browser.screen(), Some(Screen::Unavailable {message, ..}) if message == "source busy")
        );
        assert!(docs.borrow().file.is_none());
    }

    #[test]
    fn obsolete_open_cannot_replace_document_or_replay_input() -> io::Result<()> {
        for late_error in [false, true] {
            let (started, waiting) = mpsc::channel();
            let (returned, finished) = mpsc::channel();
            let release = Arc::new(tokio::sync::Notify::new());
            let resume = release.clone();
            let loader: Arc<Loader> = Arc::new(move |path| {
                if path == "slow.rs" {
                    started.send(()).expect("announce open");
                    execution::wait(resume.notified()).expect("worker can suspend");
                    returned.send(()).expect("announce return");
                    if late_error {
                        return Err(io::Error::other("obsolete"));
                    }
                }
                Ok(scanned_document("markdown", path, String::new(), &[]))
            });
            let mut docs = Documents::default();
            let mut browser = Browser::new(files(None));
            assert!(docs.open("slow.rs", loader.clone()).is_err());
            waiting
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            docs.file
                .as_mut()
                .expect("pending")
                .keys
                .push(KeyCode::Char('e').into());
            let docs = RefCell::new(docs);
            browser.enter(&|path| docs.borrow_mut().open(path, loader.clone()));
            let mut docs = docs.into_inner();
            let start = Instant::now();
            loop {
                if let Some(keys) = docs.complete(&mut browser) {
                    assert!(keys.is_empty());
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(3));
                std::thread::yield_now();
            }
            release.notify_one();
            finished
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            assert!(docs.complete(&mut browser).is_none());
            assert!(matches!(browser.screen(), Some(Screen::Outline(_))));
            assert_eq!(browser.open_path(), Some("notes.md"));
            assert!(browser.focus == crate::Focus::Outline);
        }
        Ok(())
    }
}
