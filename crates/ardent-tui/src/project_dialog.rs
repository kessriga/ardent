//! Review one project operation in the terminal while the host works on a background thread.

mod action_list;
mod agent;
mod conversation;
mod display;
mod review;
mod workspace;
pub(crate) use conversation::input_line;
pub(crate) use display::review_text;
pub(crate) use review::PlanOutline;
pub use review::PlanStep;
#[cfg(test)]
mod tests;

use ardent_execution::Job;
use std::cell::RefCell;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, TryLockError, mpsc};
#[cfg(test)]
use std::thread;
use std::time::Duration;

use action_list::{ActionList, Invocation};
pub use agent::{
    AgentFeedback, AgentPlan, AgentReply, AgentRequest, CommittedAgentEdit, ConversationTurn,
    HostedAgent, Speaker,
};
use ardent_core::actions::SourceActions;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::create::{Pick, arguments::Arguments};
use crate::keymap::Context;
use crate::message_bar::Bar;
use crate::{Action, Browser, Document, OpenFile, Screen, render::Paging};
use review::DecisionKeys;
use workspace::WorkspaceCommand;

type Actions = Arc<Mutex<dyn SourceActions + Send>>;

fn read_actions<'a>(
    host: &'a Actions,
    feedback: &AgentFeedback,
) -> io::Result<MutexGuard<'a, dyn SourceActions + Send + 'static>> {
    while feedback.active() {
        match host.try_lock() {
            Ok(actions) => return Ok(actions),
            Err(TryLockError::WouldBlock) => ardent_execution::sleep(Duration::from_millis(25))?,
            Err(TryLockError::Poisoned(_)) => {
                return Err(io::Error::other("Source actions unavailable"));
            }
        }
    }
    Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"))
}

struct Worker {
    status: mpsc::Receiver<agent::Progress>,
    result: Job<io::Result<Stage>>,
    writing: bool,
}

enum Stage {
    Prompt,
    Answer(String),
    Clarify {
        revision: String,
        question: String,
        observed_revisions: std::collections::BTreeMap<String, String>,
    },
    Waiting,
    Review(AgentPlan),
    LoadingActions,
    Available(ActionList),
    WorkspaceInputs(WorkspaceCommand),
    ConfirmDelete,
    Refresh(String, String),
    Failed(String),
    Updated(String),
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogKind {
    Agent,
    Actions,
}

enum Unread {
    Reply,
    Write,
}

pub(super) struct Dialog {
    kind: DialogKind,
    request: AgentRequest,
    stage: Stage,
    input: Arguments,
    retry: Option<Bar>,
    log: Vec<String>,
    transcript_rows: RefCell<display::TranscriptRows>,
    pub(super) scroll: usize,
    pub(super) error_scroll: usize,
    pub(super) minimized: bool,
    unread: Option<Unread>,
    worker: Option<Worker>,
    lifetime: Option<Arc<()>>,
}

fn document_revision<'a>(doc: &'a Document, request: &AgentRequest) -> Option<&'a str> {
    let owner = doc
        .outline
        .nodes
        .iter()
        .position(|node| node.path == request.node_path)?;
    if let Some(property) = &request.property {
        let rows = doc.properties.get(&owner)?;
        if !doc
            .declarations
            .range((owner, 0)..=(owner, usize::MAX))
            .any(|(&(_, row), key)| row < rows.len() && doc.declaration_for_row(key) == property)
        {
            return None;
        }
    }
    Some(&doc.action_revision)
}

impl Dialog {
    pub(super) fn prompting(&self) -> bool {
        matches!(self.stage, Stage::Prompt)
    }

    pub(super) fn problem(&self) -> Option<(&str, usize)> {
        let message = match &self.stage {
            Stage::Failed(error) | Stage::Refresh(_, error) => error,
            Stage::Available(list) => list.selected_problem()?,
            _ => return None,
        };
        Some((message, self.error_scroll))
    }

    fn resume_prompt(&mut self) {
        self.stage = Stage::Prompt;
        self.log.clear();
        self.scroll = usize::MAX;
    }

    fn reset_scroll(&mut self) {
        self.scroll = 0;
        self.error_scroll = 0;
    }

    fn command(&self) -> Action {
        match self.kind {
            DialogKind::Agent => Action::AskAgent,
            DialogKind::Actions => Action::ShowActions,
        }
    }

    pub(super) fn ready_command(&self) -> Option<Action> {
        (self.minimized && self.unread.is_some()).then(|| self.command())
    }

    fn new(kind: DialogKind, request: AgentRequest) -> Self {
        Self {
            kind,
            request,
            stage: Stage::Prompt,
            input: Arguments::text_field(),
            retry: None,
            unread: None,
            log: Vec::new(),
            transcript_rows: RefCell::default(),
            scroll: 0,
            error_scroll: 0,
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
        if !matches!(self.stage, Stage::Refresh(..)) {
            self.log.clear();
        }
        self.log.push(status.into());
        self.stage = Stage::Waiting;
        self.reset_scroll();
        if self.kind == DialogKind::Agent && writing {
            self.scroll = usize::MAX;
        }
        match ardent_execution::spawn(move || {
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
                self.stage = Stage::Failed(error.to_string());
            }
        }
    }

    fn load_actions(&mut self, actions: Actions, command: Action) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        self.work(false, "Loading available actions…", move |feedback| {
            let mut host = read_actions(&actions, feedback)?;
            if command == Action::Delete {
                let available = host.available(&target, &revision, &|| feedback.active())?;
                return if available.delete.as_deref() == Some(&target) {
                    Ok(Stage::ConfirmDelete)
                } else {
                    Err(io::Error::other("The selected subtree cannot be deleted."))
                };
            }
            let (available, choices) =
                host.action_choices(&target, &revision, &|| feedback.active())?;
            let mut list = ActionList::new(&target, available, choices);
            match host.refactorings(&target, &revision, &|| feedback.active()) {
                Ok(refactorings) => list.add_refactorings(refactorings),
                Err(error) => list.add_refactorings(vec![format!("Unavailable: {error}")]),
            }
            Ok(Stage::Available(list))
        });
        if self.worker.is_some() {
            self.stage = Stage::LoadingActions;
        }
    }

    fn unavailable_action(&mut self) {
        self.stage = Stage::Failed(
            "The selected action is no longer available. Reopen the action list.".into(),
        );
        self.reset_scroll();
    }

    fn target_revision<'a>(&self, opened: Option<&'a OpenFile>) -> Option<&'a str> {
        let file = opened.filter(|file| file.path == self.request.file)?;
        let Screen::Outline(page) = &file.screen else {
            return None;
        };
        document_revision(&page.document, &self.request)
    }

    fn refresh(&mut self, actions: Actions, path: String) {
        self.work(true, "Retrying sync…", move |feedback| {
            let result = ardent_execution::acquire(&*actions)?.refresh(&path);
            match result {
                Ok(()) => {
                    feedback.status(format!("Synced {path}"));
                    Ok(Stage::Updated(path))
                }
                Err(error) => Ok(Stage::Refresh(path, format!("Sync failed: {error}"))),
            }
        });
    }

    fn delete(&mut self, actions: Actions) {
        let target = self.request.node_path.clone();
        let revision = self.request.revision.clone();
        self.work(true, "Deleting subtree…", move |feedback| {
            let result = ardent_execution::acquire(&*actions)?.delete(&target, &revision)?;
            if let Some(error) = result.refresh_error {
                return Ok(Stage::Refresh(
                    result.node_path,
                    format!("Deleted {target}. Sync failed: {error}"),
                ));
            }
            feedback.status(format!("Deleted {target}"));
            Ok(Stage::Updated(result.node_path))
        });
    }

    fn poll(
        &mut self,
        selections: &mut Vec<String>,
        history: &mut Vec<ConversationTurn>,
    ) -> (bool, bool) {
        let Some(worker) = &self.worker else {
            return (false, false);
        };
        let before = self.log.len();
        let finished = worker.result.is_finished();
        let initial_selections = selections.len();
        for update in worker.status.try_iter() {
            self.log.push(update.message);
            selections.extend(update.selection);
        }
        if !finished {
            return (
                before != self.log.len(),
                selections.len() != initial_selections,
            );
        }
        let Some(worker) = self.worker.take() else {
            return (false, false);
        };
        let result = worker
            .result
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("Project worker stopped")));
        let reading_position = self.scroll;
        self.reset_scroll();
        self.stage = match result {
            Ok(next) => next,
            Err(error) => {
                match error
                    .get_ref()
                    .and_then(|e| e.downcast_ref::<CommittedAgentEdit>())
                {
                    Some(edit) => Stage::Refresh(edit.node_path.clone(), error.to_string()),
                    None => Stage::Failed(error.to_string()),
                }
            }
        };
        if !matches!(self.stage, Stage::Failed(_)) {
            self.retry = None;
        }
        self.unread = self.minimized.then_some(if worker.writing {
            Unread::Write
        } else {
            Unread::Reply
        });
        if self.kind == DialogKind::Agent {
            let text = match &self.stage {
                Stage::Answer(answer) => Some(answer.clone()),
                Stage::Clarify { question, .. } => Some(question.clone()),
                Stage::Review(plan) => Some(plan.outline.transcript()),
                _ => None,
            };
            if let Some(text) = text {
                history.push(ConversationTurn {
                    speaker: Speaker::Agent,
                    target: self.request.node_path.clone(),
                    property: self.request.property.clone(),
                    text,
                });
            }
            if worker.writing || matches!(self.stage, Stage::Answer(_) | Stage::Clarify { .. }) {
                self.scroll = reading_position;
            }
            if matches!(self.stage, Stage::Answer(_)) {
                self.stage = Stage::Prompt;
                self.log.clear();
            }
        }
        (true, worker.writing)
    }
}

// Esc releases the dialog immediately. The browser owns cancelled jobs until their cleanup finishes.
#[derive(Default)]
pub(super) struct CancelledWorkers(Vec<Job<io::Result<Stage>>>);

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
            if worker.writing {
                crate::writes::retain(move || match worker.result.join()?? {
                    Stage::Refresh(_, error) | Stage::Failed(error) => Err(io::Error::other(error)),
                    _ => Ok(()),
                });
            } else {
                worker.result.cancel();
                let _ = worker.result.join();
            }
        } else if matches!(self.unread, Some(Unread::Write))
            && let Stage::Refresh(_, error) | Stage::Failed(error) = &mut self.stage
        {
            let error = std::mem::take(error);
            crate::writes::retain(move || Err(io::Error::other(error)));
        }
    }
}

impl Browser {
    pub(super) fn open_dialog(&mut self, command: Action) {
        let restore = if command == Action::Delete {
            Action::ShowActions
        } else {
            command
        };
        if self
            .background_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.command() == restore)
        {
            std::mem::swap(&mut self.dialog, &mut self.background_dialog);
        }
        if let Some(dialog) = &mut self.dialog
            && dialog.command() == restore
        {
            if command == Action::Delete
                && matches!(
                    dialog.stage,
                    Stage::Done | Stage::Failed(_) | Stage::Updated(_)
                )
            {
                if let Some(next) = self.new_dialog(command) {
                    self.dialog = Some(next);
                }
            } else {
                dialog.minimized = false;
                dialog.unread = None;
                self.restore_failed_command();
            }
            return;
        }
        if let Some(next) = self.new_dialog(command) {
            self.background_dialog = self.dialog.replace(next);
        }
    }

    fn dialog_request(&self) -> Option<AgentRequest> {
        let Screen::Outline(page) = self.screen()? else {
            return None;
        };
        Some(AgentRequest {
            file: self.open_path().unwrap_or_default().to_owned(),
            node_path: page.document.outline.nodes[page.tree.selected].path.clone(),
            property: None,
            revision: page.document.action_revision.clone(),
            prompt: String::new(),
            history: Vec::new(),
            clarifications: Vec::new(),
            observed_revisions: Default::default(),
        })
    }

    fn new_dialog(&self, command: Action) -> Option<Dialog> {
        let request = self.dialog_request()?;
        match command {
            Action::AskAgent if self.agent.is_some() => {
                Some(Dialog::new(DialogKind::Agent, request))
            }
            Action::SemanticRename if self.actions.is_some() => {
                let Screen::Outline(page) = self.screen()? else {
                    return None;
                };
                let mut dialog = Dialog::new(DialogKind::Actions, request);
                dialog.stage = Stage::WorkspaceInputs(WorkspaceCommand::Rename(
                    page.document.node_commands(page.tree.selected)?,
                ));
                Some(dialog)
            }
            Action::ShowActions | Action::Delete => self.actions.clone().map(|actions| {
                let mut dialog = Dialog::new(DialogKind::Actions, request);
                dialog.load_actions(actions, command);
                dialog
            }),
            _ => None,
        }
    }

    fn restore_failed_command(&mut self) {
        if let Some(dialog) = &mut self.dialog
            && !dialog.minimized
            && let Stage::Failed(error) = &dialog.stage
            && let Some(bar) = dialog.retry.take()
        {
            let error = error.clone();
            self.dialog = self.background_dialog.take();
            self.restore_bar(Some(bar), error);
        }
    }

    pub(super) fn poll_dialog(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        self.cancelled_dialogs.0.retain(|job| !job.is_finished());
        let mut changed = false;
        let mut wrote = false;
        let mut selections = Vec::new();
        let mut follow = None;
        for dialog in self.background_dialog.iter_mut().chain(&mut self.dialog) {
            let previous = selections.len();
            let (updated, written) = dialog.poll(&mut selections, &mut self.conversation);
            changed |= updated;
            wrote |= written;
            if written && let Stage::Updated(path) = &dialog.stage {
                selections.push(path.clone());
            }
            if selections.len() > previous
                && self
                    .opened
                    .as_ref()
                    .is_some_and(|f| f.path == dialog.request.file)
            {
                follow = selections
                    .last()
                    .map(|p| ardent_core::outline::source_file(p));
            }
        }
        self.restore_failed_command();
        if wrote && let Some(file) = self.opened.take() {
            if let Some(destination) = follow
                && destination != file.path
                && self.list.file(&destination).is_some()
            {
                self.explorer.reveal(&destination);
                self.enter(load);
            }
            if self.opened.is_none() {
                self.reload(file, None, load);
            }
            let path = self.open_path().unwrap_or_default().to_owned();
            if let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen)
                && let Some(target) = selections
                    .into_iter()
                    .rev()
                    .find(|node| ardent_core::outline::source_file(node) == path)
            {
                page.select_created(target);
            }
        }
        changed
    }

    fn review_key(&mut self, key: KeyEvent, paging: &Paging) -> bool {
        let mut dialog = self.dialog.as_mut().filter(|d| !d.minimized);
        let (outline, scroll) = if let Some(dialog) = &mut dialog {
            let Stage::Review(plan) = &mut dialog.stage else {
                return false;
            };
            (&mut plan.outline, &mut dialog.scroll)
        } else {
            if self.pending_action.is_some() {
                return false;
            }
            let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen)
            else {
                return false;
            };
            let Some(review) = page.create.as_mut().and_then(|draft| draft.review_mut()) else {
                return false;
            };
            review
        };
        if let Some(action) = self.keymap.resolve(Context::Properties, key) {
            match action {
                Action::ViewText => self.text_viewer = outline.viewer(),
                Action::ToggleHints => self.show_key_hints = !self.show_key_hints,
                _ => {
                    outline.navigate(action, paging, scroll);
                }
            }
            return true;
        }
        if !(key.modifiers - KeyModifiers::SHIFT).is_empty() {
            return true;
        }
        let keys = DecisionKeys::new(&self.keymap);
        if matches!(key.code, KeyCode::Esc | KeyCode::Char('q')) || keys.rejects(key.code) {
            match dialog {
                Some(d) if d.kind == DialogKind::Agent => {
                    d.resume_prompt();
                    d.minimized = true;
                }
                Some(_) => self.dialog = self.background_dialog.take(),
                None => self.cancel_create(),
            }
        } else if key.kind == KeyEventKind::Press
            && key.modifiers.is_empty()
            && paging.page_height > 0
            && paging.width > 0
            && keys.accepts(key.code)
        {
            if let Some(dialog) = dialog {
                if let Stage::Review(plan) = std::mem::replace(&mut dialog.stage, Stage::Done) {
                    dialog.work(true, "Executing approved plan…", move |feedback| {
                        (plan.execute)(feedback)?;
                        feedback.status("Plan completed.");
                        Ok(Stage::Done)
                    });
                }
            } else {
                self.approve_create();
            }
        }
        true
    }

    pub(super) fn dialog_key(
        &mut self,
        key: KeyEvent,
        paging: &Paging,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> bool {
        if self.review_key(key, paging) {
            return true;
        }
        let Some(dialog) = self.dialog.as_mut().filter(|d| !d.minimized) else {
            return false;
        };
        if dialog.kind == DialogKind::Actions
            && !matches!(dialog.stage, Stage::WorkspaceInputs(_))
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
                    dialog.reset_scroll();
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
        if modifiers == KeyModifiers::CONTROL
            && key.code == KeyCode::Char('g')
            && matches!(dialog.stage, Stage::Clarify { .. })
        {
            dialog.input = Arguments::text_field();
            dialog.resume_prompt();
            dialog.minimized = true;
            return true;
        }
        if !modifiers.is_empty() {
            if modifiers == (KeyModifiers::CONTROL | KeyModifiers::ALT)
                && matches!(
                    dialog.stage,
                    Stage::Prompt | Stage::Clarify { .. } | Stage::WorkspaceInputs(_)
                )
                && matches!(key.code, KeyCode::Char(c) if !c.is_control())
            {
                dialog.input.edit(key.code);
            }
            return true;
        }
        let text_entry = matches!(dialog.stage, Stage::Prompt | Stage::Clarify { .. });
        let quit = key.code == KeyCode::Char('q')
            && !matches!(dialog.stage, Stage::WorkspaceInputs(_))
            && (dialog.kind == DialogKind::Actions || !text_entry);
        if dialog.kind == DialogKind::Agent && (quit || key.code == KeyCode::Esc) {
            if quit && dialog.worker.as_ref().is_some_and(|worker| !worker.writing) {
                dialog.lifetime = Some(Arc::new(()));
                if let Some(worker) = dialog.worker.take() {
                    worker.result.cancel();
                    self.cancelled_dialogs.0.push(worker.result);
                }
                dialog.resume_prompt();
            }
            if quit
                && matches!(
                    dialog.stage,
                    Stage::Refresh(..) | Stage::Done | Stage::Failed(_) | Stage::Updated(_)
                )
            {
                dialog.resume_prompt();
            }
            dialog.minimized = true;
            return true;
        }
        if quit || key.code == KeyCode::Esc {
            if dialog.worker.as_ref().is_some_and(|worker| worker.writing) {
                if quit {
                    dialog.minimized = true;
                }
            } else {
                if let Some(worker) = dialog.worker.take() {
                    worker.result.cancel();
                    self.cancelled_dialogs.0.push(worker.result);
                }
                self.dialog = self.background_dialog.take();
            }
            return true;
        }
        let history_start = paging.first_row.unwrap_or(dialog.scroll);
        if let Some(error) = &paging.dialog_error {
            match (key.code, error.next) {
                (KeyCode::PageDown, Some(next)) => {
                    dialog.error_scroll = next;
                    return true;
                }
                (KeyCode::PageUp, _) if history_start == 0 || paging.page_height == 0 => {
                    dialog.error_scroll = error.previous;
                    return true;
                }
                _ => {}
            }
        }
        match key.code {
            KeyCode::PageUp => {
                dialog.scroll = history_start.saturating_sub(paging.page_height);
                return true;
            }
            KeyCode::PageDown if paging.more => {
                dialog.scroll = history_start.saturating_add(paging.page_height);
                return true;
            }
            _ => {}
        }
        match (&mut dialog.stage, key.code) {
            (Stage::Available(list), KeyCode::Enter) => {
                let Some(invocation) = list.selected_invocation().cloned() else {
                    return true;
                };
                let (node, choice) = match invocation {
                    Invocation::Workspace(offer) => {
                        if let Some(actions) = self.actions.clone() {
                            dialog.start_workspace(WorkspaceCommand::Offered(offer), actions, &[]);
                        }
                        return true;
                    }
                    Invocation::Close => {
                        self.dialog = self.background_dialog.take();
                        return true;
                    }
                    Invocation::Move(placement) => {
                        if dialog.target_revision(self.opened.as_ref())
                            != Some(&dialog.request.revision)
                        {
                            dialog.unavailable_action();
                            return true;
                        }
                        let node = dialog.request.node_path.clone();
                        let revision = dialog.request.revision.clone();
                        self.dialog = self.background_dialog.take();
                        self.start_move(node, revision, placement);
                        return true;
                    }
                    Invocation::Delete => {
                        dialog.stage = Stage::ConfirmDelete;
                        dialog.reset_scroll();
                        return true;
                    }
                    Invocation::Create { parent, child_type } => {
                        (parent, Pick::ChildType(child_type))
                    }
                    Invocation::SetProperty { node, property } => (node, Pick::Property(property)),
                };
                let request = &dialog.request;
                let page = self
                    .opened
                    .as_mut()
                    .filter(|file| file.path == request.file)
                    .and_then(|file| match &mut file.screen {
                        Screen::Outline(page)
                            if page.document.action_revision == request.revision =>
                        {
                            Some(page)
                        }
                        _ => None,
                    });
                if page.is_some_and(|page| {
                    page.tree.show_hidden_target(&page.document.outline, &node);
                    page.tree.reveal(&page.document.outline, &node)
                }) {
                    let revision = request.revision.clone();
                    self.dialog = self.background_dialog.take();
                    self.set_focus(crate::Focus::Outline);
                    self.start_picked_action(node, revision, choice);
                } else {
                    dialog.unavailable_action();
                }
            }
            (Stage::WorkspaceInputs(command), KeyCode::Enter) => {
                if dialog.input.choose()
                    && let Some(actions) = self.actions.clone()
                {
                    let command = command.clone();
                    dialog.preview_workspace(command, actions);
                }
            }
            (Stage::WorkspaceInputs(_), key) => {
                if dialog.input.choices.is_empty()
                    || !matches!(key, KeyCode::Tab | KeyCode::BackTab)
                {
                    dialog.input.edit(key);
                }
            }
            (Stage::ConfirmDelete, KeyCode::Char('y' | 'Y'))
                if paging.page_height > 0 && paging.width > 0 && !paging.more =>
            {
                if let Some(actions) = &self.actions {
                    dialog.delete(actions.clone());
                }
            }
            (Stage::Prompt | Stage::Clarify { .. }, KeyCode::Enter) => {
                if !dialog.input.values[0].trim().is_empty()
                    && let Some(agent) = &self.agent
                {
                    dialog.plan(
                        agent.clone(),
                        self.opened.as_ref(),
                        &mut self.conversation,
                        self.loader.clone(),
                        load,
                    );
                }
            }
            (Stage::Refresh(path, _), KeyCode::Enter) => {
                let path = path.clone();
                if let Some(actions) = &self.actions {
                    dialog.refresh(actions.clone(), path);
                }
            }
            (Stage::Prompt | Stage::Clarify { .. }, key) => {
                dialog.input.edit(key);
            }
            (Stage::Done | Stage::Failed(_) | Stage::Updated(_), KeyCode::Enter)
                if dialog.kind == DialogKind::Agent =>
            {
                dialog.resume_prompt();
            }
            (Stage::ConfirmDelete, KeyCode::Char('n' | 'N'))
            | (Stage::Done | Stage::Failed(_) | Stage::Updated(_), KeyCode::Enter) => {
                self.dialog = self.background_dialog.take()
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
