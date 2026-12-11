use std::fs;
use std::io;

use super::*;

fn module_edit() -> io::Result<(tempfile::TempDir, PreparedWorkspaceEdit, Project)> {
    let (dir, mut edit, project) = super::tests::project_fixture()?;
    fs::create_dir_all(dir.path().join("old/empty/deeper"))?;
    fs::write(dir.path().join("old/child.rs"), b"fn keep() {}")?;
    edit.moves = vec![
        ReviewedMove {
            from: "a.rs".into(),
            to: "module.rs".into(),
        },
        ReviewedMove {
            from: "old".into(),
            to: "new".into(),
        },
    ];
    edit.revisions = WorkspaceSnapshot::capture(&project, "resolver", &|| true)?.revisions();
    (edit.move_directories, edit.move_sources) =
        review_moves(dir.path(), &edit.moves, &edit.revisions.files, &|| true)?;
    Ok((dir, edit, project))
}

#[test]
fn recovers_a_file_move_before_its_checkpoint_then_moves_an_entire_directory() -> io::Result<()> {
    let (dir, edit, project) = module_edit()?;
    let root = dir.path();
    let mut durable = Progress::default();
    let err = publish(
        root,
        &edit,
        &|| true,
        |p| {
            if p.completed == edit.files.len() + 1 && p.move_identities.len() == 1 {
                return Err(io::Error::other("simulated crash after rename"));
            }
            durable = p.clone();
            Ok(())
        },
        |inputs| inputs.verify(&project, "resolver", &|| true),
    )
    .expect_err("crash");
    assert!(may_have_written(&err));
    assert_eq!(fs::read(root.join("module.rs"))?, b"new");
    assert!(!root.join("a.rs").exists());
    assert!(root.join("old/empty/deeper").is_dir());
    durable.settle_capture(root, false, |_| Ok(()))?;
    ApprovedPublication::inspect(root, &edit, &durable, &|| true)?.finish(
        &|| true,
        |p| {
            durable = p.clone();
            Ok(())
        },
        |inputs| {
            assert_eq!(inputs.moved, 1);
            inputs.verify(&project, "resolver", &|| true)
        },
    )?;
    assert_eq!(fs::read(root.join("new/child.rs"))?, b"fn keep() {}");
    assert!(root.join("new/empty/deeper").is_dir());
    assert!(!root.join("old").exists());
    ApprovedPublication::inspect(root, &edit, &durable, &|| true)?.finish(
        &|| true,
        |_| Err(io::Error::other("unexpected repeat publication")),
        |_| Err(io::Error::other("unexpected recheck")),
    )?;
    assert!(applied_summary(&edit).contains("applied move old → new"));

    fs::rename(root.join("module.rs"), root.join("a.rs"))?;
    assert!(ApprovedPublication::inspect(root, &edit, &durable, &|| true).is_err());
    assert_eq!(fs::read(root.join("a.rs"))?, b"new");
    assert!(!root.join("module.rs").exists());
    Ok(())
}

#[test]
fn move_conflicts_preserve_destinations_and_descendants() -> io::Result<()> {
    for changed in ["occupied", "new child", "empty directory"] {
        let (dir, edit, project) = module_edit()?;
        let root = dir.path();
        match changed {
            "occupied" => fs::write(root.join("module.rs"), b"independent")?,
            "new child" => fs::write(root.join("old/extra"), b"independent")?,
            _ => fs::create_dir(root.join("old/extra"))?,
        }
        let err = publish(
            root,
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )
        .expect_err("unreviewed move");
        assert!(!may_have_written(&err));
        assert_eq!(fs::read(root.join("a.rs"))?, b"old");
        if changed == "occupied" {
            assert_eq!(fs::read(root.join("module.rs"))?, b"independent");
        }
        assert!(!root.join("new").exists());
    }
    Ok(())
}

#[test]
fn destination_created_after_move_intent_is_preserved() -> io::Result<()> {
    for during_capture in [false, true] {
        let (dir, edit, project) = module_edit()?;
        let root = dir.path();
        let mut durable = Progress::default();
        let err = publish(
            root,
            &edit,
            &|| true,
            |p| {
                durable = p.clone();
                if p.capture.is_some()
                    && p.move_identities.is_empty()
                    && root.join("a.rs").exists() != during_capture
                {
                    fs::write(root.join("module.rs"), b"external")?;
                }
                Ok(())
            },
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )
        .expect_err("destination appeared");
        assert!(may_have_written(&err));
        assert_eq!(root.join("a.rs").exists(), !during_capture);
        assert!(err.to_string().contains("skipped move old → new"));
        durable.settle_capture(root, false, |_| Ok(()))?;
        assert_eq!(fs::read(root.join("a.rs"))?, b"new");
        assert_eq!(fs::read(root.join("module.rs"))?, b"external");
        assert!(ApprovedPublication::inspect(root, &edit, &durable, &|| true).is_err());
    }
    Ok(())
}

#[test]
fn captures_restore_before_rechecking_authority_or_withdrawing() -> io::Result<()> {
    for withdrawing in [false, true] {
        let (dir, edit, project) = module_edit()?;
        let root = dir.path();
        let mut durable = Progress::default();
        let mut captures = 0;
        let err = publish(
            root,
            &edit,
            &|| true,
            |p| {
                if p.capture.is_some() {
                    captures += 1;
                    if captures == 2 {
                        return Err(io::Error::other("crash with object in staging"));
                    }
                }
                durable = p.clone();
                Ok(())
            },
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )
        .expect_err("crash");
        assert!(may_have_written(&err));
        assert!(!root.join("a.rs").exists());
        assert!(!root.join("module.rs").exists());
        fs::remove_dir_all(root.join(".ardent/cache"))?;
        fs::write(root.join("a.rs"), "intervening source")?;
        assert!(
            durable
                .settle_capture(root, withdrawing, |_| Ok(()))
                .is_err()
        );
        assert_eq!(fs::read(root.join("a.rs"))?, b"intervening source");
        fs::remove_file(root.join("a.rs"))?;
        durable.settle_capture(root, withdrawing, |_| Ok(()))?;
        assert_eq!(fs::read(root.join("a.rs"))?, b"new");
        if !withdrawing {
            ApprovedPublication::inspect(root, &edit, &durable, &|| true)?.finish(
                &|| true,
                |_| Ok(()),
                |inputs| inputs.verify(&project, "resolver", &|| true),
            )?;
            assert!(root.join("module.rs").exists());
        }
    }
    Ok(())
}

#[test]
fn case_only_moves_preserve_the_requested_spelling() -> io::Result<()> {
    let (dir, mut edit, project) = module_edit()?;
    edit.moves[0].to = "A.rs".into();
    let root = dir.path();
    publish(
        root,
        &edit,
        &|| true,
        |_| Ok(()),
        |inputs| inputs.verify(&project, "resolver", &|| true),
    )?;
    let names = fs::read_dir(root)?
        .map(|e| e.map(|e| e.file_name()))
        .collect::<io::Result<Vec<_>>>()?;
    assert!(names.iter().any(|name| name == "A.rs"));
    assert!(!names.iter().any(|name| name == "a.rs"));
    Ok(())
}

#[test]
fn replacing_a_move_source_or_parent_with_the_same_contents_requires_review() -> io::Result<()> {
    for replace_parent in [false, true] {
        let (dir, mut edit, project) = module_edit()?;
        let root = dir.path();
        let outside = tempfile::tempdir()?;
        if replace_parent {
            edit.moves[1] = ReviewedMove {
                from: "old/child.rs".into(),
                to: "old/another.rs".into(),
            };
            (edit.move_directories, edit.move_sources) =
                review_moves(root, &edit.moves, &edit.revisions.files, &|| true)?;
            fs::rename(root.join("old"), outside.path().join("old"))?;
            fs::create_dir(root.join("old"))?;
            for entry in ["child.rs", "empty"] {
                fs::rename(
                    outside.path().join("old").join(entry),
                    root.join("old").join(entry),
                )?;
            }
        } else {
            fs::rename(root.join("a.rs"), outside.path().join("original"))?;
            fs::write(root.join("a.rs"), b"old")?;
        }
        let error = publish(
            root,
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )
        .expect_err("substituted source or parent");
        assert!(error.to_string().contains("replaced"), "{error}");
        assert!(!may_have_written(&error));
        for file in ["a.rs", "b.rs", "c.rs"] {
            assert_eq!(fs::read(root.join(file))?, b"old");
        }
    }
    Ok(())
}
