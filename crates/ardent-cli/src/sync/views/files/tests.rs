use std::error::Error;

use super::*;
use crate::tracked::TrackedFile;

mod isolation;

type TestResult = Result<(), Box<dyn Error>>;
pub(super) const SOURCE: &str = "views/notes.md/markdown-task.yaml";
pub(super) const DESTINATION: &str = "views/plan.md/markdown-task.yaml";
pub(super) const ENTRY: &str =
    include_str!("../../../../../../examples/.ardent/views/notes.md/markdown-task.yaml");

fn scan(root: &Path) -> io::Result<Files> {
    let mut errors = Vec::new();
    let (files, _) = discover(root, CacheNames::default(), &mut errors)?;
    assert!(errors.is_empty(), "{errors:?}");
    Ok(files)
}

/// The destination was installed successfully when an external edit made removing the source fail.
fn interrupt_move(root: &Path) -> io::Result<()> {
    interrupt_entry(root, SOURCE, DESTINATION, ENTRY)
}

fn interrupt_entry(root: &Path, source: &str, destination: &str, yaml: &str) -> io::Result<()> {
    layout::write_atomic(root, source, yaml.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(source)].view.entries[0].clone();
    fs::write(root.join(source), format!("{yaml}\n# edited during sync\n"))?;
    assert!(
        move_entries(
            root,
            &mut files,
            Path::new(source),
            Path::new(destination),
            &[&entry]
        )
        .is_err()
    );
    assert!(root.join(source).is_file());
    assert!(root.join(destination).is_file());
    Ok(())
}

fn receipt(root: &Path) -> Result<PathBuf, Box<dyn Error>> {
    let entries = fs::read_dir(root.join(".view-moves"))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<Vec<_>>>()?;
    let [path] = entries.as_slice() else {
        return Err("expected exactly one pending move".into());
    };
    Ok(path.clone())
}

fn recover_clean(root: &Path) -> TestResult {
    let mut errors = Vec::new();
    assert!(recover(root, &mut errors, |_| false)?.is_empty());
    assert!(errors.is_empty(), "{errors:?}");
    Ok(())
}

#[test]
fn interrupted_move_removes_only_the_confirmed_duplicate_on_retry() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let journal = receipt(root)?;
    let destination = fs::read(root.join(DESTINATION))?;
    let before = fs::read(root.join(SOURCE))?;
    let blocked = recover(root, &mut Vec::new(), |path| path == Path::new(SOURCE))?;
    assert!(blocked.contains(Path::new(DESTINATION)));
    assert_eq!(fs::read(root.join(SOURCE))?, before);
    assert!(journal.exists());
    recover_clean(root)?;
    assert_eq!(fs::read(root.join(DESTINATION))?, destination);
    assert!(!root.join(SOURCE).exists());
    assert!(!journal.exists());
    recover_clean(root)?;
    assert_eq!(scan(root)?.len(), 1);
    Ok(())
}

#[test]
fn editor_saves_during_capture_preserve_both_views_in_sync_and_recovery() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let other = ENTRY.replace("4k2m9qx7tb", "9n2m9qx7td");
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    layout::write_atomic(root, DESTINATION, other.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(SOURCE)].view.entries[0].clone();
    removal::after_marker(|root| {
        assert!(!root.join(SOURCE).exists());
        fs::copy(root.join(DESTINATION), root.join("merged"))?;
        let edit = ENTRY
            .replace("4k2m9qx7tb", "9n2m9qx7td")
            .replace("2026-12-01", "2027-01-01");
        fs::write(root.join(DESTINATION), edit)
    });
    assert!(
        move_entries(
            root,
            &mut files,
            Path::new(SOURCE),
            Path::new(DESTINATION),
            &[&entry]
        )
        .is_err()
    );
    let journal = receipt(root)?;
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    assert_eq!(
        fs::read_to_string(root.join(DESTINATION))?,
        other.replace("2026-12-01", "2027-01-01")
    );
    fs::copy(root.join("merged"), root.join(DESTINATION))?;
    removal::after_marker(|root| fs::remove_file(root.join(DESTINATION)));
    let mut errors = Vec::new();
    let blocked = recover(root, &mut errors, |_| false)?;
    assert!(blocked.contains(Path::new(SOURCE)) && !errors.is_empty());
    assert!(journal.exists());
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    fs::copy(root.join("merged"), root.join(DESTINATION))?;
    recover_clean(root)?;
    recover_clean(root)?;
    assert!(!root.join(SOURCE).exists() && !journal.exists());
    assert_eq!(scan(root)?[Path::new(DESTINATION)].view.entries.len(), 2);
    Ok(())
}

#[test]
fn replacing_or_editing_a_destination_after_reading_it_keeps_the_pending_move() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(SOURCE)].view.entries[0].clone();
    destination::after_read(|root| {
        assert!(!root.join(SOURCE).exists());
        fs::copy(root.join(DESTINATION), root.join("arrival"))?;
        layout::write_atomic(root, DESTINATION, b"schema: 1\nentries: []\n")
    });
    assert!(
        move_entries(
            root,
            &mut files,
            Path::new(SOURCE),
            Path::new(DESTINATION),
            &[&entry]
        )
        .is_err()
    );
    let journal = receipt(root)?;
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    assert!(
        parse(&fs::read(root.join(DESTINATION))?)?
            .entries
            .is_empty()
    );

    fs::copy(root.join("arrival"), root.join(DESTINATION))?;
    destination::after_read(|root| fs::write(root.join(DESTINATION), b"schema: 1\nentries: []\n"));
    let mut errors = Vec::new();
    let blocked = recover(root, &mut errors, |_| false)?;
    assert!(blocked.contains(Path::new(SOURCE)) && blocked.contains(Path::new(DESTINATION)));
    assert!(journal.exists() && !errors.is_empty());
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    assert!(
        parse(&fs::read(root.join(DESTINATION))?)?
            .entries
            .is_empty()
    );
    fs::copy(root.join("arrival"), root.join(DESTINATION))?;
    recover_clean(root)?;
    assert!(!root.join(SOURCE).exists() && !journal.exists());
    Ok(())
}

#[test]
fn partial_move_checks_the_destination_under_the_source_lock() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut source = parse(ENTRY.as_bytes())?;
    let incoming = source.entries[0].clone();
    source.entries[0].id = Some("9n2m9qx7td".into());
    source.entries.push(incoming.clone());
    let text = yaml::to_string(&source)?;
    layout::write_atomic(root, SOURCE, text.as_bytes())?;
    let mut files = scan(root)?;
    let source_path = root.join(SOURCE);
    let destination = root.join(DESTINATION);
    destination::after_read(move |_| {
        let other = fs::File::open(&source_path)?;
        assert!(matches!(
            other.try_lock(),
            Err(fs::TryLockError::WouldBlock)
        ));
        fs::write(destination, "schema: 1\nentries: []\n")
    });
    let result = move_entries(
        root,
        &mut files,
        Path::new(SOURCE),
        Path::new(DESTINATION),
        &[&incoming],
    );
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, text);
    assert!(
        parse(&fs::read(root.join(DESTINATION))?)?
            .entries
            .is_empty()
    );
    let journal = receipt(root)?;
    layout::write_atomic(root, DESTINATION, ENTRY.as_bytes())?;
    recover_clean(root)?;
    assert!(!journal.exists());
    assert_eq!(
        scan(root)?[Path::new(SOURCE)].view.entries,
        source.entries[..1]
    );
    Ok(())
}

#[test]
fn completing_a_move_rechecks_the_published_pair_before_clearing_its_receipt() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(SOURCE)].view.entries[0].clone();
    let source = root.join(SOURCE);
    moves::before_clear(move || {
        fs::create_dir_all(source.parent().expect("view directory"))?;
        fs::write(source, ENTRY.replace("2026-12-01", "2027-01-01"))
    });
    let result = move_entries(
        root,
        &mut files,
        Path::new(SOURCE),
        Path::new(DESTINATION),
        &[&entry],
    );
    assert!(result.is_err());
    let journal = receipt(root)?;
    assert_eq!(
        parse(&fs::read(root.join(DESTINATION))?)?,
        parse(ENTRY.as_bytes())?
    );
    assert!(fs::read_to_string(root.join(SOURCE))?.contains("2027-01-01"));
    assert!(!recover(root, &mut Vec::new(), |_| false)?.is_empty());
    assert!(journal.exists());
    Ok(())
}

#[test]
fn receipt_cleanup_rechecks_both_views_even_when_no_write_is_needed() -> TestResult {
    for changed in [SOURCE, DESTINATION] {
        for missing in [true, false] {
            let dir = tempfile::tempdir()?;
            let root = dir.path();
            interrupt_move(root)?;
            let journal = receipt(root)?;
            let file = root.join(changed);
            if missing {
                fs::remove_file(&file)?;
            } else {
                fs::write(&file, "schema: 1\nentries: []\n")?;
            }
            let edited = ENTRY.replace("2026-12-01", "2027-01-01");
            let save = edited.clone();
            moves::before_clear(move || fs::write(file, save));
            let mut errors = Vec::new();
            let blocked = recover(root, &mut errors, |_| false)?;
            assert!(
                blocked.contains(Path::new(SOURCE)) && blocked.contains(Path::new(DESTINATION))
            );
            assert!(!errors.is_empty() && journal.exists());
            assert_eq!(fs::read_to_string(root.join(changed))?, edited);
            fs::write(root.join(changed), ENTRY)?;
            recover_clean(root)?;
            assert!(!journal.exists());
        }
    }
    Ok(())
}

#[test]
fn recovery_preserves_the_source_if_the_destination_changes_after_discovery() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let before = fs::read(root.join(SOURCE))?;
    let edited = ENTRY.replace("2026-12-01", "2027-01-01");
    let save = edited.clone();
    removal::after_marker(move |root| fs::write(root.join(DESTINATION), save));
    let mut errors = Vec::new();
    let blocked = recover(root, &mut errors, |_| false)?;
    assert!(!errors.is_empty() && blocked.contains(Path::new(SOURCE)));
    assert!(receipt(root)?.is_file());
    assert_eq!(fs::read(root.join(SOURCE))?, before);
    assert_eq!(fs::read_to_string(root.join(DESTINATION))?, edited);
    Ok(())
}

#[test]
fn retry_after_an_unreadable_destination_keeps_the_interrupted_move_recoverable() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let journal = receipt(root)?;
    let destination = fs::read(root.join(DESTINATION))?;
    fs::write(root.join(DESTINATION), "schema: 99\nentries: []\n")?;
    let mut errors = Vec::new();
    let blocked = recover(root, &mut errors, |_| false)?;
    assert!(!errors.is_empty());
    assert!(blocked.contains(Path::new(SOURCE)));
    assert!(blocked.contains(Path::new(DESTINATION)));
    assert!(root.join(SOURCE).is_file());
    assert!(journal.is_file());
    fs::write(root.join(DESTINATION), &destination)?;
    recover_clean(root)?;
    assert!(!root.join(SOURCE).exists());
    assert_eq!(fs::read(root.join(DESTINATION))?, destination);
    Ok(())
}

#[test]
fn recovery_reads_a_receipt_created_by_an_earlier_version_in_the_cache() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let legacy = root.join("cache/view-move.yaml");
    fs::create_dir_all(root.join("cache"))?;
    fs::rename(receipt(root)?, &legacy)?;
    let original = fs::read(root.join(DESTINATION))?;

    recover_clean(root)?;
    assert!(!legacy.exists());
    assert!(!root.join(SOURCE).exists());
    assert_eq!(fs::read(root.join(DESTINATION))?, original);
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
    move_entries(
        root,
        &mut files,
        Path::new(SOURCE),
        Path::new(DESTINATION),
        &[&entry],
    )?;
    assert_eq!(
        fs::metadata(root.join(DESTINATION))?.permissions().mode() & 0o777,
        0o600
    );
    Ok(())
}

#[test]
fn deletion_restores_a_view_saved_after_the_revision_check() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, b"external edit")?;
    let prior = structure::content_hash(b"original");
    assert!(remove_checked(root, Path::new(SOURCE), &prior, &[]).is_err());
    assert_eq!(fs::read(root.join(SOURCE))?, b"external edit");
    Ok(())
}

#[test]
fn whole_view_rename_requires_an_empty_destination_and_all_entries() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut view = parse(ENTRY.as_bytes())?;
    view.entries.truncate(1);
    let mut second = view.entries[0].clone();
    second.id = Some("8n2m9qx7tc".into());
    view.entries.push(second);
    let text = yaml::to_string(&view)?;
    layout::write_atomic(root, SOURCE, text.as_bytes())?;
    let mut files = scan(root)?;
    let source = Path::new(SOURCE);
    let destination = Path::new(DESTINATION);
    assert!(!move_whole_view(root, &mut files, source, destination, 1)?);
    layout::write_atomic(root, DESTINATION, b"editor save")?;
    assert!(move_whole_view(root, &mut files, source, destination, 2).is_err());
    assert_eq!(fs::read(root.join(destination))?, b"editor save");
    assert_eq!(fs::read_to_string(root.join(source))?, text);
    fs::remove_file(root.join(destination))?;
    assert!(move_whole_view(root, &mut files, source, destination, 2)?);
    assert_eq!(fs::read_to_string(root.join(destination))?, text);
    assert!(!root.join(source).exists());
    Ok(())
}

#[test]
fn grouped_moves_preserve_existing_order_and_recover_each_entry() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let source = Path::new(SOURCE);
    let destination = Path::new(DESTINATION);
    let make = |digits: &str| -> io::Result<ViewFile> {
        let mut view = parse(ENTRY.as_bytes())?;
        let template = view.entries.remove(0);
        view.entries = digits
            .chars()
            .map(|digit| {
                let mut entry = template.clone();
                entry.id = Some(format!("{digit}k2m9qx7tb"));
                entry
            })
            .collect();
        Ok(view)
    };
    let incoming = make("624")?;
    let existing = make("531")?;
    let mut expected = existing.clone();
    for entry in &incoming.entries {
        expected.insert_by_id(entry.clone());
    }
    layout::write_atomic(root, source, yaml::to_string(&incoming)?.as_bytes())?;
    layout::write_atomic(root, destination, yaml::to_string(&existing)?.as_bytes())?;
    let mut files = scan(root)?;
    let entries: Vec<_> = incoming.entries.iter().collect();
    fs::write(
        root.join(source),
        yaml::to_string(&incoming)? + "# changed\n",
    )?;
    assert!(move_entries(root, &mut files, source, destination, &entries).is_err());
    assert_eq!(scan(root)?[destination].view, expected);
    assert_eq!(scan(root)?[source].view, incoming);
    for _ in 0..2 {
        recover_clean(root)?;
        assert!(pending_endpoints(root)?.is_empty());
        assert_eq!(scan(root)?[destination].view, expected);
        assert!(!root.join(source).exists());
    }
    Ok(())
}

#[test]
fn grouped_moves_keep_one_merge_and_one_remainder_per_file() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let third = "views/third.md/markdown-task.yaml";
    let paths = [SOURCE, DESTINATION, third];
    for (i, path) in paths.iter().enumerate() {
        let mut view = parse_view(Path::new(path), ENTRY.as_bytes())?;
        let mut entry = view.entries[0].clone();
        view.entries[0].id = Some(format!("4k2m9qx7t{i}"));
        entry.id = Some(format!("5k2m9qx7t{i}"));
        view.entries.push(entry);
        layout::write_atomic(root, path, serialize(&view, MAX_SOURCE_BYTES)?.as_bytes())?;
    }
    let mut files = scan(root)?;
    let mut arrivals = BTreeMap::<PathBuf, Vec<_>>::new();
    for (i, path) in paths.iter().enumerate() {
        for (j, entry) in files[Path::new(path)].view.entries.iter().enumerate() {
            let dest = paths[(i + j + 1) % paths.len()];
            arrivals
                .entry(dest.into())
                .or_default()
                .push((PathBuf::from(path), entry.clone()));
        }
    }
    let mut batches = Batch::prepare(&files, &BTreeMap::new(), arrivals)?;
    assert_eq!(batches.len(), 1);
    let batch = batches.pop().expect("connected moves");
    assert_eq!(batch.writes().count(), 2 * paths.len());
    batch.publish(root, &mut files, MAX_SOURCE_BYTES)?;
    let published = scan(root)?;
    for (i, path) in paths.iter().enumerate() {
        let ids = published[Path::new(path)]
            .view
            .entries
            .iter()
            .map(|e| e.id.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                Some(format!("4k2m9qx7t{}", (i + 2) % 3)),
                Some(format!("5k2m9qx7t{}", (i + 1) % 3))
            ]
        );
    }
    assert!(fs::read_dir(root.join(".view-moves"))?.next().is_none());
    Ok(())
}
