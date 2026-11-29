use std::error::Error;

use super::*;
use crate::tracked::TrackedFile;

type TestResult = Result<(), Box<dyn Error>>;
const SOURCE: &str = "views/notes.md/markdown-task.yaml";
const DESTINATION: &str = "views/plan.md/markdown-task.yaml";
const ENTRY: &str =
    include_str!("../../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");

fn scan(root: &Path) -> io::Result<Files> {
    let mut errors = Vec::new();
    let (files, _) = discover(root, CacheNames::default(), &mut errors)?;
    assert!(errors.is_empty(), "{errors:?}");
    Ok(files)
}

/// The destination was installed successfully when an external edit made removing the source fail.
fn interrupt_move(root: &Path) -> io::Result<()> {
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(SOURCE)].view.entries[0].clone();
    fs::write(
        root.join(SOURCE),
        format!("{ENTRY}\n# edited during sync\n"),
    )?;
    assert!(
        move_entry(
            root,
            &mut files,
            Path::new(SOURCE),
            Path::new(DESTINATION),
            &entry
        )
        .is_err()
    );
    assert!(root.join(SOURCE).is_file());
    assert!(root.join(DESTINATION).is_file());
    assert!(root.join(PENDING).is_file());
    Ok(())
}

#[test]
fn interrupted_move_removes_only_the_confirmed_duplicate_on_retry() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let destination = fs::read(root.join(DESTINATION))?;
    recover(root)?;
    assert_eq!(fs::read(root.join(DESTINATION))?, destination);
    assert!(!root.join(SOURCE).exists());
    assert!(!root.join(PENDING).exists());
    recover(root)?;
    assert_eq!(scan(root)?.len(), 1);
    Ok(())
}

#[test]
fn recovery_preserves_the_source_if_the_destination_changes_after_discovery() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let mut files = scan(root)?;
    let before = fs::read(root.join(SOURCE))?;
    let edited = ENTRY.replace("2026-12-01", "2027-01-01");
    fs::write(root.join(DESTINATION), &edited)?;
    let movement = pending(root)?.ok_or("missing journal")?;
    assert!(finish(root, &mut files, movement).is_err());
    assert_eq!(fs::read(root.join(SOURCE))?, before);
    assert_eq!(fs::read_to_string(root.join(DESTINATION))?, edited);
    Ok(())
}

#[test]
fn retry_after_an_unreadable_destination_keeps_the_interrupted_move_recoverable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let destination = fs::read(root.join(DESTINATION))?;
    fs::write(root.join(DESTINATION), "schema: 99\nentries: []\n")?;
    assert!(recover(root).is_err());
    assert!(root.join(SOURCE).is_file());
    assert!(root.join(PENDING).is_file());
    fs::write(root.join(DESTINATION), &destination)?;
    recover(root)?;
    assert!(!root.join(SOURCE).exists());
    assert_eq!(fs::read(root.join(DESTINATION))?, destination);
    Ok(())
}

#[test]
fn discovery_preserves_entry_bytes_when_a_source_changes_only_case() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    let alias = Path::new("views/Notes.md/markdown-task.yaml");
    let case_insensitive = root.join(alias).try_exists()?;
    let tracked = [TrackedFile {
        path: "Notes.md".into(),
        format: 0,
    }];
    let mut errors = Vec::new();
    let (result, _) = discover(root, CacheNames::from_files(&tracked), &mut errors)?;
    assert!(errors.is_empty());
    let key = if case_insensitive {
        alias
    } else {
        Path::new(SOURCE)
    };
    assert_eq!(result.keys().collect::<Vec<_>>(), [key]);
    assert_eq!(fs::read_to_string(root.join(key))?, ENTRY);
    Ok(())
}

#[cfg(unix)]
#[test]
fn rewriting_a_private_view_preserves_its_access_mode() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    fs::set_permissions(root.join(SOURCE), fs::Permissions::from_mode(0o600))?;
    let mut files = scan(root)?;
    let stored = files.get_mut(Path::new(SOURCE)).ok_or("missing view")?;
    let mut updated = stored.view.clone();
    updated.entries[0].anchor.link.path = "notes.md#new".into();
    stored.save(root, Path::new(SOURCE), updated)?;
    assert_eq!(
        fs::metadata(root.join(SOURCE))?.permissions().mode() & 0o777,
        0o600
    );
    let entry = stored.view.entries[0].clone();
    move_entry(
        root,
        &mut files,
        Path::new(SOURCE),
        Path::new(DESTINATION),
        &entry,
    )?;
    assert_eq!(
        fs::metadata(root.join(DESTINATION))?.permissions().mode() & 0o777,
        0o600
    );
    Ok(())
}
