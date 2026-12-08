use super::*;
use ardent_core::config::Config;
use ardent_core::project_tags::{TagDraft, TagHost};
use crossterm::event::KeyCode::{Char, Down, Enter, Esc};
use std::sync::{Arc, Mutex};

use crate::render::snapshot;
use crate::tests::{files, scanned_document};

#[derive(Default)]
struct Host {
    saved: Arc<Mutex<Vec<String>>>,
}

fn catalog() -> TagCatalog {
    TagCatalog {
        definitions: Config::from_yaml(
            "schema: 1
formats: {markdown: {}}
tag-definitions:
  reviewer: {}
  issue:
    properties:
      priority: {value-type: integer, required: true}
  tagged:
    properties:
      labels: {value-type: list<tag>, required: true}",
        )
        .expect("catalog fixture")
        .tag_definitions,
        revision: "fixture".into(),
    }
}

impl TagHost for Host {
    fn catalog(&self, _: &dyn Fn() -> bool) -> io::Result<TagCatalog> {
        Ok(catalog())
    }
    fn create_tag(
        &self,
        draft: &TagDraft,
        revision: &str,
        target: Option<&EditTarget>,
        _: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        assert_eq!(revision, "fixture");
        draft.values(&catalog().definitions)?;
        self.saved.lock().expect("writes").push(format!(
            "{}:{}:{}",
            draft.name,
            draft.type_tag,
            target.is_some()
        ));
        Ok(())
    }
    fn assign_tag(&self, name: &str, target: &EditTarget) -> io::Result<()> {
        assert_eq!(target.node, "notes.md");
        self.saved
            .lock()
            .expect("writes")
            .push(format!("assign {name}"));
        Ok(())
    }
    fn tag_uses(&self, _: &str) -> io::Result<(usize, String)> {
        Ok((3, "uses".into()))
    }
    fn change_tag(&self, name: &str, replacement: Option<&str>, revision: &str) -> io::Result<()> {
        assert_eq!(revision, "uses");
        self.saved
            .lock()
            .expect("writes")
            .push(format!("{name} -> {replacement:?}"));
        Ok(())
    }
}

fn load(path: &str) -> io::Result<Document> {
    if path == TAG_CATALOG {
        return Ok(Document::tag_catalog(
            catalog(),
            Default::default(),
            Default::default(),
        ));
    }
    let mut doc = scanned_document("markdown", path, String::new(), &[]);
    doc.edits.insert(
        (0, 0),
        EditTarget {
            kind: EditKind::AssignedTags {
                type_tag: "markdown.file".into(),
                fingerprint: String::new(),
                original: vec![],
                tags: vec![],
            },
            file: path.into(),
            node: path.into(),
            plugin: "@tags".into(),
            entry: String::new(),
            field: "tags".into(),
            row_name: "tags".into(),
            original: String::new(),
        },
    );
    Ok(doc)
}

fn browser() -> (Browser, Arc<Mutex<Vec<String>>>) {
    let host = Host::default();
    let saved = host.saved.clone();
    let mut browser = Browser::new(files(None));
    browser.tag_host = Some(Box::new(host));
    key(&mut browser, Enter);
    (browser, saved)
}

fn key(browser: &mut Browser, key: KeyCode) {
    browser.key(key, 25, false, &load);
}

fn type_text(browser: &mut Browser, text: &str) {
    for c in text.chars() {
        key(browser, Char(c));
    }
}

fn view(browser: &Browser) -> String {
    snapshot(browser, 140, 38).0.join("\n")
}

#[test]
fn assign_from_outline_selects_existing_or_creates_the_shorter_name() {
    let (mut browser, saved) = browser();
    type_text(&mut browser, "t#review");
    let screen = view(&browser);
    assert!(
        screen.contains("#reviewer") && screen.contains("Create #review"),
        "{screen}"
    );
    key(&mut browser, Down);
    key(&mut browser, Enter);
    assert!(view(&browser).contains("type: #tag"));
    key(&mut browser, Enter);
    type_text(&mut browser, "t#reviewer");
    key(&mut browser, Enter);
    assert_eq!(
        *saved.lock().expect("writes"),
        ["review:tag:true", "assign reviewer"]
    );
}

#[test]
fn create_suggestion_respects_package_names_and_required_lists_accept_json() {
    let (mut browser, saved) = browser();
    type_text(&mut browser, "t#markdown.new");
    let screen = view(&browser);
    assert!(
        screen.contains("No matches") && !screen.contains("Create #markdown.new"),
        "{screen}"
    );
    key(&mut browser, Esc);
    type_text(&mut browser, "t#sample");
    key(&mut browser, Enter);
    type_text(&mut browser, "tagged");
    key(&mut browser, Enter);
    assert!(view(&browser).contains("tagged.labels: enter a JSON array"));
    type_text(&mut browser, r#"["reviewer","issue"]"#);
    key(&mut browser, Enter);
    assert_eq!(*saved.lock().expect("writes"), ["sample:tagged:true"]);
}

#[test]
fn browse_inspect_fold_and_cancel_or_finish_a_typed_tag() {
    let (mut browser, saved) = browser();
    key(&mut browser, Char('T'));
    assert_eq!(browser.open_path(), Some(TAG_CATALOG));
    assert!(!view(&browser).contains("#reviewer"));
    for k in [Down, Down, Char('l'), Down, Char('p')] {
        key(&mut browser, k);
    }
    assert!(
        view(&browser).contains("#issue properties"),
        "{}",
        view(&browser)
    );
    key(&mut browser, Esc);
    key(&mut browser, Char('d'));
    assert!(view(&browser).contains("3 places"));
    key(&mut browser, Esc);
    for finish in [false, true] {
        type_text(&mut browser, "obug");
        key(&mut browser, Enter);
        type_text(&mut browser, "issue");
        key(&mut browser, Enter);
        assert!(view(&browser).contains("issue.priority"));
        if finish {
            key(&mut browser, Char('3'));
            key(&mut browser, Enter);
        } else {
            key(&mut browser, Esc);
            assert!(saved.lock().expect("writes").is_empty());
        }
    }
    assert_eq!(*saved.lock().expect("writes"), ["bug:issue:false"]);
    key(&mut browser, Esc);
    assert_eq!(browser.open_path(), Some("notes.md"));
}

#[test]
fn pending_catalog_can_close_and_inline_assignment_replays_typed_input() {
    fn ready(browser: &mut Browser) {
        for event in browser.apply(crate::BrowserUpdate::TagCatalogReady, &load) {
            key(browser, event.code);
        }
    }
    let (mut browser, saved) = browser();
    let pending = |path: &str| {
        if path == TAG_CATALOG {
            return Err(io::Error::from(io::ErrorKind::WouldBlock));
        }
        load(path)
    };
    browser.key(Char('T'), 25, false, &pending);
    assert_eq!(browser.open_path(), Some(TAG_CATALOG));
    browser.key(Esc, 25, false, &pending);
    ready(&mut browser);
    assert_eq!(browser.open_path(), Some("notes.md"));
    for c in "t#reviewer".chars() {
        browser.key(Char(c), 25, false, &pending);
    }
    assert!(browser.reading_tag_choices());
    browser.key(Enter, 25, false, &pending);
    ready(&mut browser);
    assert_eq!(*saved.lock().expect("writes"), ["assign reviewer"]);
    browser.key(Char('T'), 25, false, &pending);
    for c in "jjljp".chars() {
        browser.key(Char(c), 25, false, &pending);
    }
    ready(&mut browser);
    assert!(view(&browser).contains("#issue properties"));
    key(&mut browser, Esc);
    key(&mut browser, Esc);
    browser.key(Char('t'), 25, false, &pending);
    browser.key(Esc, 25, false, &pending);
    ready(&mut browser);
    assert!(!browser.reading_tag_choices());
    assert_eq!(*saved.lock().expect("writes"), ["assign reviewer"]);
}

#[test]
fn buffered_assignment_cannot_retarget_a_replaced_node() {
    let (mut browser, writes) = browser();
    let pending = |_: &str| Err(io::Error::from(io::ErrorKind::WouldBlock));
    for c in "t#reviewer".chars() {
        browser.key(Char(c), 25, false, &pending);
    }
    browser.key(Enter, 25, false, &pending);
    browser.refresh(files(None), &|path| {
        let mut doc = load(path)?;
        if let EditKind::AssignedTags { fingerprint, .. } =
            &mut doc.edits.get_mut(&(0, 0)).expect("assignment").kind
        {
            *fingerprint = "replacement".into();
        }
        Ok(doc)
    });
    assert!(
        browser
            .apply(crate::BrowserUpdate::TagCatalogReady, &load)
            .is_empty()
    );
    assert!(
        browser
            .closed_draft_message
            .as_deref()
            .is_some_and(|msg| msg.contains("node changed"))
    );
    assert!(writes.lock().expect("writes").is_empty());
}
