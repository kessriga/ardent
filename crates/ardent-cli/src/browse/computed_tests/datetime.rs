use super::*;

use ardent_core::commands::{Interaction, Target};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::RequiredValueError;
use std::task::{Context, Poll, Waker};

fn prepare_date(doc: &Document, field: &str, id: &str) -> TestResult<(EditTarget, String)> {
    let (&position, _) = doc
        .edits
        .iter()
        .find(|(_, t)| {
            t.field == field
                && matches!(
                    t.kind,
                    EditKind::Stored | EditKind::Tag { .. } | EditKind::UnsetTag { .. }
                )
        })
        .ok_or("missing edit")?;
    let commands = doc.property_commands(position.0, position.1);
    assert_eq!(
        commands.len(),
        2,
        "{:?} {:?}",
        doc.edits[&position],
        doc.diagnostics
    );
    let command = commands
        .iter()
        .find(|c| c.id().as_str() == id)
        .ok_or("missing command")?;
    let Target::Property { edit, .. } = command.target() else {
        return Err("wrong target".into());
    };
    let mut future =
        doc.prepare_property_command(position, command, &[], Interaction::default())?;
    for _ in 0..100 {
        if let Poll::Ready(value) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            return Ok((*edit.clone(), value?));
        }
    }
    Err("unexpected interaction".into())
}

fn assert_date_property(document: &Document, key: &str) {
    let definitions = &document.tag_definitions;
    let kind = definitions
        .property_definition(key)
        .expect("date declaration")
        .kind()
        .expect("date type");
    let id = definitions.type_entity(kind).expect("date type entity");
    assert_eq!(id, "datetime.DateTime");
    assert_eq!(
        definitions.property_base(Some(kind)),
        "datetime.date-property"
    );
    assert!(definitions.matches_tag("datetime.date-property", &[], "system.property"));
    assert_eq!(
        definitions.declaration_label("datetime.date-property"),
        "#datetime.date-property"
    );
    assert_eq!(
        definitions
            .inspect_tag(id)
            .expect("type")
            .type_tag
            .as_deref(),
        Some("system.type")
    );
    for (field, names) in [
        ("system.type.fields", ["date", "time?"]),
        ("system.type.functions", ["nextDate", "previousDate"]),
    ] {
        let value = definitions.tag_property_value(id, field).expect("metadata");
        assert!(names.iter().all(|name| value.contains(name)), "{value}");
    }
}

#[test]
fn whole_map_rules_check_the_stored_deadline_even_after_key_membership() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    install(&dir, "markdown-task", "view.wasm")?;
    fs::write(
        root.join(FILE),
        include_bytes!("../../../../../examples/notes.md"),
    )?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
views: {markdown-task: {}}
tag-definitions:
  schedule:
    tags: [markdown.task]
    invariants:
      - {name: key, formula: '"deadline" in node.properties', message: Expected key}
      - {name: count, formula: '"deadline" in node.properties && size(node.properties) > 0', message: Count}
      - {name: compare, formula: 'node.properties != {}', message: Compare}
      - {name: iterate, formula: 'node.properties.exists(k, k == "deadline")', message: Iterate}
"#,
    )?;
    layout::write_atomic(
        &dir,
        "views/notes.md/@tags.yaml",
        b"schema: 1
entries:
  - anchor: {path: 'notes.md#list.1/item.2', fingerprint: '9b9ce72d777f1219', status: confirmed}
    fields: {tags: [schedule]}
",
    )?;
    let stored = include_str!("../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    for (date, failures) in [("next Friday", 3), ("2026-12-01", 0)] {
        layout::write_atomic(
            &dir,
            "views/notes.md/markdown-task.yaml",
            stored.replace("2026-12-01", date).as_bytes(),
        )?;
        let doc = synced(root, FILE)?;
        assert_eq!(
            doc.invariant_failures.len(),
            failures,
            "{date}: {:?}",
            doc.diagnostics
        );
        for message in doc.invariant_failures.values() {
            assert!(
                message.contains("markdown.task.deadline") && !message.contains("Expected key"),
                "{message}"
            );
        }
    }
    Ok(())
}

#[test]
fn typed_deadline_formulas_follow_the_installed_view() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    install(&dir, "markdown-task", "view.wasm")?;
    let source = include_bytes!("../../../../../examples/notes.md");
    let stored = include_str!("../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    fs::write(root.join(FILE), source)?;
    let config = r#"schema: 1
views: {markdown-task: {}}
tag-definitions:
  schedule:
    tags: [markdown.task]
    properties:
      base-name: string
      copied: string
      short: string
      tomorrow: string
      present: boolean
      original: {type: datetime.DateTime}
      count: integer
    computed:
      schedule.base-name: {formula: 'node.properties["system.root.base"]'}
      schedule.copied: {template: '$deadline'}
      schedule.short: {formula: 'nextDate(node.properties.deadline).date'}
      schedule.present: {formula: '"markdown.task.deadline" in node.properties'}
      schedule.tomorrow: {formula: 'nextDate(node.properties["markdown.task.deadline"]).date'}
      schedule.original: {formula: 'previousDate(nextDate(node.properties["markdown.task.deadline"]))'}
      schedule.count: {formula: 'node.views["markdown-task"].filter(e, has(e.deadline)).size()'}
    invariants:
      - {name: stored, formula: 'node.properties.present == ("markdown.task.deadline" in node.properties)', message: Inconsistent presence}
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let view = "views/notes.md/markdown-task.yaml";
    let open = || synced(root, FILE);
    let assignment = "schema: 1\nentries:\n  - anchor: {path: 'notes.md#list.1/item.2', fingerprint: '9b9ce72d777f1219', status: confirmed}\n    fields: {tags: [schedule]}\n";
    layout::write_atomic(&dir, "views/notes.md/@tags.yaml", assignment.as_bytes())?;
    let unset = open()?;
    assert!(unset.invariant_failures.is_empty());
    assert_date_property(&unset, "markdown.task.deadline");
    assert!(
        unset
            .properties
            .values()
            .flatten()
            .any(|row| row.name == "base-name" && row.value == "markdown.checkbox"),
        "{:?}",
        unset.diagnostics
    );
    assert!(
        unset
            .properties
            .values()
            .flatten()
            .any(|row| row.name == "present" && row.value == "false"),
        "{:?}",
        unset.diagnostics
    );
    let (_, entry) = stored.split_once("entries:\n").ok_or("example entry")?;
    let (anchor, _) = stored.split_once("    fields:").ok_or("deadline fields")?;
    let cleared = format!("{anchor}    fields: {{}}\n    owned-empty: [markdown.task.deadline]\n");
    layout::write_atomic(&dir, view, cleared.as_bytes())?;
    let reopened = open()?;
    let slot = reopened
        .declarations
        .iter()
        .find_map(|(&slot, key)| {
            (key == "markdown.task.deadline"
                && reopened.outline.nodes[slot.0].path == "notes.md#list.1/item.2")
                .then_some(slot)
        })
        .ok_or("missing cleared deadline")?;
    assert_eq!(reopened.local_values.get(&slot), Some(&None));
    assert!(!unset.local_values.contains_key(&slot));
    let second = entry
        .replace("4k2m9qx7tb", "m3tz8e5kdp")
        .replace("2026-12-01", "2026-12-02");
    let duplicate = format!("{stored}{second}");
    layout::write_atomic(&dir, view, duplicate.as_bytes())?;
    let ambiguous = open()?;
    assert!(ambiguous.invariant_failures.is_empty());
    assert!(
        ["schedule.short", "schedule.tomorrow", "schedule.copied"]
            .iter()
            .all(
                |field| ambiguous.diagnostics.iter().any(|e| e.contains(field)
                    && e.contains("markdown.task.deadline")
                    && e.contains("ambiguous"))
            ),
        "{:?}",
        ambiguous.diagnostics
    );
    assert!(
        ambiguous
            .properties
            .values()
            .flatten()
            .any(|p| p.name == "count" && p.value == "2")
    );
    for (date, next) in [
        ("2026-12-01", "2026-12-02"),
        ("2028-02-28", "2028-02-29"),
        ("2028-02-29", "2028-03-01"),
        ("", ""),
        ("next Friday", ""),
        ("2026-12-01", "2026-12-02"),
    ] {
        let bytes = stored.replace("2026-12-01", date);
        layout::write_atomic(&dir, view, bytes.as_bytes())?;
        let document = open()?;
        let (&slot, edit) = document
            .edits
            .iter()
            .find(|(_, edit)| edit.node == "notes.md#list.1/item.2" && edit.field == "deadline")
            .ok_or("missing deadline editor")?;
        assert_eq!(edit.original, date);
        assert_eq!(
            matches!(
                document.property_errors.get(&slot),
                Some(RequiredValueError::InvalidStored(reason)) if !reason.is_empty()
            ),
            next.is_empty(),
            "{date:?}: {:?}",
            document.property_errors
        );
        let rows = document
            .properties
            .values()
            .flatten()
            .map(|p| (p.name.as_str(), p.value.as_str()))
            .collect::<Vec<_>>();
        let has = |name, value| rows.contains(&(name, value));
        assert!(has("count", "1"), "{rows:?} {:?}", document.diagnostics);
        assert!(has("present", "true"));
        assert!(
            document.invariant_failures.is_empty(),
            "{:?}",
            document.diagnostics
        );
        let mut eligible = 0;
        for &(node, row) in document.declarations.keys() {
            let commands = document.property_commands(node, row);
            let declaration = document.property_definition(node, row).map(|(key, _)| key);
            if !next.is_empty()
                && declaration == Some("markdown.task.deadline")
                && document.properties[&node][row].value == date
            {
                assert_eq!(commands.len(), 2);
                eligible += 1;
            } else {
                assert!(commands.is_empty(), "{commands:?}");
            }
        }
        assert_eq!(eligible, usize::from(!next.is_empty()));
        if next.is_empty() {
            assert!(
                document
                    .diagnostics
                    .iter()
                    .any(|e| e.contains("markdown.task.deadline") && e.contains("invalid stored")),
                "{:?}",
                document.diagnostics
            );
            assert!(
                document
                    .diagnostics
                    .iter()
                    .any(|e| e.contains("schedule.copied") && e.contains("invalid stored")),
                "{:?}",
                document.diagnostics
            );
            assert!(!has("original", date));
        } else {
            assert!(
                document.diagnostics.is_empty(),
                "{:?}",
                document.diagnostics
            );
            assert!(
                has("short", next)
                    && has("tomorrow", next)
                    && has("original", date)
                    && has("copied", date),
                "{rows:?}"
            );
            let fields = &document.value_types["datetime.DateTime"].values[date];
            assert_eq!(fields["date"], date);
            assert!(!fields.contains_key("time"));
        }
        assert_eq!(fs::read(dir.join(view))?, bytes.as_bytes());
        assert_eq!(fs::read(root.join(FILE))?, source);
        assert_eq!(fs::read_to_string(dir.join("config.yaml"))?, config);
    }
    let bytes = stored.replace("2026-12-01", "2029-01-01");
    layout::write_atomic(&dir, view, bytes.as_bytes())?;
    let document = open()?;
    let (edit, candidate) = prepare_date(&document, "deadline", "datetime.previousDate")?;
    assert_eq!(candidate, "2028-12-31");
    crate::sync::views::save_edit(&crate::sync::Project::new(root), &edit, &candidate, &|| {
        true
    })?;
    assert!(
        open()?
            .edits
            .values()
            .any(|e| e.field == "deadline" && e.original == candidate)
    );
    assert_eq!(fs::read(root.join(FILE))?, source);
    layout::write_atomic(
        &dir,
        view,
        stored.replace("2026-12-01", "next Friday").as_bytes(),
    )?;
    fs::rename(
        dir.join("plugins/datetime/value.wasm"),
        dir.join("saved.wasm"),
    )?;
    let missing = open()?;
    assert!(
        !missing
            .edits
            .values()
            .any(|target| target.field == "deadline")
    );
    assert!(
        missing
            .properties
            .values()
            .flatten()
            .any(|p| p.value == "next Friday")
    );
    fs::rename(
        dir.join("saved.wasm"),
        dir.join("plugins/datetime/value.wasm"),
    )?;
    assert!(
        open()?
            .edits
            .values()
            .any(|target| target.field == "deadline")
    );
    Ok(())
}

fn synced(root: &Path, path: &str) -> TestResult<Document> {
    use crate::sync::{self, Project, Run};
    let project = Project::new(root);
    let report = sync::run_at(&project, Run::Browse { verify: None }).map_err(|e| e.to_string())?;
    let mut plugins = DocumentPlugins::new(report.browse_formats);
    plugins.positions = project.positions.clone();
    plugins.views = report.views;
    plugins.computed.values = report.values;
    plugins.tag_definitions = report.tag_definitions;
    Ok(load(root, path, &mut plugins, |_| {})?)
}

#[test]
fn standalone_property_recomputes_its_base_after_a_saved_type_edit() -> TestResult {
    use crate::sync::{Project, views};
    use ardent_core::project_tags::TagHost;
    use ardent_core::tags::{DeclarationValue, ValueType};

    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "datetime", "value.wasm")?;
    let path = dir.join("config.yaml");
    fs::write(
        &path,
        "schema: 1
value_plugins: {datetime: {}}
tag-definitions:
  marked: {}
  due:
    base: system.property
    tags: [marked]
    fields: {system.property.type: datetime.DateTime, system.property.inline: true}
tag-extensions:
  datetime.date-property: {show-when-empty: false}
",
    )?;
    let reopen = || Project::new(root).catalog(&|| true);
    let check = |base: &str, visible: bool| -> TestResult {
        let defs = reopen()?.definitions;
        let due = defs.inspect_tag("due").ok_or("missing property")?;
        assert_eq!(due.type_tag.as_deref(), Some(base));
        assert_eq!(due.tags, ["marked"]);
        assert_eq!(due.show_when_empty, visible);
        assert!(
            defs.project_property_member("due")?
                .property_definition()
                .inline
        );
        Ok(())
    };
    check("datetime.date-property", false)?;
    let change = |from: &str, to: &str| {
        let target = EditTarget {
            kind: EditKind::TagField {
                owner: "due".into(),
                declaration: ValueType::TypeReference,
                local: Some(DeclarationValue::Text(from.into())),
            },
            file: "Tags".into(),
            node: "Tags#project/due".into(),
            plugin: String::new(),
            entry: "tag-definitions".into(),
            field: "system.property.type".into(),
            row_name: "system.property.type".into(),
            original: from.into(),
        };
        views::save_edit(&Project::new(root), &target, to, &|| true)
    };
    change("datetime.DateTime", "String")?;
    check("system.property", true)?;
    change("String", "datetime.DateTime")?;
    check("datetime.date-property", false)?;
    assert!(!fs::read_to_string(path)?.contains("base: datetime.date-property"));
    Ok(())
}

#[test]
fn an_unassigned_date_default_has_inspectable_fields() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    fs::write(root.join("lib.rs"), "fn observe() {}\n")?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1
formats: {rust: {}}
value_plugins: {datetime: {}}
tag-definitions:
  issue:
    properties: {due: {type: datetime.DateTime, default: '2028-02-29'}}
tag-extensions:
  rust.fn: {tags: [issue]}
",
    )?;
    let document = synced(root, "lib.rs")?;
    let fields = &document.value_types["datetime.DateTime"].values["2028-02-29"];
    assert_eq!(fields.get("date").map(String::as_str), Some("2028-02-29"));
    assert!(!fields.contains_key("time"));
    Ok(())
}

#[test]
fn inherited_date_command_rechecks_the_default_then_writes_only_the_local_value() -> TestResult {
    use crate::sync::{Project, views::save_edit};
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    fs::write(root.join("lib.rs"), "fn observe() {}\n")?;
    let config = "schema: 1
formats: {rust: {}}
value_plugins: {datetime: {}}
tag-definitions:
  issue:
    properties: {due: {type: datetime.DateTime, inline: true}}
    fields: {issue.due: '2028-02-28'}
tag-extensions:
  rust.fn: {tags: [issue]}
";
    let file = dir.join("config.yaml");
    fs::write(&file, config)?;
    let project = Project::new(root);
    let prepare = || prepare_date(&synced(root, "lib.rs")?, "issue.due", "datetime.nextDate");
    let (target, leap) = prepare()?;
    assert_eq!(leap, "2028-02-29");
    fs::write(&file, config.replace("02-28", "02-27"))?;
    assert!(save_edit(&project, &target, &leap, &|| true).is_err());
    assert_eq!(prepare()?.0.original, "2028-02-27");
    fs::write(&file, config)?;
    let (target, leap) = prepare()?;
    let restricted = config.replace("  issue:", "  issue:\n    preconditions:\n      set-property:\n        - {name: wait, formula: 'arguments.value.date != \"2028-02-29\"', message: Not yet}");
    fs::write(&file, &restricted)?;
    let error = save_edit(&project, &target, &leap, &|| true)
        .expect_err("precondition blocks this command")
        .to_string();
    assert!(error.contains("Not yet"), "{error}");
    assert_eq!(fs::read_to_string(&file)?, restricted);
    assert!(!dir.join("views/lib.rs/@tags.yaml").exists());

    let checked = config.replace("  issue:", "  issue:\n    invariants:\n      - {name: range, formula: 'entity.properties.due.date != \"2028-02-29\"', message: Outside range}");
    fs::write(&file, &checked)?;
    save_edit(&project, &target, &leap, &|| true)?;
    let reopened = synced(root, "lib.rs")?;
    assert!(
        reopened
            .invariant_failures
            .values()
            .any(|message| message.contains("Outside range"))
    );
    assert_eq!(prepare()?.0.original, leap);
    assert_eq!(fs::read_to_string(file)?, checked);
    Ok(())
}

#[test]
fn project_date_and_boolean_reopen_on_the_same_rust_node() -> TestResult {
    use crate::sync::{Project, views::save_edit};
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    fs::write(root.join("lib.rs"), "fn observe() {}\n")?;
    let config = "schema: 1
formats: {rust: {}}
value_plugins: {datetime: {}}
tag-definitions:
  issue:
    properties:
      due: {type: datetime.DateTime, show-when-empty: true}
      closed: {type: boolean, show-when-empty: true}
tag-extensions:
  rust.fn: {tags: [issue]}
";
    fs::write(dir.join("config.yaml"), config)?;
    let project = Project::new(root);
    let open = || synced(root, "lib.rs");
    let original = open()?;
    assert_date_property(&original, "issue.due");
    let index = original
        .outline
        .nodes
        .iter()
        .position(|n| n.type_tag == "rust.fn")
        .ok_or("missing Rust function")?;
    for (field, value) in [("issue.due", "2028-02-29"), ("issue.closed", "true")] {
        let doc = open()?;
        let target = doc
            .edits
            .values()
            .find(|t| t.field == field)
            .ok_or_else(|| format!("{field}: {:?}", doc.diagnostics))?;
        if field == "issue.due" {
            assert!(save_edit(&project, target, "2027-02-29", &|| true).is_err());
        }
        save_edit(&project, target, value, &|| true)?;
    }
    let reopened = open()?;
    assert_eq!(reopened.outline.nodes[index].type_tag, "rust.fn");
    assert_eq!(reopened.tags, original.tags);
    let rows = &reopened.properties[&index];
    assert!(
        rows.iter()
            .any(|p| p.name == "due" && p.value == "2028-02-29"),
        "{rows:?}"
    );
    assert!(rows.iter().any(|p| p.name == "closed" && p.value == "true"));
    let (previous, day) = prepare_date(&reopened, "issue.due", "datetime.previousDate")?;
    assert_eq!(day, "2028-02-28");
    save_edit(&project, &previous, &day, &|| true)?;
    assert!(save_edit(&project, &previous, &day, &|| true).is_err());
    let (next, leap) = prepare_date(&open()?, "issue.due", "datetime.nextDate")?;
    assert_eq!(next.original, day);
    assert_eq!(leap, "2028-02-29");
    save_edit(&project, &next, &leap, &|| true)?;
    let mut current = open()?;
    let (edit, _) = prepare_date(&current, "issue.due", "datetime.nextDate")?;
    assert_eq!(edit.original, leap);
    let pos = *current
        .edits
        .iter()
        .find(|(_, e)| e.field == "issue.due")
        .ok_or("missing date")?
        .0;
    let command = current.property_commands(pos.0, pos.1).remove(0);
    assert!(
        current
            .prepare_property_command(
                pos,
                &command,
                &["unexpected".into()],
                Interaction::default()
            )
            .is_err()
    );
    let writable = current.edits.remove(&pos).ok_or("missing date")?;
    assert!(current.property_commands(pos.0, pos.1).is_empty());
    assert!(
        current
            .prepare_property_command(pos, &command, &[], Interaction::default())
            .is_err()
    );
    for (limit, id) in [
        ("9999-12-31", "datetime.nextDate"),
        ("0000-01-01", "datetime.previousDate"),
    ] {
        let doc = open()?;
        save_edit(&project, &doc.edits[&pos], limit, &|| true)?;
        assert!(prepare_date(&open()?, "issue.due", id).is_err());
        assert_eq!(open()?.edits[&pos].original, limit);
    }
    assert_eq!(
        fs::read_to_string(root.join("lib.rs"))?,
        "fn observe() {}\n"
    );
    assert_eq!(writable.original, leap);
    let second=config.replace("tag-extensions:", "  review:\n    properties:\n      due: {type: datetime.DateTime, show-when-empty: true}\ntag-extensions:").replace("tags: [issue]","tags: [issue, review]");
    fs::write(dir.join("config.yaml"), &second)?;
    let two = open()?;
    let other = two
        .edits
        .values()
        .find(|e| e.field == "review.due")
        .ok_or("missing second date")?;
    save_edit(&project, other, "2029-01-01", &|| true)?;
    let both = open()?;
    let (issue, candidate) = prepare_date(&both, "issue.due", "datetime.nextDate")?;
    save_edit(&project, &issue, &candidate, &|| true)?;
    let saved = open()?;
    let (review, _) = prepare_date(&saved, "review.due", "datetime.previousDate")?;
    assert_eq!(review.original, "2029-01-01");
    let (due, proposal) = prepare_date(&saved, "issue.due", "datetime.nextDate")?;
    assert_eq!(due.original, "0000-01-02");
    fs::write(
        dir.join("config.yaml"),
        second.replacen("datetime.DateTime", "String", 1),
    )?;
    assert!(save_edit(&project, &due, &proposal, &|| true).is_err());
    fs::write(
        dir.join("config.yaml"),
        config.replace("DateTime", "Datetime"),
    )?;
    let unknown = open()?;
    assert!(
        unknown
            .diagnostics
            .iter()
            .any(|e| e.contains("issue.due") && e.contains("datetime.Datetime"))
    );
    Ok(())
}

#[test]
fn a_formula_reads_only_the_requested_child_and_keeps_raw_entries() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
    install(&dir, "markdown-task", "view.wasm")?;
    fs::write(
        root.join(FILE),
        include_bytes!("../../../../../examples/notes.md"),
    )?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
views: {markdown-task: {}}
tag-definitions:
  schedule:
    properties:
      tomorrow: string
      raw: string
      present: boolean
    computed:
      schedule.tomorrow: {formula: 'nextDate(children[0].properties["markdown.task.deadline"]).date'}
      schedule.raw: {formula: 'children[1].views["markdown-task"][0].deadline'}
      schedule.present: {formula: '"markdown.task.deadline" in children[1].properties'}
"#,
    )?;
    layout::write_atomic(&dir, "views/notes.md/@tags.yaml", b"schema: 1\nentries:\n  - anchor: {path: 'notes.md#list.1', fingerprint: '01c5ad1ce7469eb9', status: confirmed}\n    fields: {tags: [schedule]}\n")?;
    let view = "views/notes.md/markdown-task.yaml";
    let second = r#"  - id: 4k2m9qx7tb
    created: 2026-11-29T08:00:00Z
    anchor: {path: 'notes.md#list.1/item.2', fingerprint: '9b9ce72d777f1219', status: confirmed}
    fields:
      deadline: "next Friday"
      "\u0000ardent-value": [due, datetime.DateTime, "2024-06-14"]
"#;
    let first = second
        .replace("item.2", "item.1")
        .replace("9b9ce72d777f1219", "40b734f758877b3d")
        .replace("4k2m9qx7tb", "m3tz8e5kdp")
        .replace("next Friday", "2028-02-28");
    for extra in [String::new(), second.replace("4k2m9qx7tb", "k2m9qx7tb4")] {
        let bytes = format!("schema: 1\nentries:\n{first}{second}{extra}");
        layout::write_atomic(&dir, view, bytes.as_bytes())?;
        let document = synced(root, FILE)?;
        for (name, value) in [
            ("tomorrow", "2028-02-29"),
            ("raw", "next Friday"),
            ("present", "true"),
        ] {
            assert!(
                document
                    .properties
                    .values()
                    .flatten()
                    .any(|row| row.name == name && row.value == value),
                "{name}: {:?}",
                document.diagnostics
            );
        }
        assert_eq!(fs::read(dir.join(view))?, bytes.as_bytes());
    }
    Ok(())
}
