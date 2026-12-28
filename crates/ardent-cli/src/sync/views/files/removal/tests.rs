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
    let private = receipt.removal.capture(root, &file)?;
    receipt.removal.retire(
        &private,
        &file,
        &structure::content_hash(b"before"),
        &file.metadata()?,
    )?;
    drop(file);
    drop(private);
    finished(root)?;
    finished(root)?;
    assert!(!root.join(VIEW).exists());
    Ok(())
}

#[test]
#[cfg(unix)]
fn saves_through_an_open_file_survive_verification_and_unlink() -> io::Result<()> {
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    layout::write_atomic(root, VIEW, b"before")?;
    let mut editor = File::options().write(true).open(root.join(VIEW))?;
    let expected = structure::content_hash(b"before");
    let result = take(root, Path::new(VIEW), &expected, |dir, name| {
        assert_eq!(read_regular(dir, name)?, b"before");
        editor.write_all(b"edited")
    });
    assert!(result.is_err());
    finished(root)?;
    assert_eq!(fs::read(root.join(VIEW))?, b"edited");
    let (receipt, file) = prepare(root)?;
    let private = receipt.removal.capture(root, &file)?;
    let path = private.pinned_path()?;
    fs::write(path.join(ORIGINAL), b"late")?;
    receipt
        .removal
        .retire(&private, &file, &expected, &file.metadata()?)
        .expect_err("open file changed");
    assert!(!path.join(ORIGINAL).exists());
    finished(root)?;
    assert_eq!(fs::read(root.join(VIEW))?, b"late");
    Ok(())
}
