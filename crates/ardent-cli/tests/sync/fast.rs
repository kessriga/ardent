use super::{Project, SPEC_STRUCTURE, TestResult, snapshot, without_example_values};

#[test]
fn writes_the_markdown_example_of_the_spec() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    assert_eq!(
        without_example_values(&project.structure("docs/spec.md")?),
        without_example_values(SPEC_STRUCTURE)
    );
    Ok(())
}

#[test]
fn second_sync_scans_nothing_and_writes_nothing() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    let before = snapshot(&project.path(".ardent/cache/files"))?;
    let run = project.sync()?;
    run.assert_success();
    assert!(run.stdout().contains("0 scanned"), "{}", run.stdout());
    assert_eq!(snapshot(&project.path(".ardent/cache/files"))?, before);
    Ok(())
}

#[test]
fn edited_file_is_scanned_again() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    project.write("README.md", "# Readme\n\nRead me.\n\n## Install\n")?;
    let run = project.sync()?;
    run.assert_success();
    assert!(run.stdout().contains("1 scanned"), "{}", run.stdout());
    let structure = project.structure("README.md")?;
    assert!(
        structure.contains("path: README.md#Readme/Install"),
        "{structure}"
    );
    Ok(())
}

#[test]
fn syntax_error_keeps_the_structure_of_the_last_scan() -> TestResult {
    let project = Project::new()?;
    project.write("src/lib.rs", "fn run() {}\n")?;
    project.sync()?.assert_success();
    let before = project.structure("src/lib.rs")?;
    project.write("src/lib.rs", "fn run() {}\nfn helper(\n")?;
    let run = project.sync()?;
    assert_eq!(run.code(), Some(1), "stderr: {}", run.stderr());
    assert!(
        run.stderr().contains("src/lib.rs: syntax error"),
        "{}",
        run.stderr()
    );
    assert_eq!(project.structure("src/lib.rs")?, before);
    project.write("src/lib.rs", "fn run() {}\nfn helper() {}\n")?;
    project.sync()?.assert_success();
    let after = project.structure("src/lib.rs")?;
    assert!(after.contains("path: src/lib.rs#fn helper\n"), "{after}");
    Ok(())
}
