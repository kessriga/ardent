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
    let saved = load(root)?.expect("pending approval");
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
fn interruptions_during_mint_and_clear_converge_without_replay() -> io::Result<()> {
    let (dir, request) = fixture()?;
    let root = dir.path();
    let private = PrivateApproval::create(root)?;
    let bytes = yaml::to_string(&Record {
        schema: 1,
        request: &request,
    })?;
    let digest = blake3::hash(bytes.as_bytes());
    private.write(Phase::Preparing, digest)?;
    assert!(load(root)?.is_none());
    private.write(Phase::Preparing, digest)?;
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
    private.write(Phase::Settled, digest)?;
    assert!(load(root)?.is_none());
    assert!(!record(root).try_exists()?);
    assert!(private.read()?.is_none());
    private.write(Phase::Settled, digest)?;
    assert!(load(root)?.is_none());
    assert!(private.read()?.is_none());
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
