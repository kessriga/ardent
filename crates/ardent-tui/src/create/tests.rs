use std::sync::{Arc, Mutex};

use ardent_core::actions::{CreateArgument, Created, SourceActions};
use ardent_core::outline::ScannedNode;
use crossterm::event::KeyCode::{self, Char, Down, Enter, Esc, Tab};

use super::*;
use crate::render::snapshot;
use crate::tests::{files, scanned_document};

struct Fixture {
    types: Vec<CreateSignature>,
    submissions: Arc<Mutex<Vec<Vec<String>>>>,
}

impl SourceActions for Fixture {
    fn list(&mut self, _: &str, _: &str) -> io::Result<Vec<CreateSignature>> {
        Ok(self.types.clone())
    }

    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        kind: &str,
        args: &[String],
    ) -> io::Result<Created> {
        assert_eq!(parent, "notes.md");
        assert_eq!(revision, structure::content_hash(b"before"));
        self.submissions
            .lock()
            .expect("submissions")
            .push(args.to_vec());
        if args.first().is_some_and(|name| name == "duplicate") {
            return Err(io::Error::other("name already exists"));
        }
        let name = args.first().map_or("new", String::as_str);
        Ok(Created {
            node_path: format!(
                "notes.md#{} {name}",
                kind.strip_prefix("rust.").expect("Rust type")
            ),
            refresh_error: None,
        })
    }
}

fn signature(kind: &str, fields: &[(&str, bool)]) -> CreateSignature {
    CreateSignature {
        child_type: kind.into(),
        arguments: fields
            .iter()
            .map(|(name, required)| CreateArgument {
                name: (*name).into(),
                required: *required,
            })
            .collect(),
    }
}

fn document(name: Option<&str>) -> Document {
    let source = if name.is_some() { "after" } else { "before" };
    let children: Vec<_> = name
        .into_iter()
        .map(|label| ScannedNode {
            label: label.to_owned(),
            kind: "fn".into(),
            range: 0..source.len(),
            declared_name: false,
            label_ranges: vec![],
            children: vec![],
        })
        .collect();
    scanned_document("rust", "notes.md", source.into(), &children)
}

fn press(browser: &mut Browser, key: KeyCode, load: &impl Fn(&str) -> io::Result<Document>) {
    browser.key(key, 12, false, load);
    browser.finish_action(load);
}

#[test]
fn name_correction_and_creation_run_through_outline_input() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| {
        let created = submissions
            .lock()
            .expect("submissions")
            .iter()
            .any(|args| args == &["q"]);
        Ok(document(created.then_some("fn q")))
    };
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('a'), &load);
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("+ rust.fn  name:")
    );
    for c in "duplicate".chars() {
        press(&mut browser, Char(c), &load);
    }
    press(&mut browser, Enter, &load);
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("name already exists")
    );
    press(&mut browser, Char('q'), &load);
    press(&mut browser, Enter, &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("duplicate")], vec![String::from("q")]]
    );
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert!(page.create.is_none());
    assert_eq!(
        page.document.outline.nodes[page.tree.selected].path,
        "notes.md#fn q"
    );
    assert!(page.tree.visible().any(|i| i == page.tree.selected));
}

#[test]
fn choose_a_type_and_confirm_a_parameterless_request() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('a'), &load);
    assert!(!snapshot(&browser, 110, 30).0.join("\n").contains("+ rust."));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![
            signature("rust.fn", &[("name", true)]),
            signature("rust.empty", &[]),
        ],
        submissions: submissions.clone(),
    })));
    press(&mut browser, Char('a'), &load);
    let picker = snapshot(&browser, 110, 30).0.join("\n");
    assert!(picker.contains("+ rust.fn"));
    assert!(picker.contains("+ rust.empty"));
    press(&mut browser, Esc, &load);
    press(&mut browser, Char('a'), &load);
    press(&mut browser, Down, &load);
    press(&mut browser, Enter, &load);
    assert!(submissions.lock().expect("submissions").is_empty());
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("Enter to create")
    );
    press(&mut browser, Enter, &load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[Vec::<String>::new()]
    );
}

#[test]
fn focus_first_required_argument_and_cancel_before_submission() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("optional", false), ("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('a'), &load);
    press(&mut browser, Enter, &load);
    assert!(
        snapshot(&browser, 110, 30)
            .0
            .join("\n")
            .contains("name is required")
    );
    press(&mut browser, Char('r'), &load);
    press(&mut browser, Tab, &load);
    press(&mut browser, Char('x'), &load);
    press(&mut browser, Esc, &load);
    assert!(submissions.lock().expect("submissions").is_empty());
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    assert!(page.create.is_none());
    assert_eq!(page.tree.selected, 0);
}

#[test]
fn cancel_a_queued_submission_before_the_service_can_take_it() -> io::Result<()> {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let fixture = Arc::new(Mutex::new(Fixture {
        types: vec![],
        submissions: submissions.clone(),
    }));
    let busy = fixture.lock().expect("service lock");
    let mut pending = Pending::start(
        fixture.clone(),
        "notes.md".into(),
        structure::content_hash(b"before"),
        Operation::Create {
            kind: "rust.fn".into(),
            arguments: vec!["later".into()],
        },
    )?;
    assert!(pending.cancel());
    drop(busy);
    assert!(pending.join().is_err());
    assert!(submissions.lock().expect("submissions").is_empty());
    Ok(())
}

#[test]
fn refreshing_a_draft_keeps_its_original_revision() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    browser.actions = Some(Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    })));
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    press(&mut browser, Char('a'), &load);
    press(&mut browser, Char('q'), &load);
    let reload = |_: &str| Ok(document(Some("other")));
    browser.refresh(files(None), &reload);
    let Some(Screen::Outline(page)) = browser.screen() else {
        unreachable!("open file")
    };
    let draft = page.create.as_ref().expect("draft survives refresh");
    assert_eq!(draft.revision, structure::content_hash(b"before"));
    assert_ne!(
        draft.revision,
        structure::content_hash(&page.document.bytes)
    );
    press(&mut browser, Esc, &reload);
    assert!(submissions.lock().expect("submissions").is_empty());
}

#[test]
fn typing_before_discovery_returns_enters_the_inline_field() {
    let submissions = Arc::new(Mutex::new(Vec::new()));
    let mut browser = Browser::new(files(None));
    let service = Arc::new(Mutex::new(Fixture {
        types: vec![signature("rust.fn", &[("name", true)])],
        submissions: submissions.clone(),
    }));
    browser.actions = Some(service.clone());
    let load = |_: &str| Ok(document(None));
    press(&mut browser, Enter, &load);
    let busy = service.lock().expect("lock service");
    for key in [Char('a'), Char('q'), Enter] {
        browser.key(key, 12, false, &load);
    }
    drop(busy);
    browser.finish_action(&load);
    browser.finish_action(&load);
    assert_eq!(
        submissions.lock().expect("submissions").as_slice(),
        &[vec![String::from("q")]]
    );
}
