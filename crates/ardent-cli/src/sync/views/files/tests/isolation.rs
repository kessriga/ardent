use super::*;
use crate::sync::{Report, Run, views};

const SIBLING: &str = "views/other.md/markdown-task.yaml";

fn sync_views(root: &Path) -> io::Result<Report> {
    let mut report = Report::default();
    views::sync(
        root,
        &[],
        &mut [],
        &HashSet::new(),
        &[],
        &Run::Once,
        &mut report,
    )?;
    Ok(report)
}

fn stage_sibling(root: &Path) -> io::Result<()> {
    let mut view = parse(ENTRY.as_bytes())?;
    view.entries[0].id = Some("8n2m9qx7tc".into());
    view.entries[0].created = None;
    layout::write_atomic(root, SIBLING, yaml::to_string(&view)?.as_bytes())
}

fn assert_sibling_repaired(root: &Path) -> TestResult {
    let sibling = parse(&fs::read(root.join(SIBLING))?)?;
    let [entry] = sibling.entries.as_slice() else {
        return Err("expected one entry in the unrelated view".into());
    };
    assert_eq!(entry.id.as_deref(), Some("8n2m9qx7tc"));
    assert!(
        entry.created.is_some(),
        "unrelated entry still lacks a timestamp"
    );
    Ok(())
}

#[test]
fn deleting_cache_after_an_interrupted_move_keeps_exactly_one_original_entry() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let original = fs::read(root.join(DESTINATION))?;
    layout::write_atomic(root, "cache/disposable", b"")?;
    fs::remove_dir_all(root.join("cache"))?;

    let report = sync_views(root)?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    assert!(!root.join(SOURCE).exists());
    assert_eq!(fs::read(root.join(DESTINATION))?, original);
    assert_eq!(scan(root)?.len(), 1);
    Ok(())
}

#[test]
fn an_edited_copy_stays_in_conflict_until_the_reader_resolves_it() -> TestResult {
    for edited in [SOURCE, DESTINATION] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        interrupt_move(root)?;
        let journal = receipt(root)?;
        let original = fs::read_to_string(root.join(edited))?;
        let changed = original.replace("2026-12-01", "2027-01-01");
        assert_ne!(original, changed);
        fs::write(root.join(edited), &changed)?;
        let source = fs::read(root.join(SOURCE))?;
        let destination = fs::read(root.join(DESTINATION))?;
        stage_sibling(root)?;
        for _ in 0..2 {
            layout::write_atomic(root, "cache/disposable", b"")?;
            fs::remove_dir_all(root.join("cache"))?;
            let report = sync_views(root)?;
            assert!(
                report.errors.iter().any(|e| e.contains("4k2m9qx7tb")),
                "{:?}",
                report.errors
            );
            assert!(journal.exists());
            assert_eq!(fs::read(root.join(SOURCE))?, source);
            assert_eq!(fs::read(root.join(DESTINATION))?, destination);
            assert_sibling_repaired(root)?;
        }
        // An edit to the second copy leaves neither digest in the receipt.
        let other = if edited == SOURCE {
            DESTINATION
        } else {
            SOURCE
        };
        let other_original = fs::read_to_string(root.join(other))?;
        let other_changed = other_original.replace("2026-12-01", "2028-01-01");
        fs::write(root.join(other), &other_changed)?;
        assert!(!sync_views(root)?.errors.is_empty());
        assert!(journal.exists());
        assert_eq!(fs::read_to_string(root.join(edited))?, changed);
        assert_eq!(fs::read_to_string(root.join(other))?, other_changed);
        fs::write(root.join(other), other_original)?;
        fs::write(root.join(edited), original)?;
        for _ in 0..2 {
            assert!(sync_views(root)?.errors.is_empty());
            assert!(!root.join(SOURCE).exists() && !journal.exists());
            assert_eq!(
                parse(&fs::read(root.join(DESTINATION))?)?,
                parse(ENTRY.as_bytes())?
            );
        }
    }
    Ok(())
}

#[test]
fn malformed_pending_destination_preserves_both_copies_and_repairs_unrelated_view() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    interrupt_move(root)?;
    let other_source = "views/old.md/markdown-task.yaml";
    let other_destination = "views/new.md/markdown-task.yaml";
    let other = ENTRY.replace("4k2m9qx7tb", "9n2m9qx7td");
    interrupt_entry(root, other_source, other_destination, &other)?;
    let other_original = fs::read(root.join(other_destination))?;
    let source = fs::read(root.join(SOURCE))?;
    let destination = fs::read(root.join(DESTINATION))?;
    let unsupported = b"schema: 99\nentries: []\n";
    fs::write(root.join(DESTINATION), unsupported)?;
    stage_sibling(root)?;

    let report = sync_views(root)?;
    assert!(
        report
            .errors
            .iter()
            .any(|error| error.replace('\\', "/").contains(DESTINATION)),
        "{:?}",
        report.errors
    );
    assert_eq!(fs::read(root.join(SOURCE))?, source);
    assert_eq!(fs::read(root.join(DESTINATION))?, unsupported);
    assert!(!root.join(other_source).exists());
    assert_eq!(fs::read(root.join(other_destination))?, other_original);
    assert_sibling_repaired(root)?;

    fs::write(root.join(DESTINATION), &destination)?;
    assert!(sync_views(root)?.errors.is_empty());
    assert!(!root.join(SOURCE).exists());
    assert_eq!(fs::read(root.join(DESTINATION))?, destination);
    Ok(())
}

#[test]
fn case_only_rename_preserves_a_blocked_move_participant() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut view = parse(ENTRY.as_bytes())?;
    view.entries[0].created = None;
    interrupt_entry(root, SOURCE, DESTINATION, &yaml::to_string(&view)?)?;
    let original = fs::read(root.join(SOURCE))?;
    fs::write(root.join(DESTINATION), "schema: 99\nentries: []\n")?;
    let tracked = [TrackedFile {
        path: "Notes.md".into(),
        format: 0,
    }];
    let mut report = Report::default();
    views::sync(
        root,
        &tracked,
        &mut [],
        &HashSet::new(),
        &[],
        &Run::Once,
        &mut report,
    )?;
    assert!(!report.errors.is_empty());
    assert_eq!(fs::read(root.join(SOURCE))?, original);
    Ok(())
}

#[test]
fn oversized_rewrite_preserves_previous_file_and_accepts_exact_limit() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = Path::new(SOURCE);
    layout::write_atomic(root, path, ENTRY.as_bytes())?;
    let mut files = scan(root)?;
    let stored = files.get_mut(path).ok_or("missing view")?;
    let previous = stored.digest.clone();
    let mut view = stored.view.clone();
    view.entries[0].anchor.link.path = "notes.md#changed".into();
    let text = yaml::to_string(&view)?;

    assert!(
        stored
            .save_checked(root, path, view.clone(), text.len() - 1, || Ok(()))
            .is_err()
    );
    assert_eq!(fs::read_to_string(root.join(path))?, ENTRY);
    assert_eq!(stored.digest, previous);
    assert_eq!(stored.view, parse(ENTRY.as_bytes())?);

    stored.save_checked(root, path, view.clone(), text.len(), || Ok(()))?;
    assert_eq!(fs::read_to_string(root.join(path))?, text);
    assert_eq!(stored.view, view);
    Ok(())
}

#[cfg(unix)]
#[test]
fn unreadable_subdirectory_leaves_its_views_intact_and_repairs_readable_sibling() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    stage_sibling(root)?;
    let source_dir = root.join("views/notes.md");
    let original = fs::metadata(&source_dir)?.permissions();
    fs::set_permissions(&source_dir, fs::Permissions::from_mode(0o000))?;
    let denied = fs::read_dir(&source_dir).is_err();
    let sync = sync_views(root);
    fs::set_permissions(&source_dir, original)?;
    let report = sync?;
    if denied {
        assert!(
            report
                .errors
                .iter()
                .any(|error| error.contains("views/notes.md")),
            "{:?}",
            report.errors
        );
    }
    assert_sibling_repaired(root)?;
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    Ok(())
}

#[test]
fn oversized_merge_keeps_both_views_and_creates_no_pending_move() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let existing = ENTRY.replace("4k2m9qx7tb", "8n2m9qx7tc");
    layout::write_atomic(root, SOURCE, ENTRY.as_bytes())?;
    layout::write_atomic(root, DESTINATION, existing.as_bytes())?;
    let mut files = scan(root)?;
    let entry = files[Path::new(SOURCE)].view.entries[0].clone();
    let limit = yaml::to_string(&files[Path::new(DESTINATION)].view)?.len();
    let err = moves::move_with_limit(
        root,
        &mut files,
        Path::new(SOURCE),
        Path::new(DESTINATION),
        &[&entry],
        limit,
    )
    .expect_err("both entries together exceed the limit");
    assert!(err.to_string().contains("exceeds"));
    assert_eq!(fs::read_to_string(root.join(SOURCE))?, ENTRY);
    assert_eq!(fs::read_to_string(root.join(DESTINATION))?, existing);
    assert!(!root.join(".view-moves").exists());
    Ok(())
}

#[cfg(windows)]
#[test]
fn rewriting_a_view_preserves_access_to_the_shared_temporary_directory() -> TestResult {
    use crate::windows_access;

    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let path = Path::new(SOURCE);
    layout::write_atomic(root, path, ENTRY.as_bytes())?;
    let access = |setup: &str| -> io::Result<Vec<u8>> {
        let script = format!(
            r#"
            $ErrorActionPreference = 'Stop'
            $tmp = [IO.DirectoryInfo]::new($env:ARDENT_TEST_TMP)
            $view = [IO.FileInfo]::new($env:ARDENT_TEST_VIEW)
            {setup}
            $tmp.GetAccessControl().GetSecurityDescriptorSddlForm('Access')
            $acl = $view.GetAccessControl()
            $aces = $acl.GetSecurityDescriptorSddlForm('Access') -creplace '^D:(?:AI|AR|P)*', ''
            "$($acl.AreAccessRulesProtected):$aces"
            "#
        );
        let output = windows_access::powershell(&script)?
            .env("ARDENT_TEST_TMP", root.join("cache/tmp"))
            .env("ARDENT_TEST_VIEW", root.join(path))
            .output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(output.stdout)
    };
    let before = access(
        r#"
        $guests = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-546')
        $acl = $tmp.GetAccessControl()
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($guests, 'WriteAttributes', 'Deny'))
        $tmp.SetAccessControl($acl)
        $acl = $view.GetAccessControl()
        $acl.AddAccessRule([Security.AccessControl.FileSystemAccessRule]::new($guests, 'WriteData', 'Deny'))
        $view.SetAccessControl($acl)
        "#,
    )?;
    let mut files = scan(root)?;
    let stored = files.get_mut(path).ok_or("missing view")?;
    let mut updated = stored.view.clone();
    updated.entries[0].anchor.link.path = "notes.md#changed".into();
    stored.save(root, path, updated.clone())?;

    assert_eq!(parse(&fs::read(root.join(path))?)?, updated);
    assert_eq!(access("")?, before);
    Ok(())
}
