//! Review one project operation in the terminal while the host works on a background thread.

mod action_list;
mod agent;
mod display;
#[cfg(test)]
mod tests;

use std::io;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

use action_list::ActionList;
pub use agent::{
    AgentFeedback, AgentPlan, AgentReply, AgentRequest, CommittedAgentEdit, HostedAgent,
};
use ardent_core::actions::{Created, PropertyAction, SourceActions};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::create::arguments::Arguments;
use crate::keymap::Context;
use crate::{Action, Browser, Document, OpenFile, Screen, render::Paging};

type Actions = Arc<Mutex<dyn SourceActions + Send>>;

struct Worker {
    status: mpsc::Receiver<String>,
    result: JoinHandle<io::Result<Stage>>,
    writing: bool,
}

enum Stage {
    Prompt,
    Clarify {
        question: String,
        observed_revisions: std::collections::BTreeMap<String, String>,
    },
    Waiting,
    Review(AgentPlan),
    Properties(Vec<PropertyAction>, usize),
    LoadingActions,
    Available(ActionList),
    Value(PropertyAction),
    Saved(Created),
    Refresh(String),
    Updated(String),
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DialogKind {
    Agent,
    Actions,
    Property,
}

pub(super) struct Dialog {
    kind: DialogKind,
    request: AgentRequest,
    stage: Stage,
    input: Arguments,
    log: Vec<String>,
    scroll: usize,
    pub(super) minimized: bool,
    worker: Option<Worker>,
    lifetime: Option<Arc<()>>,
}

impl Dialog {
    fn command(&self) -> Action {
        match self.kind {
            DialogKind::Agent => Action::AskAgent,
            DialogKind::Property => Action::SetProperty,
            DialogKind::Actions => Action::ShowActions,
        }
    }

    pub(super) fn ready_command(&self) -> Option<Action> {
        (self.minimized && self.worker.is_none()).then(|| self.command())
    }

    fn new(kind: DialogKind, request: AgentRequest) -> Self {
        Self {
            kind,
            request,
            stage: Stage::Prompt,
            input: Arguments {
                values: vec![String::new()],
                focus: 0,
                caret: 0,
                selected: false,
            },
            log: Vec::new(),
            scroll: 0,
            minimized: false,
            worker: None,
            lifetime: Some(Arc::new(())),
        }
    }

    fn work(
        &mut self,
        writing: bool,
        status: &str,
        job: impl FnOnce(&AgentFeedback) -> io::Result<Stage> + Send + 'static,
    ) {
        let Some(lifetime) = &self.lifetime else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let feedback = AgentFeedback {
            messages: tx,
            lifetime: Arc::downgrade(lifetime),
        };
        if !matches!(self.stage, Stage::Refresh(_)) {
            self.log.clear();
        }
        self.log.push(status.into());
        self.stage = Stage::Waiting;
        self.scroll = 0;
        match thread::Builder::new()
            .name("outline-dialog".into())
            .spawn(move || {
                if !feedback.active() {
                    return Err(io::Error::other("Cancelled"));
                }
                job(&feedback)
            }) {
            Ok(result) => {
                self.worker = Some(Worker {
                    status: rx,
                    result,
                    writing,
                })
            }
            Err(error) => {
                self.log.push(error.to_string());
                self.stage = Stage::Done;
            }
        }
    }

    fn explain(&mut self, actions: Actions) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        self.work(false, "Loading available actions…", move |_| {
            let mut host = actions
                .lock()
                .map_err(|_| io::Error::other("Source actions unavailable"))?;
            let available = host.available(&target, &revision)?;
            Ok(Stage::Available(ActionList::new(&target, available)))
        });
        if self.worker.is_some() {
            self.stage = Stage::LoadingActions;
        }
    }

    fn discover(&mut self, actions: Actions) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        self.work(false, "Loading source properties…", move |_| {
            let available = actions
                .lock()
                .map_err(|_| io::Error::other("Source actions unavailable"))?
                .properties(&target, &revision)?;
            if available.is_empty() {
                return Err(io::Error::other("No source property actions on this node."));
            }
            Ok(Stage::Properties(available, 0))
        });
    }

    fn target_revision<'a>(&self, opened: Option<&'a OpenFile>) -> Option<&'a str> {
        let file = opened.filter(|file| file.path == self.request.file)?;
        let Screen::Outline(page) = &file.screen else {
            return None;
        };
        page.document
            .outline
            .nodes
            .iter()
            .any(|node| node.path == self.request.node_path)
            .then_some(page.document.action_revision.as_str())
    }

    fn plan(&mut self, agent: Arc<dyn HostedAgent>, opened: Option<&OpenFile>) {
        let answer = std::mem::take(&mut self.input.values[0]);
        match &mut self.stage {
            Stage::Prompt => {
                let Some(revision) = self.target_revision(opened) else {
                    self.log.push("The target is no longer available. Select a node and submit a new request.".into());
                    self.stage = Stage::Done;
                    return;
                };
                self.request.revision = revision.to_owned();
                self.request.prompt = answer;
            }
            Stage::Clarify {
                question,
                observed_revisions,
            } => {
                self.request.observed_revisions = std::mem::take(observed_revisions);
                self.request.clarifications.push((question.clone(), answer))
            }
            _ => return,
        }
        self.input.caret = 0;
        let request = self.request.clone();
        self.work(false, "Preparing plan…", move |feedback| {
            match agent.plan(request, feedback)? {
                AgentReply::Plan(plan) => Ok(Stage::Review(plan)),
                AgentReply::Clarify {
                    question,
                    observed_revisions,
                } => Ok(Stage::Clarify {
                    question,
                    observed_revisions,
                }),
            }
        });
    }

    fn save(&mut self, actions: Actions, action: PropertyAction) {
        let revision = self.request.revision.clone();
        let value = self.input.values[0].clone();
        self.work(true, "Setting source property…", move |feedback| {
            let mut service = actions
                .lock()
                .map_err(|_| io::Error::other("Source actions unavailable"))?;
            if !feedback.active() {
                return Err(io::Error::other("Cancelled"));
            }
            service
                .set(&action.node_path, &revision, &action.property, &value)
                .map(Stage::Saved)
        });
    }

    fn refresh(&mut self, actions: Actions, path: String) {
        self.work(true, "Retrying sync…", move |feedback| {
            let result = actions
                .lock()
                .map_err(|_| io::Error::other("Source actions unavailable"))?
                .refresh(&path);
            match result {
                Ok(()) => {
                    feedback.status(format!("Synced {path}"));
                    Ok(Stage::Updated(path))
                }
                Err(error) => {
                    feedback.status(format!("Sync failed: {error}"));
                    Ok(Stage::Refresh(path))
                }
            }
        });
    }

    fn poll(&mut self) -> (bool, bool) {
        let Some(worker) = &self.worker else {
            return (false, false);
        };
        let before = self.log.len();
        self.log.extend(worker.status.try_iter());
        if !worker.result.is_finished() {
            return (before != self.log.len(), false);
        }
        let Some(worker) = self.worker.take() else {
            return (false, false);
        };
        let result = worker
            .result
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("Project worker stopped")));
        self.log.extend(worker.status.try_iter());
        self.scroll = 0;
        self.stage = match result {
            Ok(Stage::Saved(created)) => {
                self.log
                    .push(format!("Source updated at {}", created.node_path));
                match created.refresh_error {
                    Some(error) => {
                        self.log.push(format!("Sync failed: {error}"));
                        Stage::Refresh(created.node_path)
                    }
                    None => Stage::Updated(created.node_path),
                }
            }
            Ok(next) => next,
            Err(error) => {
                self.log.push(error.to_string());
                match error
                    .get_ref()
                    .and_then(|e| e.downcast_ref::<CommittedAgentEdit>())
                {
                    Some(edit) => Stage::Refresh(edit.node_path.clone()),
                    None => Stage::Done,
                }
            }
        };
        (true, worker.writing)
    }
}

// Esc releases the dialog immediately. The browser owns cancelled jobs until their cleanup finishes.
#[derive(Default)]
pub(super) struct CancelledWorkers(Vec<JoinHandle<io::Result<Stage>>>);

impl Drop for CancelledWorkers {
    fn drop(&mut self) {
        for worker in self.0.drain(..) {
            let _ = worker.join();
        }
    }
}

impl Drop for Dialog {
    fn drop(&mut self) {
        self.lifetime.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.result.join();
        }
    }
}

impl Browser {
    pub(super) fn open_dialog(&mut self, command: Action) {
        if let Some(dialog) = &mut self.dialog
            && dialog.command() == command
        {
            dialog.minimized = false;
            return;
        }
        let mut next = if let Some(index) = self
            .background_dialogs
            .iter()
            .position(|d| d.command() == command)
        {
            self.background_dialogs.remove(index)
        } else if let Some(dialog) = self.new_dialog(command) {
            dialog
        } else {
            return;
        };
        next.minimized = false;
        if let Some(previous) = self.dialog.replace(next) {
            self.background_dialogs.push(previous);
        }
    }

    fn new_dialog(&self, command: Action) -> Option<Dialog> {
        let Screen::Outline(page) = self.screen()? else {
            return None;
        };
        let request = AgentRequest {
            file: self.open_path().unwrap_or_default().to_owned(),
            node_path: page.document.outline.nodes[page.tree.selected].path.clone(),
            revision: page.document.action_revision.clone(),
            prompt: String::new(),
            clarifications: Vec::new(),
            observed_revisions: Default::default(),
        };
        match command {
            Action::AskAgent if self.agent.is_some() => {
                Some(Dialog::new(DialogKind::Agent, request))
            }
            Action::ShowActions => self.actions.clone().map(|actions| {
                let mut dialog = Dialog::new(DialogKind::Actions, request);
                dialog.explain(actions);
                dialog
            }),
            Action::SetProperty => self.actions.clone().map(|actions| {
                let mut dialog = Dialog::new(DialogKind::Property, request);
                dialog.discover(actions);
                dialog
            }),
            _ => None,
        }
    }

    pub(super) fn poll_dialog(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        self.cancelled_dialogs.0.retain(|job| !job.is_finished());
        let mut changed = false;
        let mut wrote = false;
        let mut selected = None;
        for dialog in self.background_dialogs.iter_mut().chain(&mut self.dialog) {
            let (updated, written) = dialog.poll();
            changed |= updated;
            wrote |= written;
            if written
                && let Stage::Updated(path) = &dialog.stage
                && self
                    .opened
                    .as_ref()
                    .is_some_and(|file| file.path == dialog.request.file)
            {
                selected = Some(path.clone());
            }
        }
        if wrote && let Some(file) = self.opened.take() {
            self.reload(file, None, load);
            if let Some(path) = selected
                && let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen)
            {
                page.select_created(path);
            }
        }
        changed
    }

    pub(super) fn dialog_key(&mut self, key: KeyEvent, paging: &Paging) -> bool {
        let Some(dialog) = self.dialog.as_mut().filter(|d| !d.minimized) else {
            return false;
        };
        if dialog.kind == DialogKind::Actions
            && self.keymap.resolve(Context::Properties, key) == Some(Action::ToggleHints)
        {
            self.show_key_hints = !self.show_key_hints;
            return true;
        }
        let key = if let Stage::Available(list) = &mut dialog.stage {
            match self.keymap.resolve(Context::Properties, key) {
                Some(
                    action @ (Action::Next | Action::Previous | Action::Fold | Action::Unfold),
                ) => {
                    list.navigate(action);
                    dialog.scroll = 0;
                    return true;
                }
                Some(Action::PageDown) => KeyCode::PageDown.into(),
                Some(Action::PageUp) => KeyCode::PageUp.into(),
                _ if matches!(key.code, KeyCode::Esc | KeyCode::Char('q') | KeyCode::Enter) => key,
                _ => return true,
            }
        } else {
            key
        };
        let modifiers = key.modifiers - KeyModifiers::SHIFT;
        if !modifiers.is_empty() {
            if modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
                && matches!(
                    dialog.stage,
                    Stage::Prompt | Stage::Clarify { .. } | Stage::Value(_)
                )
                && matches!(key.code, KeyCode::Char(c) if !c.is_control())
            {
                dialog.input.edit(key.code);
            }
            return true;
        }
        let text_entry = matches!(dialog.stage, Stage::Prompt | Stage::Clarify { .. });
        let quit = key.code == KeyCode::Char('q')
            && (dialog.kind == DialogKind::Actions
                || (dialog.kind == DialogKind::Agent && !text_entry));
        if quit || key.code == KeyCode::Esc {
            if dialog.worker.as_ref().is_some_and(|worker| worker.writing) {
                if quit {
                    dialog.minimized = true;
                }
            } else {
                if let Some(worker) = dialog.worker.take() {
                    self.cancelled_dialogs.0.push(worker.result);
                }
                self.dialog = self.background_dialogs.pop();
            }
            return true;
        }
        match key.code {
            KeyCode::PageUp => {
                dialog.scroll = paging
                    .first_row
                    .unwrap_or(dialog.scroll)
                    .saturating_sub(paging.page_height.max(1));
                return true;
            }
            KeyCode::PageDown if paging.more => {
                dialog.scroll = paging
                    .first_row
                    .unwrap_or(dialog.scroll)
                    .saturating_add(paging.page_height.max(1));
                return true;
            }
            _ => {}
        }
        match (&mut dialog.stage, key.code) {
            (Stage::Prompt | Stage::Clarify { .. }, KeyCode::Enter) => {
                if !dialog.input.values[0].trim().is_empty()
                    && let Some(agent) = &self.agent
                {
                    dialog.plan(agent.clone(), self.opened.as_ref());
                }
            }
            (Stage::Properties(list, i), KeyCode::Down | KeyCode::Tab) => {
                *i = (*i + 1).min(list.len() - 1);
            }
            (Stage::Properties(_, i), KeyCode::Up | KeyCode::BackTab) => *i = i.saturating_sub(1),
            (Stage::Properties(list, i), KeyCode::Enter) => {
                dialog.stage = Stage::Value(list.remove(*i));
                dialog.scroll = 0;
            }
            (Stage::Value(_), KeyCode::Enter) => {
                if let Some(actions) = &self.actions
                    && let Stage::Value(action) = std::mem::replace(&mut dialog.stage, Stage::Done)
                {
                    dialog.save(actions.clone(), action);
                }
            }
            (Stage::Refresh(path), KeyCode::Enter) => {
                let path = path.clone();
                if let Some(actions) = &self.actions {
                    dialog.refresh(actions.clone(), path);
                }
            }
            (Stage::Prompt | Stage::Clarify { .. } | Stage::Value(_), key) => {
                dialog.input.edit(key);
            }
            (Stage::Review(_), KeyCode::Char('y' | 'Y'))
                if paging.page_height > 0 && paging.width > 0 =>
            {
                if let Stage::Review(plan) = std::mem::replace(&mut dialog.stage, Stage::Done) {
                    dialog.work(true, "Executing approved plan…", move |feedback| {
                        (plan.execute)(feedback)?;
                        feedback.status("Plan completed.");
                        Ok(Stage::Done)
                    });
                }
            }
            (Stage::Review(_), KeyCode::Char('n' | 'N'))
            | (Stage::Done | Stage::Updated(_) | Stage::Available(_), KeyCode::Enter) => {
                self.dialog = self.background_dialogs.pop()
            }
            (Stage::Waiting, KeyCode::Tab)
                if dialog.worker.as_ref().is_some_and(|worker| !worker.writing) =>
            {
                dialog.minimized = true;
            }
            _ => {}
        }
        true
    }
}
