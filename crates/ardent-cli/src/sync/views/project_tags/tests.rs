use std::error::Error;
use std::fs;

use ardent_core::layout;
use ardent_core::outline;
use ardent_core::structure::Structure;
use ardent_core::view::{FieldValue, ViewFile};
use ardent_core::yaml;

use super::*;
use crate::sync::Run;

const SOURCE: &str = "# Read this\n";
const CONFIG: &str = "schema: 1\nformats: {markdown: {}, rust: {}}\n";

fn changed_draft(review: &TagReview, draft: &TagDraft) -> TagReview {
    TagReview::new(
        draft.clone(),
        review.catalog_revision().into(),
        review.digest().into(),
    )
}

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
fn tag_review_binds_the_selected_reference_until_publication() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let root = temp.path();
    let path = root.join(ARDENT_DIR).join(config::FILE_NAME);
    let original = format!(
        "{CONFIG}tag-definitions:\n  review: {{properties: {{person: reference, people: {{type: list<reference>}}}}}}\n"
    );
    fs::write(&path, &original)?;
    let file = root.join("b.md");
    let sections = |first, second| {
        format!("# Existing\n{first}\n## Summary\n\n# Existing\n{second}\n## Summary\n")
    };
    for (key, value) in [
        ("review.person", "@[b.md#Existing.2]"),
        ("review.people", r#"["@[b.md#Existing.2/Summary]"]"#),
    ] {
        fs::write(&file, sections("Alice", "Bob"))?;
        let mut draft = TagDraft::new("linked".into());
        draft.type_tag = "review".into();
        draft.fields.insert(key.into(), value.into());
        let review = project.preview_tag(&draft, &|| true)?;
        fs::write(&file, sections("Bob", "Alice"))?;
        project
            .create_tag(&review, None, &|| true)
            .expect_err("the approved tag linked to Bob");
        assert_eq!(fs::read_to_string(&path)?, original);
    }
    let mut draft = TagDraft::new("linked".into());
    draft.type_tag = "review".into();
    draft
        .fields
        .insert("review.person".into(), "@[b.md#Existing.1]".into());
    let review = project.preview_tag(&draft, &|| true)?;
    let mut different = draft.clone();
    different
        .fields
        .insert("review.person".into(), "@[b.md#Existing.2]".into());
    project
        .create_tag(&changed_draft(&review, &different), None, &|| true)
        .expect_err("another valid target needs its own review");
    let comments = root.join(".ardent/views/b.md/comments.yaml");
    fs::create_dir_all(comments.parent().ok_or("missing view directory")?)?;
    fs::write(
        &comments,
        "schema: 1\nentries:\n- anchor: {path: 'b.md#Existing.1', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: Bob}\n",
    )?;
    project
        .create_tag(&review, None, &|| true)
        .expect_err("the position changed without a source edit");
    assert_eq!(fs::read_to_string(&path)?, original);
    let review = project.preview_tag(&draft, &|| true)?;
    fs::write(root.join("unrelated.md"), "# Elsewhere\n")?;
    let staging = root.join(ARDENT_DIR).join("cache/tmp");
    let change_after_staging = || {
        if fs::read_dir(&staging).is_ok_and(|mut entries| entries.next().is_some()) {
            fs::write(&file, sections("Alice", "Bob")).expect("external edit");
        }
        true
    };
    let error = project
        .create_tag(&review, None, &change_after_staging)
        .expect_err("the link changed after the write was prepared");
    assert!(error.to_string().contains("b.md"), "{error}");
    assert_eq!(fs::read_to_string(&path)?, original);
    reorder::require_settled(root)?;
    fs::write(&file, sections("Bob", "Alice"))?;
    project.create_tag(&review, None, &|| true)?;
    assert!(fs::read_to_string(path)?.contains("@[b.md#Existing.1]"));
    Ok(())
}

#[test]
fn tag_creation_rechecks_the_assignment_supplying_a_linked_child() -> Result<(), Box<dyn Error>> {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  approved: {children: [reviewer]}
  review: {properties: {person: reference}}
"#;
    let (temp, project, target) =
        project_at(SOURCE, config, "notes.md", &[("markdown", "format.wasm")])?;
    project.assign_tag("approved", &target)?;
    let dir = temp.path().join(ARDENT_DIR);
    let tags = dir.join(view_path("notes.md", TAG_VIEW));
    let mut draft = TagDraft::new("linked".into());
    draft.type_tag = "review".into();
    draft
        .fields
        .insert("review.person".into(), "@[notes.md#reviewer]".into());
    let review = project.preview_tag(&draft, &|| true)?;
    let staging = dir.join("cache/tmp");
    let remove_after_staging = || {
        if fs::read_dir(&staging).is_ok_and(|mut entries| entries.next().is_some()) {
            fs::write(&tags, "schema: 1\nentries: []\n").expect("external tag edit");
        }
        true
    };
    let error = project
        .create_tag(&review, None, &remove_after_staging)
        .expect_err("removing the tag also removed the selected child");
    assert!(error.to_string().contains("notes.md"), "{error}");
    assert_eq!(fs::read_to_string(tags)?, "schema: 1\nentries: []\n");
    assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, config);
    reorder::require_settled(temp.path())?;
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
    let review = project.preview_tag(&draft, &|| true)?;
    assert_eq!(review.catalog_revision(), current.revision);
    draft
        .fields
        .insert("linked.source".into(), "@[notes.md]".into());
    assert!(project.preview_tag(&draft, &|| true).is_err());
    assert!(
        project
            .create_tag(&changed_draft(&review, &draft), None, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&config)?, text);
    draft
        .fields
        .insert("linked.source".into(), "@[fresh.rs]".into());
    let review = project.preview_tag(&draft, &|| true)?;
    assert!(!dir.join(layout::structure_path("fresh.rs")).exists());
    assert_eq!(fs::read_to_string(&config)?, text);
    project.create_tag(&review, None, &|| true)?;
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
    use crate::sync::views::creation_store;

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
    use ardent_core::view::{Anchor, Fields, ViewEntry};
    let stored = creation_store::StoredInitialization::new(
        None,
        ViewFile::default(),
        vec![ViewEntry {
            id: None,
            created: None,
            anchor: Anchor::for_node(heading),
            fields: Fields::from([("issue.rank".into(), FieldValue::Integer(3))]),
            properties: Default::default(),
            owned_empty: Default::default(),
            requires: Vec::new(),
            disabled_action_candidates: Default::default(),
            refs: Vec::new(),
        }],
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

    let review = project.preview_tag(&draft, &|| true)?;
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
        project.create_tag(&review, Some(&target), &|| true),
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

    project.create_tag(&review, Some(&target), &|| true)?;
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

    let mut draft = TagDraft::new("payload".into());
    draft.type_tag = "rust.field".into();
    draft
        .fields
        .insert("rust.field.declared-type".into(), "usize".into());
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, Some(&target), &|| true)?;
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
    let first = project.preview_tag(&draft, &|| true)?;

    let mut incomplete = draft.clone();
    incomplete.type_tag = "unknown.type".into();
    assert!(
        project
            .create_tag(&changed_draft(&first, &incomplete), Some(&target), &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&config)?, CONFIG);
    assert!(!view.exists());

    let changed = format!("{CONFIG}# concurrent edit\n");
    fs::write(&config, &changed)?;
    assert!(project.create_tag(&first, Some(&target), &|| true).is_err());
    let current = project.preview_tag(&draft, &|| true)?;
    target.node.push_str("#gone");
    assert!(
        project
            .create_tag(&current, Some(&target), &|| true)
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
    assert!(plain.resolve(&first.definitions)?.fields().is_empty());
    project.create_tag(&project.preview_tag(&plain, &|| true)?, None, &|| true)?;

    let mut flag = TagDraft::new("flag".into());
    flag.type_tag = "system.property".into();
    let current = project.catalog(&|| true)?;
    assert!(flag.resolve(&current.definitions)?.fields().is_empty());
    flag.fields = [
        ("system.property.type".into(), "Boolean".into()),
        ("system.property.inline".into(), "true".into()),
    ]
    .into();
    project.create_tag(&project.preview_tag(&flag, &|| true)?, None, &|| true)?;

    let mut derived = TagDraft::new("derived".into());
    derived.type_tag = "flag".into();
    let current = project.catalog(&|| true)?;
    assert!(derived.resolve(&current.definitions)?.fields().is_empty());
    project.create_tag(&project.preview_tag(&derived, &|| true)?, None, &|| true)?;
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
fn deleting_a_tag_can_leave_a_calculated_reference_unresolved() -> Result<(), Box<dyn Error>> {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  approval: {children: [approval]}
  review:
    properties:
      score: {type: reference, formula: '"@[notes.md#Note/approval]"'}
    requires: [review.score]
tag-extensions:
  markdown.heading: {tags: [approval]}
"#;
    let (temp, project, _) = project_at(
        "# Note\n",
        config,
        "notes.md",
        &[("markdown", "format.wasm")],
    )?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let revision = project.tag_revision("approval")?;
    project.change_tag("approval", None, &revision)?;
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("@[notes.md#Note/approval]"));
    let catalog = project.catalog(&|| true)?;
    assert!(!catalog.definitions.contains_tag("approval"));
    assert!(
        catalog.results["review"]["review.score"]
            .required()
            .is_err()
    );
    Ok(())
}

#[test]
fn deleting_a_tag_skips_candidate_evaluation() -> Result<(), Box<dyn Error>> {
    use crate::browse::{CANDIDATE_SESSIONS, FILE_EVALUATIONS};
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  unused: {}
  review:
    properties:
      score: {type: integer, formula: 'size(node.name)'}
    requires: [review.score]
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    let (temp, project, _) = project_at(
        "# Note\n",
        config,
        "notes.md",
        &[("markdown", "format.wasm")],
    )?;
    fs::write(temp.path().join("other.md"), "# Second\n")?;
    let report = sync::run_at(&project, Run::Once).map_err(|e| e.to_string())?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let revision = project.tag_revision("unused")?;
    CANDIDATE_SESSIONS.set(0);
    FILE_EVALUATIONS.set(0);
    project.change_tag("unused", None, &revision)?;
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert_eq!(FILE_EVALUATIONS.get(), 0);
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
fn deleting_the_last_provider_preserves_other_assignments() -> Result<(), Box<dyn Error>> {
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
    project.change_tag("planned", None, &revision)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
    assert_eq!(
        saved.entries[0].fields["tags"],
        FieldValue::Texts(vec!["recurring".into()])
    );
    assert!(!fs::read_to_string(dir.join(config::FILE_NAME))?.contains("planned"));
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
fn assignment_preserves_invalid_deadlines_for_repair() -> Result<(), Box<dyn Error>> {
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
    assert_eq!(fs::read_to_string(dir.join(view))?, invalid);
    Ok(())
}

#[test]
fn assigning_a_tag_leaves_its_default_inherited() -> Result<(), Box<dyn Error>> {
    let (temp, project, target) = project()?;
    let dir = temp.path().join(ARDENT_DIR);
    fs::write(
        dir.join(config::FILE_NAME),
        format!(
            "{CONFIG}tag-definitions:\n  issue: {{properties: {{rank: {{type: integer, default: 5}}}}, requires: [issue.rank]}}\n"
        ),
    )?;
    let path = dir.join(view_path("notes.md", TAG_VIEW));
    project.assign_tag("issue", &target)?;
    let saved = ViewFile::from_yaml(&fs::read_to_string(path)?)?;
    assert_eq!(saved.entries[0].assigned_tags(), ["issue"]);
    assert!(!saved.entries[0].fields.contains_key("issue.rank"));
    Ok(())
}

#[test]
fn tag_creation_accepts_explicit_optional_values_only_on_their_owner() -> Result<(), Box<dyn Error>>
{
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        "{CONFIG}tag-definitions:\n  review: {{properties: {{score: integer}}}}\n  other: {{properties: {{score: integer}}}}\n"
    );
    fs::write(&path, &config)?;
    let mut tag = TagDraft::new("third".into());
    tag.type_tag = "review".into();
    for (key, text) in [("other.score", "7"), ("review.score", "no")] {
        tag.fields = [(key.into(), text.into())].into();
        assert!(project.preview_tag(&tag, &|| true).is_err());
        assert_eq!(fs::read_to_string(&path)?, config);
    }
    tag.fields = [("review.score".into(), "0".into())].into();
    let review = project.preview_tag(&tag, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let reopened = Project::new(temp.path()).catalog(&|| true)?;
    assert_eq!(
        reopened
            .definitions
            .resolve_tag_property(&reopened.results, "third", "review.score")
            .required(),
        Ok(&FieldValue::Integer(0))
    );
    Ok(())
}

#[test]
fn explicit_tag_fields_override_inherited_defaults() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    fs::write(
        &path,
        format!(
            "{CONFIG}tag-definitions:
  review:
    properties: {{score: integer}}
    requires: [review.score, system.root.tags]
  extra:
    base: review
    fields: {{review.score: 10}}
"
        ),
    )?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "review".into();
    let revision = project.preview_tag(&draft, &|| true)?;
    draft.fields.insert("review.score".into(), "5".into());
    let next = project.preview_tag(&draft, &|| true)?;
    assert_eq!(next.catalog_revision(), revision.catalog_revision());
    assert_ne!(next.digest(), revision.digest());
    draft
        .fields
        .insert("system.root.tags".into(), r#"["extra"]"#.into());
    project.preview_tag(&draft, &|| true)?;
    draft.fields.remove("review.score");
    project.preview_tag(&draft, &|| true)?;
    draft.fields.insert("review.score".into(), "invalid".into());
    assert!(project.preview_tag(&draft, &|| true).is_err());
    draft.fields.insert("review.score".into(), "5".into());
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let reopened = Project::new(temp.path()).catalog(&|| true)?;
    assert_eq!(
        reopened
            .definitions
            .resolve_tag_property(&reopened.results, "third", "review.score")
            .required(),
        Ok(&FieldValue::Integer(5))
    );
    Ok(())
}

#[test]
fn tag_creation_saves_and_checks_invariant_declarations() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let key = "system.tag.invariants";
    let config = format!("{CONFIG}tag-definitions:\n  review:\n    requires: [{key}]\n");
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "review".into();
    let revision = project.preview_tag(&draft, &|| true)?;
    for invalid in [
        "invalid",
        r#"{"name":"valid","formula":"true","message":"Expected true","action":"@delete-node"}"#,
    ] {
        draft
            .fields
            .insert(key.into(), serde_json::to_string(&[invalid])?);
        assert!(project.preview_tag(&draft, &|| true).is_err(), "{invalid}");
        assert!(
            project
                .create_tag(&changed_draft(&revision, &draft), None, &|| true)
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, config);
    }
    let rule = r#"{"name":"valid","formula":"false","message":"Expected true"}"#;
    draft
        .fields
        .insert(key.into(), serde_json::to_string(&[rule])?);
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let reopened = Project::new(temp.path()).catalog(&|| true)?;
    let rules = reopened.definitions.local_rules("third");
    assert_eq!(rules.invariants.len(), 1);
    assert_eq!(rules.invariants[0].name, "valid");
    Ok(())
}

#[test]
fn tag_creation_cannot_supply_provider_commands() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let key = "system.root.commands";
    let config = format!("{CONFIG}tag-definitions:\n  review:\n    requires: [{key}]\n");
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "review".into();
    let catalog = project.catalog(&|| true)?;
    assert!(draft.resolve(&catalog.definitions)?.fields().is_empty());
    let review = project.preview_tag(&draft, &|| true)?;
    draft
        .fields
        .insert(key.into(), r#"[">task.markDone"]"#.into());
    assert!(
        project
            .create_tag(&changed_draft(&review, &draft), None, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(&path)?, config);
    Ok(())
}

#[test]
fn tag_preview_and_save_check_the_new_tags_own_metadata() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        "{CONFIG}tag-definitions:\n  review:\n    color: '#334455'\n    description: Base\n    requires: [system.tag.color, system.root.description, system.root.tags]\n  extra:\n    properties: {{points: integer}}\n    requires: [extra.points]\n"
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "review".into();
    let revision = project.preview_tag(&draft, &|| true)?;
    for (key, value) in [
        ("system.tag.color", "#778899"),
        ("system.root.description", "Third"),
        ("system.root.tags", r#"["extra"]"#),
    ] {
        draft.fields.insert(key.into(), value.into());
    }
    let next = project.preview_tag(&draft, &|| true)?;
    assert_eq!(next.catalog_revision(), revision.catalog_revision());
    assert_ne!(next.digest(), revision.digest());
    assert_eq!(fs::read_to_string(&path)?, config);
    draft.fields.insert("extra.points".into(), "0".into());
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let reopened = Project::new(temp.path()).catalog(&|| true)?;
    for (key, expected) in [
        ("system.tag.color", FieldValue::Text("#778899".into())),
        ("system.root.description", FieldValue::Text("Third".into())),
        ("system.root.tags", FieldValue::Texts(vec!["extra".into()])),
        ("extra.points", FieldValue::Integer(0)),
    ] {
        let value = reopened
            .definitions
            .resolve_tag_property(&reopened.results, "third", key);
        assert_eq!(value.required(), Ok(&expected), "{key}");
    }
    Ok(())
}

#[test]
fn an_unanswered_title_does_not_hide_an_independent_tag_failure() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        "{CONFIG}tag-definitions:\n  scale:\n    properties: {{title: string, factor: {{type: integer, formula: '10 / 0'}}}}\n    requires: [scale.title, scale.factor]\n"
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    assert!(
        project.catalog(&|| true)?.results["third"]["scale.factor"]
            .required()
            .is_err()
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
    project.preview_tag(&draft, &|| true)?;
    draft.fields.insert("scale.title".into(), "Third".into());
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let catalog = project.catalog(&|| true)?;
    assert_eq!(
        catalog.results["third"]["scale.factor"].required(),
        Ok(&FieldValue::Integer(7))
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
fn tag_formulas_check_the_target_tag_on_each_computed_reference() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "linked".into();
    let config = format!(
        r#"{CONFIG}tag-definitions:
  linked:
    properties:
      source: {{type: reference, target-tag: rust.file, formula: '"@[notes.md]"'}}
    requires: [linked.source]
"#
    );
    fs::write(temp.path().join("fresh.rs"), "fn ready() {}\n")?;
    fs::write(&path, &config)?;
    project.preview_tag(&draft, &|| true)?;
    assert!(
        project.catalog(&|| true)?.results["linked"]["linked.source"]
            .required()
            .is_err()
    );
    fs::write(&path, config.replace("notes.md", "fresh.rs"))?;
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    assert_eq!(
        project.catalog(&|| true)?.results["third"]["linked.source"].required(),
        Ok(&FieldValue::Text("@[fresh.rs]".into()))
    );
    Ok(())
}

#[test]
fn tag_creation_can_leave_a_requirement_unsatisfied() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        r#"{CONFIG}tag-definitions:
  review:
    properties:
      amount: integer
      color: {{type: string, allowed-values: [""]}}
    requires: [review.amount, review.color]
"#
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "review".into();
    project.preview_tag(&draft, &|| true)?;
    assert_eq!(fs::read_to_string(&path)?, config);
    let with_tags = config.replace(
        "review.color]",
        "review.color, system.root.tags]\n  extra: {}",
    );
    fs::write(&path, &with_tags)?;
    project.preview_tag(&draft, &|| true)?;
    let mut selected = draft.clone();
    selected
        .fields
        .insert("system.root.tags".into(), r#"["extra"]"#.into());
    let review = project.preview_tag(&selected, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    assert!(project.catalog(&|| true)?.definitions.contains_tag("third"));
    Ok(())
}

#[test]
fn tag_creation_preserves_explicit_formula_inputs() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        r#"{CONFIG}tag-definitions:
  scale:
    properties:
      direct: {{type: integer, formula: 'this.value * 2'}}
      indexed: {{type: integer, formula: 'this["value"] * 2'}}
      factor: {{type: integer, formula: 'replace(this) * 2'}}
      inherited: {{type: integer, formula: 'replace(this) * 2'}}
    fields: {{scale.inherited: 4}}
    requires: [scale.direct, scale.indexed, scale.factor, scale.inherited]
"#
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    project.preview_tag(&draft, &|| true)?;
    assert_eq!(fs::read_to_string(&path)?, config);
    for key in ["scale.direct", "scale.indexed", "scale.factor"] {
        draft.fields.insert(key.into(), "3".into());
    }
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let catalog = project.catalog(&|| true)?;
    for (key, expected) in [
        ("scale.direct", 6),
        ("scale.indexed", 6),
        ("scale.factor", 6),
        ("scale.inherited", 8),
    ] {
        assert_eq!(
            catalog.results["third"][key].required(),
            Ok(&FieldValue::Integer(expected))
        );
    }
    Ok(())
}

#[test]
fn tag_creation_never_prompts_for_a_domain_value() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    for (formula, read) in [
        (r#"true ? "" : this.value"#, false),
        (r#"[this.value, ""][1]"#, true),
        (r#"this.value != null && false ? this.value : """#, true),
        (r#"this["union"] + "x""#, false),
    ] {
        let config = format!(
            r#"{CONFIG}tag-definitions:
  scale:
    properties:
      title: {{type: string, formula: '{formula}'}}
    requires: [scale.title]
"#
        );
        fs::write(&path, &config)?;
        let mut draft = draft.clone();
        if read {
            draft.fields.insert("scale.title".into(), "Title".into());
        }
        let review = project.preview_tag(&draft, &|| true)?;
        assert_eq!(fs::read_to_string(&path)?, config);
        project.create_tag(&review, None, &|| true)?;
        assert!(project.catalog(&|| true)?.definitions.contains_tag("third"));
    }
    Ok(())
}

#[test]
fn tag_creation_retains_a_failed_calculation_for_repair() -> Result<(), Box<dyn Error>> {
    let (temp, project, _) = project()?;
    let path = temp.path().join(ARDENT_DIR).join(config::FILE_NAME);
    let config = format!(
        "{CONFIG}tag-definitions:\n  scale:\n    properties: {{factor: {{type: integer, formula: '10 / this.value'}}}}\n    requires: [scale.factor]\n"
    );
    fs::write(&path, &config)?;
    let mut draft = TagDraft::new("third".into());
    draft.type_tag = "scale".into();
    project.preview_tag(&draft, &|| true)?;
    draft.fields.insert("scale.factor".into(), "0".into());
    let review = project.preview_tag(&draft, &|| true)?;
    project.create_tag(&review, None, &|| true)?;
    let catalog = project.catalog(&|| true)?;
    assert!(catalog.results["third"]["scale.factor"].required().is_err());
    Ok(())
}
