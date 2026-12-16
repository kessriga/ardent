use super::*;
use ardent_core::structure;
use serde_json::json;

fn fixture() -> io::Result<(tempfile::TempDir, WorkspaceRequest)> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join(layout::ARDENT_DIR))?;
    let request = serde_json::from_value(json!({
        "edit": {
            "files": {"a.rs": {"before": "b2xk", "after": "bmV3"}},
            "result_path": "a.rs#new", "replacements": [{
                "file": "a.rs", "node": null, "start": 0, "end": 3,
                "line": 1, "column": 1, "old": "old", "new": "new"
            }],
            "revisions": {"files": {"a.rs": structure::content_hash(b"old")}, "resolver": "provider",
                "project_settings": "project", "user_settings": null}
        },
        "target": "a.rs#old", "id": "test.rename", "arguments": [],
        "offer": {"id": "test.rename", "node_path": "a.rs#old", "granted_by": ["test.node"],
            "arguments": [], "result": "renamed", "enabled": true},
        "format_revision": "format"
    })).map_err(io::Error::other)?;
    Ok((dir, request))
}

fn record(root: &Path) -> PathBuf {
    root.join(layout::ARDENT_DIR).join(RECORD)
}

#[test]
fn round_trips_authenticates_and_consumes_one_approval() -> io::Result<()> {
    let (dir, request) = fixture()?;
    let root = dir.path();
    store(root, &request)?;
    let approved = fs::read(record(root))?;
    let (saved, _) = load(root)?.expect("pending approval");
    assert_eq!(
        serde_json::to_value(saved)?,
        serde_json::to_value(&request)?
    );
    let (other, _) = fixture()?;
    fs::write(record(other.path()), &approved)?;
    assert!(load(other.path()).is_err());
    let mut tampered = approved.clone();
    tampered.extend_from_slice(b"\n");
    fs::write(record(root), &tampered)?;
    assert!(load(root).is_err());
    assert!(clear(root).is_err());
    assert_eq!(fs::read(record(root))?, tampered);
    fs::write(record(root), &approved)?;
    clear(root)?;
    assert!(load(root)?.is_none());
    fs::write(record(root), &approved)?;
    assert!(load(root).is_err());
    Ok(())
}

#[test]
fn semantic_evidence_is_bound_to_the_private_approval() -> io::Result<()> {
    let (dir, mut request) = fixture()?;
    request.transfer = Some(serde_json::from_value(json!({
        "paths": {}, "notes": [], "original": {}, "writes": {}, "semantic_digest": "reviewed-sites"
    }))?);
    let digest = request.digest()?;
    store(dir.path(), &request)?;
    let public = fs::read_to_string(record(dir.path()))?;
    assert!(!public.contains("reviewed-sites"));
    let (mut saved, _) = load(dir.path())?.expect("private approval");
    assert_eq!(saved.digest()?, digest);
    let transfer = saved.transfer.as_mut().expect("transfer");
    assert_eq!(transfer.semantic_digest.as_deref(), Some("reviewed-sites"));
    transfer.semantic_digest = Some("additional-caller".into());
    assert_ne!(saved.digest()?, digest);
    clear(dir.path())
}

#[test]
fn yaml_like_text_round_trips_in_old_and_new_replacement_spans() -> io::Result<()> {
    use ardent_core::actions::ReviewedReplacement;
    let (dir, mut request) = fixture()?;
    let spellings = [
        "value",
        "n",
        "Y",
        "yes",
        "No",
        "ON",
        "off",
        "true",
        "null",
        "0xFF",
        "12:34",
        "2026-01-02",
        "a\r\nb",
    ];
    let mut before = String::new();
    let mut after = String::new();
    request.edit.replacements.clear();
    for (&old, &new) in spellings.iter().zip(spellings.iter().cycle().skip(1)) {
        let start = before.len();
        before.push_str(old);
        request
            .edit
            .replacements
            .push(ReviewedReplacement::from_range(
                "a.rs",
                None,
                before.as_bytes(),
                start..before.len(),
                new,
            )?);
        after.push_str(new);
        before.push('\n');
        after.push('\n');
    }
    request
        .edit
        .revisions
        .files
        .insert("a.rs".into(), structure::content_hash(before.as_bytes()));
    let file = request.edit.files.get_mut("a.rs").expect("fixture file");
    file.before = before.into_bytes();
    file.after = after.into_bytes();

    store(dir.path(), &request)?;
    let (saved, _) = load(dir.path())?.expect("pending approval");
    assert_eq!(serde_json::to_value(saved)?, serde_json::to_value(request)?);
    clear(dir.path())
}

#[test]
fn interruptions_during_mint_and_clear_converge_without_replay() -> io::Result<()> {
    let (dir, request) = fixture()?;
    let root = dir.path();
    let private = PrivateApproval::create(root)?;
    let bytes = yaml::to_string(&Record {
        schema: 1,
        request: &request,
    })?;
    let digest = blake3::hash(bytes.as_bytes());
    private.write(Phase::Preparing, digest, &Progress::default())?;
    assert!(load(root)?.is_none());
    private.write(Phase::Preparing, digest, &Progress::default())?;
    fs::write(record(root), &bytes)?;
    assert!(load(root)?.is_some());
    assert!(matches!(
        private.read()?,
        Some(Witness {
            phase: Phase::Active,
            ..
        })
    ));
    fs::remove_file(record(root))?;
    assert!(require_settled(root).is_err());
    assert!(load(root).is_err());
    assert!(store(root, &request).is_err());
    fs::write(record(root), &bytes)?;
    private.write(Phase::Settled, digest, &Progress::default())?;
    assert!(load(root)?.is_none());
    assert!(!record(root).try_exists()?);
    assert!(private.read()?.is_none());
    private.write(Phase::Settled, digest, &Progress::default())?;
    assert!(load(root)?.is_none());
    assert!(private.read()?.is_none());
    Ok(())
}

#[test]
fn restarted_approval_preserves_restored_originals_and_legacy_approvals_require_fresh_review()
-> io::Result<()> {
    use crate::sync::actions::workspace_publish::{self, ApprovedPublication};

    for legacy in [false, true] {
        let (dir, request) = fixture()?;
        let root = dir.path();
        let path = root.join("a.rs");
        fs::write(&path, b"old")?;
        let approval = store(root, &request)?;
        workspace_publish::publish(
            root,
            &request.edit,
            &|| true,
            |p| approval.checkpoint(p),
            |_| Ok(()),
        )?;
        if legacy {
            // Previous releases saved only the phase and digest.
            let name = approval
                .private
                .directory
                .pinned_path()?
                .join(&approval.private.name);
            fs::write(name, format!("active {}", approval.digest))?;
        }
        drop(approval);
        fs::write(&path, b"old")?;
        let (request, approval) = load(root)?.expect("pending approval");
        let error =
            ApprovedPublication::inspect(root, &request.edit, &approval.progress, &|| true)?
                .finish(&|| true, |p| approval.checkpoint(p), |_| Ok(()))
                .expect_err("restored original");
        assert!(error.to_string().contains("failed a.rs:1:1"));
        assert_eq!(fs::read(&path)?, b"old");
        assert!(record(root).is_file());
        abandon(root)?;
        assert!(load(root)?.is_none());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn approval_files_are_private_and_recovery_refuses_symlinks() -> io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let (dir, request) = fixture()?;
    let root = dir.path();
    store(root, &request)?;
    let private = PrivateApproval::existing(root)?.expect("approval directory");
    let path = private.directory.pinned_path()?.join(&private.name);
    assert_eq!(fs::metadata(path)?.permissions().mode() & 0o077, 0);
    assert_eq!(fs::metadata(record(root))?.permissions().mode() & 0o077, 0);
    let original = root.join("original");
    fs::rename(record(root), &original)?;
    symlink(&original, record(root))?;
    assert!(load(root).is_err());
    assert!(clear(root).is_err());
    assert!(fs::symlink_metadata(record(root))?.is_symlink());
    Ok(())
}

fn git(root: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let output = std::process::Command::new("git")
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .args(["-c", "core.fsmonitor=false"])
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).to_string(),
        ));
    }
    Ok(output.stdout)
}

#[test]
fn ignore_migration_requires_the_cache_staging_directory() -> io::Result<()> {
    let (dir, _) = fixture()?;
    let metadata = dir.path().join(layout::ARDENT_DIR);
    let rules = metadata.join(".gitignore");
    fs::write(&rules, b"/cache/\n")?;
    let missing = metadata.join("missing");
    assert!(exclusion::ensure(dir.path(), &metadata, &missing).is_err());
    assert_eq!(fs::read(rules)?, b"/cache/\n");
    Ok(())
}

#[test]
fn older_project_preserves_ignore_rules_and_git_add_skips_the_receipt() -> io::Result<()> {
    let (dir, request) = fixture()?;
    let root = dir.path();
    git(root, &["init", "-q"])?;
    let metadata = root.join(layout::ARDENT_DIR);
    let ignore = metadata.join(".gitignore");
    let original = b"# keep my rules\r\n/cache/\r\n!/visible.yaml";
    fs::write(&ignore, original)?;
    fs::write(metadata.join("visible.yaml"), "project data")?;
    require_settled(root)?;
    assert!(load(root)?.is_none());
    assert_eq!(fs::read(&ignore)?, original);

    store(root, &request)?;
    let mut expected = original.to_vec();
    expected.extend_from_slice(b"\r\n/.pending-workspace-edit.yaml\r\n/.workspace-moves/\r\n");
    assert_eq!(fs::read(&ignore)?, expected);
    let relative = ".ardent/.pending-workspace-edit.yaml";
    git(root, &["check-ignore", "-q", "--", relative])?;
    let capture = ".ardent/.workspace-moves/private/resource";
    fs::create_dir_all(root.join(".ardent/.workspace-moves/private"))?;
    fs::write(root.join(capture), "retained original")?;
    git(root, &["check-ignore", "-q", "--", capture])?;
    git(root, &["add", "-A"])?;
    assert!(git(root, &["ls-files", "--", capture])?.is_empty());
    assert!(git(root, &["ls-files", "--", relative])?.is_empty());
    assert_eq!(
        git(root, &["ls-files", "--", ".ardent/visible.yaml"])?,
        b".ardent/visible.yaml\n"
    );
    clear(root)?;
    store(root, &request)?;
    assert_eq!(fs::read(ignore)?, expected);
    clear(root)
}

fn seed_project_index(root: &Path) -> io::Result<()> {
    git(root, &["init", "-q"])?;
    let ignore = root.join(layout::ARDENT_DIR).join(".gitignore");
    fs::write(&ignore, "/cache/\n")?;
    fs::write(record(root), "previously indexed file")?;
    git(
        root,
        &["add", "-f", "--", ".ardent/.pending-workspace-edit.yaml"],
    )?;
    fs::remove_file(record(root))
}

fn assert_index_blocks_receipt(root: &Path, request: &WorkspaceRequest) -> io::Result<()> {
    let error = store(root, request).map(drop).expect_err("tracked receipt");
    assert!(error.to_string().contains("already in the Git index"));
    assert_eq!(
        fs::read(root.join(layout::ARDENT_DIR).join(".gitignore"))?,
        b"/cache/\n"
    );
    assert!(!record(root).try_exists()?);
    Ok(())
}

#[test]
fn existing_index_entry_blocks_the_receipt_without_changing_ignore_rules() -> io::Result<()> {
    let (dir, request) = fixture()?;
    seed_project_index(dir.path())?;
    assert_index_blocks_receipt(dir.path(), &request)
}

#[test]
#[ignore = "spawned by the hook environment regression"]
fn check_prepared_project_index_from_hook() -> io::Result<()> {
    let (_, request) = fixture()?;
    let root =
        std::env::var_os("ARDENT_TEST_INDEXED_WORKTREE").expect("parent supplies fixture path");
    assert_index_blocks_receipt(Path::new(&root), &request)
}

#[test]
fn hook_environment_keeps_receipt_checks_on_the_project_index() -> io::Result<()> {
    let (project, _) = fixture()?;
    seed_project_index(project.path())?;
    let foreign = tempfile::tempdir()?;
    git(foreign.path(), &["init", "-q"])?;
    let directory = foreign.path().join(".git");
    let test = format!(
        "{}::check_prepared_project_index_from_hook",
        module_path!().split_once("::").expect("test module").1
    );
    let output = std::process::Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", &test])
        .env("ARDENT_TEST_INDEXED_WORKTREE", project.path())
        .env("GIT_DIR", &directory)
        .env("GIT_WORK_TREE", foreign.path())
        .env("GIT_INDEX_FILE", directory.join("index"))
        .env("GIT_COMMON_DIR", &directory)
        .output()?;
    let result = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && result.contains("1 passed"),
        "{result}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[cfg(target_os = "macos")]
#[test]
fn receipt_has_no_inherited_access_from_a_shared_cache() -> io::Result<()> {
    use exacl::{AclEntry, Flag, Perm};
    let (dir, request) = fixture()?;
    let root = dir.path();
    let cache = layout::create_dir(&root.join(layout::ARDENT_DIR), "cache/tmp")?;
    let inherited = AclEntry::allow_group(
        "everyone",
        Perm::READ,
        Flag::FILE_INHERIT | Flag::DIRECTORY_INHERIT,
    );
    exacl::setfacl(&[&cache], &[inherited], None)?;
    let ordinary = NamedTempFile::new_in(&cache)?;
    assert!(!exacl::getfacl(ordinary.path(), None)?.is_empty());
    store(root, &request)?;
    assert!(exacl::getfacl(record(root), None)?.is_empty());
    clear(root)
}

#[cfg(windows)]
#[test]
fn published_receipt_has_a_protected_owner_only_windows_acl() -> io::Result<()> {
    let (dir, request) = fixture()?;
    let root = dir.path();
    let cache = layout::create_dir(&root.join(layout::ARDENT_DIR), "cache/tmp")?;
    let ordinary = NamedTempFile::new_in(&cache)?;
    assert!(crate::windows_access::verify_private_file(ordinary.path()).is_err());
    store(root, &request)?;
    crate::windows_access::verify_private_file(&record(root))?;
    clear(root)
}

#[test]
fn sync_explains_how_to_withdraw_when_a_move_destination_appears() -> io::Result<()> {
    use crate::sync::{self, Project, actions::workspace_publish};
    use ardent_core::actions::ReviewedMove;

    let (dir, mut request) = fixture()?;
    let root = dir.path();
    fs::write(root.join("a.rs"), b"old")?;
    request.edit.moves.push(ReviewedMove {
        from: "a.rs".into(),
        to: "b.rs".into(),
    });
    (request.edit.move_directories, request.edit.move_sources) = workspace_publish::review_moves(
        root,
        &request.edit.moves,
        &request.edit.revisions.files,
        &|| true,
    )?;
    store(root, &request)?;
    fs::write(root.join("b.rs"), b"independent")?;
    let lock = sync::lock(&root.join(layout::ARDENT_DIR))
        .map_err(|error| io::Error::other(error.to_string()))?;
    let error = sync::actions::recover_workspace(&Project::new(root), &lock, &|| true)
        .expect_err("occupied destination");
    let message = error.to_string();
    assert!(message.contains("occupied"), "{message}");
    assert!(
        message.contains("ardent action abandon-workspace-edit"),
        "{message}"
    );
    drop(lock);
    abandon(root)?;
    assert_eq!(fs::read(root.join("a.rs"))?, b"old");
    assert_eq!(fs::read(root.join("b.rs"))?, b"independent");
    Ok(())
}

#[test]
fn withdrawal_restores_a_captured_source_after_cache_and_project_receipt_loss() -> io::Result<()> {
    use crate::sync::actions::workspace_publish;
    use ardent_core::actions::ReviewedMove;
    let (dir, mut request) = fixture()?;
    let root = dir.path();
    fs::write(root.join("a.rs"), b"old")?;
    request.edit.moves = vec![ReviewedMove {
        from: "a.rs".into(),
        to: "b.rs".into(),
    }];
    (request.edit.move_directories, request.edit.move_sources) = workspace_publish::review_moves(
        root,
        &request.edit.moves,
        &request.edit.revisions.files,
        &|| true,
    )?;
    let approval = store(root, &request)?;
    let error = workspace_publish::publish(
        root,
        &request.edit,
        &|| true,
        |p| {
            approval.checkpoint(p)?;
            if !root.join("a.rs").exists() && !root.join("b.rs").exists() {
                return Err(io::Error::other("interrupted during capture"));
            }
            Ok(())
        },
        |_| Ok(()),
    )
    .expect_err("interrupted");
    assert!(
        error.to_string().contains("interrupted during capture"),
        "{error}"
    );
    drop(approval);
    fs::remove_dir_all(root.join(".ardent/cache"))?;
    fs::write(record(root), b"changed")?;
    assert!(load(root).is_err());
    abandon(root)?;
    assert_eq!(fs::read(root.join("a.rs"))?, b"new");
    assert!(!root.join("b.rs").exists());
    assert!(load(root)?.is_none());
    Ok(())
}
