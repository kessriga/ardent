use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ardent_core::actions::CreateSignature;
use crossterm::event::KeyCode::{self, Char, Down, Enter, Esc, Tab};

use super::*;
use crate::render::snapshot;
use crate::tests::{editing_document, files};

fn load(_: &str) -> io::Result<Document> {
    editing_document("tomorrow")
}

fn press(browser: &mut Browser, key: KeyCode) {
    browser.key(key, 5, false, &load);
}

fn finish(browser: &mut Browser) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while browser
        .dialog
        .as_ref()
        .is_some_and(|dialog| dialog.worker.is_some())
    {
        browser.poll_dialog(&load);
        assert!(Instant::now() < deadline, "worker did not finish");
        thread::yield_now();
    }
}

struct Agent(Arc<AtomicUsize>);

impl HostedAgent for Agent {
    fn plan(&self, request: AgentRequest, feedback: &AgentFeedback) -> io::Result<AgentReply> {
        assert_eq!(request.file, "notes.md");
        assert_eq!(request.node_path, "notes.md");
        assert_eq!(request.prompt, "reset");
        assert_eq!(request.revision, load("notes.md")?.action_revision);
        feedback.status("Reading project");
        let applied = Arc::clone(&self.0);
        AgentPlan::new(
            vec![
                "create rust.fn reset on notes.md".into(),
                "set declared-type u32 on step 1/return".into(),
            ],
            move |progress| {
                applied.fetch_add(1, Ordering::SeqCst);
                progress.status("Created notes.md#fn reset");
                Ok(())
            },
        )
        .map(AgentReply::Plan)
    }
}

#[test]
fn the_modal_requires_explicit_approval_of_the_displayed_plan_once() {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(writes.clone())));
    browser.enter(&load);
    for decision in [Char('n'), Esc, Char('q'), Char('y')] {
        press(&mut browser, Char('g'));
        for character in "reset".chars() {
            press(&mut browser, Char(character));
        }
        press(&mut browser, Enter);
        finish(&mut browser);
        let rows = snapshot(&browser, 68, 20).0.join("\n");
        assert!(rows.contains("• create rust.fn reset"));
        assert!(rows.contains("• set declared-type u32"));
        assert!(rows.contains("Accept this plan? [Y]es / [N]o"));
        press(&mut browser, Enter);
        assert_eq!(writes.load(Ordering::SeqCst), 0);
        press(&mut browser, decision);
        if decision == Char('y') {
            press(&mut browser, decision);
            finish(&mut browser);
            assert_eq!(writes.load(Ordering::SeqCst), 1);
            let rows = snapshot(&browser, 68, 20).0.join("\n");
            assert!(rows.contains("Created notes.md#fn reset"));
        } else {
            assert!(browser.dialog.is_none());
            assert_eq!(writes.load(Ordering::SeqCst), 0);
        }
    }
}

#[test]
fn a_short_review_can_page_through_steps_and_requires_room_for_approval() {
    use KeyCode::PageDown;
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(writes.clone())));
    browser.enter(&load);
    press(&mut browser, Char('g'));
    for key in "reset".chars() {
        press(&mut browser, Char(key));
    }
    press(&mut browser, Enter);
    finish(&mut browser);

    for (width, height) in [(40, 3), (12, 10)] {
        let (_, paging) = snapshot(&browser, width, height);
        browser.dialog_key(Char('Y').into(), &paging);
        assert!(matches!(
            browser.dialog.as_ref().expect("review").stage,
            Stage::Review(_)
        ));
    }
    let (rows, paging) = snapshot(&browser, 40, 4);
    let text = rows.join("\n");
    assert!(
        text.contains("• create rust.fn reset") && text.contains("Accept? Y/N"),
        "{text}"
    );
    let mut paging = paging;
    let mut second_step = false;
    for _ in 0..3 {
        assert!(paging.more);
        browser.dialog_key(PageDown.into(), &paging);
        let (rows, next) = snapshot(&browser, 40, 4);
        paging = next;
        if rows.join("\n").contains("• set declared-type u32") {
            second_step = true;
            break;
        }
    }
    assert!(second_step, "second step must be reachable");
    assert_eq!(writes.load(Ordering::SeqCst), 0);
    browser.dialog_key(Char('y').into(), &paging);
    finish(&mut browser);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}

#[test]
fn quitting_the_agent_preserves_typed_questions_and_approved_work() -> io::Result<()> {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
    browser.enter(&load);
    press(&mut browser, Char('g'));
    for c in "query".chars() {
        press(&mut browser, Char(c));
    }
    assert_eq!(
        browser.dialog.as_ref().expect("prompt").input.values[0],
        "query"
    );
    press(&mut browser, Esc);
    assert!(browser.dialog.is_none());

    press(&mut browser, Char('g'));
    let (release, waiting) = mpsc::channel();
    browser
        .dialog
        .as_mut()
        .expect("agent")
        .work(true, "Executing", move |_| {
            waiting
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            Ok(Stage::Done)
        });
    press(&mut browser, Char('q'));
    assert!(browser.dialog.as_ref().expect("approved work").minimized);
    release.send(()).map_err(io::Error::other)?;
    finish(&mut browser);
    press(&mut browser, Char('g'));
    assert!(matches!(
        browser.dialog.as_ref().expect("outcome").stage,
        Stage::Done
    ));
    press(&mut browser, Char('q'));
    assert!(browser.dialog.is_none());
    Ok(())
}

struct Properties(Arc<AtomicUsize>);

struct FailsAfterCommit(Arc<AtomicUsize>);

impl HostedAgent for FailsAfterCommit {
    fn plan(&self, _: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        let writes = self.0.clone();
        AgentPlan::new(
            vec!["create reset".into(), "set its return type".into()],
            move |feedback| {
                writes.fetch_add(2, Ordering::SeqCst);
                feedback.status("Step 1 completed: notes.md#fn reset");
                Err(io::Error::other(CommittedAgentEdit {
                    step: 2,
                    node_path: "notes.md#fn reset/return".into(),
                    error: "busy".into(),
                }))
            },
        )
        .map(AgentReply::Plan)
    }
}

#[test]
fn committed_agent_step_retries_sync_and_keeps_completed_steps_visible() {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(FailsAfterCommit(writes.clone())));
    browser.actions = Some(Arc::new(Mutex::new(Properties(writes.clone()))));
    browser.enter(&load);
    for key in [Char('g'), Char('a'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    press(&mut browser, Char('y'));
    finish(&mut browser);
    let before = snapshot(&browser, 85, 22).0.join("\n");
    assert!(before.contains("Step 2 wrote notes.md#fn reset/return. Sync failed: busy"));
    assert!(before.contains("Enter retry sync"));
    press(&mut browser, Enter);
    finish(&mut browser);
    let after = snapshot(&browser, 85, 22).0.join("\n");
    assert!(after.contains("Step 1 completed: notes.md#fn reset"));
    assert!(after.contains("Synced notes.md#fn reset/return"));
    assert_eq!(writes.load(Ordering::SeqCst), 2);
}

struct WaitingAgent(Mutex<mpsc::Receiver<()>>);

impl HostedAgent for WaitingAgent {
    fn plan(&self, request: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        self.0
            .lock()
            .expect("wait for selection change")
            .recv()
            .expect("continue");
        AgentPlan::new(vec![format!("create on {}", request.node_path)], |_| Ok(()))
            .map(AgentReply::Plan)
    }
}

#[test]
fn browsing_during_planning_preserves_the_request_selection() {
    let (release, wait) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(WaitingAgent(Mutex::new(wait))));
    browser.enter(&load);
    for key in [Char('g'), Char('a'), Enter, Tab, Down] {
        press(&mut browser, key);
    }
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert_ne!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md"
    );
    browser.actions = Some(Arc::new(Mutex::new(Properties(Arc::new(
        AtomicUsize::new(0),
    )))));
    press(&mut browser, Char('a'));
    release.send(()).expect("continue planning");
    finish(&mut browser);
    assert!(matches!(
        browser.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Available(_))
    ));
    press(&mut browser, Char('q'));
    assert!(
        browser
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.minimized)
    );
    finish(&mut browser);
    let rows = snapshot(&browser, 68, 20).0.join("\n");
    assert!(!rows.contains("Accept this plan?"));
    press(&mut browser, Char('y'));
    assert!(matches!(
        browser.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Review(_))
    ));
    press(&mut browser, Char('g'));
    let rows = snapshot(&browser, 68, 20).0.join("\n");
    assert!(rows.contains("Target: notes.md"));
    assert!(rows.contains("• create on notes.md"));
    press(&mut browser, Esc);
    assert!(browser.dialog.is_none());
}

#[test]
fn minimized_operations_finish_and_reopen_with_their_own_shortcuts() {
    use ardent_core::config::BrowserPreferences;
    let preferences = BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {outline: {ask_agent: G, set_property: S}}}",
    )
    .expect("custom shortcuts");
    let mut browser = crate::configured(files(None), Default::default(), Ok(preferences));
    let (release, wait) = mpsc::channel();
    browser.agent = Some(Arc::new(WaitingAgent(Mutex::new(wait))));
    browser.actions = Some(Arc::new(Mutex::new(Properties(Arc::new(
        AtomicUsize::new(0),
    )))));
    browser.enter(&load);
    for key in [Char('S'), Tab, Char('G'), Char('x'), Enter, Tab, Char('a')] {
        press(&mut browser, key);
    }
    release.send(()).expect("finish planning");
    let deadline = Instant::now() + Duration::from_secs(3);
    while browser
        .background_dialogs
        .iter()
        .any(|d| d.worker.is_some())
        || browser.dialog.as_ref().is_some_and(|d| d.worker.is_some())
    {
        browser.poll_dialog(&load);
        assert!(Instant::now() < deadline);
        thread::yield_now();
    }
    press(&mut browser, Char('q'));
    let status = snapshot(&browser, 120, 20).0.join("\n");
    assert!(status.contains("Agent request ready. Press G"), "{status}");
    assert!(
        status.contains("Source properties ready. Press S"),
        "{status}"
    );
    press(&mut browser, Char('S'));
    assert!(matches!(
        browser.dialog.as_ref().expect("properties").stage,
        Stage::Properties(..)
    ));
    press(&mut browser, Esc);
    press(&mut browser, Char('G'));
    assert!(matches!(
        browser.dialog.as_ref().expect("plan").stage,
        Stage::Review(_)
    ));
}

impl SourceActions for Properties {
    fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
        Ok(vec![])
    }
    fn create(&mut self, _: &str, _: &str, _: &str, _: &[String]) -> io::Result<Created> {
        Err(io::Error::other("unexpected create"))
    }
    fn properties(&mut self, _: &str, _: &str) -> io::Result<Vec<PropertyAction>> {
        Ok(vec![PropertyAction {
            node_path: "notes.md#fn reset/return".into(),
            property: "declared-type".into(),
            constraint: "Rust type".into(),
        }])
    }
    fn set(&mut self, node: &str, rev: &str, property: &str, value: &str) -> io::Result<Created> {
        assert_eq!(
            (node, property, value),
            ("notes.md#fn reset/return", "declared-type", "u32")
        );
        assert_eq!(rev, load("notes.md")?.action_revision);
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Created {
            node_path: node.into(),
            refresh_error: Some("busy".into()),
        })
    }
    fn refresh(&mut self, path: &str) -> io::Result<()> {
        assert_eq!(path, "notes.md#fn reset/return");
        Ok(())
    }
}

#[test]
fn the_property_action_uses_its_discovered_target_and_can_retry_only_sync() {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Properties(writes.clone()))));
    browser.enter(&load);
    press(&mut browser, Down);
    press(&mut browser, Char('s'));
    finish(&mut browser);
    assert!(
        snapshot(&browser, 70, 18)
            .0
            .join("\n")
            .contains("set declared-type on notes.md#fn reset/return")
    );
    for key in [Tab, Enter, Char('u'), Char('3'), Char('2'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    assert!(
        snapshot(&browser, 70, 18)
            .0
            .join("\n")
            .contains("Enter retry sync")
    );
    press(&mut browser, Enter);
    finish(&mut browser);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}

struct ClarifyingAgent;

impl HostedAgent for ClarifyingAgent {
    fn plan(&self, request: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        assert_eq!(request.prompt, "[reset]");
        assert_eq!(request.revision, "at submission");
        let question = "Which function?";
        if request.clarifications.is_empty() {
            return Ok(AgentReply::Clarify {
                question: question.into(),
                observed_revisions: [("other.rs".into(), "observed".into())].into(),
            });
        }
        assert_eq!(request.clarifications, [(question.into(), "q".into())]);
        assert_eq!(request.observed_revisions["other.rs"], "observed");
        AgentPlan::new(vec!["set visibility pub on one".into()], |_| Ok(())).map(AgentReply::Plan)
    }
}

#[test]
fn answers_a_question_before_reviewing_and_accepts_altgr_text() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ClarifyingAgent));
    browser.enter(&load);
    press(&mut browser, Char('g'));
    for word in ["reset", "q"] {
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        if word == "reset" {
            browser.dialog_key(KeyEvent::new(Char('['), altgr), &Paging::default());
        }
        for c in word.chars() {
            press(&mut browser, Char(c));
        }
        if word == "reset" {
            browser.dialog_key(KeyEvent::new(Char(']'), altgr), &Paging::default());
        }
        browser.refresh(files(None), &|path| {
            let mut doc = load(path)?;
            doc.action_revision = if word == "reset" {
                "at submission"
            } else {
                "during clarification"
            }
            .into();
            Ok(doc)
        });
        press(&mut browser, Enter);
        finish(&mut browser);
        let rows = snapshot(&browser, 68, 20).0.join("\n");
        if word == "reset" {
            assert!(rows.contains("Which function?"));
            assert!(!rows.contains("Accept this plan?"));
        } else {
            assert!(rows.contains("Accept this plan?"));
        }
    }
}

#[test]
fn losing_the_target_while_composing_does_not_submit_on_another_node() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ClarifyingAgent));
    browser.enter(&load);
    for key in [Down, Char('g'), Char('x')] {
        press(&mut browser, key);
    }
    browser.refresh(files(None), &|path| {
        let mut doc = load(path)?;
        doc.outline.nodes.truncate(1);
        Ok(doc)
    });
    press(&mut browser, Enter);
    let dialog = browser.dialog.as_ref().expect("feedback");
    assert!(matches!(dialog.stage, Stage::Done) && dialog.worker.is_none());
    assert!(
        dialog
            .log
            .last()
            .is_some_and(|line| line.contains("target is no longer available"))
    );
}

struct CancellableAgent(mpsc::Sender<()>, mpsc::Sender<()>);

impl HostedAgent for CancellableAgent {
    fn plan(&self, _: AgentRequest, feedback: &AgentFeedback) -> io::Result<AgentReply> {
        self.0.send(()).map_err(io::Error::other)?;
        while feedback.active() {
            thread::sleep(Duration::from_millis(1));
        }
        self.1.send(()).map_err(io::Error::other)?;
        Err(io::Error::other("Cancelled"))
    }
}

#[test]
fn quitting_waits_for_active_and_cancelled_planners_to_finish() -> io::Result<()> {
    for cancel_first in [false, true] {
        let (started, waiting) = mpsc::channel();
        let (stopped, done) = mpsc::channel();
        let mut browser = Browser::new(files(None));
        browser.agent = Some(Arc::new(CancellableAgent(started, stopped)));
        browser.enter(&load);
        for key in [Char('g'), Char('a'), Enter] {
            press(&mut browser, key);
        }
        waiting
            .recv_timeout(Duration::from_secs(3))
            .map_err(io::Error::other)?;
        if cancel_first {
            press(&mut browser, Char('q'));
        }
        drop(browser);
        done.try_recv().map_err(io::Error::other)?;
    }
    Ok(())
}

#[test]
fn action_dialog_pages_from_the_visible_row_after_a_resize() {
    use crate::keymap::Keymap;
    use ardent_core::actions::AvailableActions;
    use ardent_core::config::BrowserPreferences;
    use std::fmt::Write;

    let mut long = String::new();
    for index in 0..256 {
        write!(long, "{index:03} ").expect("write to string");
    }
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Properties(Arc::new(
        AtomicUsize::new(0),
    )))));
    browser.enter(&load);
    press(&mut browser, Char('a'));
    finish(&mut browser);
    let dialog = browser.dialog.as_mut().expect("action list");
    let target = "notes.md";
    dialog.request.node_path = target.into();
    let set = vec![PropertyAction {
        node_path: target.into(),
        property: "property".into(),
        constraint: long.clone(),
    }];
    dialog.stage = Stage::Available(ActionList::new(
        target,
        AvailableActions {
            revision: String::new(),
            create: vec![],
            set,
        },
    ));
    let prefs = BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {properties: {unfold: Ctrl+x}}}",
    )
    .expect("test bindings");
    browser.keymap = Keymap::new(&prefs).expect("valid bindings");
    let rows = snapshot(&browser, 120, 22).0.join("\n");
    assert!(!rows.contains("q/Esc close"));
    press(&mut browser, Char('?'));
    assert!(
        snapshot(&browser, 120, 22)
            .0
            .join("\n")
            .contains("│ jk move · h/Ctrl+x fold · q/Esc close")
    );
    press(&mut browser, KeyCode::Right);
    assert!(
        snapshot(&browser, 120, 22)
            .0
            .join("\n")
            .contains("▸ set property")
    );
    browser.dialog_key(
        KeyEvent::new(Char('x'), KeyModifiers::CONTROL),
        &Paging::default(),
    );
    for key in [Down, Down] {
        press(&mut browser, key);
    }
    let mut narrow = snapshot(&browser, 26, 10).1;
    while narrow.more {
        browser.dialog_key(KeyCode::PageDown.into(), &narrow);
        narrow = snapshot(&browser, 26, 10).1;
    }
    let (last, widened) = snapshot(&browser, 84, 10);
    assert!(last.iter().any(|row| row.contains("255")));
    assert!(!widened.more);
    browser.dialog_key(KeyCode::PageUp.into(), &widened);
    let (prior, page) = snapshot(&browser, 84, 10);
    assert_ne!(last, prior);
    assert!(page.more);
    browser.dialog_key(KeyCode::PageDown.into(), &page);
    assert_eq!(last, snapshot(&browser, 84, 10).0);
}

#[test]
fn action_window_keeps_its_target_in_the_title_and_q_closes_each_state() {
    use ardent_core::actions::AvailableActions;

    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Properties(Arc::new(
        AtomicUsize::new(0),
    )))));
    browser.enter(&load);
    let path = "src/nested/really_long_directory_name/engine.rs#fn reset";
    for stage in [
        Stage::LoadingActions,
        Stage::Available(ActionList::new(
            path,
            AvailableActions {
                revision: String::new(),
                create: vec![],
                set: vec![],
            },
        )),
        Stage::Done,
    ] {
        press(&mut browser, Char('a'));
        let dialog = browser.dialog.as_mut().expect("action list");
        dialog.request.node_path = path.into();
        dialog.stage = stage;
        let (rows, _) = snapshot(&browser, 96, 24);
        let title = rows
            .iter()
            .find(|row| row.contains("┌ Actions:"))
            .expect("action title");
        let (before, dialog) = title.split_once("┌ Actions:").expect("left border");
        let end = dialog.find('┐').expect("right border");
        assert_eq!(before.chars().count(), 18);
        assert_eq!(
            "┌ Actions:".chars().count() + dialog[..end].chars().count() + 1,
            60
        );
        assert!(title.contains("…") && title.contains("engine.rs#fn reset"));
        assert!(!rows.iter().any(|row| row.contains("Target:")));
        press(&mut browser, Char('q'));
        assert!(browser.dialog.is_none());
        assert_eq!(browser.open_path(), Some("notes.md"));
    }
}
