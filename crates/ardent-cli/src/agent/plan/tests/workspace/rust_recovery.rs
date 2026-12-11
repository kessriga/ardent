use std::process::Command;

use super::*;

#[test]
fn live_rust_recovery_rechecks_sibling_callers() -> io::Result<()> {
    if !Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        eprintln!("Skipping the recovery smoke test: rust-analyzer is unavailable.");
        return Ok(());
    }
    let user = tempfile::tempdir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nlanguage-servers: {rust: {}}\n",
    )?;
    let test = format!(
        "{}::recover_partial_rust_rename",
        module_path!().split_once("::").expect("test module").1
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

#[test]
#[ignore = "runs in a child process with isolated user settings"]
fn recover_partial_rust_rename() -> io::Result<()> {
    let source = b"pub struct Engine;\nimpl Engine { pub fn reset(&self) {} }\nmod b; mod z;\n";
    let caller = "pub fn call(e: crate::Engine) { e.reset(); }\n";
    let (workspace, _) = rust_project(source)?;
    let library = workspace.path().join("library");
    let consumer = workspace.path().join("consumer");
    fs::create_dir(&library)?;
    fs::create_dir(&consumer)?;
    for file in [".ardent", "a.rs"] {
        fs::rename(workspace.path().join(file), library.join(file))?;
    }
    fs::write(
        workspace.path().join("Cargo.toml"),
        "[workspace]\nresolver='2'\nmembers=['library','consumer']\n",
    )?;
    fs::write(
        library.join("Cargo.toml"),
        "[package]\nname='library'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='a.rs'\n",
    )?;
    fs::write(
        consumer.join("Cargo.toml"),
        "[package]\nname='consumer'\nversion='0.1.0'\nedition='2021'\n[lib]\npath='lib.rs'\n[dependencies]\nlibrary={path='../library'}\n",
    )?;
    let sibling = consumer.join("lib.rs");
    fs::write(&sibling, "")?;
    for file in ["b.rs", "z.rs"] {
        fs::write(library.join(file), caller)?;
    }

    let project = Project::new(&library);
    let mut step = rename();
    step["verb"] = json!("rust.rename");
    let plan: Plan = serde_json::from_value(json!({"steps":[step]}))?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let reviewed = plan.review(&project, &mut revisions, &|| true)?;
    let second = library.join("b.rs");
    let active = || fs::read_to_string(&second).is_ok_and(|text| text == caller);
    let error = reviewed
        .execute(&project, revisions, &active, &|_, _| {})
        .expect_err("stop after two exchanges");
    assert!(error.to_string().contains("skipped z.rs:"), "{error}");
    let renamed = fs::read(library.join("a.rs"))?;
    assert!(std::str::from_utf8(&renamed).is_ok_and(|text| text.contains("fn restart(")));
    assert_eq!(
        fs::read_to_string(&second)?,
        caller.replace("reset", "restart")
    );
    drop(project);

    let sibling_call = "pub fn added(e: library::Engine) { e.reset(); }";
    fs::write(&sibling, sibling_call)?;
    let restarted = Project::new(&library);
    let error = run_sync(&restarted).expect_err("sibling changes the approved scope");
    assert!(
        error
            .to_string()
            .contains("outside the project write policy"),
        "{error}"
    );
    assert!(library.join(RECEIPT).is_file());
    assert_eq!(fs::read(library.join("a.rs"))?, renamed);
    assert_eq!(fs::read_to_string(library.join("z.rs"))?, caller);
    assert_eq!(fs::read_to_string(&sibling)?, sibling_call);

    fs::write(sibling, "")?;
    run_sync(&restarted)?;
    assert!(!library.join(RECEIPT).exists());
    assert_eq!(
        fs::read_to_string(library.join("z.rs"))?,
        caller.replace("reset", "restart")
    );
    Ok(())
}
