#[cfg(unix)]
mod move_provider;
mod rust_move;
mod rust_names;
mod rust_recovery;

use std::cell::RefCell;
use std::process::Command;
use std::sync::Arc;

use ardent_core::actions::WorkspaceActionOffer;
use ardent_core::tags::{DeclarationValue, FormatTag, TagDefinitions};

use super::*;
use crate::agent::action_signatures;
use crate::sync::actions::workspace::SourceReplacement;
use crate::sync::actions::workspace::tests::{RenameProvider, rename_registration};

const SOURCE: &[u8] = b"impl Engine { fn reset(&self) {} }\n";
const CALLER: &str = "Engine::reset(); Timer::reset();\n";
const TARGET: &str = "a.rs#impl Engine/fn reset";
const RESULT: &str = "a.rs#impl Engine/fn restart";
const RECEIPT: &str = ".ardent/.pending-workspace-edit.yaml";
const RENAMED_CALLER: &str = "Engine::restart(); Timer::reset();\n";

fn run_live_rust_case(module: &str, case: &str) -> io::Result<()> {
    if !Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        eprintln!("Skipping the live Rust language server test: rust-analyzer is unavailable.");
        return Ok(());
    }
    let user = tempfile::tempdir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nlanguage-servers: {rust: {}}\n",
    )?;
    let test = format!(
        "{}::{case}",
        module.split_once("::").expect("test module").1
    );
    let output = Command::new(std::env::current_exe()?)
        .args(["--ignored", "--exact", &test, "--nocapture"])
        .env("XDG_CONFIG_HOME", user.path())
        .env("XDG_DATA_HOME", user.path().join("data"))
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

fn register_rename(project: &mut Project, provider: Arc<RenameProvider>) {
    let registration = rename_registration(provider);
    project.workspace.declarations.insert(
        registration.id.clone(),
        FormatTag {
            is_node: false,
            type_tag: Some("system.action".into()),
            fields: BTreeMap::from([(
                "system.action.call".into(),
                DeclarationValue::Text("applyWorkspace(arguments)".into()),
            )]),
            ..Default::default()
        },
    );
    project.workspace.registrations.push(registration);
}

fn project() -> io::Result<(tempfile::TempDir, Project, Arc<RenameProvider>)> {
    let (dir, mut project) = rust_project(SOURCE)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  renamable: {actions: [[workspace, fixture.rename]]}\ntag-extensions:\n  rust.fn: {tags: [renamable]}\n",
    )?;
    let provider = Arc::new(RenameProvider::default());
    register_rename(&mut project, provider.clone());
    fs::write(dir.path().join("caller.txt"), CALLER)?;
    Ok((dir, project, provider))
}

fn fixture_rename_enabled(offers: &[WorkspaceActionOffer]) -> Option<bool> {
    offers
        .iter()
        .find(|offer| offer.id.as_str() == "fixture.rename")
        .map(|offer| offer.enabled)
}

fn rename_request(args: &[String]) -> PreviewRequest {
    PreviewRequest {
        verb: ActionId::Workspace("fixture.rename".into()),
        arguments: args.to_vec(),
        initialization: Vec::new(),
        scope: None,
    }
}

fn rename() -> Value {
    json!({"reason":"Rename the method and its callers","verb":"fixture.rename",
        "target":{"node_path":TARGET},"arguments":["restart"]})
}

fn interrupted_project(
    stop_after: &str,
) -> io::Result<(tempfile::TempDir, Project, Arc<RenameProvider>)> {
    let (dir, project, provider) = project()?;
    fs::write(dir.path().join("z.txt"), CALLER)?;
    let plan: Plan = serde_json::from_value(json!({"steps":[rename()]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(SOURCE))]);
    let reviewed = plan.review(&project, &mut revisions, &|| true)?;
    let boundary = dir.path().join(stop_after);
    let active =
        || fs::read(&boundary).is_ok_and(|bytes| !bytes.windows(7).any(|s| s == b"restart"));
    let error = reviewed
        .execute(&project, revisions, &active, &|_, _| {})
        .expect_err("interrupt after publication");
    let details = error.to_string();
    assert!(
        details.contains("applied a.rs:") && details.contains("skipped z.txt:"),
        "{details}"
    );
    assert!(dir.path().join(RECEIPT).is_file());
    assert_eq!(provider.calls(), 1);
    drop(project);
    let mut restarted = Project::new(dir.path());
    let provider = Arc::new(RenameProvider::default());
    register_rename(&mut restarted, provider.clone());
    Ok((dir, restarted, provider))
}

fn run_sync(project: &Project) -> io::Result<()> {
    let report = sync::run_at(project, sync::Run::Once)
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        report.files.iter().all(|(_, error)| error.is_none()),
        "{:?}",
        report.files
    );
    Ok(())
}

#[test]
fn restarted_sync_finishes_each_pending_file_once() -> io::Result<()> {
    for boundary in ["a.rs", "caller.txt"] {
        let (dir, project, provider) = interrupted_project(boundary)?;
        let declaration = dir.path().join("a.rs");
        let caller = dir.path().join("caller.txt");
        let last = dir.path().join("z.txt");
        let written_at = fs::metadata(&declaration)?.modified()?;
        assert_eq!(
            fs::read_to_string(&caller)?,
            if boundary == "a.rs" {
                CALLER
            } else {
                RENAMED_CALLER
            }
        );
        assert_eq!(fs::read_to_string(&last)?, CALLER);
        let blocked = project
            .select(RESULT, None, None)
            .err()
            .expect("pending approval blocks another edit");
        assert!(
            blocked.to_string().to_lowercase().contains("workspace"),
            "{blocked}"
        );
        run_sync(&project)?;
        assert!(!dir.path().join(RECEIPT).try_exists()?);
        assert_eq!(
            fs::read_to_string(&declaration)?,
            "impl Engine { fn restart(&self) {} }\n"
        );
        assert_eq!(fs::metadata(&declaration)?.modified()?, written_at);
        assert_eq!(fs::read_to_string(&caller)?, RENAMED_CALLER);
        assert_eq!(fs::read_to_string(&last)?, RENAMED_CALLER);
        let mark = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
        let files = [&declaration, &caller, &last];
        for path in files {
            fs::File::options()
                .write(true)
                .open(path)?
                .set_modified(mark)?;
        }
        run_sync(&project)?;
        for path in files {
            assert_eq!(fs::metadata(path)?.modified()?, mark);
        }
        assert_eq!(provider.calls(), 0);
    }
    Ok(())
}

#[test]
fn recovery_preserves_an_external_after_image_ahead_of_the_completed_files() -> io::Result<()> {
    let (dir, project, provider) = interrupted_project("a.rs")?;
    let last = dir.path().join("z.txt");
    fs::write(&last, RENAMED_CALLER)?;
    let error = run_sync(&project).expect_err("z.txt was never published");
    let message = error.to_string();
    for status in ["applied a.rs:", "skipped caller.txt:", "failed z.txt:"] {
        assert!(message.contains(status), "{message}");
    }
    assert!(dir.path().join(RECEIPT).is_file());
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    assert_eq!(fs::read_to_string(last)?, RENAMED_CALLER);
    assert_eq!(provider.calls(), 0);
    Ok(())
}

#[test]
fn recovery_reports_conflicting_caller_and_preserves_receipt_and_source() -> io::Result<()> {
    let (dir, project, provider) = interrupted_project("a.rs")?;
    let receipt = dir.path().join(RECEIPT);
    let approval = fs::read(&receipt)?;
    let caller = dir.path().join("caller.txt");
    fs::write(&caller, "external change")?;
    for _ in 0..2 {
        let error = run_sync(&project)
            .expect_err("pending caller was externally edited")
            .to_string();
        for label in [
            "applied a.rs:",
            "failed caller.txt:1:9",
            "skipped z.txt:1:9",
        ] {
            assert!(error.contains(label), "{error}");
        }
        assert_eq!(fs::read(&receipt)?, approval);
        assert_eq!(
            fs::read_to_string(dir.path().join("a.rs"))?,
            "impl Engine { fn restart(&self) {} }\n"
        );
        assert_eq!(fs::read_to_string(&caller)?, "external change");
        assert_eq!(fs::read_to_string(dir.path().join("z.txt"))?, CALLER);
    }
    assert_eq!(provider.calls(), 0);
    Ok(())
}

#[test]
fn sync_rejects_an_edited_recovery_record_before_writing() -> io::Result<()> {
    let (dir, project, provider) = interrupted_project("a.rs")?;
    let receipt = dir.path().join(RECEIPT);
    let approved = fs::read_to_string(&receipt)?;
    let changed = approved.replacen("fixture.rename", "rust.other", 1);
    assert_ne!(changed, approved);
    fs::write(&receipt, &changed)?;
    let error = run_sync(&project)
        .expect_err("approval was altered")
        .to_string();
    assert!(
        error.to_lowercase().contains("approval") || error.to_lowercase().contains("authentic"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(receipt)?, changed);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    assert_eq!(fs::read_to_string(dir.path().join("z.txt"))?, CALLER);
    assert_eq!(provider.calls(), 0);
    Ok(())
}

#[test]
fn owner_can_abandon_an_interrupted_edit_and_keep_external_changes() -> io::Result<()> {
    let (dir, project, provider) = interrupted_project("a.rs")?;
    let root = dir.path();
    let receipt = fs::read(root.join(RECEIPT))?;
    fs::write(root.join("new.txt"), "another Engine::reset();")?;
    let error = run_sync(&project)
        .expect_err("new resolver input")
        .to_string();
    assert!(
        error.contains("new.txt") && error.contains("abandon-workspace-edit"),
        "{error}"
    );
    fs::write(root.join("caller.txt"), "keep this edit")?;

    crate::action_command::run(root, crate::action_command::Command::AbandonWorkspaceEdit)
        .map_err(io::Error::other)?;
    assert!(!root.join(RECEIPT).try_exists()?);
    run_sync(&project)?;
    assert_eq!(
        fs::read_to_string(root.join("a.rs"))?,
        "impl Engine { fn restart(&self) {} }\n"
    );
    assert_eq!(
        fs::read_to_string(root.join("caller.txt"))?,
        "keep this edit"
    );
    assert_eq!(fs::read_to_string(root.join("z.txt"))?, CALLER);
    assert_eq!(
        fs::read_to_string(root.join("new.txt"))?,
        "another Engine::reset();"
    );
    assert_eq!(provider.calls(), 0);

    fs::write(root.join(RECEIPT), &receipt)?;
    assert!(sync::actions::abandon_workspace_edit(root).is_err());
    assert!(run_sync(&project).is_err());
    assert_eq!(fs::read(root.join(RECEIPT))?, receipt);
    Ok(())
}

#[test]
fn owner_can_revoke_approval_after_the_local_record_is_lost() -> io::Result<()> {
    let (dir, project, provider) = interrupted_project("a.rs")?;
    fs::remove_file(dir.path().join(RECEIPT))?;
    assert!(run_sync(&project).is_err());
    sync::actions::abandon_workspace_edit(dir.path())?;
    run_sync(&project)?;
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    assert_eq!(provider.calls(), 0);
    Ok(())
}

#[test]
fn stale_tag_assignment_preserves_independent_actions() -> io::Result<()> {
    let (dir, project, _) = project()?;
    let root = dir.path().join(".ardent");
    let config = "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  renamable: {actions: [[workspace, fixture.rename]]}\n";
    fs::write(root.join("config.yaml"), config)?;
    let baseline = project.agent_action_choices(TARGET, &|| true)?.0;
    assert!(!baseline.set_property.is_empty());
    assert_eq!(fixture_rename_enabled(&baseline.workspace), None);

    let (outline, _) = project.agent_outline("a.rs", SOURCE, &|| true)?;
    let method = outline
        .nodes
        .iter()
        .find(|node| node.path == TARGET)
        .expect("fixture method");
    let tags = root.join("views/a.rs");
    fs::create_dir_all(&tags)?;
    let write_assignment = |fingerprint: &str| {
        fs::write(
            tags.join("@tags.yaml"),
            format!(
                "schema: 1\nentries:\n  - anchor: {{path: '{TARGET}', fingerprint: '{fingerprint}', status: confirmed}}\n    fields: {{tags: [renamable]}}\n"
            ),
        )
    };
    write_assignment(&method.fingerprint)?;
    assert_eq!(
        fixture_rename_enabled(&project.agent_action_choices(TARGET, &|| true)?.0.workspace),
        Some(true)
    );

    write_assignment("0000000000000000")?;
    let available = project.agent_action_choices(TARGET, &|| true)?.0;
    assert_eq!(
        serde_json::to_value(available.set_property)?,
        serde_json::to_value(baseline.set_property)?
    );
    assert_eq!(available.workspace, baseline.workspace);

    fs::write(
        root.join("config.yaml"),
        format!("{config}tag-extensions:\n  rust.fn: {{tags: [renamable]}}\n"),
    )?;
    assert_eq!(
        fixture_rename_enabled(&project.agent_action_choices(TARGET, &|| true)?.0.workspace),
        Some(true)
    );
    Ok(())
}

#[test]
fn closing_the_outline_review_interrupts_its_project_lock_wait() -> io::Result<()> {
    use std::cell::Cell;
    use std::sync::mpsc;
    use std::time::Duration;

    let (dir, mut project, provider) = project()?;
    let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
    let lock = sync::lock(&dir.path().join(".ardent"))
        .map_err(|error| io::Error::other(error.to_string()))?;
    let (release, wait) = mpsc::channel::<()>();
    let holding_lock = std::thread::spawn(move || {
        // Release even if a broken preview ignores cancellation.
        let released = wait.recv_timeout(Duration::from_secs(3));
        drop(lock);
        released
    });
    let polled = Cell::new(false);
    let result = project.preview(
        TARGET,
        &revision,
        &rename_request(&["restart".into()]),
        &|| !polled.replace(true),
    );
    let _ = release.send(());
    assert!(
        holding_lock.join().expect("release project lock").is_ok(),
        "preview waited for the project lock after cancellation"
    );
    assert!(result.is_err());
    assert!(polled.get());
    assert_eq!(provider.calls(), 0);
    assert_eq!(fs::read(dir.path().join("caller.txt"))?, CALLER.as_bytes());
    Ok(())
}

#[test]
fn the_registered_resolver_rejects_an_unrelated_edit_from_the_provider() -> io::Result<()> {
    let (dir, mut project, _) = project()?;
    let caller = "Engine::reset(); OtherEngine::reset();";
    fs::write(dir.path().join("caller.txt"), caller)?;
    let unrelated = caller.rfind("reset").expect("OtherEngine call");
    let provider = Arc::new(RenameProvider::with_extra(SourceReplacement {
        file: "caller.txt".into(),
        range: unrelated..unrelated + "reset".len(),
        old: "reset".into(),
        new: "restart".into(),
    }));
    project.workspace.registrations = vec![rename_registration(provider.clone())];
    let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
    let err = project
        .preview(
            TARGET,
            &revision,
            &rename_request(&["restart".into()]),
            &|| true,
        )
        .expect_err("the other method is outside the grant");
    assert!(
        err.to_string().contains("outside the action grant"),
        "{err}"
    );
    assert!(err.to_string().contains("caller.txt"), "{err}");
    assert_eq!(provider.calls(), 1);
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, caller);
    assert!(!dir.path().join(RECEIPT).exists());
    Ok(())
}

#[test]
fn outline_and_agent_review_the_same_concrete_replacements() -> io::Result<()> {
    let (dir, mut project, provider) = project()?;
    let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
    let (available, _) = project.action_choices(TARGET, &revision, &|| true)?;
    let offer = available
        .workspace
        .iter()
        .find(|o| o.id.as_str() == "fixture.rename")
        .expect("outline offer");
    let (agent_available, choices) = project.agent_action_choices(TARGET, &|| true)?;
    assert!(agent_available.workspace.contains(offer));
    let signatures = action_signatures(TARGET, agent_available, choices);
    let signature = signatures
        .iter()
        .find(|o| o["verb"] == offer.id.as_str())
        .expect("agent offer");
    assert_eq!(signature["node_path"], TARGET);
    assert_eq!(signature["parameters"][0]["name"], "new-name");
    assert_eq!(signature["parameters"][0]["type"], "String");
    assert_eq!(signature["granted-by"], json!(["renamable"]));
    assert!(
        project
            .preview(TARGET, &revision, &rename_request(&[]), &|| true)
            .is_err()
    );
    let args = ["restart".into()];
    let ActionPreview::Complete {
        node_path,
        digest,
        replacements,
        moves,
        ..
    } = project.preview(TARGET, &revision, &rename_request(&args), &|| true)?
    else {
        return Err(io::Error::other("expected rename preview"));
    };
    assert_eq!(node_path, RESULT);
    assert_eq!(replacements.len(), 2);
    assert!(
        replacements
            .iter()
            .all(|r| r.old.as_bytes() == b"reset" && r.new.as_bytes() == b"restart")
    );
    let caller = &replacements[1];
    assert_eq!(
        (&*caller.file, caller.line, caller.column),
        ("caller.txt", 1, 9)
    );
    assert!(caller.node.is_none());
    assert!(
        replacements[0]
            .node
            .as_deref()
            .is_some_and(|node| node.starts_with(TARGET))
    );
    let plan: Plan = serde_json::from_value(json!({"steps":[rename()]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision.clone())]);
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert!(moves.is_empty());
    assert_eq!(review.review_steps()[0].replacements, replacements);
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    let calls = provider.calls();
    let done = project.execute_preview(TARGET, &revision, &rename_request(&args), &digest)?;
    assert_eq!(done.node_path, RESULT);
    assert!(done.refresh_error.is_none(), "{:?}", done.refresh_error);
    assert_eq!(provider.calls(), calls);
    assert_eq!(
        fs::read_to_string(dir.path().join("a.rs"))?,
        "impl Engine { fn restart(&self) {} }\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("caller.txt"))?,
        "Engine::restart(); Timer::reset();\n"
    );
    assert!(
        project
            .execute_preview(TARGET, &revision, &rename_request(&args), &digest)
            .is_err()
    );
    Ok(())
}

#[test]
fn workspace_approval_requires_the_declared_operation() -> io::Result<()> {
    for call in [Some("createNode(arguments)"), None] {
        let (dir, mut project, _) = project()?;
        let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
        let request = rename_request(&["restart".into()]);
        let ActionPreview::Complete { digest, .. } =
            project.preview(TARGET, &revision, &request, &|| true)?
        else {
            return Err(io::Error::other("expected rename preview"));
        };
        let action = project
            .workspace
            .declarations
            .get_mut("fixture.rename")
            .expect("registered action");
        action.fields.clear();
        if let Some(text) = call {
            action.fields.insert(
                "system.action.call".into(),
                DeclarationValue::Text(text.into()),
            );
        }
        assert_eq!(
            fixture_rename_enabled(&project.available(TARGET, &revision, &|| true)?.workspace),
            Some(false)
        );
        assert!(
            project
                .execute_preview(TARGET, &revision, &request, &digest)
                .is_err()
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
        assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    }
    Ok(())
}

#[test]
fn workspace_action_requires_a_declared_grant_and_respects_the_node_override() -> io::Result<()> {
    use ardent_core::commands::NodeCommands;
    use ardent_core::properties::{EditKind, EditTarget};

    let (dir, mut project, provider) = project()?;
    let (outline, revision) = project.agent_outline("a.rs", SOURCE, &|| true)?;
    let (available, _) = project.action_choices(TARGET, &revision, &|| true)?;
    let mut definitions = TagDefinitions::default();
    definitions.extend_format_metadata(BTreeMap::from([(
        "rust.fn".into(),
        FormatTag {
            commands: BTreeMap::from([("fixture.rename".into(), "Rename".into())]),
            ..Default::default()
        },
    )]));
    let node = outline
        .nodes
        .iter()
        .find(|n| n.path == TARGET)
        .expect("selected function");
    let command = NodeCommands::for_node(node, &revision, &definitions, &[])
        .discover(available)
        .into_iter()
        .find(|command| command.id().as_str() == "fixture.rename")
        .expect("fixture command on the selected function");
    let request = command.request(&["restart".into()])?;
    let run = command.node_command()?;
    let ActionPreview::Complete { digest, .. } = run.preview(&mut project, &request, &|| true)?
    else {
        return Err(io::Error::other("expected rename preview"));
    };
    let mut toggle = EditTarget {
        kind: EditKind::ActionEnabled {
            revision: revision.clone(),
        },
        file: "a.rs".into(),
        node: TARGET.into(),
        plugin: String::new(),
        entry: String::new(),
        field: "fixture.rename".into(),
        row_name: "enabled".into(),
        original: "true".into(),
    };
    project.set_action_enabled(&toggle, &revision, "false", &|| true)?;
    assert_eq!(
        fixture_rename_enabled(&project.agent_action_choices(TARGET, &|| true)?.0.workspace),
        Some(false)
    );
    assert!(run.approve(&mut project, &request, &digest).is_err());
    toggle.original = "false".into();
    project.set_action_enabled(&toggle, &revision, "true", &|| true)?;
    let ActionPreview::Complete { digest, .. } =
        project.preview(TARGET, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("expected restored rename preview"));
    };

    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\n",
    )?;
    assert_eq!(
        fixture_rename_enabled(&project.agent_action_choices(TARGET, &|| true)?.0.workspace),
        None
    );
    assert!(
        project
            .execute_preview(TARGET, &revision, &request, &digest)
            .is_err()
    );
    assert!(
        project
            .preview(TARGET, &revision, &request, &|| true)
            .is_err()
    );
    assert_eq!(provider.calls(), 2);
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    Ok(())
}

#[test]
fn new_caller_rejects_the_approved_rename_until_reviewed() -> io::Result<()> {
    let (dir, mut project, provider) = project()?;
    let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
    let args = ["restart".into()];
    let ActionPreview::Complete { digest, .. } =
        project.preview(TARGET, &revision, &rename_request(&args), &|| true)?
    else {
        return Err(io::Error::other("expected rename preview"));
    };
    let new_file = dir.path().join("another.txt");
    fs::write(&new_file, "another Engine::reset();")?;
    assert!(
        project
            .execute_preview(TARGET, &revision, &rename_request(&args), &digest)
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    assert_eq!(fs::read_to_string(&new_file)?, "another Engine::reset();");
    assert_eq!(provider.calls(), 1);
    let ActionPreview::Complete {
        digest,
        replacements,
        ..
    } = project.preview(TARGET, &revision, &rename_request(&args), &|| true)?
    else {
        return Err(io::Error::other("expected fresh preview"));
    };
    assert_eq!(replacements.len(), 3);
    let done = project.execute_preview(TARGET, &revision, &rename_request(&args), &digest)?;
    assert!(done.refresh_error.is_none());
    assert_eq!(fs::read_to_string(new_file)?, "another Engine::restart();");
    assert_eq!(provider.calls(), 2);
    Ok(())
}

fn caller_plan() -> io::Result<Plan> {
    let set = json!({"reason":"Introduce a caller","verb":"set-property",
        "target":{"node_path":"b.rs#fn caller/body"},"arguments":["system.node.content","Engine::reset();"]});
    let finish = json!({"reason":"Expose the renamed method","verb":"set-property",
        "target":{"step":2},"arguments":["visibility","pub"]});
    Ok(serde_json::from_value(
        json!({"steps":[set, rename(), finish]}),
    )?)
}

fn observed() -> BTreeMap<String, String> {
    BTreeMap::from([
        ("a.rs".into(), structure::content_hash(SOURCE)),
        ("b.rs".into(), structure::content_hash(b"fn caller() {}\n")),
        (
            "caller.txt".into(),
            structure::content_hash(CALLER.as_bytes()),
        ),
    ])
}

#[test]
fn revoking_a_later_structural_grant_prevents_every_plan_write() -> io::Result<()> {
    let set_visibility = |path| {
        json!({"reason":"Expose the function", "verb":"set-property",
        "target":{"node_path":path}, "arguments":["visibility", "pub"]})
    };
    for first in [rename(), set_visibility(TARGET)] {
        let (dir, project, provider) = project()?;
        let source = b"fn caller() {}\n";
        fs::write(dir.path().join("b.rs"), source)?;
        let target = "b.rs#fn caller";
        let (outline, _) = project.agent_outline("b.rs", source, &|| true)?;
        let function = outline
            .nodes
            .iter()
            .find(|node| node.path == target)
            .expect("caller");
        let plan: Plan = serde_json::from_value(json!({"steps":[first, set_visibility(target)]}))?;
        let mut revisions = observed();
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        let preparations = provider.calls();
        let tags = dir.path().join(".ardent/views/b.rs");
        fs::create_dir_all(&tags)?;
        fs::write(
            tags.join("@tags.yaml"),
            format!(
                "schema: 1\nentries:\n  - anchor: {{path: '{target}', fingerprint: '{}', status: confirmed}}\n    fields: {{disabled-actions: ['set-property rust.vis-item.visibility']}}\n",
                function.fingerprint,
            ),
        )?;
        let error = reviewed
            .execute(&project, revisions, &|| true, &|_, _| {})
            .expect_err("step two lost its grant");
        assert!(
            error.to_string().contains("Step 2") && error.to_string().contains("0 completed"),
            "{error}"
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
        assert_eq!(fs::read(dir.path().join("b.rs"))?, source);
        assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
        assert!(!dir.path().join(RECEIPT).exists());
        assert_eq!(provider.calls(), preparations);
    }
    Ok(())
}

#[test]
fn withdrawing_a_later_rename_rejects_the_plan_before_its_first_write() -> io::Result<()> {
    let (dir, project, provider) = project()?;
    let caller = dir.path().join("b.rs");
    fs::write(&caller, "fn caller() {}\n")?;
    let mut revisions = observed();
    let plan = caller_plan()?.review(&project, &mut revisions, &|| true)?;
    provider.withdraw();

    let error = plan
        .execute(&project, revisions, &|| true, &|_, _| {})
        .expect_err("the reviewed offer was withdrawn");
    assert!(error.to_string().contains("fixture.rename"), "{error}");
    assert_eq!(fs::read_to_string(caller)?, "fn caller() {}\n");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(dir.path().join("caller.txt"))?, CALLER);
    assert_eq!(provider.calls(), 1);
    Ok(())
}

#[test]
fn a_disk_only_provider_cannot_approve_a_projected_rename() -> io::Result<()> {
    let (dir, mut project, _) = project()?;
    project.workspace.registrations =
        vec![rename_registration(Arc::new(RenameProvider::disk_only()))];
    let caller = dir.path().join("b.rs");
    fs::write(&caller, "fn caller() {}\n")?;
    let err = caller_plan()?
        .review(&project, &mut observed(), &|| true)
        .expect_err("cannot resolve on projected files");
    let message = err.to_string();
    assert!(
        message.contains("Step 2") && message.contains("projected workspace"),
        "{message}"
    );
    assert_eq!(fs::read_to_string(caller)?, "fn caller() {}\n");
    Ok(())
}

#[test]
fn prepare_against_the_earlier_set_then_address_the_rename_result() -> io::Result<()> {
    let (dir, project, provider) = project()?;
    let caller = dir.path().join("b.rs");
    fs::write(&caller, "fn caller() {}\n")?;
    let mut revisions = observed();
    let plan = caller_plan()?.review(&project, &mut revisions, &|| true)?;
    let steps = plan.review_steps();
    assert!(
        steps[1]
            .replacements
            .iter()
            .any(|r| r.file == "b.rs" && r.old.as_bytes() == b"reset")
    );
    assert!(steps[2].details.iter().any(|d| d.contains(RESULT)));
    assert_eq!(fs::read_to_string(&caller)?, "fn caller() {}\n");
    let events = RefCell::new(Vec::new());
    plan.execute(&project, revisions, &|| true, &|msg, _| {
        events.borrow_mut().push(msg)
    })?;
    assert!(
        events
            .borrow()
            .iter()
            .any(|m| m.contains("applied caller.txt:1:9"))
    );
    assert!(fs::read_to_string(caller)?.contains("Engine::restart();"));
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains("pub fn restart"));
    assert_eq!(provider.calls(), 1);
    Ok(())
}

#[test]
fn create_can_reference_a_tagged_declaration_renamed_by_an_earlier_step() -> io::Result<()> {
    check_projected_reference("")
}

#[test]
fn create_can_reference_a_project_child_of_a_renamed_declaration() -> io::Result<()> {
    check_projected_reference("/note")
}

fn check_projected_reference(suffix: &str) -> io::Result<()> {
    let (dir, project, _) = project()?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  renamable: {actions: [[workspace, fixture.rename]]}\n  eligible: {}\n  annotated: {children: [note]}\n  review:\n    properties:\n      source: {type: reference, required: true, target-tag: eligible}\ntag-extensions:\n  rust.fn: {tags: [renamable]}\n  rust.field: {tags: [review]}\n",
    )?;
    let fields = b"struct State {}\n";
    fs::write(dir.path().join("b.rs"), fields)?;
    let (outline, _) = project.agent_outline("a.rs", SOURCE, &|| true)?;
    let method = outline
        .nodes
        .iter()
        .find(|node| node.path == TARGET)
        .expect("method");
    let tags = dir.path().join(".ardent/views/a.rs");
    fs::create_dir_all(&tags)?;
    fs::write(
        tags.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{TARGET}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [eligible, annotated]}}\n  - anchor: {{path: '{TARGET}/note', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}\n    fields: {{tags: [eligible]}}\n",
            method.fingerprint
        ),
    )?;
    let plan = |reference: &str| -> io::Result<Plan> {
        Ok(serde_json::from_value(json!({"steps":[rename(), {
            "reason":"Link the field to its method", "verb":"create-node",
            "target":{"node_path":"b.rs#struct State"},
            "arguments":["rust.field"], "initialization":[{"owner":".","declaration":"system.root.name","value":"counter"}, {"owner":".","declaration":"rust.field.declared-type","value":"u32"}, {"owner":".","declaration":"review.source","value":format!("@[{reference}]")}]
        }]}))?)
    };
    let mut revisions = BTreeMap::from([
        ("a.rs".into(), structure::content_hash(SOURCE)),
        ("b.rs".into(), structure::content_hash(fields)),
    ]);
    let target = format!("{TARGET}{suffix}");
    let result = format!("{RESULT}{suffix}");
    assert!(
        plan(&target)?
            .review(&project, &mut revisions, &|| true)
            .is_err()
    );
    let reviewed = plan(&result)?.review(&project, &mut revisions, &|| true)?;
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read(dir.path().join("b.rs"))?, fields);
    reviewed.execute(&project, revisions, &|| true, &|_, _| {})?;
    let saved = fs::read_to_string(dir.path().join(".ardent/views/b.rs/@tags.yaml"))?;
    assert!(saved.contains(&format!("@[{result}]")), "{saved}");
    Ok(())
}

#[test]
fn an_external_edit_between_steps_preserves_the_completed_set() -> io::Result<()> {
    let (dir, project, provider) = project()?;
    let caller = dir.path().join("b.rs");
    fs::write(&caller, "fn caller() {}\n")?;
    let mut revisions = observed();
    let plan = caller_plan()?.review(&project, &mut revisions, &|| true)?;
    let side_file = dir.path().join("caller.txt");
    let result = plan.execute(&project, revisions, &|| true, &|msg, _| {
        if msg.starts_with("Step 1 completed") {
            fs::write(&side_file, "external change").expect("update fixture");
        }
    });
    let error = result.expect_err("changed resolution input").to_string();
    assert!(
        error.contains("Step 2") && error.contains("1 completed") && error.contains("skipped"),
        "{error}"
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
    assert_eq!(fs::read_to_string(side_file)?, "external change");
    assert!(fs::read_to_string(caller)?.contains("Engine::reset();"));
    assert_eq!(provider.calls(), 1);
    Ok(())
}

#[test]
fn retrying_sync_after_rename_preserves_the_published_source() -> io::Result<()> {
    let (dir, mut project, provider) = project()?;
    fs::write(dir.path().join("broken.rs"), "fn (")?;
    let revision = project.agent_outline("a.rs", SOURCE, &|| true)?.1;
    let args = ["restart".into()];
    let ActionPreview::Complete { digest, .. } =
        project.preview(TARGET, &revision, &rename_request(&args), &|| true)?
    else {
        return Err(io::Error::other("expected complete preview"));
    };
    let done = project.execute_preview(TARGET, &revision, &rename_request(&args), &digest)?;
    let error = done
        .refresh_error
        .expect("committed edit with a sync error");
    assert!(
        error.contains("applied a.rs:") && error.contains("applied caller.txt:1:9"),
        "{error}"
    );
    assert!(error.contains("sync failed"), "{error}");
    let published = [dir.path().join("a.rs"), dir.path().join("caller.txt")];
    let before_retry = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400);
    for path in &published {
        fs::File::options()
            .write(true)
            .open(path)?
            .set_modified(before_retry)?;
    }
    fs::write(dir.path().join("broken.rs"), "fn fixed() {}")?;
    let report = sync::run_at(&project, sync::Run::Once)
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty());
    assert!(report.files.iter().all(|(_, error)| error.is_none()));
    for path in &published {
        assert_eq!(fs::metadata(path)?.modified()?, before_retry, "{path:?}");
    }
    assert_eq!(
        fs::read_to_string(dir.path().join("a.rs"))?,
        "impl Engine { fn restart(&self) {} }\n"
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("caller.txt"))?,
        "Engine::restart(); Timer::reset();\n"
    );
    assert_eq!(provider.calls(), 1);
    Ok(())
}

#[test]
fn final_rename_check_revalidates_permissions_and_callers_after_suspension() -> io::Result<()> {
    for revoke in [true, false] {
        let (dir, project, provider) = project()?;
        let (ready, entered) = std::sync::mpsc::channel();
        let release = Arc::new(tokio::sync::Notify::new());
        let resume = release.clone();
        assert!(
            provider
                .verify
                .set(Box::new(move || {
                    ready.send(()).expect("announce verification");
                    ardent_execution::wait(resume.notified()).expect("worker can suspend");
                }))
                .is_ok()
        );
        let plan: Plan = serde_json::from_value(json!({"steps":[rename()]}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(SOURCE))]);
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        let write = ardent_execution::spawn(move || {
            reviewed.execute(&project, revisions, &|| true, &|_, _| {})
        })?;
        entered
            .recv_timeout(std::time::Duration::from_secs(10))
            .map_err(io::Error::other)?;
        let lock = ardent_core::layout::open_lock(&dir.path().join(".ardent/cache/lock"))?;
        assert!(matches!(
            lock.try_lock(),
            Err(std::fs::TryLockError::WouldBlock)
        ));
        let caller = dir.path().join("caller.txt");
        if revoke {
            fs::write(
                dir.path().join(".ardent/config.yaml"),
                "schema: 1\nformats: {rust: {}}\n",
            )?;
        } else {
            fs::write(&caller, "external change")?;
        }
        release.notify_one();
        assert!(write.join()?.is_err());
        assert_eq!(fs::read(dir.path().join("a.rs"))?, SOURCE);
        assert_eq!(
            fs::read_to_string(caller)?,
            if revoke { CALLER } else { "external change" }
        );
        assert!(!dir.path().join(RECEIPT).exists());
        assert_eq!(provider.calls(), 1);
    }
    Ok(())
}

#[test]
fn simultaneous_approvals_publish_only_one_reviewed_revision() -> io::Result<()> {
    let (dir, project, _) = project()?;
    let start = Arc::new(tokio::sync::Barrier::new(2));
    let mut jobs = Vec::new();
    for name in ["restart", "clear"] {
        let mut step = rename();
        step["arguments"] = json!([name]);
        let plan: Plan = serde_json::from_value(json!({"steps":[step]}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(SOURCE))]);
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        let project = project.clone();
        let start = start.clone();
        jobs.push(ardent_execution::spawn(move || {
            ardent_execution::wait(start.wait()).expect("worker can suspend");
            reviewed
                .execute(&project, revisions, &|| true, &|_, _| {})
                .map(|_| name)
        })?);
    }
    let mut published = Vec::new();
    for job in jobs {
        if let Ok(name) = job.join()? {
            published.push(name);
        }
    }
    assert_eq!(published.len(), 1);
    assert_eq!(
        fs::read_to_string(dir.path().join("caller.txt"))?,
        CALLER.replacen("reset", published[0], 1)
    );
    assert_eq!(
        fs::read_to_string(dir.path().join("a.rs"))?,
        std::str::from_utf8(SOURCE)
            .expect("source")
            .replace("reset", published[0])
    );
    Ok(())
}

#[test]
fn rename_reports_calculated_links_in_unchanged_sources_after_publication() -> io::Result<()> {
    use crate::browse::CANDIDATE_SESSIONS;
    let (dir, project, _) = project()?;
    for i in 0..5 {
        fs::write(dir.path().join(format!("a{i}.rs")), "fn untouched() {}\n")?;
    }
    fs::write(dir.path().join("b.rs"), "struct Referrer;\n")?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  renamable: {actions: [[workspace, fixture.rename]]}
  review:
    properties:
      link: {type: reference, formula: '"@[a.rs#impl Engine/fn reset]"'}
    requires: [review.link]
tag-extensions:
  rust.fn: {tags: [renamable]}
  rust.struct: {tags: [review]}
"#,
    )?;
    let plan: Plan = serde_json::from_value(json!({"steps":[rename()]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(SOURCE))]);
    CANDIDATE_SESSIONS.set(0);
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    let report = sync::run(dir.path()).map_err(|e| io::Error::other(e.to_string()))?;
    assert!(
        report
            .warnings
            .iter()
            .any(|message| message.contains("b.rs#struct Referrer")
                && message.contains("review.link")),
        "{:?}",
        report.warnings
    );
    assert!(!dir.path().join(RECEIPT).exists());
    Ok(())
}

#[test]
fn workspace_rename_can_break_an_invariant() -> io::Result<()> {
    let (dir, project, _) = project()?;
    let path = dir.path().join(".ardent/config.yaml");
    let config = fs::read_to_string(&path)?.replace(
        "rust.fn: {tags: [renamable]}",
        r#"rust.fn:
    tags: [renamable]
    invariants:
      - {name: stable, formula: 'node.name != "restart"', message: Keep the method name}"#,
    );
    fs::write(path, config)?;
    let plan: Plan = serde_json::from_value(json!({"steps":[rename()]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(SOURCE))]);
    plan.review(&project, &mut revisions, &|| true)?.execute(
        &project,
        revisions,
        &|| true,
        &|_, _| {},
    )?;
    let report = sync::run(dir.path()).map_err(|e| io::Error::other(e.to_string()))?;
    assert!(
        report
            .warnings
            .iter()
            .any(|message| message.contains("Keep the method name"))
    );
    assert!(!dir.path().join(RECEIPT).exists());
    Ok(())
}
