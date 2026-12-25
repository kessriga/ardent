use std::error::Error;
use std::fs;
use std::sync::Arc;

use ardent_core::config::Config;
use ardent_core::properties::{DeclarationField, PropertyOwner};
use ardent_core::structure::Structure;
use ardent_core::tags::{DeclaredType, MemberDefinition, ReferenceType, ValueType};
use ardent_core::view::ViewFile;
use ardent_core::{layout, yaml};
use ardent_eval::inherited;

use super::*;
use crate::browse::{CANDIDATE_SESSIONS, FILE_EVALUATIONS};
use crate::sync::{Project, views};

const NOTES: &str = include_str!("../../../../../../examples/notes.md");
const VIEW: &str =
    include_str!("../../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");
const VIEW_PATH: &str = "views/notes.md/markdown-task.yaml";
const TAGS: &str = include_str!("../../../../../../examples/.ardent/views/notes.md/@tags.yaml");
const CONFIG: &str = include_str!("../../../../../../examples/.ardent/config.yaml");
const TAG_PATH: &str = "views/notes.md/@tags.yaml";

fn project() -> Result<tempfile::TempDir, Box<dyn Error>> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let ardent = root.join(layout::ARDENT_DIR);
    fs::create_dir(&ardent)?;
    fs::write(root.join("notes.md"), NOTES)?;
    fs::write(
        ardent.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for (name, wasm) in [
        ("markdown", "format.wasm"),
        ("markdown-task", "view.wasm"),
        ("datetime", "value.wasm"),
    ] {
        let installed = ardent.join("plugins").join(name);
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", wasm] {
            fs::copy(release.join(name).join(file), installed.join(file))?;
        }
    }

    Ok(project)
}

#[test]
fn a_custom_tag_cannot_store_a_second_value_for_its_nodes_native_property()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let dir = root.join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    tags: [markdown.checkbox]\n    color: '#0000ff'\n    properties: {priority: integer}\n",
    )?;
    let mut conflicting = ViewFile::from_yaml(TAGS)?;
    conflicting.entries[0]
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    conflicting.entries[0].fields.shift_remove("issue.priority");
    conflicting.entries[0]
        .fields
        .insert("markdown.checkbox.checked".into(), FieldValue::Flag(true));
    let invalid = yaml::to_string(&conflicting)?;
    layout::write_atomic(&dir, TAG_PATH, invalid.as_bytes())?;
    let report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    let diagnostic = "markdown.checkbox.checked is supplied by the node's base #markdown.checkbox";
    assert!(
        report.errors.iter().any(|e| e.contains(diagnostic)),
        "{:?}",
        report.errors
    );
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("notes.md")),
    )?)?;
    let mut edits = Default::default();
    let tag_rows = views::tag_properties(
        &dir,
        &views::ViewSource::new("notes.md", &structure),
        (&report.tag_definitions, &report.conflicting_tag_nodes),
        None,
        &mut Arc::default(),
        &mut edits,
        &mut Default::default(),
    );
    assert!(
        tag_rows.diagnostics.iter().any(|e| e.contains(diagnostic)),
        "{:?}",
        tag_rows.diagnostics
    );
    assert!(tag_rows.labels.is_empty() && edits.is_empty());

    let entry = &ViewFile::from_yaml(&invalid)?.entries[0];
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::Integer,
            original: FieldValue::Integer(1),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing test entry ID")?,
        field: "review.priority".into(),
        row_name: "review.priority".into(),
        original: "1".into(),
    };
    let rejected =
        save_edit(&session, &target, "2", &|| true).expect_err("native property conflict");
    assert!(rejected.to_string().contains(diagnostic), "{rejected}");
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, invalid);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    Ok(())
}

#[test]
fn required_reference_list_repair_checks_the_whole_draft_before_writing()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let session = Project::new(root);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {links: {type: list<reference>, required: true, target-tag: markdown.file}}\n",
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry.properties = Default::default();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    let old_marker = "@[notes.md#list.1]";
    let old = FieldValue::Texts(vec![old_marker.into(), old_marker.into()]);
    entry.fields.insert("review.links".into(), old.clone());
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::ReferenceList,
            original: old.clone(),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing entry ID")?,
        field: "review.links".into(),
        row_name: "review.links".into(),
        original: ValueType::ReferenceList
            .display(&old)
            .ok_or("invalid reference fixture")?,
    };
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    sync::run_at(&session, Run::Browse { verify: None }).map_err(|why| why.to_string())?;
    let saved = fs::read(dir.join(TAG_PATH))?;
    let draft = r#"["@[notes.md]","@[notes.md#list.1]"]"#;
    assert!(save_edit(&session, &target, draft, &|| true).is_err());
    assert_eq!(fs::read(dir.join(TAG_PATH))?, saved);
    save_edit(
        &session,
        &target,
        r#"["@[notes.md]","@[notes.md]"]"#,
        &|| true,
    )?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields["review.links"],
        FieldValue::Texts(vec!["@[notes.md]".into(); 2])
    );
    assert_eq!(saved.entries[0].refs.len(), 1);
    assert_eq!(saved.entries[0].refs[0].path, "notes.md");

    let mut current = target;
    let original = saved.entries[0].fields["review.links"].clone();
    current.original = ValueType::ReferenceList
        .display(&original)
        .ok_or("invalid reference list")?;
    current.kind = EditKind::Tag {
        declaration: ValueType::ReferenceList,
        original,
    };
    save_edit(&session, &current, "[]", &|| true)?;
    let cleared = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        cleared.entries[0].fields["review.links"],
        FieldValue::Texts(Vec::new())
    );
    assert!(cleared.entries[0].refs.is_empty());
    assert!(cleared.entries[0].owned_empty.is_empty());
    let report = sync::run_at(&session, Run::Once).map_err(|why| why.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("review.links: required value is missing")),
        "{:?}",
        report.warnings
    );
    Ok(())
}

#[test]
fn saving_an_empty_required_string_preserves_the_contribution() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = CONFIG.replace(
        "reviewer: {type: string, inline: true}",
        "reviewer: {type: string, required: true, allowed-values: ['', Ada]}",
    );
    fs::write(dir.join("config.yaml"), config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    let original = FieldValue::Text("Ada".into());
    entry
        .fields
        .insert("review.reviewer".into(), original.clone());
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::String,
            original,
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing entry ID")?,
        field: "review.reviewer".into(),
        row_name: "review.reviewer".into(),
        original: "Ada".into(),
    };
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    let session = Project::new(root);
    let report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    save_edit(&session, &target, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields["review.reviewer"],
        FieldValue::Text(String::new())
    );
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|e| e.contains("review.reviewer"))
    );
    Ok(())
}

#[test]
fn tag_edit_uses_its_declaration_after_a_label_changes() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let dir = root.join(layout::ARDENT_DIR);
    let config = CONFIG.replace(
        "description: \"Priority of the review.\"",
        "allowed-values: [1, 2], description: \"Priority of the review.\"",
    );
    fs::write(dir.join("config.yaml"), config)?;
    let mut example = ViewFile::from_yaml(TAGS)?;
    example.entries[0].properties.insert(
        "priority".into(),
        MemberDefinition::Type(ValueType::Integer),
    );
    example.entries[0]
        .fields
        .insert("self.priority".into(), FieldValue::Integer(1));
    example.entries[0]
        .fields
        .insert("issue.priority".into(), FieldValue::Integer(3));
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&example)?.as_bytes())?;
    layout::write_atomic(&dir, VIEW_PATH, VIEW.as_bytes())?;
    let report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("notes.md")),
    )?)?;
    let mut rows = Arc::default();
    let mut edits = Default::default();
    let mut declarations = Default::default();
    let tag_rows = views::tag_properties(
        &dir,
        &views::ViewSource::new("notes.md", &structure),
        (&report.tag_definitions, &report.conflicting_tag_nodes),
        None,
        &mut rows,
        &mut edits,
        &mut declarations,
    );
    assert!(
        tag_rows.diagnostics.is_empty(),
        "{:?}",
        tag_rows.diagnostics
    );
    let (&node, suffixes) = tag_rows.labels.first_key_value().ok_or("missing tags")?;
    assert_eq!(suffixes.len(), 2);
    assert_eq!(
        tag_rows.members[&node],
        [
            "system.root.description",
            "system.root.show-when-empty",
            "system.tag.final",
            "system.node.label",
            "issue.priority",
            "review.reviewer",
            "review.priority",
            "self.priority",
        ]
    );
    let target = edits
        .values()
        .find(|edit| edit.field == "issue.priority")
        .ok_or("missing issue priority")?;
    assert_eq!(
        rows[&node]
            .iter()
            .filter(|row| row.name.ends_with("priority"))
            .count(),
        3
    );

    let review = edits
        .values()
        .find(|edit| edit.field == "review.priority")
        .ok_or("missing review priority")?;
    let before = fs::read(dir.join(TAG_PATH))?;
    let rejected = save_edit(&session, review, "3", &|| true).expect_err("outside allowed-values");
    assert!(
        rejected.to_string().contains("review.priority"),
        "{rejected}"
    );
    assert_eq!(fs::read(dir.join(TAG_PATH))?, before);
    let local = edits
        .values()
        .find(|edit| edit.field == "self.priority")
        .ok_or("missing local priority")?;
    save_edit(&session, local, "5", &|| true)?;
    save_edit(&session, review, "2", &|| true)?;
    let reopened = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        reopened.entries[0].fields["self.priority"],
        FieldValue::Integer(5)
    );
    assert_eq!(
        reopened.entries[0].fields["issue.priority"],
        FieldValue::Integer(3)
    );
    assert_eq!(
        reopened.entries[0].fields["review.priority"],
        FieldValue::Integer(2)
    );
    example.entries[0]
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["urgent".into()]));
    example.entries[0].fields.shift_remove("review.priority");
    fs::write(dir.join(TAG_PATH), yaml::to_string(&example)?)?;
    save_edit(&session, target, "4", &|| true)?;
    let saved = fs::read_to_string(dir.join(TAG_PATH))?;
    let view = ViewFile::from_yaml(&saved)?;
    assert_eq!(
        view.entries[0].fields["issue.priority"],
        FieldValue::Integer(4)
    );
    assert!(save_edit(&session, target, "6", &|| true).is_err());
    let mut refreshed = target.clone();
    refreshed.original = "4".into();
    refreshed.kind = EditKind::Tag {
        declaration: ValueType::Integer,
        original: FieldValue::Integer(4),
    };
    assert!(save_edit(&session, &refreshed, "wrong", &|| true).is_err());
    fs::write(
        dir.join("config.yaml"),
        CONFIG.replacen("type: integer", "type: string", 1),
    )?;
    let retyped = saved.replace("issue.priority: 4", "issue.priority: \"4\"");
    fs::write(dir.join(TAG_PATH), &retyped)?;
    assert!(
        save_edit(&session, &refreshed, "5", &|| true)
            .expect_err("retyped field")
            .to_string()
            .contains("changed")
    );
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, retyped);
    fs::write(dir.join("config.yaml"), CONFIG)?;
    fs::write(dir.join(TAG_PATH), &saved)?;
    let conflicting = TAGS.replace("8m2tw4g6kp", "4m2tw4g6kp");
    layout::write_atomic(&dir, "views/old.md/@tags.yaml", conflicting.as_bytes())?;
    let rejected = save_edit(&session, &refreshed, "5", &|| true).expect_err("ambiguous owner");
    assert!(
        rejected.to_string().contains("Multiple @tags.yaml entries"),
        "{rejected}"
    );
    let conflict = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(conflict.conflicting_tag_nodes.contains(&target.node));
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, saved);
    assert_eq!(fs::read_to_string(dir.join(VIEW_PATH))?, VIEW);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);

    let old_entry = conflicting.replace("path: notes.md#", "path: old.md#");
    layout::write_atomic(&dir, "views/old.md/@tags.yaml", old_entry.as_bytes())?;
    fs::write(root.join("old.md"), NOTES)?;
    fs::write(dir.join("cache/files/old.md"), "blocks the structure write")?;
    save_edit(&session, &refreshed, "5", &|| true)?;
    let edited = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        edited.entries[0].fields["issue.priority"],
        FieldValue::Integer(5)
    );
    assert_eq!(
        fs::read_to_string(dir.join("views/old.md/@tags.yaml"))?,
        old_entry
    );
    Ok(())
}

#[test]
fn a_pending_move_protects_the_edit_until_sync_recovers_the_duplicate() -> Result<(), Box<dyn Error>>
{
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let ardent = root.join(layout::ARDENT_DIR);
    let old = "views/old.md/markdown-task.yaml";
    layout::write_atomic(&ardent, VIEW_PATH, VIEW.as_bytes())?;
    layout::write_atomic(&ardent, old, b"schema: 99\nentries: []\n")?;
    let view = ViewFile::from_yaml(VIEW)?;
    let entry = &view.entries[0];
    let target = EditTarget {
        kind: ardent_core::properties::EditKind::Stored,
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: "markdown-task".into(),
        entry: entry.id.clone().ok_or("missing test entry ID")?,
        field: "deadline".into(),
        row_name: "deadline".into(),
        original: "2026-12-01".into(),
    };
    let digest = structure::content_hash(yaml::to_string(entry)?.as_bytes());
    let receipt = format!("schema: 1\nsource: {old}\ndestination: {VIEW_PATH}\nentry: {digest}\n");
    layout::write_atomic(&ardent, "cache/view-move.yaml", receipt.as_bytes())?;
    let assert_blocked = || -> Result<(), Box<dyn Error>> {
        let error =
            save_edit(&session, &target, "2028-02-29", &|| true).expect_err("move still pending");
        assert!(error.to_string().contains("pending move"), "{error}");
        assert_eq!(fs::read(ardent.join(VIEW_PATH))?, VIEW.as_bytes());
        Ok(())
    };
    assert_blocked()?;
    let sync = || sync::run_at(&session, Run::Once).map_err(|e| io::Error::other(e.to_string()));
    assert!(!sync()?.errors.is_empty());
    assert_blocked()?;
    fs::write(ardent.join(old), VIEW)?;
    assert!(sync()?.errors.is_empty());
    assert!(!ardent.join(old).exists());
    save_edit(&session, &target, "2028-02-29", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(ardent.join(VIEW_PATH))?)?;
    assert_eq!(saved.entries.len(), 1);
    assert_eq!(saved.entries[0].id, entry.id);
    assert_eq!(
        saved.entries[0].fields["deadline"],
        FieldValue::Text("2028-02-29".into())
    );
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_preserves_concurrent_changes() -> Result<(), Box<dyn Error>>
{
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let ardent = root.join(layout::ARDENT_DIR);
    let view_path = ardent.join(VIEW_PATH);
    let mut view = ViewFile::from_yaml(VIEW)?;
    let mut second = view.entries[0].clone();
    second.id = Some("6k2m9qx7tb".into());
    second
        .fields
        .insert("deadline".into(), FieldValue::Text("next Friday".into()));
    view.entries.push(second);
    layout::write_atomic(&ardent, VIEW_PATH, yaml::to_string(&view)?.as_bytes())?;
    let mut report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|e| io::Error::other(e.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let structure = Structure::from_yaml(&fs::read_to_string(
        ardent.join(layout::structure_path("notes.md")),
    )?)?;
    let source =
        report.browse_formats[0].source_properties(NOTES.as_bytes(), &structure.outline)?;
    let node = structure
        .outline
        .nodes
        .iter()
        .position(|node| node.path == "notes.md#list.1/item.2")
        .ok_or("missing checkbox")?;
    let source_rows = source.properties[&node].len();
    let views::ViewProperties {
        rows,
        edits,
        declarations,
        view_declarations,
        ..
    } = views::properties(
        &mut report.views,
        &ardent,
        &views::ViewSource::new("notes.md", &structure),
        &views::SourceInputs::from(source),
        None,
        &Default::default(),
    );
    let first = &declarations[&(node, source_rows)];
    let second = &declarations[&(node, source_rows + 1)];
    assert_ne!(first, second);
    assert_eq!(view_declarations[first], "markdown.task.deadline");
    assert_eq!(view_declarations[second], "markdown.task.deadline");
    assert_eq!(edits.len(), 2);
    assert_eq!(rows[&node][0].name, "checked");
    assert!((0..source_rows).all(|row| !edits.contains_key(&(node, row))));
    assert_eq!(rows[&node][source_rows].name, "deadline");
    assert_eq!(edits[&(node, source_rows)].entry, "4k2m9qx7tb");
    let target = &edits[&(node, source_rows + 1)];
    assert_eq!(target.entry, "6k2m9qx7tb");
    assert_eq!(target.original, "next Friday");

    let mut concurrent = ViewFile::from_yaml(&fs::read_to_string(&view_path)?)?;
    concurrent.entries[0]
        .fields
        .insert("deadline".into(), FieldValue::Text("later".into()));
    concurrent.entries[1]
        .fields
        .insert("note".into(), FieldValue::Text("Keep this".into()));
    let before = yaml::to_string(&concurrent)?;
    fs::write(&view_path, &before)?;
    let mut missing_row = target.clone();
    missing_row.row_name = "old display name".into();
    assert!(save_edit(&session, &missing_row, "2028-02-29", &|| true).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, before);
    let reason = save_edit(&session, target, "2026-02-29", &|| true).expect_err("invalid leap day");
    assert!(reason.to_string().contains("YYYY-MM-DD"), "{reason}");
    assert_eq!(fs::read_to_string(&view_path)?, before);

    assert!(save_edit(&session, target, "2028-02-29", &|| false).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, before);
    save_edit(&session, target, "2028-02-29", &|| true)?;
    let bytes = fs::read_to_string(&view_path)?;
    concurrent.entries[1]
        .fields
        .insert("deadline".into(), FieldValue::Text("2028-02-29".into()));
    assert_eq!(ViewFile::from_yaml(&bytes)?, concurrent);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    assert!(save_edit(&session, target, "2029-01-01", &|| true).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, bytes);

    let mut clear = target.clone();
    clear.kind = EditKind::UnsetValue {
        declaration: "markdown.task.deadline".into(),
        writer: Box::new(clear.kind),
    };
    assert!(save_edit(&session, &clear, "", &|| true).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, bytes);
    clear.original = "2028-02-29".into();
    let plugin = ardent.join("plugins/datetime/value.wasm");
    let provider = fs::read(&plugin)?;
    fs::remove_file(&plugin)?;
    assert!(save_edit(&session, &clear, "", &|| true).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, bytes);
    fs::write(plugin, provider)?;
    save_edit(&session, &clear, "", &|| true)?;
    let cleared = ViewFile::from_yaml(&fs::read_to_string(&view_path)?)?;
    assert_eq!(cleared.entries[0], concurrent.entries[0]);
    assert!(
        cleared.entries[1]
            .owned_empty
            .contains("markdown.task.deadline")
    );
    assert!(!cleared.entries[1].fields.contains_key("deadline"));
    assert_eq!(
        cleared.entries[1].fields["note"],
        FieldValue::Text("Keep this".into())
    );
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    concurrent.entries.remove(1);
    let removed = yaml::to_string(&concurrent)?;
    fs::write(&view_path, &removed)?;
    assert!(save_edit(&session, target, "2029-01-01", &|| true).is_err());
    assert_eq!(fs::read_to_string(&view_path)?, removed);
    Ok(())
}

#[test]
fn provider_defaults_survive_reopening_and_provider_changes_invalidate_verification()
-> Result<(), Box<dyn Error>> {
    use crate::sync::views::{context, files::Files, reference_choices};
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      due: datetime.DateTime
      peer: {type: reference, default: '@[notes.md]'}
      peers: {type: list<reference>, default: ['@[notes.md]']}
";
    fs::write(dir.join("config.yaml"), config)?;
    let open = || {
        sync::run_at(&Project::new(root), Run::Browse { verify: None })
            .map_err(|error| io::Error::other(error.to_string()))
    };
    let bundled = open()?;
    assert!(bundled.errors.is_empty(), "{:?}", bundled.errors);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../ardent-format/tests/components/test-default.wasm");
    fs::copy(fixture, dir.join("plugins/datetime/value.wasm"))?;
    for _ in 0..2 {
        let mut report = open()?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let key = "review.due";
        let definition = report
            .tag_definitions
            .property_definition(key)
            .ok_or("missing due")?;
        let value = report
            .tag_definitions
            .property_default(key, &definition, |text| {
                reference_choices::validate(&dir, &report, &definition, text)
                    .map_err(|e| e.to_string())
            })?;
        assert_eq!(value, Some(FieldValue::Text("2028-02-29".into())));
        let fields = report.values.parse("datetime.DateTime", "2028-02-29")?;
        assert_eq!(fields.get("date").map(String::as_str), Some("2028-02-29"));
        assert!(!fields.contains_key("time"));
        let before = context::signature(&report, &[], true, &Files::default(), false);
        report.values = bundled.values.clone();
        assert_ne!(
            before,
            context::signature(&report, &[], true, &Files::default(), false)
        );
    }
    fs::remove_file(root.join("notes.md"))?;
    let reopened = open()?;
    for key in ["review.peer", "review.peers"] {
        let peer = reopened
            .tag_definitions
            .property_definition(key)
            .ok_or("missing peer")?;
        assert!(reference_choices::validate_default(&dir, &reopened, key, &peer).is_err());
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_type_and_rejects_empty_dates() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let path = root.join(layout::ARDENT_DIR).join("config.yaml");
    let source = "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      due: {type: datetime.DateTime, required: true}
    fields: {review.priority: 3, review.due: '2028-02-29'}
";
    fs::write(&path, source)?;
    let defs = Config::browse_settings(source)?.tag_definitions;
    let target = |key: &str| EditTarget {
        kind: EditKind::TagField {
            owner: "review".into(),
            declaration: defs.tag_field_kind("review", key).expect("editable field"),
            local: defs.local_tag_field_value("review", key).cloned(),
        },
        file: "Tags".into(),
        node: "Tags#project/review".into(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: key.into(),
        row_name: key.into(),
        original: defs.tag_property_value("review", key).expect("saved value"),
    };
    let date = target("review.due");
    let error = save_edit(&session, &date, "", &|| true).expect_err("empty date");
    assert!(error.to_string().contains("YYYY-MM-DD"), "{error}");
    assert_eq!(fs::read_to_string(&path)?, source);
    let mut stale = target("review.priority");
    let replacement = source
        .replace("priority: integer", "priority: string")
        .replace("priority: 3", "priority: '3'");
    fs::write(&path, &replacement)?;
    assert!(save_edit(&session, &stale, "4", &|| true).is_err());
    stale.kind = EditKind::UnsetValue {
        declaration: stale.field.clone(),
        writer: Box::new(stale.kind),
    };
    assert!(save_edit(&session, &stale, "", &|| true).is_err());
    assert_eq!(fs::read_to_string(&path)?, replacement);
    Ok(())
}

fn declaration_target(
    path: &Path,
    key: &str,
    field: DeclarationField,
) -> Result<EditTarget, Box<dyn Error>> {
    let edit = Config::browse_settings(&fs::read_to_string(path)?)?
        .tag_definitions
        .declaration_edit(key, field)
        .ok_or("missing declaration row")?;
    Ok(EditTarget {
        kind: EditKind::Declaration {
            field,
            local: edit.local,
            member: edit.member,
        },
        file: String::new(),
        node: String::new(),
        plugin: String::new(),
        entry: edit.section.into(),
        field: key.into(),
        row_name: field.name().into(),
        original: edit.value,
    })
}

#[test]
fn editing_rechecks_the_selected_row_provider_before_clearing_an_optional_date()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let session = Project::new(root);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties: {due: datetime.DateTime}
",
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    owner
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    let key = "review.due";
    let date = "2028-02-29";
    let original = FieldValue::Text(date.into());
    owner.fields.insert(key.into(), original.clone());
    let definition = Config::browse_settings(&fs::read_to_string(dir.join("config.yaml"))?)?
        .tag_definitions
        .property_definition(key)
        .ok_or("missing date declaration")?;
    let target = EditTarget {
        kind: EditKind::UnsetValue {
            declaration: key.into(),
            writer: Box::new(EditKind::Tag {
                declaration: definition.kind().ok_or("missing date type")?,
                original,
            }),
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: owner.id.clone().ok_or("missing test entry ID")?,
        field: key.into(),
        row_name: key.into(),
        original: date.into(),
    };
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let plugin = dir.join("plugins/datetime/value.wasm");
    let provider = fs::read(&plugin)?;
    fs::remove_file(&plugin)?;
    let error = save_edit(&session, &target, "", &|| true).expect_err("missing provider");
    assert!(error.to_string().contains("datetime"), "{error}");
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, text);
    let mut restore = target.clone();
    restore.kind = EditKind::RestoreValue {
        formula: Some("replace(this)".into()),
        writer: Box::new(target.kind.writer().clone()),
    };
    let error = save_edit(&session, &restore, "", &|| true).expect_err("missing provider");
    assert!(error.to_string().contains("datetime"), "{error}");
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, text);
    fs::write(plugin, provider)?;
    save_edit(&session, &target, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert!(saved.entries[0].owned_empty.contains(key));
    assert!(!saved.entries[0].fields.contains_key(key));
    Ok(())
}

#[test]
fn adding_a_requirement_preserves_a_date_that_needs_repair() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let session = Project::new(root);
    let config = "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties: {due: {type: datetime.DateTime, required: true}}
    fields: {review.due: ''}
  linked: {tags: [review]}
";
    fs::write(&path, config)?;
    let report =
        sync::run_at(&session, Run::Browse { verify: None }).map_err(|error| error.to_string())?;
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("review.due") && e.contains("YYYY-MM-DD")),
        "{:?}",
        report.errors
    );
    assert_eq!(fs::read_to_string(&path)?, config);
    let optional = config.replace("required: true", "required: false");
    fs::write(&path, &optional)?;
    let edit = declaration_target(&path, "review", DeclarationField::TagRequires)?;
    save_edit(&session, &edit, "review.due", &|| true)?;
    let saved = fs::read_to_string(&path)?;
    assert!(
        saved.contains("requires:") && saved.contains("review.due: ''"),
        "{saved}"
    );
    let report =
        sync::run_at(&session, Run::Browse { verify: None }).map_err(|error| error.to_string())?;
    assert!(
        report
            .errors
            .iter()
            .any(|e| e.contains("review.due") && e.contains("YYYY-MM-DD")),
        "{:?}",
        report.errors
    );
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_setting_plugin_and_reference_defaults()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      due: {type: datetime.DateTime, default: '2028-02-29'}
      peer: {type: reference, default: '@[gone.md]'}
";
    fs::write(&path, config)?;
    let session = Project::new(root);
    fs::remove_file(dir.join("plugins/datetime/value.wasm"))?;
    for key in ["review.due", "review.peer"] {
        let target = declaration_target(&path, key, DeclarationField::PropertyDefault)?;
        let error = save_edit(
            &session,
            &target,
            if key == "review.due" {
                "2028-03-01"
            } else {
                "@[another-missing.md]"
            },
            &|| true,
        )
        .expect_err("invalid default");
        assert!(error.to_string().contains(key), "{error}");
        assert_eq!(fs::read_to_string(&path)?, config);
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_changing_a_local_reference_default()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let session = Project::new(root);
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    let member: MemberDefinition =
        serde_json::from_str(r#"{"type":"reference","default":"@[missing.md]"}"#)?;
    owner.properties.insert("peer".into(), member.clone());
    let id = owner.id.as_ref().ok_or("missing test entry ID")?;
    let target = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: DeclarationField::PropertyDefault,
            member,
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.peer"),
        field: "peer".into(),
        original: "@[missing.md]".into(),
    };
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let error =
        save_edit(&session, &target, "@[new.md]", &|| true).expect_err("missing reference target");
    assert!(error.to_string().contains("peer"), "{error}");
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, text);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_changing_a_declaration_default()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = dir.join("config.yaml");
    fs::write(
        &config,
        "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      due: datetime.DateTime
      priority: {type: {integer: {min: 1}}, default: 5}
      rank: {type: integer, allowed-values: [1, 2]}
      next: {type: reference, target-tag: markdown.checkbox}
",
    )?;
    let session = Project::new(root);
    let target = |name: &str| {
        declaration_target(
            &config,
            &format!("review.{name}"),
            DeclarationField::PropertyDefault,
        )
    };
    let date = target("due")?;
    save_edit(&session, &date, "2028-02-29", &|| true)?;
    let saved = fs::read_to_string(&config)?;
    assert!(saved.contains("2028-02-29"));
    assert!(save_edit(&session, &date, "2028-03-01", &|| true).is_err());
    assert_eq!(fs::read_to_string(&config)?, saved);
    for (edit, value) in [
        (target("due")?, "2027-02-29"),
        (target("priority")?, "0"),
        (target("rank")?, "3"),
        (target("next")?, "@[notes.md]"),
    ] {
        let error = save_edit(&session, &edit, value, &|| true).expect_err("invalid default");
        assert!(error.to_string().contains(&edit.field), "{error}");
        assert_eq!(fs::read_to_string(&config)?, saved);
    }
    let mut stale = target("priority")?;
    let replacement = saved.replace("{integer: {min: 1}}, default: 5", "string, default: '5'");
    assert_ne!(saved, replacement);
    fs::write(&config, &replacement)?;
    assert_eq!(target("priority")?.original, stale.original);
    assert!(save_edit(&session, &stale, "6", &|| true).is_err());
    stale.kind = EditKind::UnsetValue {
        declaration: "system.property.default".into(),
        writer: Box::new(stale.kind),
    };
    assert!(save_edit(&session, &stale, "", &|| true).is_err());
    assert_eq!(fs::read_to_string(&config)?, replacement);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_clearing_an_inherited_priority()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = dir.join("config.yaml");
    let settings = "schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, default: 5}
    fields: {review.priority: 3}
";
    fs::write(&config, settings)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    let key = "review.priority";
    let mut target = EditTarget {
        kind: EditKind::UnsetTag {
            label_formula: None,
            declaration: ValueType::Integer,
            type_tag: "markdown.checkbox".into(),
            fingerprint: entry.anchor.link.fingerprint.clone(),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing id")?,
        field: key.into(),
        row_name: key.into(),
        original: "3".into(),
    };
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let session = Project::new(root);
    let mut clear = target.clone();
    clear.kind = EditKind::UnsetValue {
        declaration: key.into(),
        writer: Box::new(clear.kind),
    };
    let path = dir.join(TAG_PATH);
    fs::write(&config, settings.replace("priority: 3", "priority: 4"))?;
    assert!(save_edit(&session, &clear, "", &|| true).is_err());
    assert_eq!(fs::read_to_string(&path)?, original);

    fs::write(&config, settings.replace("default: 5", "required: true"))?;
    save_edit(&session, &clear, "", &|| true)?;
    let warnings = |session: &Project| -> Result<bool, Box<dyn Error>> {
        let report = sync::run_at(session, Run::Once).map_err(|why| why.to_string())?;
        Ok(report
            .warnings
            .iter()
            .any(|message| message.contains("review.priority: required value is missing")))
    };
    assert!(warnings(&Project::new(root))?);
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert!(saved.entries[0].owned_empty.contains(key));
    assert!(!saved.entries[0].fields.contains_key(key));
    target.original.clear();
    let mut restore = target.clone();
    restore.kind = EditKind::RestoreValue {
        formula: Some("replace(this)".into()),
        writer: Box::new(target.kind.clone()),
    };
    save_edit(&Project::new(root), &restore, "", &|| true)?;
    assert!(!warnings(&Project::new(root))?);
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert!(!saved.entries[0].owned_empty.contains(key));
    assert!(!saved.entries[0].fields.contains_key(key));
    assert!(save_edit(&session, &restore, "", &|| true).is_err());
    target.original = "3".into();
    save_edit(&Project::new(root), &target, "0", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert!(!saved.entries[0].owned_empty.contains(key));
    assert_eq!(saved.entries[0].fields[key], FieldValue::Integer(0));
    assert!(save_edit(&session, &restore, "", &|| true).is_err());
    restore.original = "0".into();
    restore.kind = EditKind::RestoreValue {
        formula: Some("replace(this)".into()),
        writer: Box::new(EditKind::Tag {
            declaration: ValueType::Integer,
            original: FieldValue::Integer(0),
        }),
    };
    fs::write(
        &config,
        settings.replace("default: 5", "default: 5, formula: null"),
    )?;
    assert!(save_edit(&session, &restore, "", &|| true).is_err());
    assert_eq!(
        ViewFile::from_yaml(&fs::read_to_string(&path)?)?.entries[0].fields[key],
        FieldValue::Integer(0)
    );
    let before = fs::read(&path)?;
    let mut custom = restore.clone();
    for (formula, valid) in [("this.value", false), ("7", true)] {
        let mut config_text = settings.replace(
            "default: 5",
            &format!("required: true, formula: '{formula}'"),
        );
        if valid {
            config_text = config_text.replace("    fields: {review.priority: 3}\n", "");
        }
        fs::write(&config, config_text)?;
        custom.kind = EditKind::RestoreValue {
            formula: Some(formula.into()),
            writer: Box::new(restore.kind.writer().clone()),
        };
        let result = save_edit(&Project::new(root), &custom, "", &|| true);
        result?;
        assert!(
            !ViewFile::from_yaml(&fs::read_to_string(&path)?)?.entries[0]
                .fields
                .contains_key(key)
        );
        fs::write(&path, &before)?;
    }
    fs::write(&config, settings)?;
    save_edit(&Project::new(root), &restore, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert!(!saved.entries[0].fields.contains_key(key));
    assert!(!saved.entries[0].owned_empty.contains(key));
    assert_eq!(fs::read_to_string(config)?, settings);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_on_an_unassigned_project_tag() -> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let session = Project::new(temp.path());
    let path = temp.path().join(layout::ARDENT_DIR).join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      divisor: {type: integer, formula: '10 / this.value'}
      length: {type: integer, formula: 'size(node.name)'}
    fields: {review.divisor: 2}
    requires: [review.divisor, review.length]
  broken: {base: review, fields: {review.divisor: 0}}
"#;
    fs::write(&path, config)?;
    let defs = Config::from_yaml(config)?.tag_definitions;
    let key = "review.divisor";
    let target = EditTarget {
        kind: EditKind::TagField {
            owner: "review".into(),
            declaration: ValueType::Integer,
            local: defs.local_tag_field_value("review", key).cloned(),
        },
        file: "Tags".into(),
        node: "Tags#project/review".into(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: key.into(),
        row_name: key.into(),
        original: "2".into(),
    };
    save_edit(&session, &target, "0", &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains(key) && m.contains("Division by zero"))
    );
    fs::write(&path, config)?;
    save_edit(&session, &target, "5", &|| true)?;
    assert!(fs::read_to_string(&path)?.contains("review.divisor: 5"));
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
    assert!(report.warnings[0].contains("#broken: review.divisor"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_restoring_a_required_tag_field()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let path = root.join(layout::ARDENT_DIR).join("config.yaml");
    for (formula, failure) in [
        ("this.value", Some("required")),
        ("this.value == null ? 1 : this.value", Some("Score too low")),
        ("7", None),
    ] {
        let config = format!(
            "schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      score: {{type: integer, required: true, formula: '{formula}'}}
    fields: {{review.score: 4}}
    invariants:
      - {{name: minimum, formula: 'entity.properties.score >= 4', message: Score too low}}
"
        );
        fs::write(&path, &config)?;
        let key = "review.score";
        let defs = Config::from_yaml(&config)?.tag_definitions;
        let target = EditTarget {
            kind: EditKind::RestoreValue {
                formula: Some(formula.into()),
                writer: Box::new(EditKind::TagField {
                    owner: "review".into(),
                    declaration: ValueType::Integer,
                    local: defs.local_tag_field_value("review", key).cloned(),
                }),
            },
            file: "notes.md".into(),
            node: String::new(),
            plugin: TAG_VIEW.into(),
            entry: "tag-definitions".into(),
            field: key.into(),
            row_name: key.into(),
            original: "4".into(),
        };
        let result = save_edit(&Project::new(root), &target, "", &|| true);
        let saved = fs::read_to_string(&path)?;
        result?;
        assert!(
            Config::from_yaml(&saved)?
                .tag_definitions
                .local_tag_field("review", key)
                .is_none()
        );
        if failure == Some("Score too low") {
            let report = sync::run(root).map_err(|e| e.to_string())?;
            assert!(report.warnings.iter().any(|m| m.contains("Score too low")));
        }
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_keeps_a_union_contribution_equal_to_its_ancestor()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = "schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      labels: {type: list<string>, formula: 'union(this)'}
    fields: {review.labels: [a]}
";
    fs::write(dir.join("config.yaml"), config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    let key = "review.labels";
    let target = EditTarget {
        kind: EditKind::UnsetTag {
            label_formula: None,
            declaration: ValueType::StringList,
            type_tag: "markdown.checkbox".into(),
            fingerprint: entry.anchor.link.fingerprint.clone(),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing id")?,
        field: key.into(),
        row_name: key.into(),
        original: r#"["a"]"#.into(),
    };
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    save_edit(&Project::new(root), &target, &target.original, &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields[key],
        FieldValue::Texts(vec!["a".into()])
    );
    Ok(())
}

fn install_rust(dir: &Path) -> io::Result<()> {
    let plugin = dir.join("plugins/rust");
    fs::create_dir_all(&plugin)?;
    for file in ["plugin.yaml", "format.wasm"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../plugins/rust")
                .join(file),
            plugin.join(file),
        )?;
    }
    Ok(())
}

#[test]
fn first_instance_value_creates_one_anchored_entry_after_validation() -> Result<(), Box<dyn Error>>
{
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    install_rust(&dir)?;
    let config = "schema: 1\nformats: {rust: {}}\n";
    fs::write(dir.join("config.yaml"), config)?;
    let source = "fn observe() {}\n";
    fs::write(root.join("lib.rs"), source)?;
    let session = Project::new(root);
    let report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("lib.rs")),
    )?)?;
    let body = structure
        .outline
        .nodes
        .iter()
        .find(|n| n.type_tag == "rust.body")
        .ok_or("missing body")?;
    let mut target = EditTarget {
        kind: EditKind::UnsetTag {
            label_formula: None,
            declaration: ValueType::Boolean,
            type_tag: body.type_tag.clone(),
            fingerprint: body.fingerprint.clone(),
        },
        file: "lib.rs".into(),
        node: body.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: String::new(),
        field: "system.root.show-when-empty".into(),
        row_name: "system.root.show-when-empty".into(),
        original: "false".into(),
    };
    let path = dir.join("views/lib.rs/@tags.yaml");
    save_edit(&session, &target, "false", &|| true)?;
    assert!(save_edit(&session, &target, "true", &|| false).is_err());
    assert!(save_edit(&session, &target, "invalid", &|| true).is_err());
    assert!(!path.exists());
    save_edit(&session, &target, "true", &|| true)?;
    let first = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(first.entries.len(), 1);
    let entry = &first.entries[0];
    assert_eq!(entry.anchor.link.path, body.path);
    assert_eq!(entry.anchor.link.fingerprint, body.fingerprint);
    assert_eq!(
        entry.fields["system.root.show-when-empty"],
        FieldValue::Flag(true)
    );
    assert!(entry.created.is_some());
    assert!(save_edit(&session, &target, "true", &|| true).is_err());

    let config = format!(
        "{config}tag-extensions:\n  rust.fn:\n    child-defaults: {{body: {{system.root.description: inherited}}}}\n"
    );
    fs::write(dir.join("config.yaml"), &config)?;
    target.entry = entry.id.clone().ok_or("missing entry id")?;
    target.kind = EditKind::UnsetTag {
        label_formula: None,
        declaration: ValueType::String,
        type_tag: body.type_tag.clone(),
        fingerprint: body.fingerprint.clone(),
    };
    target.row_name = "system.root.description".into();
    target.field = target.row_name.clone();
    target.original = "inherited".into();
    fs::write(
        dir.join("config.yaml"),
        config.replace("inherited", "changed"),
    )?;
    assert!(save_edit(&session, &target, "", &|| true).is_err());
    fs::write(dir.join("config.yaml"), config)?;
    save_edit(&session, &target, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(saved.entries.len(), 1);
    assert_eq!(saved.entries[0].id, entry.id);
    assert_eq!(
        saved.entries[0].fields["system.root.description"],
        FieldValue::Text(String::new())
    );
    assert_eq!(
        saved.entries[0].fields["system.root.show-when-empty"],
        FieldValue::Flag(true)
    );
    assert_eq!(fs::read_to_string(root.join("lib.rs"))?, source);
    Ok(())
}

#[test]
fn adding_a_local_declaration_creates_one_entry_and_checks_its_owner() -> Result<(), Box<dyn Error>>
{
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let session = Project::new(root);
    let node = deadline_target(root)?;
    let EditKind::UnsetStored { fingerprint, .. } = node.kind else {
        return Err("missing node fingerprint".into());
    };
    let type_tag = String::from("markdown.checkbox");
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("notes.md")),
    )?)?;
    let original = identity::with_suffix(
        structure.action_revision(),
        identity::suffix(&dir, "notes.md")?,
    );
    let mut add = EditTarget {
        original,
        kind: EditKind::AddProperty {
            owner: PropertyOwner::Node {
                type_tag: type_tag.clone(),
                fingerprint: fingerprint.clone(),
            },
            member: MemberDefinition::Type(ValueType::String),
        },
        field: "review-note".into(),
        row_name: "review-note".into(),
        plugin: TAG_VIEW.into(),
        entry: String::new(),
        ..node
    };
    let path = dir.join(TAG_PATH);
    let mut stale_target = add.clone();
    if let EditKind::AddProperty {
        owner: PropertyOwner::Node { fingerprint, .. },
        ..
    } = &mut stale_target.kind
    {
        *fingerprint = "0000000000000000".into();
    }
    assert!(save_edit(&session, &stale_target, "", &|| true).is_err());
    let mut obsolete_revision = add.clone();
    obsolete_revision.original = "obsolete".into();
    assert!(save_edit(&session, &obsolete_revision, "", &|| true).is_err());
    assert!(save_edit(&session, &add, "", &|| false).is_err());
    assert!(!path.exists());
    save_edit(&session, &add, "", &|| true)?;
    let stored = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert!(stored.entries[0].fields.is_empty());
    assert!(stored.entries[0].properties.contains_key("review-note"));
    let first = fs::read(&path)?;
    let raced = save_edit(&session, &add, "", &|| true).expect_err("another first save won");
    assert!(raced.to_string().contains("already declared"), "{raced}");
    add.entry = stored.entries[0].id.clone().ok_or("missing entry ID")?;
    assert!(
        save_edit(&session, &add, "", &|| true)
            .expect_err("duplicate name")
            .to_string()
            .contains("already declared")
    );
    assert_eq!(fs::read(&path)?, first);
    let mut value = EditTarget {
        kind: EditKind::UnsetTag {
            label_formula: None,
            type_tag,
            fingerprint,
            declaration: ValueType::String,
        },
        field: "self.review-note".into(),
        row_name: "self.review-note".into(),
        original: String::new(),
        ..add.clone()
    };
    save_edit(&session, &value, "ready", &|| true)?;
    value.kind = EditKind::Tag {
        declaration: ValueType::String,
        original: FieldValue::Text("ready".into()),
    };
    value.original = "ready".into();
    save_edit(&session, &value, "checked", &|| true)?;
    let mut current = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(current.entries[0].properties, stored.entries[0].properties);
    assert_eq!(
        current.entries[0].fields["self.review-note"],
        FieldValue::Text("checked".into())
    );

    current.entries[0]
        .fields
        .insert("system.tag.final".into(), FieldValue::Flag(true));
    let closed = yaml::to_string(&current)?;
    fs::write(&path, &closed)?;
    add.field = "second".into();
    add.row_name.clone_from(&add.field);
    assert!(
        save_edit(&session, &add, "", &|| true)
            .expect_err("final owner")
            .to_string()
            .contains("is final")
    );
    assert_eq!(fs::read_to_string(&path)?, closed);
    value.original = "checked".into();
    value.kind = EditKind::Tag {
        declaration: ValueType::String,
        original: FieldValue::Text(value.original.clone()),
    };
    save_edit(&session, &value, "edited while final", &|| true)?;
    let edited = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(
        edited.entries[0].fields["system.tag.final"],
        FieldValue::Flag(true)
    );
    assert_eq!(
        edited.entries[0].fields["self.review-note"],
        FieldValue::Text("edited while final".into())
    );

    let mut ambiguous = stored;
    let mut second = ambiguous.entries[0].clone();
    second.id = Some("bc12345678".into());
    ambiguous.entries.push(second);
    let ambiguous = yaml::to_string(&ambiguous)?;
    fs::write(&path, &ambiguous)?;
    let refused = save_edit(&session, &add, "", &|| true).expect_err("ambiguous owner");
    assert!(
        refused.to_string().contains("Multiple @tags.yaml entries"),
        "{refused}"
    );
    assert_eq!(fs::read_to_string(&path)?, ambiguous);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_a_proposed_property()
-> Result<(), Box<dyn Error>> {
    for (tag, key) in [(false, "self.estimate"), (true, "review.estimate")] {
        let temp = project()?;
        let root = temp.path();
        let dir = root.join(layout::ARDENT_DIR);
        let config = format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
views: {{markdown-task: {{}}}}
tag-definitions:
  review:
    preconditions:
      add-property:
        - name: estimate
          message: Only estimate is allowed
          formula: "arguments.property.name == 'estimate' && arguments.property.qualified_name == '{key}' && !('{key}' in entity.properties)"
tag-extensions:
  markdown.checkbox: {{tags: [review]}}
"#
        );
        fs::write(dir.join("config.yaml"), &config)?;
        let node = deadline_target(root)?;
        let EditKind::UnsetStored { fingerprint, .. } = node.kind else {
            return Err("missing node fingerprint".into());
        };
        let owner = if tag {
            PropertyOwner::Tag("review".into())
        } else {
            PropertyOwner::Node {
                type_tag: "markdown.checkbox".into(),
                fingerprint,
            }
        };
        let structure = Structure::from_yaml(&fs::read_to_string(
            dir.join(layout::structure_path("notes.md")),
        )?)?;
        let mut target = EditTarget {
            kind: EditKind::AddProperty {
                owner,
                member: MemberDefinition::Type(ValueType::Integer),
            },
            plugin: TAG_VIEW.into(),
            field: "wrong".into(),
            row_name: "wrong".into(),
            original: structure.action_revision(),
            ..node
        };
        let session = Project::new(root);
        let error = save_edit(&session, &target, "", &|| true).expect_err("wrong name");
        assert!(error.to_string().contains("condition is false"), "{error}");
        assert!(!dir.join(TAG_PATH).exists());
        assert_eq!(fs::read_to_string(dir.join("config.yaml"))?, config);
        target.field = "estimate".into();
        target.row_name.clone_from(&target.field);
        save_edit(&session, &target, "", &|| true)?;
        if tag {
            let config = Config::from_yaml(&fs::read_to_string(dir.join("config.yaml"))?)?;
            assert!(config.tag_definitions.property_definition(key).is_some());
        } else {
            let file = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
            assert!(file.entries[0].properties.contains_key("estimate"));
        }
    }
    Ok(())
}

#[test]
fn first_declaration_save_records_its_unselected_reference_target() -> Result<(), Box<dyn Error>> {
    use ardent_core::tags::DeclarationValue;

    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\ntag-definitions: {review: {color: '#334455'}}\n",
    )?;
    let node = deadline_target(root)?;
    let EditKind::UnsetStored { fingerprint, .. } = node.kind else {
        return Err("missing node fingerprint".into());
    };
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("notes.md")),
    )?)?;
    let target = EditTarget {
        kind: EditKind::AddProperty {
            owner: PropertyOwner::Node {
                type_tag: "markdown.checkbox".into(),
                fingerprint,
            },
            member: MemberDefinition::draft(
                ValueType::Reference,
                Some(vec![DeclarationValue::Text("@[notes.md]".into())]),
            ),
        },
        row_name: "related".into(),
        field: "related".into(),
        plugin: TAG_VIEW.into(),
        original: structure.action_revision(),
        ..node
    };
    let session = Project::new(root);
    let mut invalid = target.clone();
    let EditKind::AddProperty { member, .. } = &mut invalid.kind else {
        return Err("expected a property draft".into());
    };
    *member = MemberDefinition::draft(
        ValueType::ReferenceList,
        Some(vec![DeclarationValue::Text("@[missing.md]".into())]),
    );
    let project_declaration = EditKind::AddProperty {
        owner: PropertyOwner::Tag("review".into()),
        member: member.clone(),
    };
    let config_before = fs::read(dir.join("config.yaml"))?;
    for kind in [invalid.kind.clone(), project_declaration] {
        invalid.kind = kind;
        let why = save_edit(&session, &invalid, "", &|| true)
            .expect_err("cannot restrict a declaration to an unknown target");
        assert!(why.to_string().contains("@[missing.md]"), "{why}");
        assert!(!dir.join(TAG_PATH).exists());
        assert_eq!(fs::read(dir.join("config.yaml"))?, config_before);
    }
    save_edit(&session, &target, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    let entry = &saved.entries[0];
    assert!(entry.fields.is_empty());
    assert_eq!(entry.refs.len(), 1);
    assert_eq!(entry.refs[0].path, "notes.md");
    assert_eq!(
        entry.refs[0].fingerprint,
        structure.outline.nodes[0].fingerprint
    );
    let EditKind::AddProperty { member, .. } = target.kind else {
        return Err("expected a property draft".into());
    };
    let tag_target = EditTarget {
        kind: EditKind::AddProperty {
            owner: PropertyOwner::Tag("review".into()),
            member,
        },
        ..target
    };
    save_edit(&Project::new(root), &tag_target, "", &|| true)?;
    let config = Config::browse_settings(&fs::read_to_string(dir.join("config.yaml"))?)?;
    assert_eq!(config.refs, entry.refs);
    let both = MemberDefinition::draft(
        ValueType::ReferenceList,
        Some(
            ["@[notes.md]", "@[notes.md#list.1]"]
                .map(|v| DeclarationValue::Text(v.into()))
                .into(),
        ),
    );
    let values = FieldValue::Texts(vec!["@[notes.md]".into(), "@[notes.md#list.1]".into()]);
    let mut list = tag_target.clone();
    list.field = "related-list".into();
    list.row_name.clone_from(&list.field);
    let EditKind::AddProperty { member, .. } = &mut list.kind else {
        return Err("expected a property draft".into());
    };
    *member = both.clone();
    save_edit(&session, &list, "", &|| true)?;
    let config = Config::browse_settings(&fs::read_to_string(dir.join("config.yaml"))?)?;
    assert_eq!(
        config
            .tag_definitions
            .local_tag_field("review", "review.related-list")
            .as_deref(),
        Some(r#"["@[notes.md]","@[notes.md#list.1]"]"#)
    );
    list.entry = entry.id.clone().ok_or("missing entry id")?;
    list.kind = EditKind::AddProperty {
        owner: PropertyOwner::Node {
            type_tag: "markdown.checkbox".into(),
            fingerprint: entry.anchor.link.fingerprint.clone(),
        },
        member: both,
    };
    save_edit(&session, &list, "", &|| true)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(view.entries[0].fields["self.related-list"], values);
    assert!(!view.entries[0].fields.contains_key("self.related"));
    assert_eq!(view.entries[0].refs, config.refs);
    assert_eq!(config.refs.len(), 2);

    Ok(())
}

fn deadline_target(root: &Path) -> Result<EditTarget, Box<dyn Error>> {
    let report = sync::run_at(&Project::new(root), Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let structure = Structure::from_yaml(&fs::read_to_string(
        root.join(layout::ARDENT_DIR)
            .join(layout::structure_path("notes.md")),
    )?)?;
    let node = structure
        .outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "markdown.checkbox")
        .ok_or("missing checkbox")?;
    Ok(EditTarget {
        kind: EditKind::UnsetStored {
            declaration: "markdown.task.deadline".into(),
            fingerprint: node.fingerprint.clone(),
        },
        file: "notes.md".into(),
        node: node.path.clone(),
        plugin: "markdown-task".into(),
        entry: String::new(),
        field: "deadline".into(),
        row_name: "deadline".into(),
        original: String::new(),
    })
}

#[test]
fn first_stored_edit_is_rejected_if_an_older_write_fails_recovery() -> io::Result<()> {
    let source = layout::DirectorySync {
        directory: layout::PublishedDirectory::capture(std::path::Path::new("."))?,
        source: io::Error::other("cannot flush an earlier view"),
    };
    let outcome = save_error(sync::SyncError::Io {
        path: layout::ARDENT_DIR.into(),
        source: source.into(),
    });
    assert!(matches!(outcome, SaveError::Rejected(_)));
    assert!(outcome.to_string().contains("earlier view"));
    Ok(())
}

#[cfg(unix)]
#[test]
fn first_stored_edit_retry_refuses_a_replacement_directory() -> Result<(), Box<dyn Error>> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join("views");
    let original = root.join("original");
    fs::create_dir(&dir)?;
    let saved = layout::PublishedDirectory::capture(&dir)?;
    fs::rename(&dir, &original)?;
    fs::create_dir(&dir)?;
    let failure = sync::source::retry_directory(root, &saved, None).expect_err("replacement");
    let SaveError::DirectorySync { error, .. } = failure else {
        return Err(format!("expected a retryable failure, got {failure}").into());
    };
    assert_eq!(error.directory, saved);
    assert!(error.source.to_string().contains("replaced"));
    fs::remove_dir(&dir)?;
    fs::rename(original, dir)?;
    sync::source::retry_directory(root, &error.directory, None)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn first_stored_edit_retries_only_the_unflushed_directory() -> Result<(), Box<dyn Error>> {
    use std::os::unix::fs::PermissionsExt;

    let project = project()?;
    let root = project.path();
    let mut target = deadline_target(root)?;
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join(VIEW_PATH);
    let parent = path.parent().expect("view directory");
    fs::create_dir_all(parent)?;
    let permissions = fs::metadata(parent)?.permissions();
    fs::set_permissions(parent, fs::Permissions::from_mode(0o300))?;
    let result = layout::write_atomic(&dir, VIEW_PATH, VIEW.as_bytes());
    fs::set_permissions(parent, permissions)?;
    assert_eq!(fs::read_to_string(&path)?, VIEW);
    let Err(source) = result else {
        // Privileged users can still open a write-only directory.
        return Ok(());
    };
    let outcome = save_error(sync::SyncError::Edit(source.into()));
    let SaveError::DirectorySync { error, .. } = outcome else {
        return Err(format!("expected a published edit, got {outcome}").into());
    };
    assert_eq!(error.directory.path(), parent);
    target.kind = EditKind::SyncDirectory(error.directory);
    fs::write(&path, "later edit")?;
    save_edit_with_result(&Project::new(root), &target, "unused", &|| true, |_| {})?;
    assert_eq!(fs::read_to_string(path)?, "later edit");
    Ok(())
}

#[test]
fn first_stored_edit_validates_then_creates_one_anchored_entry() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let path = root.join(layout::ARDENT_DIR).join(VIEW_PATH);
    let target = deadline_target(root)?;
    assert!(!path.exists());
    assert!(save_edit(&session, &target, "2027-02-31", &|| true).is_err());
    let mut stale_target = target.clone();
    if let EditKind::UnsetStored { fingerprint, .. } = &mut stale_target.kind {
        *fingerprint = "0000000000000000".into();
    }
    assert!(save_edit(&session, &stale_target, "2028-02-29", &|| true).is_err());
    assert!(!path.exists());
    save_edit(&session, &target, "2028-02-29", &|| true)?;
    let saved = fs::read_to_string(&path)?;
    let view = ViewFile::from_yaml(&saved)?;
    assert_eq!(view.entries.len(), 1);
    let entry = &view.entries[0];
    assert!(entry.id.is_some() && entry.created.is_some());
    assert_eq!(entry.anchor.link.path, target.node);
    assert_eq!(
        entry.fields["deadline"],
        FieldValue::Text("2028-02-29".into())
    );
    assert!(save_edit(&session, &target, "2028-02-29", &|| true).is_err());
    assert_eq!(fs::read_to_string(&path)?, saved);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    Ok(())
}

#[test]
fn first_stored_edit_reuses_only_the_expected_sole_entry() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join(VIEW_PATH);
    let session = Project::new(root);
    let mut target = deadline_target(root)?;
    let mut view = ViewFile::from_yaml(VIEW)?;
    let entry = &mut view.entries[0];
    entry.anchor.link.path = target.node.clone();
    if let EditKind::UnsetStored { fingerprint, .. } = &target.kind {
        entry.anchor.link.fingerprint = fingerprint.clone();
    }
    entry.fields.shift_remove("deadline");
    entry
        .fields
        .insert("note".into(), FieldValue::Text("Keep this".into()));
    let initial = yaml::to_string(&view)?;
    layout::write_atomic(&dir, VIEW_PATH, initial.as_bytes())?;
    assert!(save_edit(&session, &target, "2028-02-29", &|| true).is_err());
    target.entry = view.entries[0].id.clone().ok_or("entry ID")?;
    let mut other = view.entries[0].clone();
    other.id = Some("bc12345678".into());
    view.entries.push(other);
    let ambiguous = yaml::to_string(&view)?;
    layout::write_atomic(&dir, VIEW_PATH, ambiguous.as_bytes())?;
    assert!(save_edit(&session, &target, "2028-02-29", &|| true).is_err());
    assert_eq!(fs::read_to_string(&path)?, ambiguous);
    layout::write_atomic(&dir, VIEW_PATH, initial.as_bytes())?;
    save_edit(&session, &target, "2028-02-29", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
    view.entries.truncate(1);
    view.entries[0]
        .fields
        .insert("deadline".into(), FieldValue::Text("2028-02-29".into()));
    assert_eq!(saved, view);
    Ok(())
}

#[test]
fn first_stored_edit_rechecks_a_project_tag_that_inherits_the_provider()
-> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("plugins/markdown-task/plugin.yaml");
    let manifest = fs::read_to_string(&path)?;
    fs::write(
        &path,
        manifest
            .lines()
            .filter(|line| !line.contains("applies-to"))
            .collect::<Vec<_>>()
            .join("\n"),
    )?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\ntag-definitions:\n  scheduled: {color: '#123456', tags: [markdown.task]}\n",
    )?;
    let target = deadline_target(root)?;
    let session = Project::new(root);
    assert!(save_edit(&session, &target, "2028-02-29", &|| true).is_err());
    assert!(!dir.join(VIEW_PATH).exists());

    let mut assignment = ViewFile::from_yaml(TAGS)?;
    let entry = &mut assignment.entries[0];
    entry.anchor.link.path = target.node.clone();
    if let EditKind::UnsetStored { fingerprint, .. } = &target.kind {
        entry.anchor.link.fingerprint = fingerprint.clone();
    }
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["scheduled".into()]));
    let tags = yaml::to_string(&assignment)?;
    layout::write_atomic(&dir, TAG_PATH, tags.as_bytes())?;
    save_edit(&session, &target, "2028-02-29", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(VIEW_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields["deadline"],
        FieldValue::Text("2028-02-29".into())
    );
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, tags);
    Ok(())
}

#[test]
fn editing_local_metadata_preserves_the_owner_and_its_values() -> Result<(), Box<dyn Error>> {
    use ardent_core::properties::DeclarationField::*;

    let project = project()?;
    let root = project.path();
    let session = Project::new(root);
    let dir = root.join(layout::ARDENT_DIR);
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    owner
        .fields
        .insert("system.tag.final".into(), FieldValue::Flag(true));
    owner
        .fields
        .insert("self.note".into(), FieldValue::Text("ready".into()));
    owner
        .fields
        .insert("self.link".into(), FieldValue::Text("@[notes.md]".into()));
    let note = MemberDefinition::Type(ValueType::String);
    let link = MemberDefinition::Type(ValueType::Reference);
    owner.properties.insert("note".into(), note.clone());
    owner.properties.insert("link".into(), link.clone());
    let scores = MemberDefinition::Type(ValueType::IntegerList);
    owner.properties.insert("scores".into(), scores.clone());
    owner.fields.insert(
        "self.scores".into(),
        FieldValue::Values(vec![FieldValue::Integer(3), FieldValue::Integer(5)]),
    );
    let id = owner.id.clone().ok_or("missing test entry ID")?;
    let node = owner.anchor.link.path.clone();
    let target = |name: &str, member: &MemberDefinition, field, original: &str| EditTarget {
        kind: EditKind::LocalDeclaration {
            field,
            member: member.clone(),
        },
        file: "notes.md".into(),
        node: node.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.{name}"),
        field: name.into(),
        original: original.into(),
    };
    let yaml = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, yaml.as_bytes())?;
    let path = dir.join(TAG_PATH);
    let default = target("note", &note, PropertyDefault, "");
    save_edit(&session, &default, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    let current = &saved.entries[0];
    assert_eq!(current.fields, view.entries[0].fields);
    let authored = &current.properties["note"];
    assert_eq!(
        authored.local_declaration_value(PropertyDefault).as_deref(),
        Some("")
    );
    let mut clear = target("note", authored, PropertyDefault, "");
    clear.kind = EditKind::UnsetValue {
        declaration: "system.property.default".into(),
        writer: Box::new(clear.kind),
    };
    save_edit(&session, &clear, "", &|| true)?;
    let cleared = fs::read_to_string(&path)?;
    let saved = ViewFile::from_yaml(&cleared)?;
    assert_eq!(saved.entries[0].id, view.entries[0].id);
    assert_eq!(saved.entries[0].fields, view.entries[0].fields);
    let restored = &saved.entries[0].properties["note"];
    assert_eq!(restored.property_definition(), note.property_definition());
    assert!(restored.explicit_default().is_none());
    let inherit = target("note", restored, PropertyFormula, "replace(this)");
    assert!(save_edit(&session, &inherit, "this.value", &|| false).is_err());
    assert_eq!(fs::read_to_string(&path)?, cleared);
    save_edit(&session, &inherit, "this.value", &|| true)?;
    let stale = target("note", restored, PropertyDescription, "");
    assert!(save_edit(&session, &stale, "raced", &|| true).is_err());

    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(saved.entries.len(), 1);
    let current = &saved.entries[0];
    assert_eq!(current.id, view.entries[0].id);
    assert_eq!(current.fields, view.entries[0].fields);
    assert!(
        current.properties["note"]
            .property_definition()
            .formula
            .expression()
            == Some("this.value")
    );
    let mut clear = target(
        "note",
        &current.properties["note"],
        PropertyFormula,
        "this.value",
    );
    clear.kind = EditKind::UnsetValue {
        declaration: "system.property.formula".into(),
        writer: Box::new(clear.kind),
    };
    save_edit(&session, &clear, "", &|| true)?;
    let cleared = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    let member = &cleared.entries[0].properties["note"];
    assert_eq!(
        member.local_declaration_value(PropertyFormula).as_deref(),
        Some("")
    );
    let mut restore = target("note", member, PropertyFormula, "");
    restore.kind = EditKind::RestoreValue {
        formula: None,
        writer: Box::new(restore.kind),
    };
    save_edit(&session, &restore, "", &|| true)?;
    let reopened = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(
        reopened.entries[0].properties["note"].local_declaration_value(PropertyFormula),
        None
    );
    assert_eq!(reopened.entries[0].fields, current.fields);
    let previous = fs::read(&path)?;
    let restriction = target(
        "link",
        &link,
        DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG),
        "",
    );
    assert!(save_edit(&session, &restriction, "markdown.checkbox", &|| true).is_err());
    assert_eq!(fs::read(&path)?, previous);

    let max = ValueType::Integer
        .setting_fields()
        .iter()
        .find(|setting| setting.name == "max")
        .copied()
        .ok_or("missing Integer max")?;
    let setting =
        ardent_core::properties::DeclarationField::type_setting(ValueType::IntegerList, max);
    let bound = target("scores", &scores, setting, "");
    assert!(save_edit(&session, &bound, "4", &|| true).is_err());
    assert_eq!(fs::read(&path)?, previous);
    save_edit(&session, &bound, "5", &|| true)?;
    assert!(save_edit(&session, &bound, "9", &|| true).is_err());
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    let configured = &saved.entries[0].properties["scores"];
    let kind = configured
        .property_definition()
        .kind()
        .ok_or("missing type")?;
    assert_eq!(kind.setting_value(max).as_deref(), Some("5"));
    assert_eq!(saved.entries[0].fields, current.fields);
    save_edit(
        &session,
        &target("scores", configured, setting, "5"),
        "",
        &|| true,
    )?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(
        saved.entries[0].properties["scores"]
            .property_definition()
            .kind(),
        Some(ValueType::IntegerList)
    );
    let after_clear = fs::read(&path)?;
    let owner = &saved.entries[0].properties["scores"];
    let result = save_edit(
        &session,
        &target("scores", owner, setting, ""),
        "8",
        &|| {
            let staged = fs::read_dir(path.parent().expect("view directory"))
                .expect("list staging directory")
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with(".ardent-"));
            if staged {
                fs::write(root.join("notes.md"), "# Replaced owner\n")
                    .expect("external source edit");
            }
            true
        },
    );
    assert!(result.is_err());
    assert_eq!(
        fs::read_to_string(root.join("notes.md"))?,
        "# Replaced owner\n"
    );
    assert_eq!(fs::read(&path)?, after_clear);
    Ok(())
}

#[test]
fn tightening_a_reference_restriction_requires_its_target_source_to_scan()
-> Result<(), Box<dyn Error>> {
    let target_tag =
        DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG);

    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let session = Project::new(root);
    let source = root.join("target.md");
    fs::write(&source, "# Target\n")?;
    let config_file = dir.join("config.yaml");
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {color: '#123456', properties: {peer: reference}}\n";
    fs::write(&config_file, config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    let member = MemberDefinition::Type(ValueType::Reference);
    owner.properties.insert("peer".into(), member.clone());
    owner.fields.clear();
    owner
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    for key in ["self.peer", "review.peer"] {
        owner
            .fields
            .insert(key.into(), FieldValue::Text("@[target.md]".into()));
    }
    let id = owner.id.as_ref().ok_or("missing test entry ID")?;
    let local = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: target_tag,
            member,
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.peer"),
        field: "peer".into(),
        original: String::new(),
    };
    let inherited = EditTarget {
        kind: EditKind::Declaration {
            field: target_tag,
            member: None,
            local: None,
        },
        entry: "tag-definitions".into(),
        field: "review.peer".into(),
        row_name: target_tag.name().into(),
        ..local.clone()
    };
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    let report = sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let saved_view = fs::read(dir.join(TAG_PATH))?;

    fs::File::create(&source)?.set_len(ardent_format::MAX_SOURCE_BYTES as u64 + 1)?;
    for edit in [&local, &inherited] {
        let error = save_edit(&session, edit, "review", &|| true).expect_err("target scan failed");
        assert!(error.to_string().contains("target.md"), "{error}");
        assert_eq!(fs::read(dir.join(TAG_PATH))?, saved_view);
        assert_eq!(fs::read_to_string(&config_file)?, config);
    }
    fs::write(&source, "# Target\n")?;
    for edit in [&local, &inherited] {
        save_edit(&session, edit, "markdown.file", &|| true)?;
    }
    Ok(())
}

#[test]
fn loosening_a_local_declaration_preserves_an_orphaned_reference() -> Result<(), Box<dyn Error>> {
    let target_tag =
        DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG);
    use ardent_core::tags::DeclarationValue;
    use ardent_core::view::{Reference, Status};

    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join(TAG_PATH);
    let session = Project::new(root);
    let marker = "@[removed.md]";
    let member = MemberDefinition::draft(
        DeclaredType::from(ValueType::Reference)
            .with_target_tag("markdown.checkbox")
            .expect("reference type"),
        Some(vec![DeclarationValue::Text(marker.into())]),
    );
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.properties.insert("link".into(), member);
    owner.fields.clear();
    owner
        .fields
        .insert("self.link".into(), FieldValue::Text(marker.into()));
    let orphan = Reference {
        path: "removed.md".into(),
        fingerprint: "0123456789abcdef".into(),
        status: Status::Orphan,
        was: None,
    };
    owner.refs.push(orphan.clone());
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    let owner = &saved.entries[0];
    let member = &owner.properties["link"];
    let id = owner.id.as_ref().ok_or("missing test entry ID")?;
    let target = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: target_tag,
            member: member.clone(),
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.link"),
        field: "link".into(),
        original: member
            .local_declaration_value(target_tag)
            .ok_or("missing test constraint")?,
    };
    save_edit(&session, &target, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    assert_eq!(saved.entries[0].fields, view.entries[0].fields);
    assert_eq!(saved.entries[0].refs, [orphan]);
    let declaration = saved.entries[0].properties["link"].property_definition();
    assert_eq!(
        declaration.choices.into_allowed(),
        Some(vec![FieldValue::Text(marker.into())])
    );
    assert!(declaration.value_type.target_tag().is_none());
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_preserves_a_formula_fallback_and_a_union()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    fs::write(
        &path,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties:
      priority: {type: integer, default: 5, formula: 'this.value == null ? 7 : this.value'}
      labels: {type: list<string>, formula: 'union(this)'}
      start: {type: integer, default: 3}
      due: {type: integer, formula: 'this.value == null ? node.properties.start + 1 : this.value'}
    fields: {issue.labels: [a]}
"#,
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let fields = &mut view.entries[0].fields;
    fields.clear();
    fields.insert("tags".into(), FieldValue::Texts(vec!["issue".into()]));
    fields.insert("issue.labels".into(), FieldValue::Texts(Vec::new()));
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;

    let project = Project::new(temp.path());
    for required in ["issue.priority", "issue.priority, issue.labels"] {
        let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
        save_edit(&project, &target, required, &|| true)?;
        assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    }
    let report = sync::run_at(&project, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.tag_definitions.local_requirements("issue"),
        ["issue.priority", "issue.labels"]
    );
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(
        &project,
        &target,
        "issue.priority, issue.labels, issue.due, issue.start",
        &|| true,
    )?;
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    let report = sync::run_at(&project, Run::Once).map_err(|why| why.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|message| message.contains("issue.start: required value is missing")),
        "{:?}",
        report.warnings
    );
    assert!(!report.warnings.iter().any(|message| message.contains("issue.labels:") || message.contains("issue.priority:")), "{:?}", report.warnings);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_when_a_required_value_loses_its_provider()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let project = Project::new(temp.path());
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  task: {properties: {due: string, start: string}}
  planned: {base: task, fields: {task.due: Friday}}
  recurring: {base: task, requires: [task.due]}
  alternate:
    base: task
    computed:
      task.due: {formula: 'true ? "Friday" : node.properties.start'}
"#;
    fs::write(&path, config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    let assigned = vec!["planned".into(), "recurring".into()];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(assigned.clone()));
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let entry = &view.entries[0];
    let mut combined = assigned.clone();
    combined.push("alternate".into());
    for (tags, _missing) in [
        (vec!["recurring".into()], "task.due"),
        (combined, "task.start"),
    ] {
        let target = EditTarget {
            kind: EditKind::AssignedTags {
                type_tag: "markdown.checkbox".into(),
                fingerprint: entry.anchor.link.fingerprint.clone(),
                original: assigned.clone(),
                tags,
            },
            file: "notes.md".into(),
            node: entry.anchor.link.path.clone(),
            plugin: TAG_VIEW.into(),
            entry: entry.id.clone().ok_or("missing id")?,
            field: "system.root.tags".into(),
            row_name: "system.root.tags".into(),
            original: "#planned #recurring".into(),
        };
        save_edit(&project, &target, "", &|| true)?;
        assert_ne!(fs::read_to_string(dir.join(TAG_PATH))?, original);
        fs::write(dir.join(TAG_PATH), &original)?;
    }

    let defs = Config::from_yaml(config)?.tag_definitions;
    let key = "task.due";
    let clear = EditTarget {
        kind: EditKind::UnsetValue {
            declaration: key.into(),
            writer: Box::new(EditKind::TagField {
                owner: "planned".into(),
                declaration: ValueType::String,
                local: defs.local_tag_field_value("planned", key).cloned(),
            }),
        },
        file: "Tags".into(),
        node: "Tags#project/planned".into(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: key.into(),
        row_name: key.into(),
        original: "Friday".into(),
    };
    save_edit(&project, &clear, "", &|| true)?;
    assert_ne!(fs::read_to_string(&path)?, config);
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    Ok(())
}

#[test]
fn adding_a_requirement_leaves_a_hundred_nodes_untouched() -> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let root = temp.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties: {priority: {type: integer, default: 5}}
tag-extensions:
  markdown.checkbox: {tags: [issue]}
"#;
    fs::write(&path, config)?;
    let sources = ["notes.md", "other.md"];
    for file in sources {
        fs::write(
            root.join(file),
            (0..50)
                .map(|id| format!("- [ ] Issue {id}\n"))
                .collect::<String>(),
        )?;
    }
    let project = Project::new(root);
    let report = sync::run_at(&project, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(&project, &target, "issue.priority", &|| true)?;
    let edited = fs::read_to_string(&path)?;
    assert!(edited.contains("requires"));
    for file in sources {
        assert!(!dir.join(view_path(file, TAG_VIEW)).exists());
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_without_scanning_instances() -> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    fs::write(
        &path,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties:
      score: {type: integer, default: 5, formula: 'this.value * 2'}
tag-extensions:
  markdown.heading: {tags: [issue]}
"#,
    )?;
    let files = ["notes.md", "other.md"];
    for file in files {
        fs::write(temp.path().join(file), "# Task\n")?;
    }
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    CANDIDATE_SESSIONS.set(0);
    FILE_EVALUATIONS.set(0);
    save_edit(&Project::new(temp.path()), &target, "issue.score", &|| true)?;
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert_eq!(FILE_EVALUATIONS.get(), 0);
    for file in files {
        assert!(!dir.join(view_path(file, TAG_VIEW)).exists());
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_dependent_requirements()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    fs::write(
        &path,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties:
      estimate: {type: integer, formula: 'node.properties.score + 1'}
      score: {type: integer, default: 4, formula: 'this.value == null ? null : this.value'}
tag-extensions:
  markdown.checkbox: {tags: [issue]}
"#,
    )?;
    fs::write(temp.path().join("notes.md"), "- [ ] First\n")?;
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(
        &Project::new(temp.path()),
        &target,
        "issue.estimate, issue.score",
        &|| true,
    )?;
    assert!(!dir.join(TAG_PATH).exists());
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("issue.estimate") && saved.contains("issue.score"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_writes_only_the_new_requirement()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let root = temp.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties: {priority: {type: integer, allowed-values: [2, 4]}}
tag-extensions:
  markdown.checkbox: {tags: [issue]}
"#;
    fs::write(&path, config)?;
    fs::write(root.join("notes.md"), "- [ ] First\n- [ ] Second\n")?;
    let project = Project::new(root);
    sync::run_at(&project, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(&project, &target, "issue.priority", &|| true)?;
    assert!(fs::read_to_string(&path)?.contains("issue.priority"));
    assert!(!dir.join(TAG_PATH).exists());
    let report = sync::run_at(&project, Run::Once).map_err(|error| error.to_string())?;
    assert_eq!(
        report
            .warnings
            .iter()
            .filter(|w| w.contains("issue.priority"))
            .count(),
        2
    );
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_an_inherited_formula_with_optional_inputs()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  task:
    requires: [task.start]
    properties:
      start: integer
      offset: integer
      due: {type: integer, formula: 'node.properties.start + 1'}
  recurring: {base: task, requires: [task.due]}
"#;
    fs::write(&path, config)?;
    let project = Project::new(temp.path());
    for (key, field, value) in [
        ("task", DeclarationField::TagRequires, ""),
        (
            "task.due",
            DeclarationField::PropertyFormula,
            "node.properties.offset",
        ),
    ] {
        let target = declaration_target(&path, key, field)?;
        save_edit(&project, &target, value, &|| true)?;
        assert_eq!(declaration_target(&path, key, field)?.original, value);
        assert!(!dir.join(TAG_PATH).exists());
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_replacing_explicit_absence()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let root = temp.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties: {priority: {type: integer, default: 5}}
    fields: {issue.priority: 9}
"#;
    fs::write(&path, config)?;
    let project = Project::new(root);
    let key = "issue.priority";
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["issue".into()]));
    entry.owned_empty.insert(key.into());
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    fs::write(root.join("other.md"), NOTES)?;
    let other_path = view_path("other.md", TAG_VIEW);
    let entry = &mut view.entries[0];
    entry.anchor.link.path = entry.anchor.link.path.replace("notes.md", "other.md");
    entry.id = Some("7m2tw4g6kp".into());
    entry.owned_empty.clear();
    entry
        .fields
        .insert(key.into(), FieldValue::Text("bad".into()));
    let invalid = yaml::to_string(&view)?;
    layout::write_atomic(&dir, &other_path, invalid.as_bytes())?;
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(&project, &target, key, &|| true)?;
    assert_ne!(fs::read_to_string(&path)?, config);
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    assert_eq!(fs::read_to_string(dir.join(&other_path))?, invalid);

    view.entries[0]
        .fields
        .insert(key.into(), FieldValue::Integer(0));
    let valid = yaml::to_string(&view)?;
    layout::write_atomic(&dir, &other_path, valid.as_bytes())?;
    assert_eq!(fs::read_to_string(dir.join(&other_path))?, valid);
    let initialized = fs::read_to_string(dir.join(TAG_PATH))?;
    let saved = ViewFile::from_yaml(&initialized)?;
    assert!(saved.entries[0].owned_empty.contains(key));
    assert!(!saved.entries[0].fields.contains_key(key));
    let report = sync::run_at(&project, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains(key) && m.contains("notes.md"))
    );
    assert!(
        !report
            .warnings
            .iter()
            .any(|m| m.contains(key) && m.contains("other.md"))
    );
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(&project, &target, "", &|| true)?;
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, initialized);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_a_required_local_formula()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.checkbox:
    preconditions:
      set-property:
        - name: edit
          message: Check the selected declaration and the formula text
          formula: "arguments.property == property(self.due) && type(arguments.value) == string"
"#,
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    let member: MemberDefinition = serde_json::from_str(r#"{"type":"integer","formula":"7"}"#)?;
    owner.properties.insert("due".into(), member.clone());
    owner
        .properties
        .insert("start".into(), serde_json::from_str(r#""integer""#)?);
    owner.requires = vec!["self.due".into()];
    owner
        .fields
        .insert("self.start".into(), FieldValue::Integer(4));
    let id = owner.id.as_ref().ok_or("missing test entry ID")?;
    let target = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: DeclarationField::PropertyFormula,
            member,
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.due"),
        field: "due".into(),
        original: "7".into(),
    };
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let session = Project::new(temp.path());
    let mut target = target;
    for formula in [
        "node.properties.start + 1",
        "null",
        "node.properties.due",
        "1 + )",
        "node.properties.start + 2",
    ] {
        save_edit(&session, &target, formula, &|| true)?;
        let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
        let owner = &saved.entries[0];
        let member = &owner.properties["due"];
        assert_eq!(
            member.property_definition().formula.expression(),
            Some(formula)
        );
        assert_eq!(owner.fields["self.start"], FieldValue::Integer(4));
        assert_eq!(owner.requires, ["self.due"]);
        let report = sync::run_at(&session, Run::Browse { verify: None })
            .map_err(|error| error.to_string())?;
        let file = crate::browse::Candidates::new(&report).view(temp.path(), "notes.md")?;
        let index = file.receiver_index(&target.node)?;
        let result = file
            .property(index, "self.due")?
            .ok_or("missing due")?
            .required();
        match formula {
            "node.properties.start + 1" => assert_eq!(result?, &FieldValue::Integer(5)),
            "node.properties.start + 2" => assert_eq!(result?, &FieldValue::Integer(6)),
            _ => assert!(result.is_err(), "{formula}: {result:?}"),
        }
        target.original = formula.into();
        target.kind = EditKind::LocalDeclaration {
            field: DeclarationField::PropertyFormula,
            member: member.clone(),
        };
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_does_not_initialize_away_an_evaluation_failure()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties:
      divisor: integer
      score: {type: integer, default: 5, formula: 'this.value == null ? 10 / node.properties.divisor : this.value'}
    requires: [issue.divisor]
"#;
    fs::write(&path, config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let fields = &mut view.entries[0].fields;
    fields.clear();
    fields.insert("tags".into(), FieldValue::Texts(vec!["issue".into()]));
    fields.insert("issue.divisor".into(), FieldValue::Integer(0));
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let target = declaration_target(&path, "issue", DeclarationField::TagRequires)?;
    save_edit(
        &Project::new(temp.path()),
        &target,
        "issue.divisor, issue.score",
        &|| true,
    )?;
    assert!(fs::read_to_string(&path)?.contains("issue.score"));
    let report = sync::run_at(&Project::new(temp.path()), Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report.warnings.iter().any(|e| e.contains("issue.score")),
        "{:?}",
        report.warnings
    );
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_references_from_unchanged_files()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(temp.path().join("reviewer.md"), "# Referrer\n")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  eligible: {}
  review:
    properties:
      score: {type: reference, target-tag: eligible, formula: '"@[notes.md#list.1/item.2]"'}
    requires: [review.score]
tag-extensions:
  markdown.heading:
    tags: [review]
"#;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["eligible".into()]));
    let target = EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: "markdown.checkbox".into(),
            fingerprint: entry.anchor.link.fingerprint.clone(),
            original: vec!["eligible".into()],
            tags: vec![],
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing entry ID")?,
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        original: "#eligible".into(),
    };
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let session = Project::new(temp.path());
    let verify_removal = |reason: &str| -> Result<(), Box<dyn Error>> {
        save_edit(&session, &target, "", &|| true)?;
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(
            report
                .warnings
                .iter()
                .any(|m| m.contains("reviewer.md#Referrer") && m.contains(reason)),
            "{:?}",
            report.warnings
        );
        fs::write(dir.join(TAG_PATH), &original)?;
        Ok(())
    };
    let path = dir.join("config.yaml");
    fs::write(&path, config)?;
    verify_removal("review.score")?;
    fs::write(
        &path,
        format!(
            r#"{config}    invariants:
      - {{name: valid, formula: 'node.properties.score == "@[notes.md#list.1/item.2]"', message: Expected eligible target}}
"#
        ),
    )?;
    verify_removal("valid")?;
    fs::write(path, format!("{config}views: {{markdown-task: {{}}}}\n"))?;
    layout::write_atomic(&dir, VIEW_PATH, VIEW.as_bytes())?;
    for _ in 0..2 {
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    }
    verify_removal("review.score")?;
    assert_eq!(fs::read_to_string(dir.join(VIEW_PATH))?, VIEW);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_against_saved_and_calculated_values()
-> Result<(), Box<dyn Error>> {
    let max = ValueType::Integer
        .setting_fields()
        .iter()
        .find(|s| s.name == "max")
        .ok_or("missing maximum")?;
    let bound = DeclarationField::type_setting(ValueType::Integer, *max);
    let target_tag =
        DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG);
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let session = Project::new(temp.path());
    fs::write(temp.path().join("notes.md"), "# Note\n")?;
    for (property, field, invalid, valid) in [
        (
            "{type: {integer: {max: 5}}, formula: 'size(node.name)'}",
            bound,
            "3",
            "4",
        ),
        (
            r#"{type: reference, formula: '"@[notes.md#" + node.name + "]"'}"#,
            target_tag,
            "markdown.checkbox",
            "markdown.heading",
        ),
    ] {
        let config = format!(
            "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    properties:\n      score: {property}\n    requires: [review.score]\ntag-extensions:\n  markdown.heading: {{tags: [review]}}\n"
        );
        fs::write(&path, &config)?;
        let target = declaration_target(&path, "review.score", field)?;
        save_edit(&session, &target, invalid, &|| true)?;
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(
            report
                .warnings
                .iter()
                .any(|e| e.contains("notes.md#Note: review.score"))
        );
        let target = declaration_target(&path, "review.score", field)?;
        save_edit(&session, &target, valid, &|| true)?;
        assert_eq!(
            declaration_target(&path, "review.score", field)?.original,
            valid
        );
    }

    fs::write(temp.path().join("notes.md"), NOTES)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let fields = &mut view.entries[0].fields;
    fields.clear();
    fields.insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    fields.insert("review.score".into(), FieldValue::Integer(4));
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    for rules in [
        "",
        "    invariants: [{name: valid, formula: 'true', message: Valid}]\n",
    ] {
        let config = format!(
            "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    properties:\n      score: {{type: {{integer: {{max: 5}}}}}}\n{rules}"
        );
        fs::write(&path, &config)?;
        let target = declaration_target(&path, "review.score", bound)?;
        let error = save_edit(&session, &target, "3", &|| true).expect_err("invalid saved value");
        assert!(error.to_string().contains("review.score"), "{error}");
        assert_eq!(fs::read_to_string(&path)?, config);
        assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
        save_edit(&session, &target, "4", &|| true)?;
        assert_eq!(
            declaration_target(&path, "review.score", bound)?.original,
            "4"
        );
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_dependent_calculations_without_invariants()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      divisor: integer
      result: {type: integer, formula: '10 / node.properties.divisor'}
    requires: [review.divisor, review.result]
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    entry
        .fields
        .insert("review.divisor".into(), FieldValue::Integer(2));
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::Integer,
            original: FieldValue::Integer(2),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing entry ID")?,
        field: "review.divisor".into(),
        row_name: "review.divisor".into(),
        original: "2".into(),
    };
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let session = Project::new(temp.path());
    save_edit(&session, &target, "0", &|| true)?;
    let warnings = || {
        sync::run_at(&session, Run::Once)
            .map(|r| r.warnings)
            .map_err(|e| e.to_string())
    };
    assert!(warnings()?.iter().any(|e| e.contains("review.result")));
    let mut repair = target.clone();
    repair.original = "0".into();
    repair.kind = EditKind::Tag {
        declaration: ValueType::Integer,
        original: FieldValue::Integer(0),
    };
    save_edit(&session, &repair, "3", &|| true)?;
    assert!(!warnings()?.iter().any(|e| e.contains("review.result")));
    assert!(fs::read_to_string(dir.join(TAG_PATH))?.contains("review.divisor: 3"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_calculations_that_inherit_a_tag_field()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      divisor: integer
      result: {type: integer, formula: '10 / node.properties.divisor'}
    fields: {review.divisor: 2}
    requires: [review.divisor, review.result]
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    let path = dir.join("config.yaml");
    fs::write(&path, config)?;
    fs::write(temp.path().join("other.md"), "# Inheritor\n")?;
    let defs = Config::browse_settings(config)?.tag_definitions;
    let key = "review.divisor";
    let target = EditTarget {
        kind: EditKind::TagField {
            owner: "review".into(),
            declaration: ValueType::Integer,
            local: defs.local_tag_field_value("review", key).cloned(),
        },
        file: "Tags".into(),
        node: "Tags#project/review".into(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: key.into(),
        row_name: key.into(),
        original: "2".into(),
    };
    let project = Project::new(temp.path());
    save_edit(&project, &target, "0", &|| true)?;
    let report = sync::run_at(&project, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("other.md#Inheritor: review.result"))
    );
    fs::write(&path, config)?;
    assert!(!dir.join(TAG_PATH).exists());
    CANDIDATE_SESSIONS.set(0);
    FILE_EVALUATIONS.set(0);
    save_edit(&project, &target, "5", &|| true)?;
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert_eq!(FILE_EVALUATIONS.get(), 0);
    assert!(fs::read_to_string(&path)?.contains("review.divisor: 5"));
    let plain = config
        .replace(
            "      result: {type: integer, formula: '10 / node.properties.divisor'}\n",
            "",
        )
        .replace(", review.result", "");
    fs::write(&path, plain)?;
    CANDIDATE_SESSIONS.set(0);
    FILE_EVALUATIONS.set(0);
    save_edit(&project, &target, "4", &|| true)?;
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert_eq!(FILE_EVALUATIONS.get(), 0);
    assert!(fs::read_to_string(&path)?.contains("review.divisor: 4"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_protects_a_child_when_its_parent_loses_a_tag()
-> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    install_rust(&dir)?;
    fs::write(temp.path().join("lib.rs"), "fn observe() {}\n")?;
    let config = r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {properties: {priority: integer}, requires: [review.priority]}
  planned:
    children: [body]
    child-defaults: {body: {review.priority: 5}}
tag-extensions:
  rust.body: {tags: [review]}
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let session = Project::new(temp.path());
    sync::run_at(&session, Run::Browse { verify: None })
        .map_err(|e| io::Error::other(e.to_string()))?;
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("lib.rs")),
    )?)?;
    let parent = structure
        .outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "rust.fn")
        .ok_or("missing fn")?;
    let path = "views/lib.rs/@tags.yaml";
    let view = format!(
        "schema: 1\nentries:\n- id: 4k2m9qx7tb\n  anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [planned]}}\n",
        parent.path, parent.fingerprint
    );
    layout::write_atomic(&dir, path, view.as_bytes())?;
    let target = EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: parent.type_tag.clone(),
            fingerprint: parent.fingerprint.clone(),
            original: vec!["planned".into()],
            tags: vec![],
        },
        file: "lib.rs".into(),
        node: parent.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: "4k2m9qx7tb".into(),
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        original: "#planned".into(),
    };
    save_edit(&session, &target, "", &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("observe/body: review.priority"))
    );
    fs::write(dir.join(path), &view)?;
    let fallback = config.replace("requires:", "fields: {review.priority: 0}, requires:");
    let calculated = fallback
        .replace(
            "priority: integer",
            "priority: integer, score: {type: integer, formula: '10 / node.properties.priority'}",
        )
        .replace(
            "requires: [review.priority]",
            "requires: [review.priority, review.score]",
        );
    fs::write(dir.join("config.yaml"), &calculated)?;
    save_edit(&session, &target, "", &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("observe/body: review.score"))
    );
    fs::write(dir.join(path), &view)?;

    // An unrelated calculation that was already broken must not block a valid zero.
    fs::write(
        dir.join("config.yaml"),
        calculated.replace("10 / node.properties.priority", "10 / 0"),
    )?;
    save_edit(&session, &target, "", &|| true)?;
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_validates_the_result_of_empty_string_input()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue:
    properties:
      note: {type: string, formula: "this.value == '' ? 'default' : this.value"}
    requires: [issue.note]
"#;
    let path = dir.join("config.yaml");
    fs::write(&path, config)?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["issue".into()]));
    entry
        .fields
        .insert("issue.note".into(), FieldValue::Text("old".into()));
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::String,
            original: FieldValue::Text("old".into()),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing id")?,
        field: "issue.note".into(),
        row_name: "issue.note".into(),
        original: "old".into(),
    };
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let session = Project::new(temp.path());
    fs::write(&path, config.replace("'default'", "''"))?;
    save_edit(&session, &target, "", &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(report.warnings.iter().any(|m| m.contains("issue.note")));
    fs::write(&path, config)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| io::Error::other(e.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        !report.warnings.iter().any(|e| e.contains("issue.note")),
        "{:?}",
        report.warnings
    );
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields["issue.note"],
        FieldValue::Text(String::new())
    );
    Ok(())
}

#[test]
fn first_stored_edit_checks_the_normalized_date_before_writing() -> Result<(), Box<dyn Error>> {
    let project = project()?;
    let root = project.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = dir.join("config.yaml");
    fs::write(
        &config,
        fs::read_to_string(&config)?
            + r#"tag-extensions:
  markdown.task:
    invariants:
      - name: date-range
        formula: '!has(entity.properties.deadline) || entity.properties.deadline.date >= "2028-03-01"'
        message: Deadline precedes start
"#,
    )?;
    let target = deadline_target(root)?;
    let session = Project::new(root);
    save_edit(&session, &target, "2028-02-29", &|| true)?;
    let saved = fs::read_to_string(dir.join(VIEW_PATH))?;
    assert!(saved.contains("2028-02-29"));
    let warnings = || -> Result<Vec<String>, Box<dyn Error>> {
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        Ok(report
            .warnings
            .into_iter()
            .filter(|w| w.contains("Deadline precedes start"))
            .collect())
    };
    assert_eq!(warnings()?.len(), 1);
    let mut invalid = ViewFile::from_yaml(&saved)?;
    let repair = EditTarget {
        kind: EditKind::Stored,
        entry: invalid.entries[0].id.clone().ok_or("missing id")?,
        original: "2028-02-29".into(),
        ..target
    };
    invalid.entries.extend(ViewFile::from_yaml(VIEW)?.entries);
    fs::write(dir.join(VIEW_PATH), yaml::to_string(&invalid)?)?;
    assert_eq!(warnings()?.len(), 2);
    assert_eq!(warnings()?.len(), 2);
    save_edit(&session, &repair, "2028-03-02", &|| true)?;
    let remaining = warnings()?;
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].contains("item.2"));
    assert!(fs::read_to_string(dir.join(VIEW_PATH))?.contains("2026-12-01"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_against_inheritors_without_entries()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let root = temp.path();
    let dir = root.join(layout::ARDENT_DIR);
    let path = dir.join("config.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  task:
    properties: {frequency: integer}
    fields: {task.frequency: 3}
  recurring: {base: task}
tag-extensions:
  markdown.file: {tags: [recurring]}
"#;
    fs::write(&path, config)?;
    fs::write(root.join("notes.md"), "# First\n")?;
    fs::write(root.join("other.md"), "# Second\n# Third\n")?;
    let session = Project::new(root);
    let rule = r#"{"name":"progress","formula":"children.size() < entity.properties.frequency","message":"Check frequency"}"#;
    let target = declaration_target(&path, "task", DeclarationField::TagRules)?;
    let bad = serde_json::to_string(&[rule.replace("< entity.properties.frequency", "< 2")])?;
    save_edit(&session, &target, &bad, &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("other.md") && m.contains("Check frequency"))
    );
    let target = declaration_target(&path, "task", DeclarationField::TagRules)?;
    let precondition = r#"{"action":"add-property","name":"locked","description":"Inherited lock","formula":"false","message":"Read only"}"#;
    let limit = r#"{"action":"set-property","name":"limit","formula":"arguments.value <= entity.properties.frequency","message":"Cannot increase frequency"}"#;
    let draft = serde_json::to_string(&[rule, precondition, limit])?;
    save_edit(&session, &target, &draft, &|| true)?;
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("Read only"));
    let defs = Config::browse_settings(&saved)?.tag_definitions;
    let key = "task.frequency";
    let target = EditTarget {
        kind: EditKind::TagField {
            owner: "task".into(),
            declaration: defs
                .tag_field_kind("task", key)
                .ok_or("editable frequency")?,
            local: defs.local_tag_field_value("task", key).cloned(),
        },
        file: "Tags".into(),
        node: "Tags#project/task".into(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: key.into(),
        row_name: key.into(),
        original: "3".into(),
    };
    let error = save_edit(&session, &target, "4", &|| true)
        .expect_err("tag precondition")
        .to_string();
    assert!(
        error.contains("#task.@set-property.limit") && error.contains("Cannot increase frequency"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&path)?, saved);
    save_edit(&session, &target, "2", &|| true)?;
    let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|m| m.contains("other.md") && m.contains("Check frequency"))
    );
    assert!(!dir.join(TAG_PATH).exists());
    assert!(!dir.join("views/other.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_a_tag_assignment() -> Result<(), Box<dyn Error>>
{
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  special: {}
  ordinary: {}
tag-extensions:
  markdown.checkbox:
    preconditions:
      set-property:
        - name: allowed
          formula: arguments.property != property(system.root.tags) || !(tag("special") in arguments.value)
          message: Special is forbidden
"#,
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    let id = entry.id.as_ref().ok_or("missing entry")?;
    let target = |tag: &str| EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: "markdown.checkbox".into(),
            fingerprint: entry.anchor.link.fingerprint.clone(),
            original: vec![],
            tags: vec![tag.into()],
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        original: String::new(),
    };
    let special = target("special");
    let ordinary = target("ordinary");
    let original = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, original.as_bytes())?;
    let session = Project::new(temp.path());
    let error = save_edit(&session, &special, "", &|| true).expect_err("forbidden tag");
    assert!(
        error.to_string().contains("Special is forbidden"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, original);
    save_edit(&session, &ordinary, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(saved.entries[0].assigned_tags(), ["ordinary"]);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_when_a_tag_changes_a_local_input() -> Result<(), Box<dyn Error>>
{
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {properties: {score: string}}\n",
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    owner.properties.insert(
        "total".into(),
        serde_json::from_str(r#"{"type":"integer","formula":"has(node.properties.score) ? node.properties.score + 1 : 0"}"#)?,
    );
    let target = EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: "markdown.checkbox".into(),
            fingerprint: owner.anchor.link.fingerprint.clone(),
            original: vec![],
            tags: vec!["review".into()],
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: owner.id.clone().ok_or("entry")?,
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        original: String::new(),
    };
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let session = Project::new(temp.path());
    save_edit(&session, &target, "", &|| true)?;
    let current = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(current.entries[0].assigned_tags(), ["review"]);

    // Also check the reverse order, where the tag is already assigned.
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {}\n";
    fs::write(dir.join("config.yaml"), config)?;
    view.entries[0]
        .fields
        .insert("tags".into(), FieldValue::Texts(vec!["review".into()]));
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let add = EditTarget {
        kind: EditKind::AddProperty {
            owner: PropertyOwner::Tag("review".into()),
            member: MemberDefinition::Type(ValueType::String),
        },
        field: "score".into(),
        ..target
    };
    save_edit(&Project::new(temp.path()), &add, "", &|| true)?;
    assert_eq!(fs::read_to_string(dir.join(TAG_PATH))?, text);
    assert!(fs::read_to_string(dir.join("config.yaml"))?.contains("score"));
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_and_reports_the_assigned_tags_invariant()
-> Result<(), Box<dyn Error>> {
    let dir = project()?;
    let root = dir.path();
    let metadata = root.join(layout::ARDENT_DIR);
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    invariants:
      - {name: heading, formula: 'node.kind == "heading"', message: Select a heading}
"#;
    fs::write(metadata.join("config.yaml"), config)?;
    let target = deadline_target(root)?;
    let EditKind::UnsetStored { fingerprint, .. } = target.kind else {
        return Err("missing fingerprint".into());
    };
    let assign = EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: "markdown.checkbox".into(),
            fingerprint,
            original: vec![],
            tags: vec!["review".into()],
        },
        plugin: TAG_VIEW.into(),
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        ..target
    };
    let session = Project::new(root);
    save_edit(&session, &assign, "", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(metadata.join(TAG_PATH))?)?;
    assert_eq!(saved.entries[0].assigned_tags(), ["review"]);
    let report = sync::run_at(&session, Run::Once).map_err(|why| why.to_string())?;
    assert!(
        report
            .warnings
            .iter()
            .any(|message| message.contains(&assign.node) && message.contains("Select a heading")),
        "{:?}",
        report.warnings
    );
    assert_eq!(fs::read_to_string(metadata.join("config.yaml"))?, config);
    assert_eq!(fs::read_to_string(root.join("notes.md"))?, NOTES);
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_renaming_a_rule_input() -> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let root = temp.path();
    let session = Project::new(root);
    let file = root.join(layout::ARDENT_DIR).join("config.yaml");
    let target = EditTarget {
        kind: EditKind::RenameProperty {
            member: MemberDefinition::Type(ValueType::Boolean),
        },
        file: String::new(),
        node: String::new(),
        plugin: String::new(),
        entry: "tag-definitions".into(),
        field: "review.locked".into(),
        row_name: "review.locked".into(),
        original: "locked".into(),
    };
    for (owner, action, formula) in [
        (
            "review",
            "delete-node",
            "!has(entity.properties.locked) || !entity.properties.locked",
        ),
        (
            "policy",
            "delete-node",
            "children.all(c, !has(c.properties.locked))",
        ),
        (
            "review",
            "delete-node",
            r#"children.all(c, !c.properties["review.locked"])"#,
        ),
        (
            "review",
            "set-property",
            r#"arguments.property != property(review.locked)"#,
        ),
    ] {
        let config = format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties: {{locked: boolean}}
    fields: {{review.locked: true}}
  policy: {{}}
tag-extensions:
  {owner}:
    preconditions:
      {action}:
        - {{name: protect, formula: '{formula}', message: Locked}}
"#
        );
        fs::write(&file, &config)?;
        let outcome = save_edit(&session, &target, "protected", &|| true);
        let saved = fs::read_to_string(&file)?;
        outcome?;
        assert!(saved.contains(formula), "{saved}");
        assert!(saved.contains("review.protected"), "{saved}");
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_with_a_typed_local_argument() -> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.checkbox:
    preconditions:
      set-property:
        - name: minimum
          formula: arguments.property != property(self.priority) || arguments.value >= 2
          message: Minimum priority is two
"#,
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let entry = &mut view.entries[0];
    entry.fields.clear();
    entry.properties.insert(
        "priority".into(),
        MemberDefinition::Type(ValueType::Integer),
    );
    entry
        .fields
        .insert("self.priority".into(), FieldValue::Integer(3));
    let target = EditTarget {
        kind: EditKind::Tag {
            declaration: ValueType::Integer,
            original: FieldValue::Integer(3),
        },
        file: "notes.md".into(),
        node: entry.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: entry.id.clone().ok_or("missing id")?,
        field: "self.priority".into(),
        row_name: "self.priority".into(),
        original: "3".into(),
    };
    layout::write_atomic(&dir, TAG_PATH, yaml::to_string(&view)?.as_bytes())?;
    let session = Project::new(temp.path());
    sync::run_at(&session, Run::Once).map_err(|e| io::Error::other(e.to_string()))?;
    let before = fs::read(dir.join(TAG_PATH))?;
    let error = save_edit(&session, &target, "1", &|| true)
        .expect_err("below minimum")
        .to_string();
    assert!(
        error.contains("Minimum priority") && error.contains("false"),
        "{error}"
    );
    assert_eq!(fs::read(dir.join(TAG_PATH))?, before);
    save_edit(&session, &target, "2", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].fields["self.priority"],
        FieldValue::Integer(2)
    );
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_while_another_optional_error_remains()
-> Result<(), Box<dyn Error>> {
    for broken in ["node.name", "1 + (3 + )"] {
        let temp = project()?;
        let dir = temp.path().join(layout::ARDENT_DIR);
        let path = dir.join("config.yaml");
        let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  issue:\n    properties:\n      count: {type: integer, formula: 'BROKEN'}\n      other: {type: integer, formula: 'node.label'}\n      good: {type: integer, formula: '7'}\n";
        let config = config.replace("BROKEN", broken);
        fs::write(&path, &config)?;
        let session = Project::new(temp.path());
        let field = DeclarationField::PropertyFormula;
        let target = declaration_target(&path, "issue.count", field)?;
        let mut target = target;
        for formula in ["1 + )", "node.label", "node.name.size()"] {
            save_edit(&session, &target, formula, &|| true)?;
            target = declaration_target(&path, "issue.count", field)?;
            assert_eq!(target.original, formula);
        }
        let saved = fs::read_to_string(&path)?;
        let definitions = Config::from_yaml(&saved)?.tag_definitions;
        assert_eq!(
            declaration_target(&path, "issue.count", field)?.original,
            "node.name.size()"
        );
        let error =
            inherited::validate_requirements(&definitions, &definitions).expect_err("one error");
        assert!(
            error.contains("issue.other") && !error.contains("issue.count"),
            "{error}"
        );
        let target = declaration_target(&path, "issue.other", field)?;
        save_edit(&session, &target, "7", &|| true)?;
        let definitions = Config::from_yaml(&fs::read_to_string(&path)?)?.tag_definitions;
        inherited::validate_requirements(&definitions, &definitions)?;
    }
    Ok(())
}

#[test]
fn editing_rechecks_the_selected_row_before_saving_an_optional_local_formula()
-> Result<(), Box<dyn Error>> {
    let temp = project()?;
    let dir = temp.path().join(layout::ARDENT_DIR);
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.checkbox:
    preconditions:
      set-property:
        - name: edit
          message: Allow the formula edit
          formula: "true"
"#,
    )?;
    let mut view = ViewFile::from_yaml(TAGS)?;
    let owner = &mut view.entries[0];
    owner.fields.clear();
    let member: MemberDefinition = serde_json::from_str(r#"{"type":"integer","formula":"7"}"#)?;
    owner.properties.insert("count".into(), member.clone());
    owner.properties.insert(
        "broken".into(),
        serde_json::from_str(r#"{"type":"integer","formula":"node.label"}"#)?,
    );
    let id = owner.id.as_ref().ok_or("entry")?;
    let target = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: DeclarationField::PropertyFormula,
            member,
        },
        file: "notes.md".into(),
        node: owner.anchor.link.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: id.clone(),
        row_name: format!("self:{id}.count"),
        field: "count".into(),
        original: "7".into(),
    };
    let text = yaml::to_string(&view)?;
    layout::write_atomic(&dir, TAG_PATH, text.as_bytes())?;
    let session = Project::new(temp.path());
    save_edit(&session, &target, "node.name", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    let member = saved.entries[0].properties["count"].clone();
    assert_eq!(
        member.property_definition().formula.expression(),
        Some("node.name")
    );
    let target = EditTarget {
        kind: EditKind::LocalDeclaration {
            field: DeclarationField::PropertyFormula,
            member,
        },
        original: "node.name".into(),
        ..target
    };
    save_edit(&session, &target, "node.name.size()", &|| true)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAG_PATH))?)?;
    assert_eq!(
        saved.entries[0].properties["count"]
            .property_definition()
            .formula
            .expression(),
        Some("node.name.size()")
    );
    assert_eq!(
        saved.entries[0].properties["broken"],
        view.entries[0].properties["broken"]
    );
    Ok(())
}
