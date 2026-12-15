use super::*;
use std::os::unix::fs::PermissionsExt;

#[test]
fn another_provider_can_deny_access_without_a_visibility_change() -> io::Result<()> {
    let user = tempfile::tempdir()?;
    fs::create_dir(user.path().join("ardent"))?;
    let server = user.path().join("server");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/common/stalled_language_server.py"),
        &server,
    )?;
    fs::set_permissions(&server, fs::Permissions::from_mode(0o700))?;
    fs::write(server.with_extension("stall"), "movement")?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        format!(
            "schema: 1\nlanguage-servers: {{probe: {{executable: '{}'}}}}\n",
            server.display()
        ),
    )?;
    let test = format!(
        "{}::probe_transfer",
        module_path!().split_once("::").expect("test module").1
    );
    let output = Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", &test, "--nocapture"])
        .env("XDG_CONFIG_HOME", user.path())
        .env("XDG_DATA_HOME", user.path().join("data"))
        .output()?;
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
#[ignore = "runs in an isolated child process"]
fn probe_transfer() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let plugin = root.join(".ardent/plugins/probe");
    fs::create_dir_all(&plugin)?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {probe: {}}\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/components/test-move.wasm"),
        plugin.join("format.wasm"),
    )?;
    fs::write(
        plugin.join("plugin.yaml"),
        "schema: 1\nkind: format\nname: probe\nversion: 0.1.0\ncomponent: format.wasm\nfiles: ['*.probe']\nlanguage-server:\n  language: probe\n  executable: server\n  commands:\n    move: {base: lsp.move, granted-by: [text]}\n",
    )?;
    fs::write(root.join("a.probe"), "item")?;
    fs::write(root.join("b.probe"), "")?;
    let project = Project::new(root);
    for (text, verb) in [("plain", "move-node"), ("item", "probe.move")] {
        fs::write(root.join("a.probe"), text)?;
        let (outline, revision) = project.agent_outline("a.probe", text.as_bytes(), &|| true)?;
        let path = &outline.nodes[1].path;
        let offers = project.available_actions(path, None, Some(&|| true))?;
        assert_eq!(offers.workspace.len(), 1);
        assert_eq!(offers.workspace[0].id.as_str(), verb);
        let args = if verb == "move-node" {
            vec!["into".into(), "b.probe".into()]
        } else {
            vec!["b.probe".into()]
        };
        let preview = project.review_workspace_action(path, &revision, verb, &args, &|| true);
        if verb == "move-node" {
            preview?;
        } else {
            let message = preview.expect_err("private dependency").to_string();
            assert!(message.contains("private dependency"), "{message}");
        }
        assert_eq!(fs::read_to_string(root.join("a.probe"))?, text);
        assert_eq!(fs::read_to_string(root.join("b.probe"))?, "");
    }
    let text = "item local";
    fs::write(root.join("a.probe"), text)?;
    let (outline, revision) = project.agent_outline("a.probe", text.as_bytes(), &|| true)?;
    let error = project
        .review_workspace_action(
            &outline.nodes[1].path,
            &revision,
            "probe.move",
            &["b.probe".into()],
            &|| true,
        )
        .expect_err("query for a local alone must fail");
    assert!(
        error.to_string().contains("selected declaration"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(root.join("a.probe"))?, text);
    let text = "item duplicate";
    fs::write(root.join("a.probe"), text)?;
    let (outline, revision) = project.agent_outline("a.probe", text.as_bytes(), &|| true)?;
    let error = project
        .review_workspace_action(
            &outline.nodes[1].path,
            &revision,
            "probe.move",
            &["b.probe".into()],
            &|| true,
        )
        .expect_err("duplicate reference locations");
    assert!(
        error.to_string().contains("Duplicate semantic location"),
        "{error}"
    );
    let text = "item allowed";
    fs::write(root.join("a.probe"), text)?;
    let (outline, revision) = project.agent_outline("a.probe", text.as_bytes(), &|| true)?;
    let path = &outline.nodes[1].path;
    let selected = project.select(path, Some(&revision), Some(&|| true))?;
    fs::write(root.join("blocked.probe"), "")?;
    let error = selected
        .prepare_workspace(
            &project,
            &outline.nodes[1].path,
            "probe.move",
            &["blocked.probe".into()],
            &Default::default(),
            &|| true,
        )
        .err()
        .expect("direct request must respect provider eligibility");
    assert!(error.to_string().contains("ineligible"), "{error}");
    assert_eq!(fs::read(root.join("blocked.probe"))?, b"");
    let review = selected.prepare_workspace(
        &project,
        path,
        "probe.move",
        &["b.probe".into()],
        &Default::default(),
        &|| true,
    )?;
    let error = selected
        .commit_workspace(&project, &review.request, &mut Default::default(), &|| true)
        .expect_err("revoked while verifying the projected references");
    assert!(error.to_string().contains("@tags.yaml"), "{error}");
    assert_eq!(fs::read_to_string(root.join("a.probe"))?, text);
    assert_eq!(fs::read_to_string(root.join("b.probe"))?, "");
    assert!(!root.join(RECEIPT).exists());
    Ok(())
}
