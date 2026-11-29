use std::path::Path;

use ardent_core::view::{FieldValue, Status, ViewFile};

use super::{Project, TestResult, create_project, fs, temp_dir};

const NOTES: &str = include_str!("../../../../examples/notes.md");
const VIEW: &str = include_str!("../../../../examples/.ardent/views/notes.md/markdown-task.yaml");

#[test]
fn disappearing_anchor_quote_requires_confirmation() -> TestResult {
    let project = Project { dir: temp_dir()? };
    create_project(project.root(), &["markdown"])?;
    project.write("notes.md", NOTES)?;
    let path = ".ardent/views/notes.md/markdown-task.yaml";
    let quoted = VIEW.replace(
        "status: confirmed",
        "status: confirmed\n      quote: Send the report\n      lines: 0..1",
    );
    project.write(path, &quoted)?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(path))?, quoted);

    project.write(
        "notes.md",
        &NOTES.replace("Send the report", "Revise the report"),
    )?;
    project.sync()?.assert_success();
    let saved = fs::read_to_string(project.path(path))?;
    let view = ViewFile::from_yaml(&saved)?;
    let anchor = &view.entries[0].anchor.link;
    assert_eq!(anchor.status, Status::Unconfirmed);
    assert_eq!(anchor.was.as_deref(), Some(anchor.path.as_str()));
    assert!(saved.contains("quote: Send the report"));
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(path))?, saved);
    Ok(())
}

#[test]
fn repeated_quote_keeps_its_selected_lines_when_occurrences_overlap() -> TestResult {
    let project = Project { dir: temp_dir()? };
    create_project(project.root(), &["markdown"])?;
    project.write("notes.md", "head\nX\nX\nX\n")?;
    let path = ".ardent/views/notes.md/markdown-task.yaml";
    project.write(
        path,
        r#"schema: 1
entries:
  - anchor:
      path: notes.md
      fingerprint: '0000000000000000'
      status: confirmed
      quote: "X\nX"
      lines: 2..4
    fields: {}
"#,
    )?;
    project.sync()?.assert_success();
    let saved = fs::read_to_string(project.path(path))?;
    assert!(saved.contains("lines: 2..4"), "{saved}");
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(path))?, saved);
    Ok(())
}

#[test]
fn references_follow_normalized_fields_and_their_order() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nviews: {test-view: {}}\n",
    )?;
    project.write(
        ".ardent/plugins/test-view/plugin.yaml",
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        project.path(".ardent/plugins/test-view/view.wasm"),
    )?;
    project.write("labels.md", "# @[docs/spec.md]\n")?;
    let path = ".ardent/views/README.md/test-view.yaml";
    project.write(
        path,
        "schema: 1
entries:
  - anchor: {path: README.md, fingerprint: '0000000000000000', status: confirmed}
    fields:
      last-label: '@[README.md]'
      text: 'Read @[README.md#Readme]'
      file: labels.md
",
    )?;

    project.sync()?.assert_success();
    let saved = fs::read_to_string(project.path(path))?;
    let mut view = ViewFile::from_yaml(&saved)?;
    let entry = &view.entries[0];
    assert_eq!(
        entry.fields.keys().map(String::as_str).collect::<Vec<_>>(),
        ["text", "file", "last-label", "last-parent"]
    );
    assert_eq!(
        entry.fields["last-label"],
        FieldValue::Text("@[docs/spec.md]".into())
    );
    assert_eq!(
        entry
            .refs
            .iter()
            .map(|link| link.path.as_str())
            .collect::<Vec<_>>(),
        ["README.md#Readme", "docs/spec.md"]
    );
    view.entries[0].fields.move_index(3, 0);
    project.write(path, &ardent_core::yaml::to_string(&view)?)?;
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(path))?, saved);
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(path))?, saved);
    Ok(())
}

#[test]
fn duplicate_ids_follow_byte_order_across_directory_components() -> TestResult {
    let project = Project { dir: temp_dir()? };
    create_project(project.root(), &["markdown"])?;
    for file in ["a.md", "a/notes.md"] {
        project.write(file, NOTES)?;
        project.write(
            &format!(".ardent/views/{file}/markdown-task.yaml"),
            &VIEW.replace("notes.md#", &format!("{file}#")),
        )?;
    }
    let first = project.path(".ardent/views/a.md/markdown-task.yaml");
    let later = project.path(".ardent/views/a/notes.md/markdown-task.yaml");
    let original = fs::read_to_string(&first)?;
    let result = project.sync()?;
    result.assert_success();
    assert!(result.stderr().contains("duplicate entry"));
    assert_eq!(fs::read_to_string(&first)?, original);
    let repaired = fs::read_to_string(&later)?;
    let view = ViewFile::from_yaml(&repaired)?;
    assert_ne!(view.entries[0].id.as_deref(), Some("4k2m9qx7tb"));
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(&first)?, original);
    assert_eq!(fs::read_to_string(&later)?, repaired);
    Ok(())
}
