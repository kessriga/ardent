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
tag-definitions:
  reviewer: {}
  issue:
    properties:
      priority: {value-type: integer, required: true}",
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
