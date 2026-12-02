//! Review one project operation in the terminal while the host works on a background thread.

mod agent;
mod display;
#[cfg(test)]
mod tests;

use std::io;
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};

pub use agent::{
    AgentFeedback, AgentPlan, AgentReply, AgentRequest, CommittedAgentEdit, HostedAgent,
};
use ardent_core::actions::{Created, PropertyAction, SourceActions};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::create::arguments::Arguments;
use crate::{Action, Browser, Document, Screen, render::Paging};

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
    Available(Vec<String>),
    Value(PropertyAction),
    Saved(Created),
    Refresh(String),
    Updated(String),
    Done,
}

pub(super) struct Dialog {
    title: &'static str,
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
    pub(super) fn ready_in_background(&self) -> bool {
        self.minimized && self.worker.is_none()
    }

    fn new(title: &'static str, request: AgentRequest) -> Self {
        Self {
            title,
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
            let mut lines = Vec::new();
            let available = host.available(&target, &revision)?;
            for action in available.create {
                lines.push(format!("create {} on {target}", action.child_type));
                lines.push(format!(
                    "  child_type (required text): {}",
                    action.child_type
                ));
                for arg in action.arguments {
                    let required = if arg.required { "required" } else { "optional" };
                    let constraint = arg.constraint.map(|c| format!(": {c}")).unwrap_or_default();
                    lines.push(format!("  {} ({required} text){constraint}", arg.name));
                }
            }
            for action in available.set {
                lines.push(format!("set {} on {}", action.property, action.node_path));
                lines.push(format!("  property (required text): {}", action.property));
                lines.push(format!("  value (required text): {}", action.constraint));
            }
            if lines.is_empty() {
                lines.push("No source actions available on this node.".into());
            }
            Ok(Stage::Available(lines))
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

    fn plan(&mut self, agent: Arc<dyn HostedAgent>) {
        let answer = std::mem::take(&mut self.input.values[0]);
        match &mut self.stage {
            Stage::Prompt => self.request.prompt = answer,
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
        if command == Action::ShowActions && self.actions.is_none() {
            return;
        }
        if command != Action::ShowActions
            && let Some(dialog) = &mut self.dialog
        {
            dialog.minimized = false;
            return;
        }
        let Some(Screen::Outline(page)) = self.screen() else {
            return;
        };
        let request = AgentRequest {
            file: self.open_path().unwrap_or_default().to_owned(),
            node_path: page.document.outline.nodes[page.tree.selected].path.clone(),
            revision: page.document.action_revision.clone(),
            prompt: String::new(),
            clarifications: Vec::new(),
            observed_revisions: Default::default(),
        };
        if command == Action::ShowActions {
            self.background_dialog = self.dialog.take();
        }
        self.dialog = match command {
            Action::AskAgent if self.agent.is_some() => Some(Dialog::new("Ask agent", request)),
            Action::ShowActions => self.actions.clone().map(|actions| {
                let mut dialog = Dialog::new("Available source actions", request);
                dialog.explain(actions);
                dialog
            }),
            Action::SetProperty => self.actions.clone().map(|actions| {
                let mut dialog = Dialog::new("Set source property", request);
                dialog.discover(actions);
                dialog
            }),
            _ => None,
        };
    }

    pub(super) fn poll_dialog(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        self.cancelled_dialogs.0.retain(|job| !job.is_finished());
        let Some(dialog) = &mut self.dialog else {
            return false;
        };
        let (changed, wrote) = dialog.poll();
        if wrote && let Some(file) = self.opened.take() {
            let selected = match &dialog.stage {
                Stage::Updated(path) if file.path == dialog.request.file => Some(path.clone()),
                _ => None,
            };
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
        match key.code {
            KeyCode::Esc => {
                if dialog.worker.as_ref().is_none_or(|worker| !worker.writing) {
                    if let Some(worker) = dialog.worker.take() {
                        self.cancelled_dialogs.0.push(worker.result);
                    }
                    self.dialog = self.background_dialog.take();
                }
                return true;
            }
            KeyCode::PageUp => {
                dialog.scroll = dialog.scroll.saturating_sub(paging.page_height.max(1));
                return true;
            }
            KeyCode::PageDown if paging.more => {
                dialog.scroll = dialog.scroll.saturating_add(paging.page_height.max(1));
                return true;
            }
            _ => {}
        }
        match (&mut dialog.stage, key.code) {
            (Stage::Prompt | Stage::Clarify { .. }, KeyCode::Enter) => {
                if !dialog.input.values[0].trim().is_empty()
                    && let Some(agent) = &self.agent
                {
                    dialog.plan(agent.clone());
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
            (Stage::Review(_), KeyCode::Char('y' | 'Y')) => {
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
