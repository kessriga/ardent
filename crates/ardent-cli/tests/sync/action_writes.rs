use std::fs;
use std::process::Stdio;

use super::super::{Project, TestResult, common};
use ardent_core::layout;

#[test]
fn competing_creates_preserve_both_inserts_in_source_and_structure() -> TestResult {
    let project = Project::new()?;
    let file = "src/shared.rs";
    let parent = "src/shared.rs#impl Shared";
    project.write(file, "impl Shared {}\n")?;
    project.sync()?.assert_success();

    let lock = layout::open_lock(&project.path(".ardent").join(layout::LOCK_FILE))?;
    lock.lock()?;
    let spawn = |name| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args(["action", "run", parent, "create", "rust.fn", name])
            .current_dir(project.root())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
    };
    let first = spawn("first")?;
    let second = spawn("second")?;
    drop(lock);

    for process in [first, second] {
        let output = process.wait_with_output()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let bytes = fs::read_to_string(project.path(file))?;
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure(file)?)?;
    for name in ["first", "second"] {
        assert_eq!(bytes.matches(&format!("fn {name}() {{}}")).count(), 1);
        assert!(
            structure.outline.nodes.iter().any(
                |node| node.path == format!("{parent}/fn {name}") && node.type_tag == "rust.fn"
            )
        );
    }
    Ok(())
}
