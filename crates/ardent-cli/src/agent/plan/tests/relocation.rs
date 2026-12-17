use super::*;
use ardent_core::view::FieldValue;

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
        let selected = project.select(path, None, Some(&|| true))?;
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
        let selected = project.select(path, None, Some(&|| true))?;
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
        let selected = project.select(path, None, Some(&|| true))?;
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
        let selected = project.select(target, None, Some(&|| true))?;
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
    let selected = project.select(path, None, Some(&|| true))?;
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
