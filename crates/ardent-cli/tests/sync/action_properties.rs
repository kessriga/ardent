use std::fs;

use super::super::{Project, TestResult, common};

#[test]
fn edit_function_properties_incrementally_through_the_project_host() -> TestResult {
    let project = Project::new()?;
    let file = "src/engine.rs";
    let parent = "src/engine.rs#impl Engine";
    project.write(file, "impl Engine {}\n")?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let created = action(&["run", parent, "create", "rust.fn", "reset"])?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let function = String::from_utf8(created.stdout)?.trim().to_owned();
    let listed = action(&["list", "--with-revision", &function])?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let actions = String::from_utf8(listed.stdout)?;
    assert!(actions.contains(&format!("set return-type <value> on {function}")));
    assert!(actions.contains(&format!("set visibility <value> on {function}")));
    let revision = actions
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("revision "))
        .expect("revision");
    let guarded = action(&[
        "run",
        "--revision",
        revision,
        &function,
        "set",
        "return-type",
        "u32",
    ])?;
    assert!(
        guarded.status.success(),
        "{}",
        String::from_utf8_lossy(&guarded.stderr)
    );
    assert_eq!(String::from_utf8(guarded.stdout)?.trim(), function);
    let before = fs::read(project.path(file))?;
    for (node, args) in [
        (function.as_str(), ["set", "visibility", "pub"]),
        (parent, ["create", "rust.fn", "stale"]),
    ] {
        let rejected = action(&[
            "run",
            "--revision",
            revision,
            node,
            args[0],
            args[1],
            args[2],
        ])?;
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("Source changed"));
        assert_eq!(fs::read(project.path(file))?, before);
    }
    for (node, property, value) in [
        (function.as_str(), "visibility", "pub"),
        (function.as_str(), "visibility", "pub(crate)"),
        (function.as_str(), "return-type", "Result<u32, E>"),
    ] {
        let out = action(&["run", node, "set", property, value])?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout)?.trim(), node);
    }
    let bytes = fs::read(project.path(file))?;
    assert!(String::from_utf8_lossy(&bytes).contains("pub(crate) fn reset() -> Result<u32, E> {}"));
    for (node, property, value) in [
        (&function, "declared-type", "u32"),
        (&format!("{function}/return"), "return-type", "u32"),
        (&function, "return-type", "u32; fn other()"),
    ] {
        assert!(
            !action(&["run", node, "set", property, value])?
                .status
                .success()
        );
        assert_eq!(fs::read(project.path(file))?, bytes);
    }
    project.write(file, "pub(crate)fn reset<T>() -> (u8)where T: Copy { 0 }\n")?;
    let node = "src/engine.rs#fn reset";
    for (property, value) in [
        ("visibility", "pub"),
        ("return-type", "u32"),
        (
            "return-type",
            "[u8; { const fn count() -> usize { 4 } count() }]",
        ),
        ("return-type", "u8"),
    ] {
        let result = action(&["run", node, "set", property, value])?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        "pub fn reset<T>() -> u8 where T: Copy { 0 }\n"
    );
    Ok(())
}
