#[path = "deletion_boundaries.rs"]
mod boundaries;
#[path = "deletion_references.rs"]
mod references;

use std::fs;
use std::io;
use std::process::{Output, Stdio};

use super::super::{Project, TestResult, common};

fn action(project: &Project, args: &[&str]) -> io::Result<Output> {
    common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .arg("action")
        .args(args)
        .current_dir(project.root())
        .stdin(Stdio::null())
        .output()
}

fn successful(output: Output) -> Result<String, Box<dyn std::error::Error>> {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

#[test]
fn a_required_tag_reference_protects_its_target_without_nodes_or_invariants() -> TestResult {
    let project = Project::new()?;
    let file = "other.md";
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[other.md#Target]"'}
    requires: [review.link]
"#;
    project.write(".ardent/config.yaml", config)?;
    project.write(file, "# Target\n")?;
    for verb in ["preview", "run"] {
        let output = action(&project, &[verb, "other.md#Target", "delete-node"])?;
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{message}");
        assert!(
            message.contains("#review: review.link") && message.contains("@[other.md#Target]"),
            "{message}"
        );
        assert_eq!(fs::read_to_string(project.path(file))?, "# Target\n");
        assert_eq!(
            fs::read_to_string(project.path(".ardent/config.yaml"))?,
            config
        );
    }
    project.write(file, "")?;
    for _ in 0..2 {
        let sync = project.sync()?;
        sync.assert_success();
        assert_eq!(sync.stderr().matches("#review: review.link").count(), 1);
    }
    project.write(file, "# Target\n")?;
    assert!(!project.sync()?.stderr().contains("review.link"));
    Ok(())
}

#[test]
fn deleting_a_calculated_target_checks_unchanged_files_before_writing() -> TestResult {
    let project = Project::new()?;
    project.write("other.md", "# Target\n")?;
    project.write("notes.md", "# Referrer\n")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[other.md#Target]"'}
    requires: [review.link]
tag-extensions:
  markdown.heading:
    tags: [review]
"#;
    for rule in [
        "",
        r#"    invariants:
      - {name: valid, formula: 'node.properties.link == "@[other.md#Target]"', message: Expected a valid link}
"#,
    ] {
        project.write(".ardent/config.yaml", &format!("{config}{rule}"))?;
        for verb in ["preview", "run"] {
            let result = action(&project, &[verb, "other.md#Target", "delete-node"])?;
            let message = String::from_utf8_lossy(&result.stderr);
            assert!(!result.status.success(), "{message}");
            assert!(message.contains("review.link"), "{message}");
            if !rule.is_empty() {
                assert!(message.contains("Expected a valid link"), "{message}");
            }
            assert_eq!(fs::read_to_string(project.path("other.md"))?, "# Target\n");
        }
    }
    Ok(())
}

#[test]
fn deleting_a_rust_function_removes_its_annotations_and_intervening_comments() -> TestResult {
    let project = Project::new()?;
    let file = "lib.rs";
    let before = "// Keep.\n";
    let after = "fn public() {}\n";
    project.write(
        file,
        &format!("{before}#[cfg(any())]\n// Between.\n/// Hidden.\nfn hidden() {{}}\n{after}"),
    )?;
    let owner = "lib.rs#fn hidden";
    for child in ["attribute.1", "doc-comment.1"] {
        let path = format!("{owner}/{child}");
        assert!(
            successful(action(&project, &["list", &path])?)?
                .contains(&format!("delete-node on {path}"))
        );
    }
    assert_eq!(
        successful(action(&project, &["run", owner, "delete-node"])?)?,
        file
    );
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        format!("{before}{after}")
    );
    Ok(())
}

#[test]
fn rust_deletion_preserves_neighbors_and_honors_the_reviewed_revision() -> TestResult {
    let project = Project::new()?;
    let file = "engine.rs";
    let node = "engine.rs#impl Engine/fn reset";
    let original = "impl Engine {\r\n    // keep\r\n    /// Reset.\r\n    #[inline]\r\n    fn reset() {}\r\n    fn next() { Self::reset(); }\r\n}\r\n";
    project.write(file, original)?;
    let listing = successful(action(&project, &["list", "--with-revision", node])?)?;
    assert!(listing.contains(&format!(
        "delete-node on {node} (this node and all its descendants)"
    )));
    let revision = listing
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("revision "))
        .ok_or("missing revision")?;
    let changed = format!("// external\r\n{original}");
    project.write(file, &changed)?;
    for args in [
        vec!["run", "--revision", revision, node, "delete-node"],
        vec!["run", node, "delete-node", "extra"],
        vec!["run", file, "delete-node"],
        vec!["run", "engine.rs#impl Engine/fn missing", "delete-node"],
    ] {
        assert!(!action(&project, &args)?.status.success(), "{args:?}");
        assert_eq!(fs::read(project.path(file))?, changed.as_bytes());
    }
    assert_eq!(
        successful(action(&project, &["run", node, "delete-node"])?)?,
        "engine.rs#impl Engine"
    );
    assert_eq!(
        fs::read(project.path(file))?,
        b"// external\r\nimpl Engine {\r\n    // keep\r\n    fn next() { Self::reset(); }\r\n}\r\n"
    );
    Ok(())
}

#[test]
fn markdown_deletion_checks_the_surviving_parent_and_renumbers_peers() -> TestResult {
    let project = Project::new()?;
    let file = "guide.md";
    let section = "guide.md#Install.1";
    let peer = "# Install\n\n- retain\n";
    project.write(
        file,
        &format!("# Install\n\nfirst\n\n---\n\n### Nested\n\ntext\n\n{peer}"),
    )?;
    assert_eq!(
        successful(action(&project, &["run", section, "delete-node"])?)?,
        file
    );
    assert_eq!(fs::read_to_string(project.path(file))?, peer);
    let only_item = "guide.md#Install/list.1/item.1";
    assert!(!successful(action(&project, &["list", only_item])?)?.contains("delete-node on"));
    assert!(
        !action(&project, &["run", only_item, "delete-node"])?
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(project.path(file))?, peer);
    assert_eq!(
        successful(action(
            &project,
            &["run", "guide.md#Install", "delete-node"]
        )?)?,
        file
    );
    assert!(fs::read(project.path(file))?.is_empty());
    Ok(())
}

#[test]
fn deleting_a_heading_from_a_list_item_preserves_the_list_boundary() -> TestResult {
    let project = Project::new()?;
    let file = "guide.md";
    project.write(file, "- ## First\r\n- second\r\n")?;
    let parent = "guide.md#list.1/item.1";
    assert_eq!(
        successful(action(
            &project,
            &["run", &format!("{parent}/First"), "delete-node"]
        )?)?,
        parent
    );
    assert_eq!(fs::read(project.path(file))?, b"- \r\n- second\r\n");
    Ok(())
}

#[test]
fn deleting_a_quoted_heading_keeps_its_peers_original_prefix() -> TestResult {
    let project = Project::new()?;
    project.write("guide.md", ">## A\n> ## B\n")?;
    assert_eq!(
        successful(action(
            &project,
            &["run", "guide.md#quote.1/A", "delete-node"]
        )?)?,
        "guide.md#quote.1"
    );
    assert_eq!(fs::read(project.path("guide.md"))?, b">\n> ## B\n");
    Ok(())
}

#[test]
fn a_disabled_method_is_removed_only_with_its_enabled_impl() -> TestResult {
    let project = Project::new()?;
    let file = "engine.rs";
    let node = "engine.rs#impl Engine/fn reset";
    let source = "impl Engine { fn reset() {} fn next() {} }\n";
    project.write(file, source)?;
    project.sync()?.assert_success();
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure(file)?)?;
    let selected = structure
        .outline
        .nodes
        .iter()
        .find(|n| n.path == node)
        .ok_or("missing method")?;
    project.write(".ardent/views/engine.rs/@tags.yaml", &format!(
        "schema: 1\nentries:\n  - anchor: {{path: '{node}', fingerprint: '{}', status: confirmed}}\n    fields: {{disabled-actions: [delete]}}\n", selected.fingerprint
    ))?;
    assert!(!successful(action(&project, &["list", node])?)?.contains("delete-node on"));
    assert!(
        !action(&project, &["run", node, "delete-node"])?
            .status
            .success()
    );
    assert_eq!(fs::read_to_string(project.path(file))?, source);
    assert_eq!(
        successful(action(
            &project,
            &["run", "engine.rs#impl Engine", "delete-node"]
        )?)?,
        file
    );
    assert!(fs::read(project.path(file))?.is_empty());
    Ok(())
}

#[test]
fn retry_sync_after_a_committed_deletion_preserves_the_next_section() -> TestResult {
    let project = Project::new()?;
    project.write("guide.md", "# Remove\n\n## Nested\n\nx\n\n# Keep\n")?;
    project.write("broken.rs", "fn (")?;
    let result = action(&project, &["run", "guide.md#Remove", "delete-node"])?;
    assert!(!result.status.success());
    let diagnostic = String::from_utf8(result.stderr)?;
    assert!(
        diagnostic.contains("Deleted subtree") && diagnostic.contains("Sync failed"),
        "{diagnostic}"
    );
    assert_eq!(fs::read(project.path("guide.md"))?, b"# Keep\n");
    project.write("broken.rs", "fn fixed() {}")?;
    project.sync()?.assert_success();
    assert_eq!(fs::read(project.path("guide.md"))?, b"# Keep\n");
    assert!(project.structure("guide.md")?.contains("guide.md#Keep"));
    Ok(())
}
