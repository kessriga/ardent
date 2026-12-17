use std::error::Error;
use std::fs;

use ardent_core::layout;
use ardent_core::outline;
use ardent_core::structure::Structure;
use ardent_core::view::ViewFile;
use ardent_core::yaml;

use super::*;
use crate::sync::Run;

const SOURCE: &str = "# Read this\n";
const CONFIG: &str = "schema: 1\nformats: {markdown: {}, rust: {}}\n";

#[test]
fn deleting_a_tag_retires_inherited_values_on_project_children() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    fs::write(
        dir.join(config::FILE_NAME),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  base: {properties: {rank: integer}}
  issue: {tags: [base]}
  parent: {children: [review]}
tag-extensions:
  markdown.file: {tags: [parent, base]}
"#,
    )?;
    fs::write(temp.path().join("empty.md"), "")?;
    let path = view_path("notes.md", TAG_VIEW);
    let fingerprint = outline::fingerprint(&[], 0..0, &[]);
    let view = format!(
        r#"schema: 1
entries:
  - anchor: {{path: 'notes.md#review', fingerprint: '{fingerprint}', status: confirmed}}
    fields: {{tags: [issue], base.rank: 3}}
"#
    );
    layout::write_atomic(&dir, &path, view.as_bytes())?;

    let (_, revision) = project.tag_uses("issue")?;
    project.change_tag("issue", None, &revision)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(dir.join(path))?)?;
    assert!(!saved.entries[0].fields.contains_key("base.rank"));
    Ok(())
}

#[test]
fn the_property_picker_discovers_unused_formats_and_properties_on_other_nodes()
-> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    fs::write(
        dir.join(config::FILE_NAME),
        format!(
            "{CONFIG}tag-definitions: {{progress: {{properties: {{points: integer}}, computed: {{progress.points: !formula '2'}}}}}}\n"
        ),
    )?;
    let entries = dir.join(view_path("other.md", TAG_VIEW));
    fs::create_dir_all(entries.parent().ok_or("missing view directory")?)?;
    fs::write(
        &entries,
        "schema: 1\nentries:\n  - anchor: {path: 'other.md#Item', fingerprint: '0000000000000000', status: confirmed}\n    properties: {estimate: {type: integer, required: true}}\n    fields: {}\n",
    )?;
    let choices = project.property_catalog(&|| true)?;
    for key in [
        "⁘system.root.description",
        "⁘rust.fn.return-type",
        "⁘markdown.checkbox.checked",
        "⁘progress.points",
    ] {
        assert!(choices.contains_key(key), "{key}");
    }
    let estimate = &choices["⁘other.md#Item.estimate"];
    assert_eq!(estimate.name, "estimate");
    assert!(
        !estimate
            .member
            .as_ref()
            .expect("copy of a local integer")
            .property_definition()
            .required
    );
    Ok(())
}

#[test]
fn create_tag_with_a_required_reference_to_an_unsynced_source() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    let config = dir.join(config::FILE_NAME);
    let text = format!(
        "{CONFIG}tag-definitions:\n  linked:\n    properties:\n      source: {{type: reference, required: true, target-tag: rust.file}}\n"
    );
    fs::write(&config, &text)?;
    fs::write(temp.path().join("fresh.rs"), "fn ready() {}\n")?;
    assert!(!dir.join(layout::structure_path("fresh.rs")).exists());
    let current = project.catalog(&|| true)?;
    let mut draft = TagDraft::new("related".into());
    draft.type_tag = "linked".into();
    let (review, missing) = project.preview_tag(&draft, &|| true)?;
    assert_eq!(review, current.revision);
    assert_eq!(missing.len(), 1);
    assert_eq!(
        missing[0].allowed_values,
        Some(vec![FieldValue::Text("@[fresh.rs]".into())])
    );
    draft
        .fields
        .insert("linked.source".into(), "@[notes.md]".into());
    assert!(project.preview_tag(&draft, &|| true).is_err());
    assert!(
        project
            .create_tag(&draft, &current.revision, None, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&config)?, text);
    draft
        .fields
        .insert("linked.source".into(), "@[fresh.rs]".into());
    assert!(project.preview_tag(&draft, &|| true)?.1.is_empty());
    assert!(!dir.join(layout::structure_path("fresh.rs")).exists());
    assert_eq!(fs::read_to_string(&config)?, text);
    project.create_tag(&draft, &current.revision, None, &|| true)?;
    let saved = settings::project(&dir, &fs::read_to_string(&config)?, settings::Read::Browse)?;
    assert_eq!(saved.refs.len(), 1);
    assert_eq!(saved.refs[0].path, "fresh.rs");
    assert_eq!(
        saved
            .tag_definitions
            .local_tag_field("related", "linked.source")
            .as_deref(),
        Some("@[fresh.rs]")
    );
    Ok(())
}

fn project() -> Result<(tempfile::TempDir, Project, EditTarget), Box<dyn Error>> {
    project_at(
        SOURCE,
        CONFIG,
        "notes.md",
        &[("markdown", "format.wasm"), ("rust", "format.wasm")],
    )
}

fn project_at(
    source: &str,
    config: &str,
    path: &str,
    plugins: &[(&str, &str)],
) -> Result<(tempfile::TempDir, Project, EditTarget), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    fs::create_dir(&dir)?;
    fs::write(root.join("notes.md"), source)?;
    fs::write(dir.join(config::FILE_NAME), config)?;
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for &(package, wasm) in plugins {
        let installed = dir.join("plugins").join(package);
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", wasm] {
            fs::copy(release.join(package).join(file), installed.join(file))?;
        }
    }
    let project = Project::new(root);
    let report = sync::run_at(&project, Run::Browse { verify: None })
        .map_err(|e| io::Error::other(e.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let structure = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("notes.md")),
    )?)?;
    let node = structure
        .outline
        .nodes
        .iter()
        .find(|node| node.path == path)
        .ok_or("missing assignment target")?;
    let target = EditTarget {
        kind: EditKind::AssignedTags {
            type_tag: node.type_tag.clone(),
            fingerprint: node.fingerprint.clone(),
            original: Vec::new(),
            tags: Vec::new(),
        },
        file: "notes.md".into(),
        node: node.path.clone(),
        plugin: TAG_VIEW.into(),
        entry: String::new(),
        field: "system.root.tags".into(),
        row_name: "system.root.tags".into(),
        original: String::new(),
    };
    Ok((temp, project, target))
}

#[test]
fn deletion_recovers_interrupted_creation_before_counting_and_committing()
-> Result<(), Box<dyn Error>> {
    use crate::sync::views::{ActionTags, creation_store};

    let (temp, project, _) = project()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    fs::write(
        dir.join(config::FILE_NAME),
        format!("{CONFIG}tag-definitions: {{issue: {{properties: {{rank: integer}}}}}}\n"),
    )?;
    let (uses, stale) = project.tag_uses("issue")?;
    assert_eq!(uses, 0);

    let file = "notes.md";
    let structure =
        Structure::from_yaml(&fs::read_to_string(dir.join(layout::structure_path(file)))?)?;
    let heading = &structure.outline.nodes[1];
    let tags = ActionTags::load(&dir, file, Default::default())?;
    let stored = creation_store::prepare(
        &tags,
        &structure.outline,
        vec![(
            heading.path.clone(),
            "issue.rank".into(),
            FieldValue::Integer(3),
        )],
        None,
        &BTreeMap::new(),
        &project.catalog(&|| true)?.definitions,
    )?;
    fs::write(root.join(file), "")?;
    stored.stage(root, file, b"", SOURCE.as_bytes(), None)?;
    fs::write(root.join(file), SOURCE)?;
    let journal = dir.join(".pending-create.yaml");
    let receipt = fs::read(&journal)?;

    let (uses, revision) = project.tag_uses("issue")?;
    assert_eq!(uses, 1);
    assert!(!journal.exists());
    assert!(project.change_tag("issue", None, &stale).is_err());

    // A crash after the view was written can leave its receipt behind.
    fs::write(&journal, receipt)?;
    project.change_tag("issue", None, &revision)?;
    assert!(!journal.exists());
    let report = sync::run_at(&project, Run::Once).map_err(|e| io::Error::other(e.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let view = ViewFile::from_yaml(&fs::read_to_string(dir.join(view_path(file, TAG_VIEW)))?)?;
    assert!(
        view.entries
            .iter()
            .all(|entry| !entry.fields.contains_key("issue.rank"))
    );
    Ok(())
}

#[test]
fn busy_reader_tag_edits_return_without_writing_and_can_be_retried() -> Result<(), Box<dyn Error>> {
    let (temp, mut project, target) = project()?;
    project.tag_edit_lock = TagEditLock::Try;
    let dir = temp.path().join(ARDENT_DIR);
    let config = dir.join(config::FILE_NAME);
    let original = fs::read_to_string(&config)?;
    let catalog = project.catalog(&|| true)?;
    let draft = TagDraft::new("review".into());

    let lock = sync::lock(&dir).map_err(|error| io::Error::other(error.to_string()))?;
    let (release, released) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let _ = released.recv_timeout(std::time::Duration::from_secs(3));
        drop(lock);
    });

    for attempt in [
        project.tag_choices().map(|_| ()),
        project.preview_tag(&draft, &|| true).map(|_| ()),
        project.tag_uses("review").map(|_| ()),
        project.change_tag("review", None, &catalog.revision),
        project.assign_tag("rust.fn", &target),
        project.create_tag(&draft, &catalog.revision, Some(&target), &|| true),
    ] {
        let error = attempt.expect_err("the reader must regain control while the project is busy");
        assert_eq!(error.kind(), io::ErrorKind::WouldBlock);
        assert!(error.to_string().contains("Retry"));
    }
    assert_eq!(fs::read_to_string(&config)?, original);
    let view = dir.join(view_path(&target.file, TAG_VIEW));
    assert!(!view.exists());
    release.send(())?;
    holder.join().expect("lock holder");

    project.create_tag(&draft, &catalog.revision, Some(&target), &|| true)?;
    assert!(project.tag_choices()?.contains_tag("review"));
    let saved = ViewFile::from_yaml(&fs::read_to_string(view)?)?;
    assert_eq!(
        saved.entries[0].fields["tags"],
        FieldValue::Texts(vec!["review".into()])
    );
    Ok(())
}

#[test]
fn create_and_assign_a_tag_typed_by_an_unused_plugin() -> Result<(), Box<dyn Error>> {
    let (temp, mut project, target) = project()?;
    let (saved, after_save) = std::sync::mpsc::channel();
    project.saved_tag_definitions = Some(saved);
    fs::write(temp.path().join("unscanned.md"), "# Newly created\n")?;
    let catalog = project.catalog(&|| true)?;
    let mut draft = TagDraft::new("payload".into());
    draft.type_tag = "rust.field".into();
    draft
        .fields
        .insert("rust.field.declared-type".into(), "usize".into());
    project.create_tag(&draft, &catalog.revision, Some(&target), &|| true)?;
    let immediate = after_save.try_recv()?;
    assert!(immediate.contains_tag("payload") && immediate.contains_tag("rust.field"));

    let dir = temp.path().join(ARDENT_DIR);
    let reopened = Project::new(temp.path());
    let saved = reopened.catalog(&|| true)?.definitions;
    assert_eq!(
        saved
            .inspect_tag("payload")
            .and_then(|tag| tag.type_tag)
            .as_deref(),
        Some("rust.field")
    );
    assert_eq!(
        saved
            .local_tag_field("payload", "rust.field.declared-type")
            .as_deref(),
        Some("usize")
    );
    let view = ViewFile::from_yaml(&fs::read_to_string(
        dir.join(view_path("notes.md", TAG_VIEW)),
    )?)?;
    assert_eq!(view.entries.len(), 1);
    assert_eq!(
        view.entries[0].fields["tags"],
        FieldValue::Texts(vec!["payload".into()])
    );
    assert_eq!(view.entries[0].anchor.link.path, target.node);
    let path = dir.join(view_path("notes.md", TAG_VIEW));
    let commented = format!("# existing assignment\n{}", fs::read_to_string(&path)?);
    fs::write(&path, &commented)?;
    let mut existing = target;
    existing.entry = view.entries[0].id.clone().ok_or("missing assignment id")?;
    if let EditKind::AssignedTags { original, .. } = &mut existing.kind {
        original.push("payload".into());
    }
    reopened.assign_tag("payload", &existing)?;
    assert_eq!(fs::read_to_string(&path)?, commented);

    project.assign_tag("rust.fn", &existing)?;
    let immediate = after_save.try_recv()?;
    let assigned = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
    assert_eq!(
        immediate
            .assignment_for_type(Some("markdown.file"), &assigned.entries[0].fields)?
            .tags
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        ["payload", "rust.fn"]
    );
    assert_eq!(fs::read_to_string(temp.path().join("notes.md"))?, SOURCE);
    Ok(())
}

#[test]
fn invalid_drafts_stale_revisions_and_changed_targets_leave_both_files_untouched()
-> Result<(), Box<dyn Error>> {
    let (temp, project, mut target) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    let config = dir.join(config::FILE_NAME);
    let view = dir.join(view_path("notes.md", TAG_VIEW));
    let draft = TagDraft::new("review".into());
    let first = project.catalog(&|| true)?;

    let mut incomplete = draft.clone();
    incomplete.type_tag = "rust.field".into();
    assert!(
        project
            .create_tag(&incomplete, &first.revision, Some(&target), &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&config)?, CONFIG);
    assert!(!view.exists());

    let changed = format!("{CONFIG}# concurrent edit\n");
    fs::write(&config, &changed)?;
    assert!(
        project
            .create_tag(&draft, &first.revision, Some(&target), &|| true)
            .is_err()
    );
    let current = project.catalog(&|| true)?;
    target.node.push_str("#gone");
    assert!(
        project
            .create_tag(&draft, &current.revision, Some(&target), &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&config)?, changed);
    assert!(!view.exists());
    assert!(
        !Project::new(temp.path())
            .catalog(&|| true)?
            .definitions
            .contains_tag("review")
    );
    Ok(())
}

#[test]
fn create_tags_with_root_and_property_types_and_inherit_their_values() -> Result<(), Box<dyn Error>>
{
    let (temp, project, _) = project()?;
    let mut plain = TagDraft::new("plain".into());
    plain.type_tag = "system.root".into();
    let first = project.catalog(&|| true)?;
    assert!(plain.required_fields(&first.definitions)?.is_empty());
    project.create_tag(&plain, &first.revision, None, &|| true)?;

    let mut flag = TagDraft::new("flag".into());
    flag.type_tag = "system.property".into();
    let current = project.catalog(&|| true)?;
    let keys: Vec<_> = flag
        .required_fields(&current.definitions)?
        .into_iter()
        .map(|field| field.declaration)
        .collect();
    assert!(keys.iter().any(|key| key == "system.property.type"));
    assert!(!keys.iter().any(|key| key == "system.property.formula"));
    flag.fields = [
        ("system.property.type".into(), "Boolean".into()),
        ("system.property.inline".into(), "true".into()),
    ]
    .into();
    project.create_tag(&flag, &current.revision, None, &|| true)?;

    let mut derived = TagDraft::new("derived".into());
    derived.type_tag = "flag".into();
    let current = project.catalog(&|| true)?;
    assert!(derived.required_fields(&current.definitions)?.is_empty());
    project.create_tag(&derived, &current.revision, None, &|| true)?;
    let reopened = Project::new(temp.path()).catalog(&|| true)?.definitions;
    assert_eq!(
        reopened
            .inspect_tag("plain")
            .and_then(|tag| tag.type_tag)
            .as_deref(),
        Some("system.root")
    );
    assert_eq!(
        reopened
            .inspect_tag("derived")
            .and_then(|tag| tag.type_tag)
            .as_deref(),
        Some("flag")
    );
    assert_eq!(
        reopened
            .tag_property_value("derived", "system.property.inline")
            .as_deref(),
        Some("true")
    );
    assert!(
        reopened
            .local_tag_field("derived", "system.property.inline")
            .is_none()
    );
    Ok(())
}

#[test]
fn deletion_rechecks_live_types_and_preserves_a_format_provided_value_without_cache()
-> Result<(), Box<dyn Error>> {
    let (temp, project, target) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    let config = format!(
        "{CONFIG}tag-definitions:\n  base: {{properties: {{rank: integer}}}}\n  issue: {{tags: [base]}}\ntag-extensions:\n  markdown.file: {{tags: [base]}}\n"
    );
    fs::write(dir.join(config::FILE_NAME), config)?;
    let path = view_path(&target.file, TAG_VIEW);
    let view = "schema: 1\nentries:\n  - id: '0000000000'\n    anchor: {path: notes.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {tags: [issue], base.rank: 3}\n";
    layout::write_atomic(&dir, &path, view.as_bytes())?;
    fs::remove_file(dir.join(layout::structure_path(&target.file)))?;

    let (count, revision) = project.tag_uses("issue")?;
    assert_eq!(count, 1);
    fs::write(temp.path().join(&target.file), "A different paragraph\n")?;
    assert!(project.change_tag("issue", None, &revision).is_err());
    assert_eq!(fs::read_to_string(dir.join(&path))?, view);
    let (_, current) = project.tag_uses("issue")?;
    project.change_tag("issue", None, &current)?;
    let stored = ViewFile::from_yaml(&fs::read_to_string(dir.join(path))?)?;
    assert_eq!(
        stored.entries[0].fields["base.rank"],
        FieldValue::Integer(3)
    );
    Ok(())
}

#[test]
fn append_from_definition_inspector_preserves_optional_applications() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions: {issue: {tags: [first]}, first: {}, triage: {}, reviewer: {}}\ntag-extensions:\n  issue:\n    tags:\n      - {tag: triage, required: false} # optional\n";
    let resolved = config::Config::browse_settings(source)
        .map_err(io::Error::other)?
        .tag_definitions;
    let target = EditTarget {
        kind: EditKind::AppendDeclaredTag {
            owner: "issue".into(),
            original: vec!["first".into(), "triage".into()],
        },
        file: "Tags".into(),
        node: "Tags#project/issue".into(),
        plugin: String::new(),
        entry: "tag-extensions".into(),
        field: "system.root.tags".into(),
        row_name: "tags".into(),
        original: "#triage".into(),
    };
    let edited = definition_edit::edit(source, &target, "reviewer", &resolved)?;
    let saved = config::Config::browse_settings(&edited)
        .map_err(io::Error::other)?
        .tag_definitions;
    let metadata = saved.inspect_tag("issue").ok_or_else(stale)?;
    assert_eq!(metadata.tags, ["first", "triage", "reviewer"]);
    assert!(edited.contains("# optional"));
    assert!(!saved.tag_applications("issue")[0].required);
    assert!(definition_edit::edit(&edited, &target, "triage", &saved).is_err());
    assert!(definition_edit::edit(source, &target, "issue", &resolved).is_err());
    Ok(())
}

#[test]
fn deleting_an_unrelated_tag_leaves_a_missing_value_for_repair() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    let config = dir.join(config::FILE_NAME);
    fs::write(
        &config,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  unused: {}
  issue: {properties: {due: string}, requires: [issue.due]}
tag-extensions:
  markdown.heading: {tags: [issue]}
"#,
    )?;
    let (_, revision) = project.tag_uses("unused")?;
    project.change_tag("unused", None, &revision)?;
    let saved = fs::read_to_string(config)?;
    assert!(!saved.contains("unused"));
    assert!(saved.contains("issue.due"));
    assert!(!dir.join(view_path("notes.md", TAG_VIEW)).exists());
    Ok(())
}

#[test]
fn deleting_the_last_provider_preserves_the_tag_and_assignment() -> Result<(), Box<dyn Error>> {
    let (temp, project, target) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    let config = format!(
        "{CONFIG}tag-definitions:\n  task: {{properties: {{due: string}}}}\n  planned: {{base: task, fields: {{task.due: Friday}}}}\n  recurring: {{base: task, requires: [task.due]}}\n"
    );
    fs::write(dir.join(config::FILE_NAME), &config)?;
    project.assign_tag("planned", &target)?;
    let path = dir.join(view_path(&target.file, TAG_VIEW));
    let mut view = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
    view.entries[0].fields.insert(
        "tags".into(),
        FieldValue::Texts(vec!["planned".into(), "recurring".into()]),
    );
    let original = yaml::to_string(&view)?;
    fs::write(&path, &original)?;
    let (_, revision) = project.tag_uses("planned")?;
    let error = project
        .change_tag("planned", None, &revision)
        .expect_err("missing provider");
    assert!(error.to_string().contains("task.due"), "{error}");
    assert_eq!(fs::read_to_string(path)?, original);
    assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, config);
    Ok(())
}

#[test]
fn assigned_tag_can_compute_a_required_property_declared_by_its_base() -> Result<(), Box<dyn Error>>
{
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  issue: {properties: {rank: integer}}
  urgent:
    base: issue
    computed: {issue.rank: {formula: '7'}}
    requires: [issue.rank]
"#;
    let (temp, project, target) =
        project_at(SOURCE, config, "notes.md", &[("markdown", "format.wasm")])?;
    project.assign_tag("urgent", &target)?;
    let dir = temp.path().join(ARDENT_DIR);
    let tags = dir.join(view_path(&target.file, TAG_VIEW));
    let saved = ViewFile::from_yaml(&fs::read_to_string(tags)?)?;
    assert_eq!(
        saved.entries[0].fields["tags"],
        FieldValue::Texts(vec!["urgent".into()])
    );
    assert!(!saved.entries[0].fields.contains_key("issue.rank"));
    Ok(())
}

#[test]
fn assignment_checks_existing_deadlines_with_the_value_plugin() -> Result<(), Box<dyn Error>> {
    let source = include_str!("../../../../../../examples/notes.md");
    let stored =
        include_str!("../../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");
    let config = r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-definitions:
  scheduled: {tags: [markdown.task], requires: [markdown.task.deadline]}
"#;
    let (temp, project, target) = project_at(
        source,
        config,
        "notes.md#list.1/item.2",
        &[
            ("markdown", "format.wasm"),
            ("markdown-task", "view.wasm"),
            ("datetime", "value.wasm"),
        ],
    )?;
    let dir = temp.path().join(ARDENT_DIR);
    let view = view_path(&target.file, "markdown-task");
    let tags = dir.join(view_path(&target.file, TAG_VIEW));
    let invalid = stored.replace("2026-12-01", "next Friday");
    layout::write_atomic(&dir, &view, invalid.as_bytes())?;
    let error = project
        .assign_tag("scheduled", &target)
        .expect_err("invalid saved date");
    assert!(
        error.to_string().contains("markdown.task.deadline"),
        "{error}"
    );
    assert!(!tags.exists());
    assert_eq!(fs::read_to_string(dir.join(&view))?, invalid);

    layout::write_atomic(&dir, &view, stored.as_bytes())?;
    project.assign_tag("scheduled", &target)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(tags)?)?;
    assert_eq!(
        saved.entries[0].fields["tags"],
        FieldValue::Texts(vec!["scheduled".into()])
    );
    assert!(
        !saved.entries[0]
            .fields
            .contains_key("markdown.task.deadline")
    );
    assert_eq!(fs::read_to_string(dir.join(view))?, stored);
    Ok(())
}

#[test]
fn assigning_a_tag_requires_confirmation_before_publishing_the_default()
-> Result<(), Box<dyn Error>> {
    use ardent_core::properties::RequiredInput;
    let (temp, project, mut target) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    fs::write(
        dir.join(config::FILE_NAME),
        format!(
            "{CONFIG}tag-definitions:\n  issue: {{properties: {{rank: {{type: integer, default: 5}}}}, requires: [issue.rank]}}\n"
        ),
    )?;
    let path = dir.join(view_path("notes.md", TAG_VIEW));
    let input = project
        .assign_tag("issue", &target)
        .expect_err("missing answer")
        .downcast::<RequiredInput>()?;
    assert_eq!(input.field.suggestion.as_deref(), Some("5"));
    assert!(!path.exists());
    target.kind.prompt(input);
    if let EditKind::Initialize { answers, .. } = &mut target.kind {
        answers.insert("issue.rank".into(), "0".into());
    }
    project.assign_tag("issue", &target)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
    assert_eq!(
        saved.entries[0].fields["issue.rank"],
        FieldValue::Integer(0)
    );
    Ok(())
}

#[test]
fn a_tag_formula_can_supply_its_own_missing_input() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    fs::write(
        &path,
        format!(
            "{CONFIG}tag-definitions:\n  scale:\n    properties: {{factor: {{type: integer, formula: 'this.value == null ? 7 : this.value'}}, title: string}}\n    requires: [scale.factor, scale.title]\n"
        ),
    )?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    let (revision, pending) = project.preview_tag(&draft, &|| true)?;
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].declaration, "scale.title");
    draft.fields.insert("scale.title".into(), "Third".into());
    assert!(project.preview_tag(&draft, &|| true)?.1.is_empty());
    project.create_tag(&draft, &revision, None, &|| true)?;
    let catalog = project.catalog(&|| true)?;
    assert_eq!(
        catalog.results["third"]["scale.factor"],
        Ok(Some("7".into()))
    );
    assert!(
        catalog
            .definitions
            .local_tag_field_value("third", "scale.factor")
            .is_none()
    );
    Ok(())
}

#[test]
fn required_tag_result_is_checked_before_preview_and_save() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        "{CONFIG}tag-definitions:\n  scale:\n    properties: {{factor: {{type: integer, formula: '10 / this.value'}}}}\n    requires: [scale.factor]\n"
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    let (revision, outstanding) = project.preview_tag(&draft, &|| true)?;
    assert_eq!(outstanding.len(), 1);
    draft.fields.insert("scale.factor".into(), "0".into());
    assert!(project.preview_tag(&draft, &|| true).is_err());
    assert!(
        project
            .create_tag(&draft, &revision, None, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&path)?, config);
    draft.fields.insert("scale.factor".into(), "3".into());
    assert!(project.preview_tag(&draft, &|| true)?.1.is_empty());
    project.create_tag(&draft, &revision, None, &|| true)?;
    assert_eq!(
        project.catalog(&|| true)?.results["third"]["scale.factor"],
        Ok(Some("3".into()))
    );
    Ok(())
}
