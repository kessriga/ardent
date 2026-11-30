use super::{Project, SPEC_STRUCTURE, TestResult, snapshot, without_example_values};

#[test]
fn invalid_edit_declaration_preserves_its_entries_until_the_manifest_is_fixed() -> TestResult {
    let project = Project::new()?;
    let manifest = ".ardent/plugins/tasks/plugin.yaml";
    let stored = ".ardent/views/README.md/tasks.yaml";
    let before = ".ardent/views/README.md/notes.yaml";
    let after = ".ardent/views/README.md/todo.yaml";
    let consumer = ".ardent/views/README.md/test-view.yaml";
    let base = "schema: 1\nname: tasks\nversion: '1'\nkind: view\ncomponent: view.wasm\n";
    let entry = "schema: 1\nentries:\n  - anchor: {path: README.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {deadline: Friday}\n";
    project.write(
        manifest,
        &format!("{base}writable_fields: {{deadline: unknown}}\n"),
    )?;
    let duplicate = entry.replace("- anchor:", "- id: 4k2m9qx7tb\n    anchor:");
    let referring = duplicate.replace("Friday", "'See @[README.md#Readme]'");
    project.write(stored, &referring)?;
    project.write(
        ".ardent/plugins/test-view/plugin.yaml",
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        project.path(".ardent/plugins/test-view/view.wasm"),
    )?;
    project.write(
        consumer,
        &entry.replace("deadline: Friday", "target: 'README.md#Readme'"),
    )?;
    for (formats, views) in [
        ("{markdown: {}, tasks: {}}", "{test-view: {}}"),
        ("{markdown: {}}", "{tasks: {}, test-view: {}}"),
        ("{markdown: {}}", "{test-view: {}}"),
    ] {
        project.write(before, &duplicate)?;
        project.write(after, &duplicate)?;
        project.write(
            ".ardent/config.yaml",
            &format!("schema: 1\nformats: {formats}\nviews: {views}\n"),
        )?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1));
        assert!(result.stderr().contains("unknown"), "{}", result.stderr());
        assert_eq!(std::fs::read_to_string(project.path(stored))?, referring);
        for repaired in [before, after] {
            assert!(result.stderr().contains(repaired), "{}", result.stderr());
            let text = std::fs::read_to_string(project.path(repaired))?;
            let view = ardent_core::view::ViewFile::from_yaml(&text)?;
            assert!(view.entries[0].created.is_some());
            let id = view.entries[0].id.as_ref().ok_or("missing repaired ID")?;
            assert_ne!(id, "4k2m9qx7tb");
        }
        assert!(std::fs::read_to_string(project.path(consumer))?.contains("link-summary:"));
    }
    project.write(manifest, base)?;
    project.sync()?.assert_success();
    assert!(std::fs::read_to_string(project.path(stored))?.contains("created:"));
    Ok(())
}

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

#[test]
fn computed_formulas_stop_at_their_budget_and_remain_independent() -> TestResult {
    use ardent_format::{CelEngine, CelError};

    let cache = super::common::test_home().join("cache/ardent/compiled/shared");
    let engine = CelEngine::new(Some(&cache))?;
    let mut count = engine.compile("descendants.filter(n, n == 1).size()")?;
    let small = r#"{"node":{},"descendants":[1,2,1]}"#;
    assert_eq!(count.evaluate(small)?, "2");
    assert!(matches!(engine.compile("node."), Err(CelError::Compile(_))));
    assert!(matches!(
        engine.compile("node.missing")?.evaluate(small),
        Err(CelError::Evaluation(_))
    ));
    assert!(matches!(
        engine.compile("descendants")?.evaluate(small),
        Err(CelError::UnsupportedResult)
    ));

    let large = serde_json::json!({"node": {}, "descendants": vec![1; 600]}).to_string();
    let mut nested = engine.compile("descendants.map(n, descendants.map(m, n + m)).size()")?;
    let mut remaining = 80_000_000;
    assert!(matches!(
        nested.evaluate_metered(&large, &mut remaining),
        Err(CelError::ExecutionLimit)
    ));
    assert!(remaining < 80_000_000);
    let before_count = remaining;
    assert_eq!(count.evaluate_metered(small, &mut remaining)?, "2");
    assert!(remaining < before_count);

    // Recovery also has to compile within the document's remaining allowance.
    let mut last_unit = 1;
    assert!(matches!(
        nested.evaluate_metered(small, &mut last_unit),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(last_unit, 0);
    assert!(matches!(
        count.evaluate_metered(small, &mut last_unit),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(nested.evaluate(small)?, "3");
    assert_eq!(count.evaluate(small)?, "2");
    Ok(())
}
