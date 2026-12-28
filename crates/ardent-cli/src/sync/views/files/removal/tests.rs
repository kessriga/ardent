use super::*;

const VIEW: &str = "views/book.md/links.yaml";

fn prepare(root: &Path) -> io::Result<(Record, File)> {
    layout::write_atomic(root, VIEW, b"before")?;
    let path = Path::new(VIEW);
    let (parent, name) = parts(path)?;
    let parent = Directory::open(root, parent)?;
    let file = parent.open_entry(name)?;
    Ok((Record::prepare(root, path, &parent, &file)?, file))
}

fn finished(root: &Path) -> io::Result<()> {
    recover(root)?;
    require_settled(root)?;
    assert_eq!(fs::read_dir(root.join(WORKSPACE_MOVES_DIR))?.count(), 0);
    Ok(())
}

#[test]
fn recover_before_capture_after_capture_and_after_restore() -> io::Result<()> {
    for step in 0..=2 {
        let project = tempfile::tempdir()?;
        let root = project.path().join(layout::ARDENT_DIR);
        fs::create_dir(&root)?;
        let (receipt, file) = prepare(&root)?;
        let removal = &receipt.removal;
        assert!(require_settled(&root).is_err());
        if step >= 1 {
            removal.capture(&root, &file)?;
        }
        drop(file);
        if step >= 1 {
            fs::write(root.join(&removal.stage).join(ORIGINAL), b"changed")?;
        }
        if step == 2 {
            removal.restore(&root)?;
        }
        fs::remove_dir_all(root.join("cache"))?;
        crate::sync::views::reorder::recover(project.path())?;
        assert_eq!(
            fs::read_to_string(root.join(VIEW))?,
            if step == 0 { "before" } else { "changed" }
        );
        assert_eq!(
            FileIdentity::read(&File::open(root.join(VIEW))?)?,
            removal.original
        );
        finished(&root)?;
    }
    Ok(())
}

#[test]
fn occupied_path_and_replaced_parent_keep_the_capture_for_retry() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    receipt.removal.capture(root, &file)?;
    drop(file);
    let saved = root.join(&receipt.removal.stage).join(ORIGINAL);
    fs::write(root.join(VIEW), b"editor")?;
    let error = recover(root).expect_err("occupied source");
    assert!(error.get_ref().is_some_and(|e| e.is::<RecoveryRequired>()));
    assert_eq!(fs::read(root.join(VIEW))?, b"editor");
    assert_eq!(fs::read(&saved)?, b"before");
    fs::rename(root.join("views"), root.join("elsewhere"))?;
    fs::create_dir_all(root.join("views/book.md"))?;
    assert!(recover(root).is_err());
    assert!(!root.join(VIEW).exists());
    assert_eq!(fs::read(&saved)?, b"before");
    fs::rename(root.join("views"), root.join("new"))?;
    fs::rename(root.join("elsewhere"), root.join("views"))?;
    fs::rename(root.join(VIEW), root.join("editor"))?;
    finished(root)?;
    assert_eq!(fs::read(root.join(VIEW))?, b"before");
    Ok(())
}

#[test]
fn damaged_record_or_missing_unverified_file_cannot_complete_a_removal() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    receipt.removal.capture(root, &file)?;
    drop(file);
    let saved = root.join(&receipt.removal.stage).join(ORIGINAL);
    let text = fs::read_to_string(root.join(record()))?;
    fs::write(
        root.join(record()),
        text.replace("links.yaml", "tasks.yaml"),
    )?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(&saved)?, b"before");
    fs::write(root.join(record()), text)?;
    fs::rename(&saved, root.join("saved"))?;
    assert!(recover(root).is_err());
    fs::write(&saved, b"other")?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(&saved)?, b"other");
    assert!(!root.join(VIEW).exists());
    assert!(require_settled(root).is_err());
    Ok(())
}

#[test]
fn interrupted_after_verified_unlink_finishes_once() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    receipt.removal.capture(root, &file)?;
    receipt.retire(root, &file, &structure::content_hash(b"before"), &[])?;
    drop(file);
    finished(root)?;
    finished(root)?;
    assert!(!root.join(VIEW).exists());
    Ok(())
}

#[test]
fn replacing_save_before_capture_cancels_the_unused_record() -> io::Result<()> {
    for interrupted in [false, true] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let (receipt, file) = prepare(root)?;
        layout::write_atomic(root, VIEW, b"saved by editor")?;
        if interrupted {
            drop(file);
        } else {
            let error = receipt
                .execute(root, file, &structure::content_hash(b"before"), &[])
                .expect_err("file replaced");
            assert!(!error.get_ref().is_some_and(|e| e.is::<RecoveryRequired>()));
            require_settled(root)?;
        }
        finished(root)?;
        assert_eq!(fs::read(root.join(VIEW))?, b"saved by editor");
        take(
            root,
            Path::new(VIEW),
            &structure::content_hash(b"saved by editor"),
            &[],
        )?;
        finished(root)?;
    }
    Ok(())
}

#[test]
fn a_failed_final_check_restores_the_original_file_without_copying() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    let identity = receipt.removal.original;
    let stage = root.join(&receipt.removal.stage);
    after_marker(move |_| {
        assert!(stage.join(VERIFIED).is_file());
        assert_eq!(fs::read(stage.join(ORIGINAL))?, b"before");
        Err(io::ErrorKind::StorageFull.into())
    });
    let err = receipt
        .execute(root, file, &structure::content_hash(b"before"), &[])
        .expect_err("failed verification");
    assert_eq!(err.kind(), io::ErrorKind::StorageFull);
    finished(root)?;
    assert_eq!(FileIdentity::read(&File::open(root.join(VIEW))?)?, identity);
    Ok(())
}

#[test]
fn earlier_saved_late_edits_still_recover() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    receipt.removal.capture(root, &file)?;
    drop(file);
    let private = root.join(&receipt.removal.stage);
    fs::write(private.join(VERIFIED), b"")?;
    fs::remove_file(private.join(ORIGINAL))?;
    fs::write(private.join(LATE), b"saved")?;
    finished(root)?;
    assert_eq!(fs::read(root.join(VIEW))?, b"saved");
    Ok(())
}

#[test]
#[cfg(unix)]
fn saves_through_an_open_file_keep_the_original_and_its_permissions() -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    let identity = receipt.removal.original;
    fs::set_permissions(root.join(VIEW), fs::Permissions::from_mode(0o640))?;
    let mut editor = File::options().write(true).open(root.join(VIEW))?;
    after_read(move |root| {
        assert!(!root.join(VIEW).exists());
        editor.write_all(b"edited")
    });
    let result = receipt.execute(root, file, &structure::content_hash(b"before"), &[]);
    assert!(result.is_err());
    finished(root)?;
    assert_eq!(fs::read(root.join(VIEW))?, b"edited");
    let restored = File::open(root.join(VIEW))?;
    assert_eq!(FileIdentity::read(&restored)?, identity);
    assert_eq!(restored.metadata()?.permissions().mode() & 0o777, 0o640);
    Ok(())
}

#[test]
fn rechecks_the_first_destination_after_reading_the_last() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let (receipt, file) = prepare(root)?;
    let first = Path::new("views/one.md/links.yaml");
    let last = Path::new("views/two.md/links.yaml");
    layout::write_atomic(root, first, b"one")?;
    layout::write_atomic(root, last, b"two")?;
    let destinations = [
        Destination::contents(first, "one", None),
        Destination::contents(last, "two", None),
    ];
    after_read(move |root| layout::write_atomic(root, first, b"new"));
    let error = receipt
        .execute(
            root,
            file,
            &structure::content_hash(b"before"),
            &destinations,
        )
        .expect_err("the first destination was replaced");
    assert!(error.to_string().contains("one.md"), "{error}");
    assert_eq!(fs::read(root.join(VIEW))?, b"before");
    assert_eq!(fs::read(root.join(first))?, b"new");
    assert_eq!(fs::read(root.join(last))?, b"two");
    finished(root)
}
