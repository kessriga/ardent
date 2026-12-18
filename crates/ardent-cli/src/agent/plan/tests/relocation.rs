use super::*;
use ardent_core::view::FieldValue;
use jiff::ZonedDateTime;

#[test]
fn markdown_move_discovers_only_receiving_parents_and_checks_direct_invocations() -> io::Result<()>
{
    let original = b"# Guide\n## Usage\nText\n### Examples\n## Next\n# Local\n";
    let (dir, project) = format_project("markdown", "a.md", original)?;
    let manual = b"---\ntitle: Manual\n---\n# Manual\n";
    fs::write(dir.path().join("b.md"), manual)?;
    fs::write(dir.path().join("ignored.md"), b"# Ignored\n")?;
    fs::write(dir.path().join(".gitignore"), "ignored.md\n")?;
    let path = "a.md#Guide/Usage";
    let mut selected = project.select(path, None, Some(&|| true))?;
    let offers = selected.collect_offers(path, &|| true)?;
    let into = offers
        .workspace
        .iter()
        .find(|o| o.id == ActionId::MoveNode)
        .ok_or_else(|| io::Error::other(format!("no move on {path}")))?;
    let parents = into.arguments[1]
        .allowed_values
        .as_ref()
        .expect("eligible destinations");
    for parent in ["a.md#Local", "b.md#Manual"] {
        assert!(
            parents.contains(&FieldValue::Text(parent.into())),
            "{parents:?}"
        );
    }
    for parent in [
        "a.md#Guide",
        "a.md#Guide/Usage/Examples",
        path,
        "ignored.md#Ignored",
        "missing.md",
    ] {
        assert!(!parents.contains(&FieldValue::Text(parent.into())));
        assert!(
            selected
                .prepare_workspace(
                    &project,
                    path,
                    "move-node",
                    &["into".into(), parent.into()],
                    &Default::default(),
                    &|| true
                )
                .is_err()
        );
    }
    selected.finish_review()?;
    let args = ["into".into(), "b.md#Manual".into()];
    let ActionPreview::Complete {
        node_path,
        replacements,
        ..
    } = project.review_workspace_action(path, &offers.revision, "move-node", &args, &|| true)?
    else {
        return Err(io::Error::other("incomplete move"));
    };
    assert_eq!(node_path, "b.md#Manual/Usage");
    assert_eq!(replacements.len(), 2);
    assert_eq!(fs::read(dir.path().join("a.md"))?, original);
    assert_eq!(fs::read(dir.path().join("b.md"))?, manual);
    fs::write(dir.path().join("b.md"), b"# Renamed\n")?;
    assert!(
        project
            .review_workspace_action(path, &offers.revision, "move-node", &args, &|| true)
            .is_err()
    );
    Ok(())
}

#[test]
fn a_section_can_move_to_an_earlier_parent_or_to_a_file_root() -> io::Result<()> {
    let source = b"# First\n# Guide\n## Usage\nText\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    fs::write(dir.path().join("b.md"), b"---\ntitle: Manual\n---\n")?;
    for (path, parent, expected) in [
        ("a.md#Guide/Usage", "a.md#First", "a.md#First/Usage"),
        ("a.md#Guide", "b.md", "b.md#Guide"),
    ] {
        let mut selected = project.select(path, None, Some(&|| true))?;
        let review = selected.prepare_workspace(
            &project,
            path,
            "move-node",
            &["into".into(), parent.into()],
            &Default::default(),
            &|| true,
        )?;
        assert_eq!(review.request.edit.result_path, expected);
        selected.finish_review()?;
    }
    Ok(())
}

#[test]
fn approved_transfer_rejects_a_forged_result_and_a_late_view_change() -> io::Result<()> {
    let source = b"# Guide\n## Usage\nText\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), "# Manual\n")?;
    let path = "a.md#Guide/Usage";
    let args = ["into".into(), "b.md#Manual".into()];
    for forged in [true, false] {
        let mut selected = project.select(path, None, Some(&|| true))?;
        let mut review = selected.prepare_workspace(
            &project,
            path,
            "move-node",
            &args,
            &Default::default(),
            &|| true,
        )?;
        if forged {
            review.request.edit.result_path = "b.md#Manual".into();
        } else {
            fs::create_dir_all(root.join(".ardent/views/a.md"))?;
            fs::write(
                root.join(".ardent/views/a.md/late.yaml"),
                "schema: 1\nentries: []\n",
            )?;
        }
        assert!(
            selected
                .commit_workspace(&project, &review.request, &mut Default::default(), &|| true)
                .is_err()
        );
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n");
    }
    Ok(())
}

#[test]
fn interrupted_transfer_preserves_identical_sections_and_their_saved_references() -> io::Result<()>
{
    let source = b"# Guide\n## Same\nbody\n## Same\nbody\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), "# Manual\n")?;
    let local = root.join(".ardent/views/a.md");
    fs::create_dir_all(&local)?;
    let path = "a.md#Guide/Same.1";
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let selected = outline
        .nodes
        .iter()
        .find(|n| n.path == path)
        .expect("first section");
    let entry = format!(
        "schema: 1\nentries:\n- anchor: {{path: '{path}', fingerprint: '{}', status: confirmed}}\n  fields: {{note: 'See @[a.md#Guide/Same.2]'}}\n",
        selected.fingerprint
    );
    fs::write(local.join("note.yaml"), &entry)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(local.join("note.yaml"), fs::Permissions::from_mode(0o600))?;
    }
    let (_, revision) = project.agent_outline("a.md", source, &|| true)?;
    let mut revisions = BTreeMap::from([("a.md".into(), revision)]);
    let plan: Plan = serde_json::from_value(
        json!({"steps":[{"reason":"Transfer the first section","target":{"node_path":path},"verb":"move-node","arguments":["into","b.md#Manual"]}]}),
    )?;
    let review = plan.review(&project, &mut revisions, &|| true)?;
    let active = || fs::read(root.join("a.md")).is_ok_and(|bytes| bytes == source);
    assert!(
        review
            .execute(&project, revisions, &active, &|_, _| {})
            .is_err()
    );
    let record = root.join(".ardent/.pending-workspace-edit.yaml");
    assert!(record.exists());
    drop(project);
    let cache = root.join(".ardent/cache");
    if cache.exists() {
        fs::remove_dir_all(cache)?
    }
    fs::write(local.join("note.yaml"), entry.replace("See", "External"))?;
    assert!(sync::run(root).is_err());
    assert!(record.exists());
    assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n");
    fs::write(local.join("note.yaml"), entry)?;
    for _ in 0..2 {
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        assert!(!record.exists());
        assert_eq!(fs::read(root.join("a.md"))?, b"# Guide\n## Same\nbody\n");
        assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n## Same\nbody\n");
        assert!(!local.join("note.yaml").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(root.join(".ardent/views/b.md/note.yaml"))?
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        let saved = fs::read_to_string(root.join(".ardent/views/b.md/note.yaml"))?;
        assert!(saved.contains("b.md#Manual/Same"), "{saved}");
        assert!(saved.contains("@[a.md#Guide/Same]"), "{saved}");
    }
    Ok(())
}

#[test]
fn recover_each_authored_boundary_without_replaying_completed_writes() -> io::Result<()> {
    for stop in 0..4 {
        let source = b"# Guide\n## Usage\n### Child\n";
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        fs::write(root.join("b.md"), "# Manual\n")?;
        fs::write(root.join("c.md"), "# Index\n")?;
        let path = "a.md#Guide/Usage";
        let child = "a.md#Guide/Usage/Child";
        let result = "b.md#Manual/Usage/Child";
        let config = root.join(".ardent/config.yaml");
        fs::write(
            &config,
            format!(
                "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{target: reference}}\n    fields: {{review.target: '@[{child}]'}}\n"
            ),
        )?;
        let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
        let fingerprint = &outline
            .nodes
            .iter()
            .find(|n| n.path == child)
            .expect("nested section")
            .fingerprint;
        let views = root.join(".ardent/views");
        for file in ["a.md", "c.md"] {
            fs::create_dir_all(views.join(file))?;
        }
        let local = views.join("a.md/@tags.yaml");
        let received = views.join("b.md/@tags.yaml");
        let incoming = views.join("c.md/note.yaml");
        fs::write(
            &local,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{child}', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [review], disabled-actions: ['move-node']}}\n"
            ),
        )?;
        fs::write(
            &incoming,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: 'c.md#Index', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'See @[{child}]'}}\n"
            ),
        )?;
        let mut selected = project.select(path, None, Some(&|| true))?;
        let args = ["into".into(), "b.md#Manual".into()];
        let review = selected.prepare_workspace(
            &project,
            path,
            "move-node",
            &args,
            &Default::default(),
            &|| true,
        )?;
        let active = || {
            if fs::read(root.join("b.md")).is_ok_and(|bytes| bytes == b"# Manual\n") {
                return true;
            }
            let count = [
                received.exists(),
                !local.exists(),
                fs::read_to_string(&config).is_ok_and(|s| s.contains(result)),
                fs::read_to_string(&incoming).is_ok_and(|s| s.contains(result)),
            ]
            .into_iter()
            .filter(|v| *v)
            .count();
            count < stop
        };
        let (created, _, _) = selected.commit_workspace(
            &project,
            &review.request,
            &mut Default::default(),
            &active,
        )?;
        assert!(created.refresh_error.is_some());
        assert_eq!(created.node_path, "b.md#Manual/Usage");
        let receipt = root.join(".ardent/.pending-workspace-edit.yaml");
        assert!(receipt.exists());
        drop(project);
        let cache = root.join(".ardent/cache");
        if cache.exists() {
            fs::remove_dir_all(cache)?;
        }
        if stop == 1 {
            let contents = fs::read(&received)?;
            fs::remove_file(&received)?;
            assert!(sync::run(root).is_err());
            assert!(receipt.exists() && !received.exists());
            fs::write(&received, contents)?;
        }
        for _ in 0..2 {
            sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
            assert!(!receipt.exists() && !local.exists());
            let saved = fs::read_to_string(&received)?;
            assert!(
                saved.contains(result) && saved.contains("review") && saved.contains("move-node"),
                "{saved}"
            );
            assert!(fs::read_to_string(&config)?.contains(result));
            let view = ardent_core::view::ViewFile::from_yaml(&fs::read_to_string(&incoming)?)
                .map_err(io::Error::other)?;
            assert_eq!(view.entries[0].anchor.link.path, "c.md#Index");
            assert_eq!(view.entries[0].refs[0].path, result);
            assert_eq!(
                fs::read(root.join("b.md"))?,
                b"# Manual\n## Usage\n### Child\n"
            );
            let reopened = Project::new(root);
            let offers = reopened.available_actions(result, None, Some(&|| true))?;
            assert!(!offers.workspace.iter().any(|o| o.id == ActionId::MoveNode));
        }
    }
    Ok(())
}

#[test]
fn approval_cannot_be_redirected_or_used_after_destination_policy_changes() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    let (dir, mut project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    let dest = b"# Manual\n# Other\n";
    fs::write(root.join("b.md"), dest)?;
    let target = "a.md#Guide/Usage";
    let (_, revision) = project.agent_outline("a.md", source, &|| true)?;
    let request = |parent: &str| PreviewRequest {
        verb: ActionId::MoveNode,
        arguments: vec!["into".into(), parent.into()],
        initialization: vec![],
        scope: None,
    };
    let intended = request("b.md#Manual");
    let ActionPreview::Complete { digest, .. } =
        project.preview(target, &revision, &intended, &|| true)?
    else {
        return Err(io::Error::other("missing preview"));
    };
    assert!(
        project
            .execute_preview(target, &revision, &request("b.md#Other"), &digest)
            .is_err()
    );
    let (outline, _) = project.agent_outline("b.md", dest, &|| true)?;
    let views = root.join(".ardent/views/b.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: 'b.md#Manual', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['move-node']}}\n",
            outline.nodes[1].fingerprint
        ),
    )?;
    assert!(
        project
            .execute_preview(target, &revision, &intended, &digest)
            .is_err()
    );
    let denied = project
        .preview(target, &revision, &intended, &|| true)
        .expect_err("disabled destination");
    assert!(denied.to_string().contains("b.md#Manual"), "{denied}");
    assert_eq!(fs::read(root.join("a.md"))?, source);
    assert_eq!(fs::read(root.join("b.md"))?, dest);
    Ok(())
}

#[test]
fn consecutive_moves_share_projected_notes_and_config() -> io::Result<()> {
    let first = b"# A\n## One\n";
    let second = b"# C\n## Two\n## Two\n";
    let (dir, project) = format_project("markdown", "a.md", first)?;
    let root = dir.path();
    fs::write(root.join("b.md"), "# B\n")?;
    fs::write(root.join("c.md"), second)?;
    fs::write(root.join("d.md"), "# D\n")?;
    let config = root.join(".ardent/config.yaml");
    fs::write(
        &config,
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {target: reference, parent: reference}\n    fields: {review.target: '@[a.md#A/One]', review.parent: '@[a.md#A]'}\n",
    )?;
    let (outline, _) = project.agent_outline("a.md", first, &|| true)?;
    let node = outline
        .nodes
        .iter()
        .find(|n| n.path == "a.md#A/One")
        .expect("first section");
    let local = root.join(".ardent/views/a.md");
    fs::create_dir_all(&local)?;
    let old = local.join("note.yaml");
    fs::write(
        &old,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{note: 'See @[c.md#C/Two.1]'}}\n- anchor: {{path: 'a.md#A', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'Parent'}}\n",
            node.path, node.fingerprint
        ),
    )?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let mut revisions = BTreeMap::from([
        (
            "a.md".into(),
            project.agent_outline("a.md", first, &|| true)?.1,
        ),
        (
            "c.md".into(),
            project.agent_outline("c.md", second, &|| true)?.1,
        ),
    ]);
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Move One","verb":"move-node","target":{"node_path":"a.md#A/One"},"arguments":["into","b.md#B"]},
        {"reason":"Move Two","verb":"move-node","target":{"node_path":"c.md#C/Two.1"},"arguments":["into","d.md#D"]}
    ]}))?;
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert!(old.exists());
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    let retained = fs::read_to_string(&old)?;
    assert!(
        retained.contains("Parent") && !retained.contains("See"),
        "{retained}"
    );
    let saved = fs::read_to_string(root.join(".ardent/views/b.md/note.yaml"))?;
    assert!(
        saved.contains("b.md#B/One") && saved.contains("@[d.md#D/Two]"),
        "{saved}"
    );
    assert!(fs::read_to_string(config)?.contains("b.md#B/One"));
    assert_eq!(fs::read(root.join("d.md"))?, b"# D\n## Two\n");
    Ok(())
}

#[test]
fn later_move_checks_the_relocated_parents_restrictions_before_approval() -> io::Result<()> {
    let source = b"# A\n## One\n### Child\n";
    let other = b"# C\n## Parent\n### Middle\n#### Two\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), "# B\n")?;
    fs::write(root.join("c.md"), other)?;
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let child = outline
        .nodes
        .iter()
        .find(|n| n.path == "a.md#A/One/Child")
        .expect("child");
    let views = root.join(".ardent/views/a.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['move-node']}}\n",
            child.path, child.fingerprint
        ),
    )?;
    let review = || -> io::Result<_> {
        let plan: Plan = serde_json::from_value(json!({"steps":[
            {"reason":"Move One","verb":"move-node","target":{"node_path":"a.md#A/One"},"arguments":["into","b.md#B"]},
            {"reason":"Move Two","verb":"move-node","target":{"node_path":"c.md#C/Parent/Middle/Two"},"arguments":["into","b.md#B/One/Child"]}
        ]}))?;
        let mut revisions = BTreeMap::from([
            (
                "a.md".into(),
                project.agent_outline("a.md", source, &|| true)?.1,
            ),
            (
                "c.md".into(),
                project.agent_outline("c.md", other, &|| true)?.1,
            ),
        ]);
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        Ok((reviewed, revisions))
    };
    let error = review().expect_err("disabled parent");
    assert!(
        error
            .to_string()
            .contains("b.md#B/One/Child cannot receive"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("a.md"))?, source);
    assert_eq!(fs::read(root.join("b.md"))?, b"# B\n");

    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review:\n    color: '#334455'\n",
    )?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review]}}\n",
            child.path, child.fingerprint
        ),
    )?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let (review, revisions) = review()?;
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read(root.join("b.md"))?,
        b"# B\n## One\n### Child\n#### Two\n"
    );
    let tags = fs::read_to_string(root.join(".ardent/views/b.md/@tags.yaml"))?;
    assert!(
        tags.contains("b.md#B/One/Child") && tags.contains("review"),
        "{tags}"
    );
    Ok(())
}

#[test]
fn transfer_saves_and_rechecks_an_existing_receiver_before_rewriting_a_donor() -> io::Result<()> {
    for interfere in [false, true] {
        let source = b"# A\n## One\n## Other\n";
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        fs::write(root.join("b.md"), "# B\n")?;
        let views = root.join(".ardent/views");
        for file in ["a.md", "b.md"] {
            fs::create_dir_all(views.join(file))?;
        }
        let donor = views.join("a.md/note.yaml");
        let receiver = views.join("b.md/note.yaml");
        let entry = |path: &str, note: &str| {
            format!(
                "- anchor: {{path: '{path}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: '{note}'}}\n"
            )
        };
        fs::write(
            &donor,
            format!(
                "schema: 1\nentries:\n{}{}",
                entry("a.md#A/One", "Transfer me"),
                entry("a.md#A/Other", "Keep me")
            ),
        )?;
        fs::write(
            &receiver,
            format!("schema: 1\nentries:\n{}", entry("b.md#B", "Original")),
        )?;
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        let before = fs::read(&receiver)?;
        let target = "a.md#A/One";
        let mut selected = project.select(target, None, Some(&|| true))?;
        let review = selected.prepare_workspace(
            &project,
            target,
            "move-node",
            &["into".into(), "b.md#B".into()],
            &Default::default(),
            &|| true,
        )?;
        #[cfg(unix)]
        let selected = {
            use std::os::unix::fs::PermissionsExt;
            let permissions = fs::metadata(&donor)?.permissions();
            fs::set_permissions(&donor, fs::Permissions::from_mode(0o600))?;
            fs::set_permissions(&receiver, fs::Permissions::from_mode(0o644))?;
            let denied = selected.commit_workspace(
                &project,
                &review.request,
                &mut Default::default(),
                &|| true,
            );
            let err = denied.expect_err("private note into a shared view");
            assert!(
                err.to_string().contains("Incompatible view permissions"),
                "{err}"
            );
            assert_eq!(fs::read(&receiver)?, before);
            assert_eq!(fs::read(root.join("a.md"))?, source);
            fs::set_permissions(&donor, permissions.clone())?;
            fs::set_permissions(&receiver, permissions)?;
            project.select(target, None, Some(&|| true))?
        };
        let saved = std::cell::RefCell::new(None);
        let active = || {
            if saved.borrow().is_none()
                && fs::read_to_string(&receiver).is_ok_and(|s| s.contains("Transfer me"))
            {
                *saved.borrow_mut() = fs::read(&receiver).ok();
                if interfere {
                    fs::write(&receiver, &before).expect("simulate an editor restoring the view");
                }
                return interfere;
            }
            true
        };
        let (result, _, _) = selected.commit_workspace(
            &project,
            &review.request,
            &mut Default::default(),
            &active,
        )?;
        assert!(result.refresh_error.is_some());
        assert!(fs::read_to_string(&donor)?.contains("Transfer me"));
        let received = saved.into_inner().expect("destination saved first");
        if interfere {
            assert!(sync::run(root).is_err());
            assert_eq!(fs::read(&receiver)?, before);
            fs::write(&receiver, received)?;
        }
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        let retained = fs::read_to_string(&donor)?;
        assert!(retained.contains("Keep me") && !retained.contains("Transfer me"));
        assert_eq!(
            fs::read_to_string(&receiver)?
                .matches("Transfer me")
                .count(),
            1
        );
    }
    Ok(())
}

#[test]
fn inserting_before_removal_keeps_identical_sections_restrictions_separate() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), source)?;
    let view = root.join(".ardent/views/a.md");
    fs::create_dir_all(&view)?;
    let tags = view.join("@tags.yaml");
    fs::write(
        &tags,
        "schema: 1\nentries:\n- anchor: {path: 'a.md#Guide/Usage', fingerprint: '0000000000000000', status: confirmed}\n  fields: {disabled-actions: ['move-node']}\n",
    )?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let (_, revision) = project.agent_outline("b.md", source, &|| true)?;
    let mut revisions = BTreeMap::from([("b.md".into(), revision)]);
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Move Usage","verb":"move-node","target":{"node_path":"b.md#Guide/Usage"},"arguments":["into","a.md#Guide"]}
    ]}))?;
    plan.review(&project, &mut revisions, &|| true)?.execute(
        &project,
        revisions,
        &|| true,
        &|_, _| {},
    )?;
    assert_eq!(
        fs::read(root.join("a.md"))?,
        b"# Guide\n## Usage\n## Usage\n"
    );
    assert_eq!(fs::read(root.join("b.md"))?, b"# Guide\n");
    let saved = fs::read_to_string(tags)?;
    assert!(
        saved.contains("a.md#Guide/Usage.1") && saved.contains("move-node"),
        "{saved}"
    );
    assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
    Ok(())
}

#[test]
fn recovery_resolves_matching_parent_grants_from_before_the_removal() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), source)?;
    let view = root.join(".ardent/views/a.md");
    fs::create_dir_all(&view)?;
    let tags = view.join("@tags.yaml");
    fs::write(
        &tags,
        "schema: 1\nentries:\n- anchor: {path: 'a.md#Guide', fingerprint: '0000000000000000', status: confirmed}\n  fields: {disabled-actions: ['move-node']}\n",
    )?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let path = "a.md#Guide/Usage";
    let mut selected = project.select(path, None, Some(&|| true))?;
    let review = selected.prepare_workspace(
        &project,
        path,
        "move-node",
        &["into".into(), "b.md#Guide".into()],
        &Default::default(),
        &|| true,
    )?;
    let active = || fs::read(root.join("a.md")).is_ok_and(|bytes| bytes == source);
    assert!(
        selected
            .commit_workspace(&project, &review.request, &mut Default::default(), &active)
            .is_err()
    );
    let receipt = root.join(".ardent/.pending-workspace-edit.yaml");
    assert!(receipt.exists());
    assert_eq!(fs::read(root.join("a.md"))?, b"# Guide\n");
    assert_eq!(fs::read(root.join("b.md"))?, source);
    drop(project);
    fs::remove_dir_all(root.join(".ardent/cache"))?;
    for _ in 0..2 {
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        assert!(!receipt.exists());
        assert_eq!(
            fs::read(root.join("b.md"))?,
            b"# Guide\n## Usage\n## Usage\n"
        );
        assert!(fs::read_to_string(&tags)?.contains("a.md#Guide"));
    }
    Ok(())
}

#[test]
fn moving_a_child_validates_both_affected_parents_before_publication() -> io::Result<()> {
    let source = b"# Guide\n## Usage\nText\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    let destination = "# Manual\n";
    fs::write(root.join("b.md"), destination)?;
    let path = "a.md#Guide/Usage";
    for (formula, affected) in [
        (
            r#"node.name != "Guide" || children.size() > 0"#,
            "a.md#Guide",
        ),
        (
            r#"node.name != "Manual" || children.size() == 0"#,
            "b.md#Manual",
        ),
    ] {
        fs::write(
            root.join(".ardent/config.yaml"),
            format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-extensions:
  markdown.heading:
    invariants:
      - {{name: structure, formula: '{formula}', message: Keep the sections}}
"#
            ),
        )?;
        let mut selected = project.select(path, None, Some(&|| true))?;
        let error = selected
            .prepare_workspace(
                &project,
                path,
                "move-node",
                &["into".into(), "b.md#Manual".into()],
                &Default::default(),
                &|| true,
            )
            .expect_err("invalid move")
            .to_string();
        selected.finish_review()?;
        assert!(
            error.contains(affected) && error.contains("Keep the sections"),
            "{error}"
        );
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read_to_string(root.join("b.md"))?, destination);
        assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
    }
    Ok(())
}

fn rejected_transfer(root: &Path, project: &Project, name: &str, message: &str) -> io::Result<()> {
    let source = fs::read(root.join("a.md"))?;
    let destination = "# Manual\n";
    fs::write(root.join("b.md"), destination)?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let view = root.join(".ardent/views/a.md").join(name);
    let saved = fs::read(&view)?;
    let path = "a.md#Guide/Usage";
    let mut selected = project.select(path, None, Some(&|| true))?;
    let error = selected
        .prepare_workspace(
            project,
            path,
            "move-node",
            &["into".into(), "b.md#Manual".into()],
            &Default::default(),
            &|| true,
        )
        .expect_err("invalid destination")
        .to_string();
    selected.finish_review()?;
    assert!(
        error.contains("b.md#Manual") && error.contains(message),
        "{error}"
    );
    assert_eq!(fs::read(root.join("a.md"))?, source);
    assert_eq!(fs::read_to_string(root.join("b.md"))?, destination);
    assert_eq!(fs::read(view)?, saved);
    assert!(!root.join(".ardent/views/b.md").join(name).exists());
    assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
    Ok(())
}

fn install_deadline(metadata: &Path, node: &str) -> io::Result<()> {
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for (name, wasm) in [("markdown-task", "view.wasm"), ("datetime", "value.wasm")] {
        let installed = metadata.join("plugins").join(name);
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", wasm] {
            fs::copy(release.join(name).join(file), installed.join(file))?;
        }
    }
    let views = metadata.join("views/a.md");
    fs::create_dir_all(&views)?;
    let view = include_str!("../../../../../../examples/.ardent/views/notes.md/markdown-task.yaml")
        .replace("notes.md#list.1/item.2", node);
    fs::write(views.join("markdown-task.yaml"), view)?;
    Ok(())
}

#[test]
fn moving_a_subtree_checks_stored_properties_at_the_destination() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n- [ ] Send the report\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-extensions:
  markdown.heading:
    invariants:
      - name: no-deadlines
        formula: 'node.name != "Manual" || descendants.all(c, !("markdown.task.deadline" in c.properties))'
        message: Deadlines forbidden under Manual
"#,
    )?;
    install_deadline(&metadata, "a.md#Guide/Usage/list.1/item.1")?;
    rejected_transfer(
        dir.path(),
        &project,
        "markdown-task.yaml",
        "Deadlines forbidden",
    )
}

#[test]
fn moving_an_assignment_includes_its_required_children_at_the_destination() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {children: [approval]}
tag-extensions:
  markdown.heading:
    invariants:
      - name: cap
        formula: 'node.name != "Manual" || descendants.size() <= 1'
        message: Only one descendant
"#,
    )?;
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let views = metadata.join("views/a.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: 'a.md#Guide/Usage', fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review]}}\n",
            outline.nodes[2].fingerprint,
        ),
    )?;
    rejected_transfer(dir.path(), &project, "@tags.yaml", "Only one descendant")
}

#[test]
fn discovery_checks_each_sibling_and_destination_before_offering_moves() -> io::Result<()> {
    let (dir, project) = format_project(
        "markdown",
        "a.md",
        b"# Guide\n## A\n## B\n## C\n# Manual\n# Archive\n",
    )?;
    let path = "a.md#Guide/B";
    let config = dir.path().join(".ardent/config.yaml");
    let settings = r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      move-node:
        - {name: unlocked, formula: 'node.name != "Locked"', message: Locked receiver}
        - name: placement
          formula: >-
            arguments.direction == "into" ? arguments.destination == "a.md#Manual" :
            arguments.direction == "before" && arguments.sibling == "a.md#Guide/A"
          message: Restricted placement
"#;
    fs::write(&config, settings)?;
    let (actions, choices) = project.agent_action_choices(path, &|| true)?;
    assert_eq!(actions.moves.len(), 1);
    assert_eq!(actions.moves[0].sibling, "a.md#Guide/A");
    assert_eq!(actions.moves[0].direction.as_str(), "before");
    let into = actions
        .workspace
        .iter()
        .find(|o| o.id == ActionId::MoveNode)
        .expect("into");
    assert_eq!(
        into.arguments[1].allowed_values,
        Some(vec![FieldValue::Text("a.md#Manual".into())])
    );
    assert!(actions.blocked[path]["move-node into a.md#Archive"].contains("Restricted placement"));
    assert!(!actions.blocked[path].contains_key("move-node"));
    let signatures = crate::agent::action_signatures(path, actions, choices);
    assert!(
        signatures
            .iter()
            .any(|s| s["arguments"] == json!(["after", "a.md#Guide/C"]) && s["enabled"] == false)
    );
    fs::write(&config, settings.replace("a.md#", "other.md#"))?;
    let actions = project.available_actions(path, None, None)?;
    assert!(actions.moves.is_empty());
    assert!(
        actions
            .workspace
            .iter()
            .all(|o| o.id != ActionId::MoveNode || !o.enabled)
    );
    assert!(actions.blocked[path]["move-node"].contains("Restricted placement"));
    fs::write(&config, settings.replace(r#""Locked""#, r#""B""#))?;
    let actions = project.available_actions(path, None, None)?;
    assert!(actions.blocked[path]["move-node"].contains("Locked receiver"));
    Ok(())
}

#[test]
fn the_next_plan_step_checks_the_deadline_at_its_new_position() -> io::Result<()> {
    let source = b"- [ ] Send the report\n- [ ] Other\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-extensions:
  markdown.checkbox:
    preconditions:
      delete-node:
        - name: scheduled
          formula: '!("markdown.task.deadline" in node.properties)'
          message: Keep scheduled tasks
"#,
    )?;
    let first = "a.md#list.1/item.1";
    install_deadline(&metadata, first)?;
    sync::run(dir.path()).map_err(|e| io::Error::other(e.to_string()))?;
    let (_, revision) = project.agent_outline("a.md", source, &|| true)?;
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"User request","verb":"move-node","target":{"node_path":first},"arguments":["after","a.md#list.1/item.2"]},
        {"reason":"User request","verb":"delete-node","target":{"step":1},"arguments":[]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.md".into(), revision)]);
    let error = plan
        .review(&project, &mut revisions, &|| true)
        .expect_err("scheduled task")
        .to_string();
    assert!(
        error.contains("Keep scheduled tasks") && error.contains("a.md#list.1/item.2"),
        "{error}"
    );
    assert_eq!(fs::read(dir.path().join("a.md"))?, source);
    Ok(())
}

#[test]
fn rewritten_references_must_still_satisfy_tag_and_node_rules() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    for on_tag in [true, false] {
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        fs::write(root.join("b.md"), "# Manual\n")?;
        let config = root.join(".ardent/config.yaml");
        let view = root.join(".ardent/views/c.md/@tags.yaml");
        let fields = if on_tag {
            "    fields: {review.target: '@[a.md#Guide/Usage]'}"
        } else {
            ""
        };
        fs::write(
            &config,
            format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties: {{target: reference}}
{fields}
    invariants:
      - name: pinned
        formula: '!has(entity.properties.target) || entity.properties.target == "@[a.md#Guide/Usage]"'
        message: Keep the original target
"#
            ),
        )?;
        if !on_tag {
            let index = b"# Index\n";
            fs::write(root.join("c.md"), index)?;
            let (outline, _) = project.agent_outline("c.md", index, &|| true)?;
            let node = outline
                .nodes
                .iter()
                .find(|n| n.path == "c.md#Index")
                .expect("index");
            fs::create_dir_all(root.join(".ardent/views/c.md"))?;
            fs::write(
                &view,
                format!(
                    "schema: 1\nentries:\n- anchor: {{path: 'c.md#Index', fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review], review.target: '@[a.md#Guide/Usage]'}}\n",
                    node.fingerprint
                ),
            )?;
        }
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        let original = fs::read(&config)?;
        let saved = fs::read(&view).ok();
        let (_, revision) = project.agent_outline("a.md", source, &|| true)?;
        for (verb, args) in [
            ("set-property", ["name", "New"]),
            ("move-node", ["into", "b.md#Manual"]),
        ] {
            let plan: Plan = serde_json::from_value(json!({"steps":[
                {"reason":"Move heading","verb":verb,"target":{"node_path":"a.md#Guide/Usage"},"arguments":args}
            ]}))?;
            let mut revisions = BTreeMap::from([("a.md".into(), revision.clone())]);
            let error = plan
                .review(&project, &mut revisions, &|| true)
                .expect_err("pinned reference")
                .to_string();
            assert!(
                error.contains("Keep the original target"),
                "{verb}: {error}"
            );
            assert_eq!(fs::read(root.join("a.md"))?, source);
            assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n");
            assert_eq!(fs::read(&config)?, original);
            assert_eq!(fs::read(&view).ok(), saved);
            assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
        }
    }
    Ok(())
}

#[test]
fn expired_move_blocks_the_plan_before_the_first_write() -> io::Result<()> {
    use crate::browse::predicates::TEST_CLOCK;
    let source = b"# Guide\n## Usage\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    let todo = b"- [ ] First\n";
    fs::write(root.join("todo.md"), todo)?;
    fs::write(root.join("b.md"), "# Manual\n")?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      move-node:
        - {name: window, formula: 'today < "2026-12-18"', message: Move window closed}
"#,
    )?;
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Finish","verb":"set-property","target":{"node_path":"todo.md#list.1/item.1"},"arguments":["markdown.checkbox.checked","true"]},
        {"reason":"Move","verb":"move-node","target":{"node_path":"a.md#Guide/Usage"},"arguments":["into","b.md#Manual"]}
    ]}))?;
    let mut revisions = BTreeMap::from([
        (
            "todo.md".into(),
            project.agent_outline("todo.md", todo, &|| true)?.1,
        ),
        (
            "a.md".into(),
            project.agent_outline("a.md", source, &|| true)?.1,
        ),
    ]);
    TEST_CLOCK.set(Some(
        "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
    ));
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    TEST_CLOCK.set(Some(
        "2026-12-18T00:00:00+00:00[UTC]".parse().expect("after"),
    ));
    let result = approved.execute(&project, revisions, &|| true, &|_, _| {});
    TEST_CLOCK.set(None);
    let error = result.expect_err("closed window").to_string();
    for part in [
        "Step 2",
        "after 0 completed",
        "Move window closed",
        "a.md#Guide/Usage",
    ] {
        assert!(error.contains(part), "{error}");
    }
    assert_eq!(fs::read(root.join("todo.md"))?, todo);
    assert_eq!(fs::read(root.join("a.md"))?, source);
    assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n");
    assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
    Ok(())
}

#[test]
fn a_started_move_finishes_even_when_its_window_closes() -> io::Result<()> {
    use crate::browse::predicates::TEST_CLOCK;
    let before: ZonedDateTime = "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before");
    let after: ZonedDateTime = "2026-12-18T00:00:00+00:00[UTC]".parse().expect("after");
    for interrupt in [false, true] {
        let source = b"# Guide\n## Usage\n";
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        fs::write(root.join("b.md"), "# Manual\n")?;
        fs::write(
            root.join(".ardent/config.yaml"),
            r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      move-node:
        - {name: window, formula: 'today < "2026-12-18"', message: Move window closed}
"#,
        )?;
        let target = "a.md#Guide/Usage";
        TEST_CLOCK.set(Some(before.clone()));
        let mut selected = project.select(target, None, Some(&|| true))?;
        let review = selected.prepare_workspace(
            &project,
            target,
            "move-node",
            &["into".into(), "b.md#Manual".into()],
            &Default::default(),
            &|| true,
        )?;
        let active = || {
            if fs::read(root.join("a.md")).is_ok_and(|bytes| bytes != source) {
                TEST_CLOCK.set(Some(after.clone()));
                return !interrupt;
            }
            true
        };
        let result =
            selected.commit_workspace(&project, &review.request, &mut Default::default(), &active);
        if interrupt {
            assert!(result.is_err());
            assert!(root.join(".ardent/.pending-workspace-edit.yaml").exists());
            sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        } else {
            result?;
        }
        TEST_CLOCK.set(None);
        assert_eq!(fs::read(root.join("a.md"))?, b"# Guide\n");
        assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n## Usage\n");
        assert!(!root.join(".ardent/.pending-workspace-edit.yaml").exists());
    }
    Ok(())
}

#[test]
fn later_steps_see_rewritten_configuration_and_third_file_views() -> io::Result<()> {
    for inherited in [true, false] {
        let source = b"# Guide\n## Usage\n";
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        let config = root.join(".ardent/config.yaml");
        let index = b"# Index\n";
        fs::write(root.join("c.md"), index)?;
        fs::write(root.join("b.md"), "# Manual\n")?;
        let fields = if inherited {
            "    fields: {review.target: '@[a.md#Guide/Usage]'}\n    invariants: [{name: present, formula: 'has(entity.properties.target)', message: Missing target}]"
        } else {
            ""
        };
        fs::write(
            &config,
            format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties: {{target: reference}}
{fields}
    preconditions:
      set-property:
        - name: pinned
          formula: '!has(entity.properties.target) || entity.properties.target == "@[a.md#Guide/Usage]"'
          message: Original reference required
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )?;
        let view = root.join(".ardent/views/c.md/@tags.yaml");
        if !inherited {
            let (outline, _) = project.agent_outline("c.md", index, &|| true)?;
            let node = outline
                .nodes
                .iter()
                .find(|n| n.path == "c.md#Index")
                .expect("index");
            fs::create_dir_all(root.join(".ardent/views/c.md"))?;
            fs::write(
                &view,
                format!(
                    "schema: 1\nentries:\n- anchor: {{path: 'c.md#Index', fingerprint: '{}', status: confirmed}}\n  fields: {{review.target: '@[a.md#Guide/Usage]'}}\n",
                    node.fingerprint
                ),
            )?;
        }
        sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
        let original = fs::read(&config)?;
        let saved = fs::read(&view).ok();
        for (verb, args) in [
            ("set-property", ["name", "New"]),
            ("move-node", ["into", "b.md#Manual"]),
        ] {
            let target = if inherited {
                json!({"step":1})
            } else {
                json!({"node_path":"c.md#Index"})
            };
            let plan: Plan = serde_json::from_value(json!({"steps":[
                {"reason":"Change path","verb":verb,"target":{"node_path":"a.md#Guide/Usage"},"arguments":args},
                {"reason":"Rename","verb":"set-property","target":target,"arguments":["name","Final"]}
            ]}))?;
            let mut revisions = BTreeMap::from([
                (
                    "a.md".into(),
                    project.agent_outline("a.md", source, &|| true)?.1,
                ),
                (
                    "c.md".into(),
                    project.agent_outline("c.md", index, &|| true)?.1,
                ),
            ]);
            let error = plan
                .review(&project, &mut revisions, &|| true)
                .expect_err("rewritten input")
                .to_string();
            assert!(
                error.contains("Original reference required"),
                "{verb}, inherited={inherited}: {error}"
            );
            assert_eq!(fs::read(root.join("a.md"))?, source);
            assert_eq!(fs::read(root.join("b.md"))?, b"# Manual\n");
            assert_eq!(fs::read(&config)?, original);
            assert_eq!(fs::read(&view).ok(), saved);
        }
    }
    Ok(())
}

#[test]
fn a_rewritten_default_checks_other_files_against_their_proposed_text() -> io::Result<()> {
    let source = b"# Guide\n## Usage\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    let index = b"# Index\n";
    fs::write(root.join("c.md"), index)?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {target: reference}
    fields: {review.target: '@[a.md#Guide/Usage]'}
    invariants:
      - name: pinned
        formula: '!has(entity.name) || entity.name != "Pinned" || entity.properties.target == "@[a.md#Guide/Usage]"'
        message: Keep the pinned reference
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    sync::run(root).map_err(|e| io::Error::other(e.to_string()))?;
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Pin","verb":"set-property","target":{"node_path":"c.md#Index"},"arguments":["name","Pinned"]},
        {"reason":"Rename","verb":"set-property","target":{"node_path":"a.md#Guide/Usage"},"arguments":["name","New"]}
    ]}))?;
    let mut revisions = BTreeMap::from([
        (
            "a.md".into(),
            project.agent_outline("a.md", source, &|| true)?.1,
        ),
        (
            "c.md".into(),
            project.agent_outline("c.md", index, &|| true)?.1,
        ),
    ]);
    let error = plan
        .review(&project, &mut revisions, &|| true)
        .expect_err("proposed heading pins the old reference")
        .to_string();
    assert!(
        error.contains("Keep the pinned reference") && error.contains("c.md#Pinned"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("c.md"))?, index);
    assert_eq!(fs::read(root.join("a.md"))?, source);
    Ok(())
}

#[test]
fn moving_a_sibling_preserves_an_existing_warning_when_the_survivor_loses_its_number()
-> io::Result<()> {
    let source = b"# Guide\n## Same\n## Same\nbody\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), "# Manual\n")?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    invariants:
      - {name: empty, formula: 'node.name != "Same" || children.size() == 0', message: Keep Same empty}
"#,
    )?;
    let path = "a.md#Guide/Same.1";
    let mut selected = project.select(path, None, Some(&|| true))?;
    let review = selected.prepare_workspace(
        &project,
        path,
        "move-node",
        &["into".into(), "b.md#Manual".into()],
        &Default::default(),
        &|| true,
    )?;
    selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true)?;
    assert_eq!(fs::read(root.join("a.md"))?, b"# Guide\n## Same\nbody\n");
    let report =
        sync::run_at(&project, sync::Run::Once).map_err(|e| io::Error::other(e.to_string()))?;
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.contains("a.md#Guide/Same:") && w.contains("Keep Same empty")),
        "{:?}",
        report.warnings
    );
    Ok(())
}

#[test]
fn moving_an_invalid_heading_must_fix_its_own_violation() -> io::Result<()> {
    let source = b"# Guide\n## Bad\n# Manual\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    fs::write(dir.path().join("b.md"), "# Remote\n")?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    invariants:
      - {name: forbidden, formula: 'node.name != "Bad"', message: Rename me}
"#,
    )?;
    let path = "a.md#Guide/Bad";
    let mut selected = project.select(path, None, Some(&|| true))?;
    for parent in ["a.md#Manual", "b.md#Remote"] {
        let error = selected
            .prepare_workspace(
                &project,
                path,
                "move-node",
                &["into".into(), parent.into()],
                &Default::default(),
                &|| true,
            )
            .expect_err("invalid moved node")
            .to_string();
        assert!(
            error.contains(&format!("{parent}/Bad")) && error.contains("Rename me"),
            "{error}"
        );
    }
    selected.finish_review()?;
    assert_eq!(fs::read(dir.path().join("a.md"))?, source);
    Ok(())
}
