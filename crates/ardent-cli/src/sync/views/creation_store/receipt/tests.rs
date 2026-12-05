use std::fs;
use std::io;
use std::path::Path;

use ardent_core::layout::ARDENT_DIR;
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{FieldValue, ViewFile};
use tempfile::TempDir;

use super::{RECEIPT, StoredInitialization, parse, recover, require_settled, view_path};

const FILE: &str = "C#.rs";
const OLD: &[u8] = b"struct State {}";
const NEW: &[u8] = b"struct State { count: u32 }";

fn staged() -> io::Result<TempDir> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    fs::create_dir(root.join(ARDENT_DIR))?;
    fs::write(root.join(FILE), OLD)?;
    stage(root)?;
    Ok(project)
}

fn stage(root: &Path) -> io::Result<()> {
    let entry = ViewFile::from_yaml(
        r"schema: 1
entries:
  - anchor: {path: 'C\#.rs#struct State/count', fingerprint: '0123456789abcdef', status: confirmed}
    fields: {root.audit.rank: 2}
",
    )
    .map_err(io::Error::other)?;
    let draft = StoredInitialization {
        before: None,
        bytes: Vec::new(),
        additions: entry.entries.clone(),
        draft: entry,
        digest: String::new(),
    };
    draft.stage(root, FILE, OLD, NEW).map(|_| ())
}

fn view(root: &Path) -> std::path::PathBuf {
    root.join(ARDENT_DIR).join(view_path(FILE, TAG_VIEW))
}

#[test]
fn interruption_before_source_publication_discards_the_intent() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    assert!(require_settled(root).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(root.join(ARDENT_DIR).join(RECEIPT))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
    recover(root)?;
    require_settled(root)?;
    assert_eq!(fs::read(root.join(FILE))?, OLD);
    assert!(!view(root).exists());
    Ok(())
}

#[test]
fn recovery_after_either_write_finishes_the_same_entry_once() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    let receipt_path = root.join(ARDENT_DIR).join(RECEIPT);
    let receipt = fs::read(&receipt_path)?;
    fs::write(root.join(FILE), NEW)?;
    recover(root)?;
    let saved = fs::read(view(root))?;
    let result = parse(&saved)?;
    assert_eq!(result.entries.len(), 1);
    assert_eq!(
        result.entries[0].fields["root.audit.rank"],
        FieldValue::Integer(2)
    );
    assert!(result.entries[0].id.is_some());
    assert!(result.entries[0].created.is_some());
    // Reproduce a crash after the view was persisted, before journal cleanup.
    fs::write(&receipt_path, receipt)?;
    recover(root)?;
    recover(root)?;
    assert_eq!(fs::read(view(root))?, saved);
    assert_eq!(fs::read(root.join(FILE))?, NEW);
    require_settled(root)
}

#[test]
fn recovery_preserves_intervening_edits_and_the_pending_intent() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    fs::write(root.join(FILE), b"unrelated source edit")?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(root.join(FILE))?, b"unrelated source edit");
    assert!(!view(root).exists());
    fs::write(root.join(FILE), NEW)?;
    let sidecar = view(root);
    fs::create_dir_all(
        sidecar
            .parent()
            .ok_or_else(|| io::Error::other("missing parent"))?,
    )?;
    fs::write(&sidecar, b"unrelated view edit")?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(&sidecar)?, b"unrelated view edit");
    assert_eq!(fs::read(root.join(FILE))?, NEW);
    assert!(require_settled(root).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unwritable_tag_directory_refuses_staging_before_the_source_write() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR).join("views").join(FILE);
    fs::create_dir_all(&dir)?;
    fs::write(root.join(FILE), OLD)?;
    let original = fs::metadata(&dir)?.permissions();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555))?;
    // A privileged test runner can still create files here.
    let writable = tempfile::tempfile_in(&dir).is_ok();
    let result = if writable { Ok(()) } else { stage(root) };
    fs::set_permissions(&dir, original)?;
    if !writable {
        assert!(result.is_err());
        require_settled(root)?;
        assert!(!view(root).exists());
        assert_eq!(fs::read(root.join(FILE))?, OLD);
    }
    Ok(())
}
