use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use ardent_core::actions::{CreateSignature, Created, PropertyAction};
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
    finish_with(browser, &load);
}

fn finish_with(browser: &mut Browser, load: &impl Fn(&str) -> io::Result<Document>) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while browser
        .dialog
        .as_ref()
        .is_some_and(|dialog| dialog.worker.is_some())
    {
        browser.poll_dialog(load);
        assert!(Instant::now() < deadline, "worker did not finish");
        thread::yield_now();
    }
}

struct Agent(Arc<AtomicUsize>);

#[test]
fn outline_previews_exact_workspace_replacements_and_approves_once() -> io::Result<()> {
    use ardent_core::actions::{
        ActionId, ActionParameter, ActionPreview, AvailableActions, PreviewRequest, ReviewedMove,
        ReviewedReplacement, WorkspaceActionOffer,
    };

    use ardent_core::view::FieldValue;

    #[derive(Default)]
    struct Provider {
        disabled: bool,
        rename_lookups: usize,
        previews: usize,
        writes: usize,
        cancelled: bool,
        pause: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
    }

    impl SourceActions for Provider {
        fn available(
            &mut self,
            node: &str,
            revision: &str,
            _: &dyn Fn() -> bool,
        ) -> io::Result<AvailableActions> {
            Ok(AvailableActions {
                node_path: node.into(),
                revision: revision.into(),
                workspace: vec![WorkspaceActionOffer {
                    destination_effects: Default::default(),
                    id: ActionId::Workspace("demo.rename".into()),
                    node_path: node.into(),
                    granted_by: vec!["demo.symbol".into()],
                    arguments: vec![ActionParameter {
                        allowed_values: Some(vec![
                            FieldValue::Text("query".into()),
                            FieldValue::Text("ready for review".into()),
                        ]),
                        ..ActionParameter::required("new-name", None)
                    }],
                    result: "renamed node".into(),
                    enabled: !self.disabled,
                }],
                ..Default::default()
            })
        }

        fn semantic_rename(
            &mut self,
            node: &str,
            revision: &str,
            active: &dyn Fn() -> bool,
        ) -> io::Result<WorkspaceActionOffer> {
            self.rename_lookups += 1;
            self.available(node, revision, active)?
                .workspace
                .pop()
                .ok_or_else(|| io::Error::other("Missing rename offer"))
        }

        fn refactorings(
            &mut self,
            _: &str,
            _: &str,
            _: &dyn Fn() -> bool,
        ) -> io::Result<Vec<String>> {
            Ok(vec!["Extract function".into()])
        }

        fn preview(
            &mut self,
            node: &str,
            _: &str,
            request: &PreviewRequest,
            active: &dyn Fn() -> bool,
        ) -> io::Result<ActionPreview> {
            if let Some((started, wait)) = self.pause.take() {
                started.send(()).expect("preview started");
                wait.recv_timeout(Duration::from_secs(3))
                    .expect("dismiss preview");
                self.cancelled = !active();
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
            }
            let args = request.arguments.as_slice();
            assert_eq!(request.verb.as_str(), "demo.rename");
            assert_eq!(args, ["query"]);
            self.previews += 1;
            Ok(ActionPreview::Complete {
                node_path: node.into(),
                digest: "reviewed".into(),
                notes: Vec::new(),
                moves: vec![ReviewedMove {
                    from: "before.rs".into(),
                    to: "after.rs".into(),
                }],
                replacements: vec![ReviewedReplacement::from_range(
                    "calls",
                    None,
                    b"old()",
                    0..3,
                    &args[0],
                )?],
            })
        }

        fn execute_preview(
            &mut self,
            node: &str,
            _: &str,
            request: &PreviewRequest,
            digest: &str,
        ) -> io::Result<Created> {
            assert_eq!(
                (request.verb.as_str(), request.arguments.as_slice(), digest),
                ("demo.rename", &["query".to_owned()][..], "reviewed")
            );
            self.writes += 1;
            Ok(Created {
                node_path: node.into(),
                refresh_error: None,
                remapped: Default::default(),
            })
        }
        fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
            Ok(Vec::new())
        }
        fn create(&mut self, _: &str, _: &str, _: &str, _: &[String]) -> io::Result<Created> {
            Err(io::Error::other("unexpected create"))
        }
        fn refresh(&mut self, _: &str) -> io::Result<()> {
            Ok(())
        }
    }

    let (started, previewing) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let host = Arc::new(Mutex::new(Provider {
        pause: Some((started, wait)),
        ..Default::default()
    }));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(host.clone());
    let load = |_: &str| {
        use ardent_core::tags::FormatTag;
        use std::collections::BTreeMap;
        let mut doc = editing_document("tomorrow")?;
        doc.tag_definitions.extend_format_metadata(
            doc.outline
                .nodes
                .iter()
                .map(|node| {
                    (
                        node.type_tag.clone(),
                        FormatTag {
                            commands: BTreeMap::from([("demo.rename".into(), "Rename".into())]),
                            ..Default::default()
                        },
                    )
                })
                .collect(),
        );
        Ok(doc)
    };
    browser.enter(&load);
    {
        let busy = host.lock().expect("host");
        press(&mut browser, Char('r'));
        assert!(
            browser
                .dialog
                .as_ref()
                .is_some_and(|dialog| dialog.worker.is_none())
        );
        assert!(
            snapshot(&browser, 110, 30)
                .0
                .join("\n")
                .contains("new-name:")
        );
        press(&mut browser, Char('q'));
        assert_eq!(
            browser.dialog.as_ref().expect("rename input").input.values,
            ["q"]
        );
        press(&mut browser, Esc);
        assert!(browser.dialog.is_none());
        assert_eq!(busy.rename_lookups, 0);
    }
    for (shortcut, decision) in [
        ('A', None),
        ('r', Some('n')),
        ('>', Some('n')),
        ('r', Some('y')),
    ] {
        if shortcut == 'A' {
            press(&mut browser, Char('A'));
            finish(&mut browser);
            // The server's contextual titles can be inspected without invoking them.
            press(&mut browser, Down);
            press(&mut browser, Char('l'));
            press(&mut browser, Down);
            press(&mut browser, Enter);
            let Some(Stage::Available(list)) = browser.dialog.as_ref().map(|dialog| &dialog.stage)
            else {
                return Err(io::Error::other("inspecting a refactoring ran an action"));
            };
            assert!(list.selected_invocation().is_none());
            assert!(
                snapshot(&browser, 110, 30)
                    .0
                    .join("\n")
                    .contains("Extract function")
            );
            press(&mut browser, Esc);
            press(&mut browser, Char('A'));
            finish(&mut browser);
            press(&mut browser, Enter);
        } else if shortcut == '>' {
            press(&mut browser, Char('>'));
            browser.wait_for_menu();
            assert!(
                snapshot(&browser, 110, 30)
                    .0
                    .join("\n")
                    .contains(">demo.rename")
            );
            for ch in "rename".chars() {
                press(&mut browser, Char(ch));
            }
            press(&mut browser, Enter);
            assert!(
                snapshot(&browser, 110, 30)
                    .0
                    .join("\n")
                    .contains("new-name:")
            );
        } else {
            press(&mut browser, Char('r'));
            assert!(
                snapshot(&browser, 110, 30)
                    .0
                    .join("\n")
                    .contains("new-name")
            );
        }
        for ch in "query".chars() {
            press(&mut browser, Char(ch));
        }
        press(&mut browser, Enter);
        let Some(decision) = decision else {
            previewing
                .recv_timeout(Duration::from_secs(3))
                .expect("running preview");
            press(&mut browser, Esc);
            resume.send(()).expect("reader closed");
            assert!(host.lock().expect("host").cancelled);
            continue;
        };
        finish(&mut browser);
        press(&mut browser, Char('l'));
        let (rows, _) = snapshot(&browser, 110, 30);
        let text = rows.join("\n");
        for expected in [
            "▸ file: calls",
            "Move \"before.rs\" → \"after.rs\"",
            "Apply reviewed edit?",
        ] {
            assert!(text.contains(expected), "{text}");
        }
        assert!(!text.contains("target: (no enclosing node)") && !text.contains("range:"));
        let navigate = |browser: &mut Browser, key: KeyCode| {
            let paging = snapshot(browser, 110, 30).1;
            browser.dialog_key(key.into(), &paging, &load);
            snapshot(browser, 110, 30).0
        };
        for label in [
            "result:",
            "reason:",
            "new-name:",
            "Move ",
            "▸ file: calls",
            "▸ target: (no enclosing node)",
            "range: 1:1",
            "old: \"old\"",
            "new: \"query\"",
        ] {
            let rows = navigate(&mut browser, Down);
            assert!(
                rows.iter().any(|r| r.contains('>') && r.contains(label)),
                "cursor on {label}: {rows:?}"
            );
            if label.starts_with('▸') {
                assert!(!rows.join("\n").contains("range:"));
                navigate(&mut browser, Char('l'));
            }
        }
        let rows = navigate(&mut browser, Char('h'));
        assert!(
            rows.iter()
                .any(|r| r.contains('>') && r.contains("▾ target:"))
        );
        let target_folded = navigate(&mut browser, Char('h')).join("\n");
        assert!(target_folded.contains("▸ target:") && !target_folded.contains("range:"));
        navigate(&mut browser, Char('h'));
        let file_folded = navigate(&mut browser, Char('h')).join("\n");
        assert!(
            file_folded.contains("▸ file: calls")
                && !file_folded.contains("target: (no enclosing node)")
        );
        assert!(file_folded.contains("Move \"before.rs\" → \"after.rs\""));
        let paging = snapshot(&browser, 110, 30).1;
        assert_eq!(host.lock().expect("host").writes, 0);
        browser.dialog_key(Char(decision).into(), &paging, &load);
        finish(&mut browser);
        if decision == 'y' {
            let (rows, _) = snapshot(&browser, 110, 30);
            assert!(
                rows.join("\n")
                    .contains("Moved \"before.rs\" → \"after.rs\"")
            );
        }
    }
    let mut by_name = Browser::new(files(None));
    let line_host = Arc::new(Mutex::new(Provider::default()));
    by_name.actions = Some(line_host.clone());
    by_name.enter(&load);
    by_name.agent = Some(Arc::new(Agent(Arc::default())));
    press(&mut by_name, Char('G'));
    by_name.dialog.as_mut().expect("agent").stage = Stage::Clarify {
        revision: "initial".into(),
        question: "Which name?".into(),
        observed_revisions: Default::default(),
    };
    press(&mut by_name, Esc);
    for ch in ":>rename ready".chars() {
        press(&mut by_name, Char(ch));
    }
    by_name.wait_for_menu();
    press(&mut by_name, Tab);
    assert_eq!(
        by_name.bar_input().expect("bar").values[0],
        ">rename \"ready for review\""
    );
    assert!(matches!(
        by_name.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Clarify { .. })
    ));
    press(&mut by_name, Esc);
    for ch in ":>rename".chars() {
        press(&mut by_name, Char(ch));
    }
    press(&mut by_name, Enter);
    by_name.wait_for_menu();
    assert!(
        snapshot(&by_name, 110, 32)
            .0
            .join("\n")
            .contains("new-name:")
    );
    for ch in "bad name".chars() {
        press(&mut by_name, Char(ch));
    }
    press(&mut by_name, Enter);
    finish_with(&mut by_name, &load);
    by_name.wait_for_menu();
    assert_eq!(
        by_name.bar_input().expect("invalid argument").values[0],
        ">rename \"bad name\""
    );
    assert!(
        by_name
            .closed_draft_message
            .as_deref()
            .is_some_and(|error| error.contains("accepts these arguments"))
    );
    press(&mut by_name, Esc);
    for ch in ":>demo.rename query".chars() {
        press(&mut by_name, Char(ch));
    }
    press(&mut by_name, Enter);
    by_name.wait_for_menu();
    finish_with(&mut by_name, &load);
    assert!(
        snapshot(&by_name, 110, 32)
            .0
            .join("\n")
            .contains("Apply reviewed edit?")
    );
    press(&mut by_name, Esc);
    let (started, waiting) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    line_host.lock().expect("host").pause = Some((started, resume));
    for ch in ":>rename query".chars() {
        press(&mut by_name, Char(ch));
    }
    by_name.wait_for_menu();
    press(&mut by_name, Enter);
    waiting
        .recv_timeout(Duration::from_secs(3))
        .expect("preview");
    press(&mut by_name, Tab);
    release.send(()).expect("resume");
    finish_with(&mut by_name, &load);
    assert!(by_name.bar.is_none());
    press(&mut by_name, Char('A'));
    by_name.wait_for_menu();
    by_name.refresh(files(None), &load);
    by_name.wait_for_menu();
    assert_eq!(
        by_name.bar_input().expect("retry").values[0],
        ">rename query"
    );
    assert!(
        by_name
            .closed_draft_message
            .as_deref()
            .is_some_and(|e| e.contains("Cancelled"))
    );

    line_host.lock().expect("host").disabled = true;
    by_name.refresh(files(None), &load);
    press(&mut by_name, Enter);
    by_name.wait_for_menu();
    assert!(by_name.command_menu.is_none());
    assert_eq!(
        by_name.bar_input().expect("retained").values[0],
        ">rename query"
    );
    assert!(
        by_name
            .closed_draft_message
            .as_deref()
            .is_some_and(|e| e.contains("refresh"))
    );
    let provider = line_host.lock().expect("host");
    assert_eq!((provider.previews, provider.writes), (1, 0));
    let mut denied = Browser::new(files(None));
    denied.actions = Some(host.clone());
    denied.enter(&|_| editing_document("tomorrow"));
    for key in [Char('r'), Char('x'), Enter] {
        press(&mut denied, key);
    }
    finish(&mut denied);
    assert!(matches!(
        denied.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Failed(_))
    ));
    let provider = host.lock().expect("host");
    assert_eq!(
        (provider.rename_lookups, provider.previews, provider.writes),
        (3, 3, 1)
    );
    Ok(())
}

impl HostedAgent for Agent {
    fn plan(&self, request: AgentRequest, feedback: &AgentFeedback) -> io::Result<AgentReply> {
        assert_eq!(request.file, "notes.md");
        assert_eq!(request.node_path, "notes.md");
        assert_eq!(request.prompt, "reset");
        assert_eq!(request.revision, load("notes.md")?.action_revision);
        feedback.status("Reading project");
        let applied = Arc::clone(&self.0);
        AgentPlan::reviewed(
            vec![
                PlanStep {
                    reason: "User request".into(),
                    summary: "Create function reset".into(),
                    details: vec!["create-node rust.fn reset on notes.md".into()],
                    initialized_type: None,
                    moves: Vec::new(),
                    replacements: Vec::new(),
                    replaces_contents: false,
                    arguments: Vec::new(),
                },
                PlanStep {
                    reason: "User request".into(),
                    summary: "Set return type to u32".into(),
                    details: vec!["set-property return-type u32 on step 1".into()],
                    initialized_type: None,
                    moves: Vec::new(),
                    replacements: Vec::new(),
                    replaces_contents: false,
                    arguments: Vec::new(),
                },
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
fn replay_enters_a_new_prompt_but_cannot_approve_a_plan() -> io::Result<()> {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(writes.clone())));
    browser.enter(&load);
    let queued = "Greset"
        .chars()
        .map(Char)
        .chain([Enter, Char('y')])
        .map(KeyEvent::from)
        .collect();
    let handle = |browser: &mut Browser, key: KeyEvent| {
        press(browser, key.code);
        finish(browser);
        Ok(None)
    };
    crate::terminal::replay(&mut browser, queued, handle)?;
    assert!(matches!(
        browser.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Review(_))
    ));
    assert_eq!(writes.load(Ordering::SeqCst), 0);
    press(&mut browser, Char('y'));
    finish(&mut browser);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn the_modal_requires_explicit_approval_of_the_displayed_plan_once() {
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(writes.clone())));
    browser.enter(&load);
    for decision in [Char('n'), Esc, Char('q'), Char('y')] {
        press(&mut browser, Char('G'));
        for character in "reset".chars() {
            press(&mut browser, Char(character));
        }
        press(&mut browser, Enter);
        finish(&mut browser);
        let rows = snapshot(&browser, 68, 20).0.join("\n");
        assert!(rows.contains("1 Create function reset"));
        assert!(rows.contains("2 Set return type to u32"));
        assert!(rows.contains("Accept whole plan? Y/N"));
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
            assert!(browser.dialog.as_ref().is_some_and(|dialog| dialog.minimized && matches!(dialog.stage, Stage::Prompt)));
            assert_eq!(writes.load(Ordering::SeqCst), 0);
        }
    }
}

#[test]
fn remapped_navigation_on_a_wrapped_target_cannot_approve_the_plan() -> io::Result<()> {
    use crate::keymap::Keymap;
    use ardent_core::config::BrowserPreferences;

    let mut browser = Browser::new(files(None));
    let prefs = BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {properties: {next: y, view_text: n}}}",
    )
    .expect("bindings");
    browser.keymap = Keymap::new(&prefs).expect("valid bindings");
    browser.agent = Some(Arc::new(Agent(Arc::default())));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    let tag = "long_tag_name_".repeat(25);
    let writes = Arc::new(AtomicUsize::new(0));
    let counter = writes.clone();
    let step = PlanStep {
        summary: format!("Create project tag #{tag}"),
        details: vec![format!("target: #{tag}"), "action: @create-tag".into()],
        reason: "User request".into(),
        arguments: vec![],
        initialized_type: None,
        moves: Vec::new(),
        replacements: Vec::new(),
        replaces_contents: false,
    };
    browser.dialog.as_mut().expect("modal").stage =
        Stage::Review(AgentPlan::reviewed(vec![step], move |_| {
            counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })?);
    let key = |browser: &mut Browser, key: KeyEvent| {
        let paging = snapshot(browser, 40, 10).1;
        browser.handle_key(key, &paging, &load, |_, _, _| unreachable!());
    };
    assert!(snapshot(&browser, 100, 20).0.join("\n").contains("F1/Esc"));
    for code in [Char('l'), Char('y'), KeyCode::PageDown] {
        key(&mut browser, code.into());
    }
    let (rows, _) = snapshot(&browser, 40, 10);
    assert!(
        rows.iter()
            .any(|line| line.contains("> ") && line.contains("tag")),
        "{rows:?}"
    );
    for code in [Char('y'), Char('y'), Char('n')] {
        key(&mut browser, code.into());
    }
    assert!(browser.text_viewer.is_some());
    key(&mut browser, Esc.into());
    key(
        &mut browser,
        KeyEvent::new(KeyCode::F(1), KeyModifiers::SHIFT),
    );
    assert!(matches!(
        browser.dialog.as_ref().expect("pending review").stage,
        Stage::Review(_)
    ));
    assert_eq!(writes.load(Ordering::SeqCst), 0);
    key(&mut browser, KeyCode::F(1).into());
    finish(&mut browser);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
    Ok(())
}

#[test]
fn a_short_review_can_page_through_steps_and_requires_room_for_approval() {
    use KeyCode::PageDown;
    let writes = Arc::new(AtomicUsize::new(0));
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(writes.clone())));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    for key in "reset".chars() {
        press(&mut browser, Char(key));
    }
    press(&mut browser, Enter);
    finish(&mut browser);

    for (width, height) in [(40, 3), (12, 10)] {
        let (_, paging) = snapshot(&browser, width, height);
        browser.dialog_key(Char('Y').into(), &paging, &load);
        assert!(matches!(
            browser.dialog.as_ref().expect("review").stage,
            Stage::Review(_)
        ));
    }
    let (rows, paging) = snapshot(&browser, 40, 4);
    let text = rows.join("\n");
    assert!(
        text.contains("1 Create function reset") && text.contains("Accept whole plan? Y/N"),
        "{text}"
    );
    let mut paging = paging;
    let mut second_step = false;
    for _ in 0..3 {
        assert!(paging.more);
        browser.dialog_key(PageDown.into(), &paging, &load);
        let (rows, next) = snapshot(&browser, 40, 4);
        paging = next;
        if rows.join("\n").contains("2 Set return type to u32") {
            second_step = true;
            break;
        }
    }
    assert!(second_step, "second step must be reachable");
    assert_eq!(writes.load(Ordering::SeqCst), 0);
    browser.dialog_key(Char('y').into(), &paging, &load);
    finish(&mut browser);
    assert_eq!(writes.load(Ordering::SeqCst), 1);
}

#[test]
fn both_review_windows_page_multiline_replacements_before_dismissal() -> io::Result<()> {
    use ardent_core::actions::ReviewedReplacement;

    let edits = [
        ReviewedReplacement::from_range("calls", None, b"a\na", 2..3, "new\r\n\tvalue")?,
        ReviewedReplacement::from_range(
            "declaration",
            Some("declaration#item"),
            b"a",
            0..1,
            &("x".repeat(240) + " Ω"),
        )?,
    ];
    for (command, dismissal) in [('A', Char('n')), ('G', Esc)] {
        let mut browser = Browser::new(files(None));
        browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
        browser.agent = Some(Arc::new(Agent(Arc::default())));
        browser.enter(&load);
        press(&mut browser, Char(command));
        finish(&mut browser);
        let plan = AgentPlan::reviewed(
            vec![PlanStep {
                summary: "Rename".into(),
                reason: "User request".into(),
                details: vec![],
                initialized_type: None,
                replaces_contents: false,
                arguments: vec![],
                moves: Vec::new(),
                replacements: edits.to_vec(),
            }],
            |_| unreachable!("inspection and dismissal cannot publish"),
        )?;
        browser.dialog.as_mut().expect("review window").stage = Stage::Review(plan);
        press(&mut browser, Char('l'));
        // Open both files and their targets before paging through the replacement text.
        for key in "jjljljjjjljl".chars() {
            let paging = snapshot(&browser, 110, 30).1;
            browser.dialog_key(Char(key).into(), &paging, &load);
        }
        let paging = snapshot(&browser, 110, 30).1;
        browser.dialog_key(KeyCode::PageUp.into(), &paging, &load);
        let mut seen = Vec::new();
        for _ in 0..64 {
            let (rows, paging) = snapshot(&browser, 58, 12);
            seen.extend(rows);
            if !paging.more {
                break;
            }
            browser.dialog_key(KeyCode::PageDown.into(), &paging, &load);
        }
        let seen = seen.join("\n");
        for expected in [r#"new: "new\r\n\tvalue""#, "declaration#item", "2:1", "Ω"] {
            assert!(seen.contains(expected), "{seen}");
        }
        press(&mut browser, dismissal);
        assert!(
            browser
                .dialog
                .as_ref()
                .is_none_or(|d| d.minimized && matches!(d.stage, Stage::Prompt))
        );
    }
    Ok(())
}

#[test]
fn closing_the_session_collects_an_approved_write_failure() {
    for (committed, minimized) in [(false, false), (true, false), (true, true)] {
        let result = crate::writes::run(|| {
            let mut browser = Browser::new(files(None));
            browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
            browser.enter(&load);
            press(&mut browser, Char('G'));
            let (started, ready) = mpsc::channel();
            browser
                .dialog
                .as_mut()
                .expect("agent")
                .work(true, "Executing", move |_| {
                    started.send(()).expect("started");
                    if committed {
                        Err(io::Error::other(CommittedAgentEdit {
                            step: 1,
                            node_path: "notes.md".into(),
                            error: "disk full".into(),
                        }))
                    } else {
                        Ok(Stage::Refresh(
                            "notes.md".into(),
                            "Deleted notes.md. Sync failed: disk full".into(),
                        ))
                    }
                });
            ready
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            if minimized {
                press(&mut browser, Esc);
                finish(&mut browser);
            }
            Ok(())
        });
        let message = result.expect_err("unclaimed write").to_string();
        assert!(
            message.contains("notes.md") && message.contains("disk full"),
            "{message}"
        );
    }
}

#[test]
fn closing_reports_only_unread_write_failures_after_polling() {
    for (writing, reopen) in [(true, false), (true, true), (false, false)] {
        let result = crate::writes::run(|| {
            let mut browser = Browser::new(files(None));
            browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
            browser.enter(&load);
            press(&mut browser, Char('G'));
            browser
                .dialog
                .as_mut()
                .expect("agent")
                .work(writing, "Working", |_| {
                    Err(io::Error::other(
                        "Applied a.rs\nFailed b.rs\nRun ardent sync",
                    ))
                });
            press(&mut browser, Esc);
            finish(&mut browser);
            if reopen {
                press(&mut browser, Char('G'));
            }
            Ok(())
        });
        if writing && !reopen {
            assert_eq!(
                result.expect_err("partial write").to_string(),
                "Applied a.rs\nFailed b.rs\nRun ardent sync"
            );
        } else {
            result.expect("no unread write");
        }
    }
}

#[test]
fn quitting_the_agent_preserves_typed_questions_and_approved_work() -> io::Result<()> {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    for c in "query".chars() {
        press(&mut browser, Char(c));
    }
    assert_eq!(
        browser.dialog.as_ref().expect("prompt").input.values[0],
        "query"
    );
    press(&mut browser, Esc);
    assert!(
        browser
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.minimized && matches!(dialog.stage, Stage::Prompt))
    );

    press(&mut browser, Char('G'));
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
    press(&mut browser, Char('G'));
    assert!(matches!(
        browser.dialog.as_ref().expect("outcome").stage,
        Stage::Done
    ));
    press(&mut browser, Char('q'));
    assert!(
        browser
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.minimized && matches!(dialog.stage, Stage::Prompt))
    );
    Ok(())
}

struct Properties {
    reads: usize,
    offers: Vec<PropertyAction>,
}

impl Default for Properties {
    fn default() -> Self {
        Self {
            reads: 0,
            offers: vec![PropertyAction {
                node_path: "notes.md#fn reset".into(),
                declaration: "rust.fn.return-type".into(),
                property: "return-type".into(),
                constraint: "Rust type".into(),
            }],
        }
    }
}

struct FailsAfterCommit(Arc<AtomicUsize>);

impl HostedAgent for FailsAfterCommit {
    fn plan(&self, _: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        let writes = self.0.clone();
        AgentPlan::new(
            vec![
                ("create reset".into(), "User request".into()),
                ("set its return type".into(), "User request".into()),
            ],
            move |feedback| {
                writes.fetch_add(2, Ordering::SeqCst);
                feedback.status("Step 1 completed: notes.md#fn reset");
                Err(io::Error::other(CommittedAgentEdit {
                    step: 2,
                    node_path: "notes.md#fn reset".into(),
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
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    browser.enter(&load);
    for key in [Char('G'), Char('a'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    press(&mut browser, Char('y'));
    finish(&mut browser);
    let before = snapshot(&browser, 85, 22).0.join("\n");
    let failure = "Step 2 wrote notes.md#fn reset. Sync failed: busy";
    assert_eq!(before.matches(failure).count(), 1);
    assert!(
        before
            .lines()
            .last()
            .expect("message bar")
            .contains(failure)
    );
    assert!(before.contains("Enter retry sync"));
    press(&mut browser, Esc);
    press(&mut browser, Char('G'));
    assert!(
        snapshot(&browser, 85, 22)
            .0
            .join("\n")
            .contains("Enter retry sync")
    );
    press(&mut browser, Enter);
    finish(&mut browser);
    let after = snapshot(&browser, 85, 22).0.join("\n");
    assert!(after.contains("Step 1 completed: notes.md#fn reset"));
    assert!(after.contains("Synced notes.md#fn reset"));
    assert_eq!(writes.load(Ordering::SeqCst), 2);
}

#[test]
fn destination_picker_filters_parent_paths_and_cancels_without_preview() -> io::Result<()> {
    use ardent_core::actions::{ActionId, MoveTarget, WorkspaceActionOffer};
    let mut browser = Browser::new(files(None));
    let host = Arc::new(Mutex::new(Properties::default()));
    browser.actions = Some(host.clone());
    browser.enter(&load);
    press(&mut browser, Down);
    for id in [ActionId::MoveNode, ActionId::Workspace("demo.move".into())] {
        let request = browser.dialog_request().expect("outline");
        let mut arguments =
            MoveTarget::parent_parameters(vec!["first.md".into(), "second.md#Manual".into()])
                .to_vec();
        if id != ActionId::MoveNode {
            arguments.remove(0);
        }
        let offer = WorkspaceActionOffer {
            destination_effects: [(
                "second.md#Manual".into(),
                vec!["Move definition in receiver.rs".into()],
            )]
            .into(),
            id: id.clone(),
            node_path: request.node_path.clone(),
            granted_by: vec![],
            arguments,
            result: "Moved subtree".into(),
            enabled: true,
        };
        let mut dialog = Dialog::new(DialogKind::Actions, request);
        dialog.start_workspace(WorkspaceCommand::Offered(offer), host.clone(), &[]);
        browser.dialog = Some(dialog);
        for c in "Manual".chars() {
            press(&mut browser, Char(c));
        }
        let text = snapshot(&browser, 110, 30).0.join("\n");
        assert!(
            text.contains("second.md#Manual") && text.contains("Move definition in receiver.rs"),
            "{text}"
        );
        let input = &mut browser.dialog.as_mut().expect("picker").input;
        assert!(input.choose());
        assert_eq!(
            input.values.last().map(String::as_str),
            Some("second.md#Manual")
        );
        if id == ActionId::MoveNode {
            assert_eq!(input.values[0], "into");
        }
        press(&mut browser, Esc);
        assert!(browser.dialog.is_none());
    }
    assert_eq!(host.lock().expect("host").reads, 0);
    Ok(())
}

#[test]
fn completed_move_opens_the_receiving_outline_and_selects_the_result() -> io::Result<()> {
    let mut list = files(None);
    list.files.push(("other.md".into(), None));
    let mut browser = Browser::new(list);
    browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
    browser.enter(&load);
    press(&mut browser, Down);
    press(&mut browser, Char('G'));
    let target = "other.md#fn reset";
    browser.dialog.as_mut().expect("agent").stage = Stage::Review(AgentPlan::new(
        vec![("Move reset".into(), "User request".into())],
        move |feedback| {
            feedback.report("Moved".into(), Some(target));
            Ok(())
        },
    )?);
    press(&mut browser, Char('y'));
    finish_with(&mut browser, &|file| {
        let mut doc = load(file)?;
        if file == "other.md" {
            doc.outline.nodes[0].path = file.into();
            doc.outline.nodes[1].path = target.into();
        }
        Ok(doc)
    });
    assert_eq!(browser.open_path(), Some("other.md"));
    let Some(Screen::Outline(page)) = browser.screen() else {
        return Err(io::Error::other("expected destination outline"));
    };
    assert_eq!(page.document.outline.nodes[page.tree.selected].path, target);
    Ok(())
}

#[test]
fn hosted_delete_selects_the_parent_after_sync_retry_or_a_later_failure() -> io::Result<()> {
    for (retry, later_failure) in [(false, false), (true, false), (false, true)] {
        let mut browser = Browser::new(files(None));
        browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
        browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
        browser.enter(&load);
        press(&mut browser, Down);
        press(&mut browser, Char('G'));
        let parent = if retry {
            "notes.md#fn reset"
        } else {
            "notes.md"
        };
        browser.dialog.as_mut().expect("agent").stage = Stage::Review(AgentPlan::new(
            vec![(
                "delete-node on the selected node and its descendants".into(),
                "User request".into(),
            )],
            move |feedback| {
                if retry {
                    return Err(io::Error::other(CommittedAgentEdit {
                        step: 1,
                        node_path: parent.into(),
                        error: "busy".into(),
                    }));
                }
                feedback.report("Step 1 completed".into(), Some(parent));
                if later_failure {
                    return Err(io::Error::other("Step 2 rejected"));
                }
                Ok(())
            },
        )?);
        press(&mut browser, Char('y'));
        let reload = |file: &str| {
            let mut doc = load(file)?;
            if retry {
                doc.outline.nodes[1].path = parent.into();
                doc.hidden_empty_nodes.insert(1);
            }
            Ok(doc)
        };
        finish_with(&mut browser, &reload);
        if retry {
            press(&mut browser, Enter);
            finish_with(&mut browser, &reload);
        }
        let Some(Screen::Outline(page)) = browser.screen() else {
            return Err(io::Error::other("expected an open outline"));
        };
        assert_eq!(page.document.outline.nodes[page.tree.selected].path, parent);
    }
    Ok(())
}

struct Deletion {
    current_revision: String,
    deleted: Vec<String>,
}

impl SourceActions for Deletion {
    fn available(
        &mut self,
        node: &str,
        revision: &str,
        _: &dyn Fn() -> bool,
    ) -> io::Result<ardent_core::actions::AvailableActions> {
        assert_eq!(revision, self.current_revision);
        Ok(ardent_core::actions::AvailableActions {
            delete: node.contains('#').then(|| node.into()),
            revision: revision.into(),
            ..Default::default()
        })
    }

    fn delete(&mut self, node: &str, revision: &str) -> io::Result<Created> {
        if revision != self.current_revision {
            return Err(io::Error::other("Source changed"));
        }
        self.deleted.push(node.into());
        Ok(Created {
            remapped: Default::default(),
            node_path: "notes.md".into(),
            refresh_error: None,
        })
    }

    fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
        Ok(vec![])
    }

    fn create(&mut self, _: &str, _: &str, _: &str, _: &[String]) -> io::Result<Created> {
        Err(io::Error::other("unexpected create"))
    }

    fn refresh(&mut self, _: &str) -> io::Result<()> {
        Err(io::Error::other("unexpected sync retry"))
    }
}

#[test]
fn delete_requires_confirmation_of_the_reviewed_subtree_and_selects_its_parent() -> io::Result<()> {
    let doc = load("notes.md")?;
    let revision = doc.action_revision;
    let target = &doc.outline.nodes[1].path;
    let host = Arc::new(Mutex::new(Deletion {
        current_revision: revision.clone(),
        deleted: Vec::new(),
    }));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(host.clone());
    browser.enter(&load);
    press(&mut browser, Char('d'));
    finish(&mut browser);
    assert!(
        snapshot(&browser, 100, 20)
            .0
            .join("\n")
            .contains("cannot be deleted")
    );
    press(&mut browser, Char('y'));
    assert!(host.lock().expect("deletion host").deleted.is_empty());
    press(&mut browser, Esc);
    press(&mut browser, Down);
    for decision in [Char('n'), Esc, Char('q'), Char('y')] {
        if decision == Char('n') {
            press(&mut browser, Char('A'));
            finish(&mut browser);
            assert!(
                snapshot(&browser, 100, 20)
                    .0
                    .join("\n")
                    .contains("delete-node")
            );
            press(&mut browser, Enter);
        } else {
            press(&mut browser, Char('d'));
            finish(&mut browser);
        }
        let rows = snapshot(&browser, 100, 20).0.join("\n");
        assert!(rows.contains(&format!("Delete {target} and all its descendants?")));
        assert!(rows.contains("Delete? Y/N"));
        press(&mut browser, Enter);
        assert!(host.lock().expect("deletion host").deleted.is_empty());
        if decision == Char('y') {
            host.lock().expect("deletion host").current_revision = "new".into();
        }
        press(&mut browser, decision);
        finish(&mut browser);
        assert!(host.lock().expect("deletion host").deleted.is_empty());
        if decision == Char('y') {
            assert!(
                snapshot(&browser, 100, 20)
                    .0
                    .join("\n")
                    .contains("Source changed")
            );
            press(&mut browser, Esc);
        }
    }
    host.lock().expect("deletion host").current_revision = revision;
    press(&mut browser, Char('d'));
    finish(&mut browser);
    for key in [Char('Y'), Char('Y')] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    assert_eq!(
        host.lock().expect("deletion host").deleted,
        [target.as_str()]
    );
    let Some(Screen::Outline(page)) = browser.screen() else {
        return Err(io::Error::other("expected an open outline"));
    };
    assert_eq!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md"
    );
    Ok(())
}

#[test]
fn a_move_picker_reports_when_its_file_disappears_before_submission() {
    use ardent_core::actions::{AvailableActions, MoveDirection, SiblingPlacement};

    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    browser.enter(&load);
    press(&mut browser, Down);
    press(&mut browser, Char('A'));
    finish(&mut browser);
    let dialog = browser.dialog.as_mut().expect("action picker");
    let mut choices = ActionList::from_offers(
        &dialog.request.node_path,
        AvailableActions {
            moves: vec![SiblingPlacement {
                direction: MoveDirection::Before,
                sibling: "notes.md#other".into(),
            }],
            ..Default::default()
        },
    );
    choices.navigate(Action::Unfold);
    choices.navigate(Action::Next);
    dialog.stage = Stage::Available(choices);
    let mut updated = files(None);
    updated.files.clear();
    browser.refresh(updated, &load);
    press(&mut browser, Enter);
    let dialog = browser.dialog.as_ref().expect("stale picker");
    assert!(matches!(dialog.stage, Stage::Failed(_)));
    assert!(
        snapshot(&browser, 100, 26)
            .0
            .last()
            .expect("message bar")
            .contains("Reopen the action list")
    );
    assert!(browser.pending_action.is_none());
}

#[test]
fn delete_shortcut_restores_pending_work_then_targets_the_current_selection() -> io::Result<()> {
    let doc = load("notes.md")?;
    let target = doc.outline.nodes[1].path.clone();
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Deletion {
        current_revision: doc.action_revision,
        deleted: Vec::new(),
    })));
    browser.enter(&load);
    press(&mut browser, Char('A'));
    finish(&mut browser);
    let (release, waiting) = mpsc::channel();
    browser
        .dialog
        .as_mut()
        .expect("actions")
        .work(true, "Deleting", move |_| {
            waiting
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            Ok(Stage::Updated("notes.md".into()))
        });
    press(&mut browser, Char('q'));
    press(&mut browser, Char('d'));
    assert!(matches!(
        browser.dialog.as_ref().expect("pending deletion").stage,
        Stage::Waiting
    ));
    press(&mut browser, Char('q'));
    release.send(()).map_err(io::Error::other)?;
    finish(&mut browser);
    press(&mut browser, Down);
    press(&mut browser, Char('d'));
    finish(&mut browser);
    let dialog = browser.dialog.as_ref().expect("new confirmation");
    assert!(matches!(dialog.stage, Stage::ConfirmDelete));
    assert_eq!(dialog.request.node_path, target);
    press(&mut browser, Esc);
    assert!(browser.dialog.is_none());
    Ok(())
}

#[test]
fn narrow_delete_confirmation_requires_paging_to_the_end_even_with_hints_hidden() {
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    browser.show_key_hints = false;
    press(&mut browser, Char('A'));
    finish(&mut browser);
    let dialog = browser.dialog.as_mut().expect("action dialog");
    dialog.request.node_path = format!("guide.md#{}end", "parent/".repeat(32));
    dialog.stage = Stage::ConfirmDelete;
    let (_, too_small) = snapshot(&browser, 12, 4);
    browser.dialog_key(Char('y').into(), &too_small, &load);
    for (width, height) in [(42, 6), (64, 6), (38, 6)] {
        let (rows, paging) = snapshot(&browser, width, height);
        assert!(paging.more);
        assert!(rows.join("\n").contains("PgDn: more"));
        browser.dialog_key(Char('y').into(), &paging, &load);
        assert!(matches!(
            browser.dialog.as_ref().map(|d| &d.stage),
            Some(Stage::ConfirmDelete)
        ));
        browser.dialog_key(KeyCode::PageDown.into(), &paging, &load);
    }
    let (mut rows, mut paging) = snapshot(&browser, 80, 6);
    while paging.more {
        browser.dialog_key(KeyCode::PageDown.into(), &paging, &load);
        (rows, paging) = snapshot(&browser, 80, 6);
    }
    let last = rows.join("\n");
    assert!(last.contains("descendants?") && last.contains("Delete? Y/N"));
    browser.dialog_key(KeyCode::PageUp.into(), &paging, &load);
    assert!(snapshot(&browser, 80, 6).1.more);
    browser.dialog.as_mut().expect("action dialog").stage =
        Stage::Refresh("guide.md".into(), "Sync failed".into());
    assert!(
        snapshot(&browser, 80, 12)
            .0
            .join("\n")
            .contains("Enter retry sync")
    );
}

struct WaitingAgent(Mutex<mpsc::Receiver<()>>);

impl HostedAgent for WaitingAgent {
    fn plan(&self, request: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        self.0
            .lock()
            .expect("wait for selection change")
            .recv()
            .expect("continue");
        AgentPlan::new(
            vec![(
                format!("create on {}", request.node_path),
                "User request".into(),
            )],
            |_| Ok(()),
        )
        .map(AgentReply::Plan)
    }
}

#[test]
fn browsing_during_planning_preserves_the_request_selection() {
    let (release, wait) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(WaitingAgent(Mutex::new(wait))));
    browser.enter(&load);
    for key in [Char('G'), Char('a'), Enter, Tab, Down] {
        press(&mut browser, key);
    }
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert_ne!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md"
    );
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    press(&mut browser, Char('A'));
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
    assert!(!rows.contains("Accept whole plan?"));
    press(&mut browser, Char('y'));
    assert!(matches!(
        browser.dialog.as_ref().map(|d| &d.stage),
        Some(Stage::Review(_))
    ));
    press(&mut browser, Char('G'));
    let rows = snapshot(&browser, 68, 20).0.join("\n");
    assert!(rows.contains("Ask agent: notes.md"));
    assert!(rows.contains("1 create on notes.md"));
    press(&mut browser, Esc);
    assert!(
        browser
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.minimized && matches!(dialog.stage, Stage::Prompt))
    );
}

impl SourceActions for Properties {
    fn preview(
        &mut self,
        node: &str,
        _: &str,
        request: &ardent_core::actions::PreviewRequest,
        _: &dyn Fn() -> bool,
    ) -> io::Result<ardent_core::actions::ActionPreview> {
        assert_eq!(request.arguments, ["demo.deadline", "tomorrow"]);
        Ok(ardent_core::actions::ActionPreview::Complete {
            notes: Vec::new(),
            moves: Vec::new(),
            replacements: vec![ardent_core::actions::ReviewedReplacement::from_range(
                "notes.md",
                Some(node),
                b"  previous value\n",
                0..17,
                "tomorrow",
            )?],
            node_path: node.into(),
            digest: "verified".into(),
        })
    }

    fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
        Ok(vec![])
    }
    fn create(&mut self, _: &str, _: &str, _: &str, _: &[String]) -> io::Result<Created> {
        Err(io::Error::other("unexpected create"))
    }
    fn properties(&mut self, _: &str, _: &str) -> io::Result<Vec<PropertyAction>> {
        self.reads += 1;
        Ok(self.offers.clone())
    }
    fn refresh(&mut self, path: &str) -> io::Result<()> {
        assert_eq!(path, "notes.md#fn reset");
        Ok(())
    }
}

#[test]
fn the_property_viewer_caches_discovery_for_the_loaded_instance() {
    fn settle(browser: &mut Browser) {
        let until = Instant::now() + Duration::from_secs(3);
        browser.poll_instance_actions();
        while browser.inspector_worker.is_some() {
            browser.poll_instance_actions();
            assert!(Instant::now() < until, "action discovery did not finish");
            thread::yield_now();
        }
    }

    let mut browser = Browser::new(files(None));
    let host = Arc::new(Mutex::new(Properties::default()));
    browser.actions = Some(host.clone());
    browser.enter(&load);
    press(&mut browser, Down);
    settle(&mut browser);
    assert_eq!(host.lock().expect("action host").reads, 0);

    press(&mut browser, Char('p'));
    browser.poll_instance_actions();
    assert!(browser.inspector_worker.is_some());
    // A project refresh can change grants even when source bytes and node paths stay identical.
    browser.refresh(files(None), &load);
    settle(&mut browser);
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!()
    };
    assert!(
        matches!(page.instance_actions(page.tree.selected), crate::instance_actions::InstanceActions::Ready(list) if list.len() == 1)
    );
    for key in [Down, Char('q'), Char('p')] {
        press(&mut browser, key);
        settle(&mut browser);
    }
    assert_eq!(host.lock().expect("action host").reads, 2);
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
        AgentPlan::new(
            vec![(
                "set-property visibility pub on one".into(),
                "User request".into(),
            )],
            |_| Ok(()),
        )
        .map(AgentReply::Plan)
    }
}

#[test]
fn clarification_keeps_the_revision_loaded_for_a_parked_target() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ClarifyingAgent));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    browser.opened.as_mut().expect("file").path = "other.md".into();
    browser.loader = Some(Arc::new(|path| {
        assert_eq!(path, "notes.md");
        let mut doc = load(path)?;
        doc.action_revision = "at submission".into();
        Ok(doc)
    }));
    for answer in ["[reset]", "q"] {
        for c in answer.chars() {
            press(&mut browser, Char(c));
        }
        press(&mut browser, Enter);
        finish(&mut browser);
    }
    assert!(matches!(
        browser.dialog.expect("dialog").stage,
        Stage::Review(_)
    ));
}

#[test]
fn answers_a_question_before_reviewing_and_accepts_altgr_text() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ClarifyingAgent));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    for word in ["reset", "q"] {
        let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
        if word == "reset" {
            browser.dialog_key(KeyEvent::new(Char('['), altgr), &Paging::default(), &load);
        }
        for c in word.chars() {
            press(&mut browser, Char(c));
        }
        if word == "reset" {
            browser.dialog_key(KeyEvent::new(Char(']'), altgr), &Paging::default(), &load);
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
            assert!(!rows.contains("Accept whole plan?"));
        } else {
            assert!(rows.contains("Accept whole plan?"));
        }
    }
}

#[test]
fn losing_the_target_while_composing_does_not_submit_on_another_node() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ClarifyingAgent));
    browser.enter(&load);
    for key in [Down, Char('G'), Char('x')] {
        press(&mut browser, key);
    }
    browser.refresh(files(None), &|path| {
        let mut doc = load(path)?;
        doc.outline.nodes.truncate(1);
        Ok(doc)
    });
    press(&mut browser, Enter);
    let dialog = browser.dialog.as_ref().expect("feedback");
    assert!(matches!(dialog.stage, Stage::Failed(_)) && dialog.worker.is_none());
    assert!(
        snapshot(&browser, 100, 26)
            .0
            .last()
            .expect("message bar")
            .contains("target is no longer available")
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
        for key in [Char('G'), Char('a'), Enter] {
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
fn picker_submits_the_selected_descendants_existing_source_edit() -> io::Result<()> {
    use ardent_core::properties::EditKind;

    let load = |_: &str| {
        let mut doc = editing_document("tomorrow")?;
        let field = doc.edits.get_mut(&(1, 2)).expect("deadline field");
        field.kind = EditKind::Source {
            editor: ardent_core::actions::ArgumentEditor::SingleLine,
            revision: doc.action_revision.clone(),
        };
        field.row_name = "demo.deadline".into();
        Ok(doc)
    };
    let doc = load("notes.md")?;
    let target = doc.outline.nodes[1].path.clone();
    let expected = doc.edits[&(1, 2)].clone();
    let root = doc.outline.nodes[0].path.clone();
    for revoked in [true, false] {
        let mut browser = Browser::new(files(None));
        let offers = [&root, &target]
            .into_iter()
            .map(|path| PropertyAction {
                node_path: path.clone(),
                declaration: "demo.deadline".into(),
                property: "deadline".into(),
                constraint: "date".into(),
            })
            .collect();
        let host = Arc::new(Mutex::new(Properties { reads: 0, offers }));
        browser.actions = Some(host.clone());
        browser.enter(&load);
        press(&mut browser, Char('A'));
        finish_with(&mut browser, &load);
        if revoked {
            // A sibling still grants this property, and the target grants a different declaration with the same name.
            host.lock().expect("action service").offers[1].declaration = "other.deadline".into();
        }
        for key in [Enter, Char('l'), Down, Down, Enter] {
            browser.key(key, 5, false, &load);
        }
        assert!(browser.dialog.is_none());
        let until = Instant::now() + Duration::from_secs(3);
        while browser.poll_actions(&load).is_none() {
            assert!(Instant::now() < until, "the property check did not finish");
            thread::yield_now();
        }
        assert_eq!(host.lock().expect("action service").reads, 2);
        if revoked {
            assert!(!browser.typing());
            assert!(
                browser
                    .closed_draft_message
                    .as_ref()
                    .is_some_and(|m| m.contains("demo.deadline is no longer available"))
            );
            continue;
        }
        assert!(browser.typing());
        browser.handle_key(Enter.into(), &Paging::default(), &load, |_, _, _| {
            unreachable!("preview is read-only")
        });
        let until = Instant::now() + Duration::from_secs(3);
        while !browser.poll_save(&load) {
            assert!(Instant::now() < until, "property preview did not finish");
            thread::yield_now();
        }
        let mut pages = Vec::new();
        for _ in 0..16 {
            let (rows, paging) = snapshot(&browser, 64, 9);
            pages.extend(rows);
            if !paging.more {
                break;
            }
            browser.handle_key(KeyCode::PageDown.into(), &paging, &load, |_, _, _| {
                unreachable!("paging a replacement cannot submit it")
            });
        }
        let review = pages.join("\n");
        assert!(review.contains(r#"old: "  previous value\n""#), "{review}");
        assert!(review.contains(r#"new: "tomorrow""#), "{review}");
        let mut confirmed = expected.clone();
        confirmed.kind = EditKind::ReviewedSource {
            revision: doc.action_revision.clone(),
            digest: "verified".into(),
        };
        let mut submitted = false;
        browser.handle_key(
            Enter.into(),
            &Paging::default(),
            &load,
            |target, value, _| {
                assert_eq!(target, &confirmed);
                assert_eq!(value, "tomorrow");
                submitted = true;
                let (tx, rx) = mpsc::channel();
                tx.send(Ok(None)).expect("open editor");
                Ok(rx)
            },
        );
        assert!(submitted);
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
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    browser.enter(&load);
    press(&mut browser, Char('A'));
    finish(&mut browser);
    let dialog = browser.dialog.as_mut().expect("action list");
    let target = "notes.md";
    dialog.request.node_path = target.into();
    let set_property = vec![PropertyAction {
        node_path: target.into(),
        declaration: "rust.fn.property".into(),
        property: "property".into(),
        constraint: long.clone(),
    }];
    dialog.stage = Stage::Available(ActionList::from_offers(
        target,
        AvailableActions {
            node_path: target.into(),
            workspace: Vec::new(),
            moves: Vec::new(),
            blocked: Default::default(),
            rejected_creations: Default::default(),
            delete: None,

            revision: String::new(),
            create: vec![],
            set_property,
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
            .contains("▸ @set-property")
    );
    browser.dialog_key(
        KeyEvent::new(Char('x'), KeyModifiers::CONTROL),
        &Paging::default(),
        &load,
    );
    press(&mut browser, Down);
    browser.dialog_key(
        KeyEvent::new(Char('x'), KeyModifiers::CONTROL),
        &Paging::default(),
        &load,
    );
    for key in [Down, Down] {
        press(&mut browser, key);
    }
    browser.dialog_key(
        KeyEvent::new(Char('x'), KeyModifiers::CONTROL),
        &Paging::default(),
        &load,
    );
    for key in [Down, Down, Down, Down] {
        press(&mut browser, key);
    }
    let mut narrow = snapshot(&browser, 26, 10).1;
    while narrow.more {
        browser.dialog_key(KeyCode::PageDown.into(), &narrow, &load);
        narrow = snapshot(&browser, 26, 10).1;
    }
    let (last, widened) = snapshot(&browser, 84, 10);
    assert!(last.iter().any(|row| row.contains("255")));
    assert!(!widened.more);
    browser.dialog_key(KeyCode::PageUp.into(), &widened, &load);
    let (prior, page) = snapshot(&browser, 84, 10);
    assert_ne!(last, prior);
    assert!(page.more);
    browser.dialog_key(KeyCode::PageDown.into(), &page, &load);
    assert_eq!(last, snapshot(&browser, 84, 10).0);
}

#[test]
fn action_window_keeps_its_target_in_the_title_and_q_closes_each_state() {
    use ardent_core::actions::AvailableActions;

    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Properties::default())));
    browser.enter(&load);
    let path = "src/nested/really_long_directory_name/engine.rs#fn reset";
    for stage in [
        Stage::LoadingActions,
        Stage::Available(ActionList::from_offers(
            path,
            AvailableActions {
                node_path: path.into(),
                workspace: Vec::new(),
                moves: Vec::new(),
                blocked: Default::default(),
                rejected_creations: Default::default(),
                delete: None,

                revision: String::new(),
                create: vec![],
                set_property: vec![],
            },
        )),
        Stage::Done,
    ] {
        press(&mut browser, Char('A'));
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

#[test]
fn paging_a_failed_run_reaches_the_last_completed_step() {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(Arc::new(AtomicUsize::new(0)))));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    for message in [
        "failed".into(),
        format!("{}End of error", "long error message ".repeat(100)),
    ] {
        let dialog = browser.dialog.as_mut().expect("agent");
        let long = message.contains("End of error");
        dialog.stage = Stage::Failed(message);
        dialog.reset_scroll();
        dialog.log = (0..35).map(|i| format!("finished step {i}")).collect();
        let mut reached_last = false;
        let mut read_error = false;
        for _ in 0..50 {
            let (rows, paging) = snapshot(&browser, 60, 12);
            let text = rows.join("\n");
            read_error |= text.contains("End of error");
            reached_last |= text.contains("finished step 34");
            if reached_last {
                break;
            }
            browser.dialog_key(KeyCode::PageDown.into(), &paging, &load);
        }
        assert!(reached_last && (!long || read_error));
        for _ in 0..50 {
            let (_, paging) = snapshot(&browser, 70, 14);
            browser.dialog_key(KeyCode::PageUp.into(), &paging, &load);
        }
        let dialog = browser.dialog.as_ref().expect("agent");
        assert_eq!((dialog.scroll, dialog.error_scroll), (0, 0));
    }
}

struct ConversationAgent(mpsc::Sender<AgentRequest>);

impl HostedAgent for ConversationAgent {
    fn plan(&self, request: AgentRequest, _: &AgentFeedback) -> io::Result<AgentReply> {
        self.0.send(request).map_err(io::Error::other)?;
        Ok(AgentReply::Answer(format!(
            "{}Last line",
            "A paragraph about the selected node.\n".repeat(12)
        )))
    }
}

#[test]
fn only_unprefixed_bar_text_and_literal_modal_text_reach_the_agent() {
    let (sent, requests) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.enter(&load);
    for key in [Char(':'), Char('x'), Enter] {
        press(&mut browser, key);
    }
    assert!(
        snapshot(&browser, 80, 16)
            .0
            .join("\n")
            .contains("agent unavailable")
    );
    browser.agent = Some(Arc::new(ConversationAgent(sent)));
    for key in [KeyCode::Home, Char('>'), Enter, Tab] {
        press(&mut browser, key);
    }
    assert!(requests.try_recv().is_err());
    assert!(browser.conversation.is_empty());
    assert_eq!(browser.bar_input().expect("command").values[0], ">x");
    for key in [KeyCode::Backspace, KeyCode::End, Char('>'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    assert_eq!(requests.try_recv().expect("question").prompt, "x>");
    for key in [Char('>'), Char('x'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    assert_eq!(requests.try_recv().expect("literal text").prompt, ">x");
}

#[test]
fn property_questions_preserve_the_owner_and_qualified_name_across_turns() {
    let (sent, requests) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ConversationAgent(sent)));
    let properties = |_: &str| {
        let mut doc = editing_document("tomorrow")?;
        doc.declarations.insert((1, 1), "issue.due".into());
        doc.declarations.insert((1, 2), "review.due".into());
        doc.edits.clear();
        Ok::<_, io::Error>(doc)
    };
    browser.enter(&properties);
    for key in [Down, Tab, Char('>')] {
        browser.key(key, 5, false, &properties);
    }
    assert!(browser.command_menu.is_none());
    for c in ":>create rust.fn reset".chars() {
        browser.key(Char(c), 5, false, &properties);
    }
    browser.key(Enter, 5, false, &properties);
    assert!(
        browser
            .closed_draft_message
            .as_deref()
            .is_some_and(|s| s.contains("unavailable"))
    );
    assert!(browser.pending_action.is_none() && browser.conversation.is_empty());
    for key in [Esc, Char(':'), Char('a'), Esc, Char(':'), Char('a'), Enter] {
        browser.key(key, 5, false, &properties);
    }
    finish_with(&mut browser, &properties);
    let first = requests.try_recv().expect("inline");
    assert_eq!(first.property.as_deref(), Some("issue.due"));
    assert!(
        snapshot(&browser, 100, 22)
            .0
            .join("\n")
            .contains("⁘issue.due")
    );
    for key in [Esc, Char('q'), Char('p')] {
        browser.key(key, 5, false, &properties);
    }
    browser.select_inspector_path(&["review.due"], &properties);
    for key in [Char(':'), Char('b'), Enter] {
        browser.key(key, 5, false, &properties);
    }
    finish_with(&mut browser, &properties);
    let second = requests.try_recv().expect("modal");
    assert_eq!(second.node_path, first.node_path);
    assert_eq!(second.property.as_deref(), Some("review.due"));
    assert_eq!(second.history.len(), 2);
    assert!(second.history.iter().all(|t| t.property == first.property));
    let history = conversation::transcript_lines(&browser.conversation).join("\n");
    assert!(history.contains("⁘issue.due") && history.contains("⁘review.due"));
    browser.dialog.as_mut().expect("agent").stage = Stage::Clarify {
        revision: second.revision.clone(),
        question: "Which date?".into(),
        observed_revisions: Default::default(),
    };
    press(&mut browser, Esc);
    assert_eq!(browser.command_row().map(|(_, pos)| pos), Some((1, 2)));
    for key in [Char('q'), Tab, Char('q'), Char('G'), Char('c'), Enter] {
        browser.key(key, 5, false, &properties);
    }
    finish_with(&mut browser, &properties);
    let clarification = requests.try_recv().expect("clarification");
    assert_eq!(clarification.property, second.property);
    assert_eq!(
        clarification.clarifications,
        [("Which date?".into(), "c".into())]
    );
    browser.loader = Some(Arc::new(|_| {
        let mut doc = editing_document("tomorrow")?;
        doc.declarations.insert((1, 2), "issue.due".into());
        doc.declarations.insert((0, 0), "review.due".into());
        Ok(doc)
    }));
    for key in [Char('e'), Enter] {
        browser.key(key, 5, false, &properties);
    }
    finish_with(&mut browser, &properties);
    assert!(requests.try_recv().is_err());
    assert!(
        matches!(browser.dialog.as_ref().map(|d| &d.stage), Some(Stage::Failed(error)) if error.contains("target is no longer available"))
    );
    for key in [Esc, Char(':'), Char('d'), Enter] {
        browser.key(key, 5, false, &properties);
    }
    finish_with(&mut browser, &properties);
    assert!(requests.try_recv().expect("node").property.is_none());
}

#[test]
fn message_bar_and_modal_keep_turns_targets_and_reading_position() {
    let (sent, requests) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ConversationAgent(sent)));
    browser.enter(&load);
    for key in [Char(':'), Char(' '), Enter, Esc, Char('g')] {
        press(&mut browser, key);
    }
    assert!(browser.dialog.is_none() && requests.try_recv().is_err());
    press(&mut browser, Char(':'));
    for ch in "why?".chars() {
        press(&mut browser, Char(ch));
    }
    press(&mut browser, KeyCode::Left);
    browser.list.messages.push("project warning".into());
    let rows = snapshot(&browser, 56, 20).0.join("\n");
    assert!(rows.contains("project warning") && rows.contains(":why?"));
    press(&mut browser, Char('q'));
    press(&mut browser, Enter);
    finish(&mut browser);
    let first = requests.try_recv().expect("first question");
    assert_eq!(first.prompt, "whyq?");
    assert!(first.history.is_empty());
    let (rows, frame) = snapshot(&browser, 48, 16);
    assert!(rows.join("\n").contains("Last line"));
    browser.dialog_key(KeyCode::PageUp.into(), &frame, &load);
    let before = snapshot(&browser, 48, 16).1.first_row;
    press(&mut browser, Esc);
    press(&mut browser, Down);
    press(&mut browser, Char('G'));
    assert_eq!(snapshot(&browser, 48, 16).1.first_row, before);
    for ch in "Why: here?".chars() {
        press(&mut browser, Char(ch));
    }
    press(&mut browser, Enter);
    finish(&mut browser);
    let follow = requests.try_recv().expect("follow-up");
    assert_eq!(follow.prompt, "Why: here?");
    assert_eq!(follow.node_path, first.node_path);
    assert_eq!(follow.history.len(), 2);
    assert!(matches!(follow.history[0].speaker, Speaker::Reader));
    assert!(matches!(follow.history[1].speaker, Speaker::Agent));
    assert!(follow.history[1].text.ends_with("Last line"));
    press(&mut browser, Esc);
    for key in [Char(':'), Char('y'), Enter] {
        press(&mut browser, key);
    }
    finish(&mut browser);
    let new = requests.try_recv().expect("fresh exchange");
    assert_ne!(new.node_path, first.node_path);
    assert_eq!(new.history.len(), 4);
    let history = conversation::transcript_lines(&browser.conversation).join("\n");
    for target in [&first.node_path, &new.node_path] {
        assert!(history.contains(&format!("Ask agent: {target}")));
    }
    assert!(history.contains("You: Why: here?") && history.contains("Agent: A paragraph"));
    assert!(Browser::new(files(None)).conversation.is_empty());
}

#[test]
fn a_pending_agent_reply_preserves_the_next_bar_question() {
    let (release, wait) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(WaitingAgent(Mutex::new(wait))));
    browser.enter(&load);
    for key in [
        Char(':'),
        Char('a'),
        Enter,
        Esc,
        Char(':'),
        Char('b'),
        Enter,
    ] {
        press(&mut browser, key);
    }
    assert_eq!(browser.conversation.len(), 1);
    let draft = browser.bar_input().expect("draft retains focus");
    assert_eq!((draft.values[0].as_str(), draft.caret), ("b", 1));
    browser.message_hold = Duration::ZERO;
    browser.expire_confirmation(Instant::now());
    let notice = snapshot(&browser, 100, 24).0.join("\n");
    assert!(
        notice.contains("Pending request for notes.md. Press Tab"),
        "{notice}"
    );

    release.send(()).expect("finish planning");
    finish(&mut browser);
    press(&mut browser, Enter);
    press(&mut browser, KeyCode::Left);
    press(&mut browser, Char('y'));
    assert_eq!(browser.bar_input().expect("draft").values[0], "yb");
    assert_eq!(browser.conversation.len(), 2);
    press(&mut browser, Tab);
    assert!(matches!(
        browser.dialog.as_ref().expect("unapproved plan").stage,
        Stage::Review(_)
    ));
    press(&mut browser, Char('n'));
    let draft = browser.bar_input().expect("resume original draft");
    assert_eq!(draft.values[0], "yb");
    assert_eq!(draft.caret, 1);
}

#[test]
fn cancel_clarification_and_submit_the_parked_draft_on_another_node() {
    let (sent, requests) = mpsc::channel();
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(ConversationAgent(sent)));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    browser.dialog.as_mut().expect("dialog").stage = Stage::Clarify {
        revision: "initial".into(),
        question: "Which property?".into(),
        observed_revisions: Default::default(),
    };
    for key in [Char('q'), Esc, Down, Char(':'), Char('z'), Enter, Tab] {
        press(&mut browser, key);
    }
    assert_eq!(
        browser
            .dialog
            .as_ref()
            .expect("clarification draft")
            .input
            .values[0],
        "q"
    );
    browser.dialog_key(
        KeyEvent::new(Char('g'), KeyModifiers::CONTROL),
        &Paging::default(),
        &load,
    );
    assert!(requests.try_recv().is_err());
    press(&mut browser, Enter);
    finish(&mut browser);
    let next = requests.try_recv().expect("new request");
    assert_eq!(next.prompt, "z");
    assert_ne!(next.node_path, "notes.md");
    assert!(next.clarifications.is_empty());
}

#[test]
fn an_unbound_modal_can_be_reopened_from_the_message_bar() {
    let mut browser = Browser::new(files(None));
    let prefs = ardent_core::config::BrowserPreferences::from_yaml(
        "schema: 1\nbrowser: {keymap: {outline: {ask_agent: [], compose_agent: ';'}}}",
    )
    .expect("preferences");
    browser.keymap = crate::keymap::Keymap::new(&prefs).expect("keymap");
    let (release, wait) = mpsc::channel();
    browser.agent = Some(Arc::new(WaitingAgent(Mutex::new(wait))));
    browser.enter(&load);
    for key in [Char(';'), Char('a'), Enter, Esc] {
        press(&mut browser, key);
    }
    release.send(()).expect("finish planning");
    finish(&mut browser);
    assert!(
        browser
            .agent_notice()
            .expect("reply notice")
            .contains("Press ; in the outline, then Tab")
    );
    press(&mut browser, Char(';'));
    press(&mut browser, Tab);
    assert!(matches!(
        browser
            .dialog
            .as_ref()
            .filter(|d| !d.minimized)
            .expect("reopened plan")
            .stage,
        Stage::Review(_)
    ));
}

#[test]
fn inspect_multiline_steps_without_approving_them() -> io::Result<()> {
    let mut browser = Browser::new(files(None));
    browser.agent = Some(Arc::new(Agent(Arc::default())));
    browser.enter(&load);
    press(&mut browser, Char('G'));
    let step = |summary: &str, body: &str, reason: &str| PlanStep {
        reason: reason.into(),
        summary: summary.into(),
        details: vec![
            "target: math.rs#fn a/body".into(),
            "action: @set-property".into(),
            "using: step 1, step 2".into(),
        ],
        initialized_type: None,
        moves: Vec::new(),
        replacements: Vec::new(),
        replaces_contents: true,
        arguments: vec![("argument".into(), body.into())],
    };
    let long_reason = "Rename the declaration and update the implementation and all four call sites across three files.";
    let plan = AgentPlan::reviewed(
        vec![
            step(
                "Short",
                "\r\n    a();\r\n      b();\r\n    ",
                "Use checked arithmetic.\nReport overflow to the caller.",
            ),
            step(
                "Long",
                "first\nsecond\nthird\nfourth\nlast\u{202e}",
                long_reason,
            ),
        ],
        |_| unreachable!("navigation cannot approve a plan"),
    )?;
    browser.dialog.as_mut().expect("modal").stage = Stage::Review(plan);
    let screen = |browser: &Browser| snapshot(browser, 80, 22).0.join("\n");
    let key = |browser: &mut Browser, key: KeyCode| {
        let paging = snapshot(browser, 80, 22).1;
        browser.handle_key(key.into(), &paging, &load, |_, _, _| {
            unreachable!("read-only viewer")
        });
    };
    let start = screen(&browser);
    assert!(start.contains("> ▸ 1 Short") && start.contains("▸ 2 Long") && !start.contains("a();"));
    key(&mut browser, Char('l'));
    for label in [
        "├─⚬ target: math.rs#fn a/body",
        "├─⚬ action: @set-property",
        "├─⚬ using: step 1, step 2",
        "├─⚬ reason: (2 lines)",
        "└─⚬ argument (2 lines)",
    ] {
        key(&mut browser, Char('j'));
        assert!(screen(&browser).contains(&format!("> {label}")));
    }
    key(&mut browser, Char('k'));
    key(&mut browser, Char('l'));
    assert!(screen(&browser).contains("> ├─⚬ reason: (2 lines)"));
    key(&mut browser, Char('v'));
    assert!(
        screen(&browser).contains("View reason")
            && screen(&browser).contains("Report overflow to the caller.")
    );
    key(&mut browser, Esc);
    key(&mut browser, Char('h'));
    assert!(screen(&browser).contains("> ▾ 1 Short"));
    for ch in ['j', 'j', 'j', 'j', 'j', 'v'] {
        key(&mut browser, Char(ch));
    }
    assert!(screen(&browser).contains("View Short") && screen(&browser).contains("a();"));
    for k in [Char('e'), Char('y'), Char('n'), Enter, Char(':')] {
        key(&mut browser, k);
    }
    assert!(browser.text_viewer.is_some());
    key(&mut browser, Esc);
    assert!(
        screen(&browser).contains("> └─⚬ argument (2 lines)") && !screen(&browser).contains("a();")
    );
    for ch in ['j', 'l', 'j', 'j', 'j', 'j'] {
        key(&mut browser, Char(ch));
    }
    let review = screen(&browser);
    let mut rows = review
        .lines()
        .skip_while(|row| !row.contains("> ├─⚬ reason: Rename"));
    assert!(rows.next().is_some_and(|row| row.contains('…')), "{review}");
    assert!(
        rows.next()
            .is_some_and(|row| row.contains("⚬ argument (5 lines)")),
        "{review}"
    );
    key(&mut browser, Char('v'));
    assert_eq!(
        browser.text_viewer.as_ref().expect("full reason").text,
        long_reason
    );
    key(&mut browser, Esc);
    assert_eq!(screen(&browser), review);
    for ch in ['j', 'v'] {
        key(&mut browser, Char(ch));
    }
    let mut reached_end = false;
    for _ in 0..12 {
        let (rows, paging) = snapshot(&browser, 48, 12);
        if rows.join("\n").contains(r"last\u{202e}") {
            reached_end = true;
            break;
        }
        assert!(paging.more);
        browser.handle_key(
            KeyCode::PageDown.into(),
            &paging,
            &load,
            |_, _, _| unreachable!(),
        );
    }
    assert!(reached_end);
    key(&mut browser, Char('q'));
    assert!(screen(&browser).contains("> └─⚬ argument (5 lines)"));
    key(&mut browser, Char('n'));
    assert!(browser.dialog.as_ref().is_some_and(|d| d.minimized));
    Ok(())
}
