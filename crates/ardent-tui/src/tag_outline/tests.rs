use super::*;
use ardent_core::actions::DraftProperty;
use ardent_core::config::Config;
use ardent_core::project_tags::{TagDraft, TagHost};
use crossterm::event::KeyCode::{Char, Down, Enter, Esc};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use std::time::{Duration, Instant};

use crate::render::snapshot;
use crate::tests::{files, scanned_document};

#[derive(Default)]
struct Host {
    uses: Arc<AtomicUsize>,
    saved: Arc<Mutex<Vec<String>>>,
}

fn catalog() -> TagCatalog {
    TagCatalog {
        results: Default::default(),
        definitions: Config::from_yaml(
            "schema: 1
formats: {markdown: {}}
tag-definitions:
  reviewer: {}
  issue:
    properties:
      priority: {type: integer, required: true}
  tagged:
    properties:
      labels: {type: list<tag>, required: true}",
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
    fn preview_tag(
        &self,
        draft: &TagDraft,
        _: &dyn Fn() -> bool,
    ) -> io::Result<(String, Vec<DraftProperty>)> {
        let catalog = catalog();
        let mut fields = draft.required_fields(&catalog.definitions)?;
        fields.retain(|f| !draft.fields.contains_key(&f.declaration));
        Ok((catalog.revision, fields))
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
    fn tag_revision(&self, _: &str) -> io::Result<String> {
        Ok("rename revision".into())
    }
    fn tag_uses(&self, _: &str) -> io::Result<(usize, String)> {
        let uses = self.uses.load(Ordering::Relaxed);
        Ok((uses, uses.to_string()))
    }
    fn change_tag(&self, name: &str, replacement: Option<&str>, revision: &str) -> io::Result<()> {
        let current = match replacement {
            Some(_) => self.tag_revision(name)?,
            None => self.tag_uses(name)?.1,
        };
        if revision != current {
            return Err(io::Error::other("Tag uses changed."));
        }
        self.saved
            .lock()
            .expect("writes")
            .push(format!("{name} -> {replacement:?}"));
        Ok(())
    }
}

pub(crate) fn load(path: &str) -> io::Result<Document> {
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

pub(crate) fn browser() -> (Browser, Arc<Mutex<Vec<String>>>) {
    let host = Host::default();
    host.uses.store(3, Ordering::Relaxed);
    let saved = host.saved.clone();
    let mut browser = Browser::new(files(None));
    browser.tag_host = Some(Arc::new(Mutex::new(Box::new(host))));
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
fn assignment_runs_once_and_returns_queued_input_to_the_same_page() -> io::Result<()> {
    let (mut browser, saved) = browser();
    type_text(&mut browser, "t#reviewer");
    browser.loader = Some(Arc::new(load));
    key(&mut browser, Enter);
    let next = KeyEvent::from(Char('j'));
    browser
        .pending_tag
        .as_mut()
        .expect("pending assignment")
        .keys
        .push(next);
    let start = Instant::now();
    loop {
        if let Some(keys) = browser.poll_tag(&load) {
            assert_eq!(keys, [next]);
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::yield_now();
    }
    assert!(browser.poll_tag(&load).is_none());
    assert_eq!(*saved.lock().expect("assignment"), ["assign reviewer"]);
    Ok(())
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
    assert!(
        screen.find("Create #review") < screen.find("#reviewer"),
        "{screen}"
    );
    key(&mut browser, Enter);
    assert!(view(&browser).contains("base: #system.tag"));
    key(&mut browser, Enter);
    type_text(&mut browser, "t#review");
    key(&mut browser, Down);
    key(&mut browser, Enter);
    type_text(&mut browser, "t#reviewer");
    key(&mut browser, Enter);
    assert_eq!(
        *saved.lock().expect("writes"),
        [
            "review:system.tag:true",
            "assign reviewer",
            "assign reviewer"
        ]
    );
}

#[test]
fn create_from_the_catalog_root_reveals_project_and_scrolls_to_the_last_child() {
    let (mut browser, saved) = browser();
    key(&mut browser, Char('T'));
    assert!(!view(&browser).contains("#tagged"));
    key(&mut browser, Char('o'));
    let screen = view(&browser);
    let last = screen.find("├─+ #tagged").expect("unfolded project tags");
    let draft = screen.find("└─  New tag:").expect("name input");
    assert!(last < draft, "{screen}");
    let short = snapshot(&browser, 110, 5).0.join("\n");
    assert!(short.contains("└─  New tag:"), "{short}");
    key(&mut browser, Esc);
    assert!(view(&browser).contains("└─+ #tagged"));
    assert!(saved.lock().expect("writes").is_empty());
}

#[test]
fn rename_has_a_visible_bar_at_the_edit_position() -> Result<(), std::convert::Infallible> {
    use ratatui::{
        Terminal,
        backend::{Backend, TestBackend},
        style::Modifier,
    };
    let (mut browser, writes) = browser();
    for k in [Char('T'), Down, Down, Char('l'), Down, Char('e')] {
        key(&mut browser, k);
    }
    assert!(browser.renaming_tag());
    key(&mut browser, KeyCode::Left);
    let mut terminal = Terminal::new(TestBackend::new(120, 25))?;
    terminal.draw(|frame| {
        crate::render::draw(frame, &browser);
    })?;
    let pos = terminal.backend_mut().get_cursor_position()?;
    let cell = &terminal.backend().buffer()[pos];
    assert_eq!(cell.symbol(), "e");
    assert!(!cell.modifier.contains(Modifier::REVERSED));
    key(&mut browser, Char('x'));
    key(&mut browser, Enter);
    assert!(!browser.renaming_tag());
    assert_eq!(
        *writes.lock().expect("writes"),
        ["issue -> Some(\"issuxe\")"]
    );
    Ok(())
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
fn namespaces_combine_packages_and_sort_rows_by_kind_then_full_id() -> io::Result<()> {
    use ardent_core::tags::FormatTag;
    let mut catalog = catalog();
    let mut tags = BTreeMap::new();
    for (id, base, format) in [
        ("markdown.checkbox", "utils.li", true),
        ("markdown.field", "system.property", true),
        ("markdown.action", "system.action", false),
        ("markdown.task", "system.tag", false),
    ] {
        tags.insert(
            id.into(),
            FormatTag {
                tags: vec![base.into()],
                format_plugin: format.then(|| "markdown".into()),
                view_plugin: (!format).then(|| "markdown-task".into()),
                ..Default::default()
            },
        );
    }
    catalog
        .definitions
        .resolve_formats(tags, Default::default())
        .map_err(io::Error::other)?;
    let doc = Document::tag_catalog(catalog, Default::default(), Default::default());
    let labels: Vec<_> = doc
        .outline
        .nodes
        .iter()
        .filter(|n| n.path.starts_with("Tags#markdown/"))
        .map(|n| n.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "@markdown.action",
            "⁘markdown.field",
            "#markdown.checkbox",
            "#markdown.task"
        ]
    );
    let groups: Vec<_> = doc
        .outline
        .nodes
        .iter()
        .filter(|row| row.kind == "group")
        .map(|row| row.label.as_str())
        .collect();
    assert_eq!(groups, ["system", "project", "markdown", "utils"]);
    let mut page = Page::new(doc)?;
    let outline = &page.document.outline;
    for path in [
        "Tags#project/issue",
        "Tags#markdown/markdown.task",
        "Tags#markdown",
    ] {
        assert!(page.tree.reveal(outline, path));
    }
    page.tree.navigate(Action::Fold);
    let visible: Vec<_> = page
        .tree
        .visible()
        .map(|i| outline.nodes[i].label.as_str())
        .collect();
    assert!(visible.contains(&"#issue"));
    assert!(!visible.contains(&"#markdown.task"));
    assert!(!visible.contains(&"#markdown.checkbox"));
    Ok(())
}

#[test]
fn project_tag_markers_follow_the_type_chain_and_keep_the_selected_identity() {
    let load = |_: &str| {
        let mut catalog = catalog();
        catalog.definitions = Config::from_yaml(
            "schema: 1
tag-definitions:
  field: {base: system.property}
  qa.field: {base: field}
  command: {base: system.action}
  qa.command: {base: command}
  qa.combined: {base: field, tags: [qa.command]}
  review: {}",
        )
        .map_err(io::Error::other)?
        .tag_definitions;
        Ok(Document::tag_catalog(
            catalog,
            Default::default(),
            Default::default(),
        ))
    };
    let (mut browser, _) = browser();
    let press = |b: &mut Browser, key| b.key(key, 25, false, &load);
    for key in [Char('T'), Down, Down, Char('l')] {
        press(&mut browser, key);
    }
    let outline = view(&browser);
    assert!(
        outline.contains("@command") && outline.contains("⁘field") && outline.contains("#review"),
        "{outline}"
    );
    for id in ["qa.field", "qa.command", "qa.combined"] {
        let Screen::Outline(page) = &mut browser.opened.as_mut().expect("catalog").screen else {
            unreachable!("expected tag outline")
        };
        page.tree
            .reveal(&page.document.outline, &format!("Tags#qa/{id}"));
        assert_eq!(page.catalog_tag(), Some(id));
        assert_eq!(
            page.document.outline.nodes[page.tree.selected].label,
            if id == "qa.field" {
                "⁘qa.field"
            } else if id == "qa.command" {
                "@qa.command"
            } else {
                "@qa.combined"
            }
        );
        press(&mut browser, Char('p'));
        let inspection = view(&browser);
        if id == "qa.command" {
            assert!(
                inspection.contains("@qa.command properties"),
                "{inspection}"
            );
            assert!(inspection.contains("base: @command"), "{inspection}");
            assert!(inspection.contains("┄ @command"), "{inspection}");
        } else if id == "qa.combined" {
            assert!(
                inspection.contains("@qa.combined properties"),
                "{inspection}"
            );
            assert!(inspection.contains("tags: [@qa.command]"), "{inspection}");
        } else {
            assert!(
                inspection.contains(&format!("{id} properties")),
                "{inspection}"
            );
        }
        press(&mut browser, Esc);
        press(&mut browser, Char('e'));
        assert!(view(&browser).contains(&format!("New tag name: {id}")));
        press(&mut browser, Esc);
    }
}

#[test]
fn catalog_entries_fold_only_their_own_properties_and_open_leaf_details() -> io::Result<()> {
    use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};
    let load = |_: &str| {
        let definitions = Config::from_yaml(
            "schema: 1
formats: {demo: {}}
tag-definitions:
  issue: {properties: {estimate: integer}}
  task: {base: issue, properties: {due: string}}
  field: {base: system.property, properties: {units: string}}
  publish: {base: system.action, properties: {target: string}}
tag-extensions:
  demo.item: {properties: {extra: boolean}}",
        )
        .map_err(io::Error::other)?
        .tag_definitions;
        let mut catalog = TagCatalog {
            results: Default::default(),
            definitions,
            revision: "fixture".into(),
        };
        let item = FormatTag {
            is_final: false,
            format_plugin: Some("demo".into()),
            properties: [("local".into(), MemberDefinition::Type(ValueType::String))]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        catalog
            .definitions
            .resolve_formats(
                [("demo.item".into(), item)].into_iter().collect(),
                Default::default(),
            )
            .map_err(io::Error::other)?;
        Ok(Document::tag_catalog(
            catalog,
            Default::default(),
            Default::default(),
        ))
    };
    let (mut browser, _) = browser();
    let press = |b: &mut Browser, key| b.key(key, 25, false, &load);
    load(TAG_CATALOG)?;
    press(&mut browser, Char('T'));
    for (group, id, children) in [
        ("project", "task", &["due"][..]),
        ("project", "field", &["units"][..]),
        ("project", "publish", &["target"][..]),
        ("demo", "demo.item", &["local", "extra"][..]),
        (
            "system",
            "system.action",
            &[
                "preconditions",
                "call",
                "enabled",
                "granted-by",
                "arguments",
            ][..],
        ),
    ] {
        let tag_path = format!("Tags#{group}/{id}");
        let Screen::Outline(page) = &mut browser.opened.as_mut().expect("catalog").screen else {
            unreachable!("expected tag outline")
        };
        assert!(
            page.tree.reveal(&page.document.outline, &tag_path),
            "{tag_path}"
        );
        let paths: Vec<_> = page
            .tree
            .direct_children(page.tree.selected)
            .map(|child| {
                assert_eq!(page.tree.direct_children(child).count(), 0);
                page.document.outline.nodes[child].path.as_str()
            })
            .collect();
        let expected: Vec<_> = children
            .iter()
            .map(|name| format!("{tag_path}/{id}.{name}"))
            .collect();
        assert_eq!(paths, expected);
        press(&mut browser, Char('l'));
        press(&mut browser, Down);
        assert!(view(&browser).contains(&format!("⁘{}", children[0])));
        press(&mut browser, Char('p'));
        assert!(view(&browser).contains(&format!("⁘{id}.{} properties", children[0])));
        press(&mut browser, Esc);
        press(&mut browser, Char('h'));
        press(&mut browser, Char('h'));
    }
    Ok(())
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
        view(&browser).contains("┌─#issue properties─"),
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
fn delete_tag_modal_retains_focus_and_requires_the_updated_use_count() {
    let (mut browser, saved) = browser();
    let host = Host {
        saved: saved.clone(),
        ..Default::default()
    };
    let uses = host.uses.clone();
    browser.tag_host = Some(Arc::new(Mutex::new(Box::new(host))));
    key(&mut browser, Char('T'));
    let page = browser
        .opened
        .as_mut()
        .and_then(|file| match &mut file.screen {
            Screen::Outline(page) => Some(page),
            _ => None,
        })
        .expect("tag catalog outline");
    let target = page
        .document
        .outline
        .nodes
        .iter()
        .find(|n| n.label == "#issue")
        .expect("issue tag")
        .path
        .clone();
    page.tree.reveal(&page.document.outline, &target);
    browser.loader = Some(Arc::new(load));
    key(&mut browser, Char('d'));
    let pending = browser.pending_tag.as_mut().expect("counting uses");
    pending
        .keys
        .extend([KeyEvent::from(Enter), KeyEvent::from(Esc)]);
    let start = Instant::now();
    let queued = loop {
        if let Some(keys) = browser.poll_tag(&load) {
            break keys;
        }
        assert!(start.elapsed() < Duration::from_secs(3));
        std::thread::yield_now();
    };
    crate::terminal::replay(&mut browser, queued, |browser, event| {
        key(browser, event.code);
        Ok(None)
    })
    .expect("replay");
    assert!(browser.pending_tag.is_none());
    assert!(saved.lock().expect("writes").is_empty());
    browser.loader = None;
    let question = "Delete #issue? Used in 0 places.";
    assert!(view(&browser).contains("Confirm deletion"));
    assert_eq!(view(&browser).matches(question).count(), 1);
    for command in [KeyCode::Tab, Char('q'), Down, Char('T')] {
        key(&mut browser, command);
        assert!(view(&browser).contains(question));
    }
    key(&mut browser, Esc);
    assert!(!view(&browser).contains("Confirm deletion"));
    assert!(saved.lock().expect("writes").is_empty());
    key(&mut browser, Char('d'));
    uses.store(1, Ordering::Relaxed);
    key(&mut browser, Enter);
    assert!(view(&browser).contains("Used in 1 place."));
    assert!(saved.lock().expect("writes").is_empty());
    key(&mut browser, Enter);
    assert_eq!(*saved.lock().expect("writes"), ["issue -> None"]);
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
    assert!(view(&browser).contains("┌─#issue properties─"));
    key(&mut browser, Esc);
    key(&mut browser, Esc);
    browser.key(Char('t'), 25, false, &pending);
    browser.key(Esc, 25, false, &pending);
    ready(&mut browser);
    assert!(!browser.reading_tag_choices());
    assert_eq!(*saved.lock().expect("writes"), ["assign reviewer"]);
}

#[test]
fn commands_can_replace_loading_tags_and_navigate_immediately() {
    let (mut browser, _) = browser();
    let delayed_tags = |path: &str| match path {
        TAG_CATALOG => Err(io::Error::from(io::ErrorKind::WouldBlock)),
        crate::COMMAND_CATALOG => Ok(Document::command_catalog(
            catalog().definitions,
            vec![crate::CommandEntry {
                plugin: "test".into(),
                id: "issue".into(),
                unavailable: None,
            }],
        )),
        _ => load(path),
    };
    for c in "TjCjljp".chars() {
        browser.key(Char(c), 25, false, &delayed_tags);
    }
    assert_eq!(browser.open_path(), Some(crate::COMMAND_CATALOG));
    assert!(view(&browser).contains("#issue properties"));
    assert!(
        browser
            .apply(crate::BrowserUpdate::TagCatalogReady, &load)
            .is_empty()
    );
    assert!(view(&browser).contains("#issue properties"));
    key(&mut browser, Esc);
    key(&mut browser, Esc);
    assert_eq!(browser.open_path(), Some("notes.md"));

    // The same C is text while waiting for an inline tag assignment.
    for c in "tC".chars() {
        browser.key(Char(c), 25, false, &delayed_tags);
    }
    assert!(browser.reading_tag_choices());
    let buffered = browser.apply(crate::BrowserUpdate::TagCatalogReady, &load);
    assert_eq!(buffered.len(), 1);
    assert_eq!(buffered[0].code, Char('C'));
    key(&mut browser, buffered[0].code);
    assert_eq!(browser.open_path(), Some("notes.md"));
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
