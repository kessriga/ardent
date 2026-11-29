use super::{Project, TestResult, create_project, fs, temp_dir};
use ardent_core::structure::Structure;
use ardent_core::view::{FieldValue, Status, ViewEntry, ViewFile};
use std::io;

const NOTES: &str = include_str!("../../../../examples/notes.md");
const VIEW: &str = include_str!("../../../../examples/.ardent/views/notes.md/markdown-task.yaml");
const STORED: &str = ".ardent/views/notes.md/markdown-task.yaml";

fn project() -> io::Result<Project> {
    let project = Project { dir: temp_dir()? };
    create_project(project.root(), &["markdown", "markdown-task"])?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    project.write("notes.md", NOTES)?;
    project.write(STORED, VIEW)?;
    Ok(project)
}

fn entries(project: &Project, path: &str) -> Result<Vec<ViewEntry>, Box<dyn std::error::Error>> {
    Ok(ViewFile::from_yaml(&fs::read_to_string(project.path(path))?)?.entries)
}

fn deadline(entry: &ViewEntry) -> Option<&str> {
    match entry.fields.get("deadline") {
        Some(FieldValue::Text(value)) => Some(value),
        _ => None,
    }
}

#[test]
fn source_rename_merges_entries_into_the_destination_view() -> TestResult {
    let project = project()?;
    project.sync()?.assert_success();
    let source = Structure::from_yaml(&project.structure("notes.md")?)?;
    let sibling = source
        .outline
        .nodes
        .iter()
        .find(|node| node.path.ends_with("/item.1"))
        .ok_or("first checkbox")?;
    fs::rename(project.path("notes.md"), project.path("plan.md"))?;
    let destination = ".ardent/views/plan.md/markdown-task.yaml";
    let second_id = "m3tz8e5kdp";
    project.write(
        destination,
        &VIEW
            .replace("4k2m9qx7tb", second_id)
            .replace("notes.md#list.1/item.2", "plan.md#list.1/item.1")
            .replace("9b9ce72d777f1219", &sibling.fingerprint)
            .replace("2026-12-01", "2027-01-10"),
    )?;

    project.sync()?.assert_success();
    let moved = entries(&project, destination)?;
    assert_eq!(moved.len(), 2);
    for (entry, (id, path, date)) in moved.iter().zip([
        ("4k2m9qx7tb", "plan.md#list.1/item.2", "2026-12-01"),
        (second_id, "plan.md#list.1/item.1", "2027-01-10"),
    ]) {
        assert_eq!(entry.id.as_deref(), Some(id));
        assert_eq!(entry.created.as_deref(), Some("2026-11-29T08:00:00Z"));
        assert_eq!(entry.anchor.link.path, path);
        assert_eq!(entry.anchor.link.status, Status::Confirmed);
        assert_eq!(deadline(entry), Some(date));
    }
    assert!(!project.path(".ardent/views/notes.md").exists());
    assert_eq!(fs::read_to_string(project.path("plan.md"))?, NOTES);
    Ok(())
}

#[test]
fn reattached_anchor_survives_the_next_edit_and_cache_rebuild() -> TestResult {
    let project = project()?;
    let view = VIEW.replace("notes.md#list.1", "notes.md#Before/list.1");
    project.write(STORED, &view)?;
    project.write("notes.md", &format!("# Before\n\n{NOTES}"))?;
    project.sync()?.assert_success();

    project.write("notes.md", &format!("# After\n\n{NOTES}"))?;
    project.sync()?.assert_success();
    let target = "notes.md#After/list.1/item.2";
    assert_eq!(entries(&project, STORED)?[0].anchor.link.path, target);
    let edited = format!(
        "# After\n\n{}",
        NOTES.replace("Send the report", "Send the revised report")
    );
    project.write("notes.md", &edited)?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure("notes.md")?)?;
    let node = structure
        .outline
        .nodes
        .iter()
        .find(|node| node.path == target)
        .ok_or("edited checkbox")?;
    let entry = &entries(&project, STORED)?[0];
    assert_eq!(entry.anchor.link.path, target);
    assert_ne!(node.fingerprint, "9b9ce72d777f1219");
    assert_eq!(entry.anchor.link.fingerprint, node.fingerprint);
    assert_eq!(deadline(entry), Some("2026-12-01"));

    let before = fs::read(project.path(STORED))?;
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    assert_eq!(fs::read(project.path(STORED))?, before);
    assert_eq!(fs::read_to_string(project.path("notes.md"))?, edited);
    Ok(())
}

#[test]
fn sync_completes_missing_entry_metadata_and_keeps_the_valid_sibling() -> TestResult {
    let project = project()?;
    let incoming = VIEW.split_once("    anchor:").ok_or("fixture entry")?.1;
    project.write(
        STORED,
        &format!(
            "{VIEW}  - anchor:{}",
            incoming.replace("2026-12-01", "2027-01-10")
        ),
    )?;
    project.sync()?.assert_success();
    let saved = entries(&project, STORED)?;
    assert_eq!(saved.len(), 2);
    assert!(saved[0].id < saved[1].id, "new ID inserted in order");
    let sibling = saved
        .iter()
        .find(|entry| entry.id.as_deref() == Some("4k2m9qx7tb"))
        .ok_or("original entry lost")?;
    assert_eq!(sibling.created.as_deref(), Some("2026-11-29T08:00:00Z"));
    assert_eq!(deadline(sibling), Some("2026-12-01"));
    let new = saved
        .iter()
        .find(|entry| entry.id != sibling.id)
        .ok_or("missing new entry")?;
    let id = new.id.as_deref().ok_or("missing allocated id")?;
    assert_eq!(id.len(), 10);
    assert!(
        id.bytes()
            .all(|c| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&c))
    );
    assert!(
        new.created
            .as_deref()
            .is_some_and(|time| time.ends_with('Z'))
    );
    assert_eq!(deadline(new), Some("2027-01-10"));
    let before = fs::read(project.path(STORED))?;
    assert!(
        project
            .sync()?
            .assert_success()
            .stdout()
            .contains("0 scanned")
    );
    assert_eq!(fs::read(project.path(STORED))?, before);
    Ok(())
}

#[test]
fn sync_checks_changed_view_files_after_the_source_disappears() -> TestResult {
    let project = project()?;
    project.sync()?.assert_success();
    fs::remove_file(project.path("notes.md"))?;
    let invalid = VIEW.replace("\"2026-12-01\"", "true");
    project.write(STORED, &invalid)?;
    let run = project.sync()?;
    assert_eq!(run.code(), Some(1));
    assert!(
        run.stderr().contains("deadline must be text"),
        "{}",
        run.stderr()
    );
    assert!(run.stderr().contains("4k2m9qx7tb"), "{}", run.stderr());
    assert_eq!(fs::read_to_string(project.path(STORED))?, invalid);
    Ok(())
}

#[test]
fn duplicate_ids_are_repaired_in_the_later_view_file() -> TestResult {
    let project = project()?;
    project.write("plan.md", NOTES)?;
    let later = ".ardent/views/plan.md/markdown-task.yaml";
    project.write(
        later,
        &VIEW
            .replace("notes.md#", "plan.md#")
            .replace("2026-12-01", "2027-01-10"),
    )?;

    let result = project.sync()?;
    result.assert_success();
    let diagnostic = result.stderr();
    assert!(
        diagnostic.contains(STORED) && diagnostic.contains(later),
        "{diagnostic}"
    );
    assert_eq!(fs::read_to_string(project.path(STORED))?, VIEW);
    let repaired = entries(&project, later)?;
    assert_eq!(repaired.len(), 1);
    let id = repaired[0].id.as_deref().ok_or("missing repaired id")?;
    assert_ne!(id, "4k2m9qx7tb");
    assert_eq!(id.len(), 10);
    assert_eq!(repaired[0].created.as_deref(), Some("2026-11-29T08:00:00Z"));
    assert_eq!(deadline(&repaired[0]), Some("2027-01-10"));
    Ok(())
}

#[test]
fn disabled_view_follows_a_rename_and_edit_before_it_is_enabled_again() -> TestResult {
    let project = project()?;
    project.sync()?.assert_success();
    let config = ".ardent/config.yaml";
    let enabled = fs::read_to_string(project.path(config))?;
    project.write(
        config,
        &enabled.replace("views: {markdown-task: {}}", "views: {}"),
    )?;
    fs::rename(project.path("notes.md"), project.path("plan.md"))?;
    project.sync()?.assert_success();
    let destination = ".ardent/views/plan.md/markdown-task.yaml";
    assert!(
        project.path(destination).is_file(),
        "the disabled view should move with its source"
    );

    project.write(
        "plan.md",
        &NOTES.replace("Send the report", "Send the complete report"),
    )?;
    project.sync()?.assert_success();
    project.write(config, &enabled)?;
    project.sync()?.assert_success();
    let stored = entries(&project, destination)?;
    assert_eq!(stored.len(), 1);
    let entry = &stored[0];
    assert_eq!(entry.anchor.link.path, "plan.md#list.1/item.2");
    assert_eq!(entry.anchor.link.status, Status::Confirmed);
    assert_ne!(entry.anchor.link.fingerprint, "9b9ce72d777f1219");
    assert_eq!(deadline(entry), Some("2026-12-01"));
    Ok(())
}

#[test]
fn an_unreadable_move_destination_preserves_its_entry_and_other_moves_finish() -> TestResult {
    let project = project()?;
    project.write(
        "work.md",
        &NOTES.replace("Send the report", "Order supplies"),
    )?;
    let work = ".ardent/views/work.md/markdown-task.yaml";
    project.write(
        work,
        &VIEW
            .replace("notes.md#", "work.md#")
            .replace("4k2m9qx7tb", "m3tz8e5kdp"),
    )?;
    project.sync()?.assert_success();
    fs::rename(project.path("notes.md"), project.path("plan.md"))?;
    fs::rename(project.path("work.md"), project.path("jobs.md"))?;
    let blocked = ".ardent/views/plan.md/markdown-task.yaml";
    let unknown = "schema: 99\nentries: []\n";
    project.write(blocked, unknown)?;

    let run = project.sync()?;
    assert_eq!(run.code(), Some(1));
    assert!(
        run.stderr().contains("unknown schema 99"),
        "{}",
        run.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(blocked))?, unknown);
    assert_eq!(deadline(&entries(&project, STORED)?[0]), Some("2026-12-01"));
    let moved = entries(&project, ".ardent/views/jobs.md/markdown-task.yaml")?;
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].id.as_deref(), Some("m3tz8e5kdp"));
    assert_eq!(moved[0].anchor.link.path, "jobs.md#list.1/item.2");
    assert!(!project.path(work).exists());

    fs::remove_file(project.path(blocked))?;
    project.sync()?.assert_success();
    assert_eq!(
        deadline(&entries(&project, blocked)?[0]),
        Some("2026-12-01")
    );
    assert!(!project.path(STORED).exists());
    Ok(())
}
