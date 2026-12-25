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
fn deletion_recognizes_a_direct_child_among_descendants() -> TestResult {
    let project = Project::new()?;
    let source = "# Keep\n## Child\n";
    project.write("notes.md", source)?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      broken: {type: integer, formula: "1 / 0"}
    preconditions:
      delete-node:
        - name: protect
          message: Keep the direct child
          formula: >-
            node == entity && !descendants.exists(d, d.name == "Child" && d in children)
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let delete = |verb: &str| action(&project, &[verb, "notes.md#Keep", "delete-node"]);
    for verb in ["preview", "run"] {
        let output = delete(verb)?;
        let error = String::from_utf8(output.stderr)?;
        assert!(!output.status.success(), "{verb}");
        assert!(
            error.contains("Keep the direct child") && error.contains("condition is false"),
            "{error}"
        );
        assert_eq!(fs::read_to_string(project.path("notes.md"))?, source);
    }
    project.write("notes.md", "# Keep\n## Other\n### Child\n")?;
    successful(delete("preview")?)?;
    Ok(())
}

#[test]
fn deletion_checks_each_childs_own_local_property() -> TestResult {
    let project = Project::new()?;
    let source = "# Parent\n## Child\n";
    project.write("README.md", source)?;
    project.sync()?.assert_success();
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure("README.md")?)?;
    let parent = &structure.outline.nodes[1];
    let child = &structure.outline.nodes[2];
    let view = |properties: &str, fields: &str| {
        project.write(
            ".ardent/views/README.md/@tags.yaml",
            &format!(
                r#"schema: 1
entries:
- id: '0000000001'
  anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}
  properties: {{priority: integer}}
  fields: {{self.priority: 3}}
- id: '0000000002'
  anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}
  properties: {properties}
  fields: {fields}
"#,
                parent.path, parent.fingerprint, child.path, child.fingerprint
            ),
        )
    };
    for nodes in ["children", "descendants"] {
        project.write(".ardent/config.yaml", &format!(r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    preconditions:
      delete-node:
        - name: local
          message: Check priority
          formula: "{nodes}.all(c, !('self.priority' in c.properties) || c.properties['self.priority'] < 4)"
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#))?;
        let delete = |verb: &str| action(&project, &[verb, "README.md#Parent", "delete-node"]);
        view("{}", "{}")?;
        successful(delete("preview")?)?;
        view("{priority: integer}", "{self.priority: 3}")?;
        successful(delete("preview")?)?;
        for (properties, fields, reason) in [
            (
                "{priority: integer}",
                "{self.priority: 4}",
                "condition is false",
            ),
            (
                "{priority: {type: integer, formula: '1 / 0'}}",
                "{}",
                "Division by zero",
            ),
        ] {
            view(properties, fields)?;
            for verb in ["preview", "run"] {
                let output = delete(verb)?;
                let error = String::from_utf8(output.stderr)?;
                assert!(!output.status.success(), "{nodes} {reason} {verb}");
                assert!(
                    error.contains("Check priority") && error.contains(reason),
                    "{error}"
                );
                assert_eq!(fs::read_to_string(project.path("README.md"))?, source);
            }
        }
    }
    Ok(())
}

#[test]
fn local_property_lookups_wait_for_execution_on_the_selected_node() -> TestResult {
    let project = Project::new()?;
    project.write("README.md", "# Keep\n# Other\n")?;
    project.sync()?.assert_success();
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure("README.md")?)?;
    let first = &structure.outline.nodes[1];
    project.write(".ardent/views/README.md/@tags.yaml", &format!(
        "schema: 1\nentries:\n- id: 4k2m9qx7tb\n  anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  properties: {{priority: integer}}\n  fields: {{self.priority: 3}}\n",
        first.path, first.fingerprint))?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      label: {type: string, formula: 'node.name == "Keep" ? property(self.priority).name : "skip"'}
    preconditions:
      delete-node:
        - name: local
          message: Check priority
          formula: "property('self.priority') != property(review.priority)"
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    project.write(".ardent/config.yaml", config)?;
    let result = project.sync()?;
    result.assert_success();
    assert!(
        !result.stderr().contains("unknown declaration"),
        "{}",
        result.stderr()
    );
    let preview = |node: &str| action(&project, &["preview", node, "delete-node"]);
    successful(preview("README.md#Keep")?)?;
    let missing = preview("README.md#Other")?;
    assert!(!missing.status.success());
    let diagnostic = String::from_utf8(missing.stderr)?;
    assert!(
        diagnostic.contains("unknown declaration self.priority"),
        "{diagnostic}"
    );
    project.write(
        ".ardent/config.yaml",
        &config.replace(
            "property('self.priority')",
            "true || property(self.priority)",
        ),
    )?;
    successful(preview("README.md#Other")?)?;
    Ok(())
}

#[test]
fn a_double_limit_cannot_round_down_the_count_that_blocks_deletion() -> TestResult {
    let project = Project::new()?;
    let source = "# Keep\n";
    project.write("README.md", source)?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      floor: {type: number, formula: '9007199254740992'}
      count: {type: number, formula: 'node.properties.floor + 1u'}
    preconditions:
      delete-node:
        - {name: limit, formula: 'node.properties.count <= 9007199254740992.0', message: Too many}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    for verb in ["preview", "run"] {
        let output = action(&project, &[verb, "README.md#Keep", "delete-node"])?;
        let error = String::from_utf8(output.stderr)?;
        assert!(!output.status.success(), "{verb}");
        assert!(error.contains("Too many (condition is false)"), "{error}");
        assert_eq!(fs::read_to_string(project.path("README.md"))?, source);
    }
    Ok(())
}

#[test]
fn a_failed_calculation_cannot_look_absent_during_deletion() -> TestResult {
    let project = Project::new()?;
    let source = "# Keep\n";
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      count: {type: integer, formula: '1 / 0'}
    preconditions:
      delete-node:
        - name: protect
          message: Locked
          formula: "{rule}"
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    project.write("README.md", source)?;
    for rule in [
        "!node.properties.exists(k,k=='count')",
        "!has(node.properties.count) || node.name == 'Keep'",
    ] {
        let config = config.replace("{rule}", rule);
        project.write(".ardent/config.yaml", &config)?;
        for verb in ["preview", "run"] {
            let output = action(&project, &[verb, "README.md#Keep", "delete-node"])?;
            let error = String::from_utf8(output.stderr)?;
            assert!(!output.status.success(), "{verb}");
            assert!(
                error.contains("review.count") && error.contains("Division by zero"),
                "{error}"
            );
            assert_eq!(fs::read_to_string(project.path("README.md"))?, source);
            assert_eq!(
                fs::read_to_string(project.path(".ardent/config.yaml"))?,
                config
            );
        }
    }
    Ok(())
}

#[test]
fn a_filtered_child_can_select_the_property_that_blocks_deletion() -> TestResult {
    let project = Project::new()?;
    let source = "# Probe\n\n## F\n\n## T\n";
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      count: {type: integer, formula: '4'}
tag-extensions:
  markdown.heading:
    tags: [review]
    preconditions:
      delete-node:
        - name: protect
          message: Locked
          formula: >-
            !(((children[0].name=='T'?'zz':'co') +
            (([0]+children.map(c,c.name=='T'?c.name:0)).filter(k,type(k)==string)[0]=='T'?'unt':'xx'))
            in node.properties)
"#;
    project.write("README.md", source)?;
    project.write(".ardent/config.yaml", config)?;
    for verb in ["preview", "run"] {
        let output = action(&project, &[verb, "README.md#Probe", "delete-node"])?;
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{message}");
        assert!(
            message.contains("#markdown.heading.@delete-node.protect: Locked (condition is false)"),
            "{message}"
        );
        assert_eq!(fs::read_to_string(project.path("README.md"))?, source);
        assert_eq!(
            fs::read_to_string(project.path(".ardent/config.yaml"))?,
            config
        );
    }
    Ok(())
}

#[test]
fn deleting_a_target_reports_the_invalid_reference_on_an_unused_tag() -> TestResult {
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
        successful(action(&project, &[verb, "other.md#Target", "delete-node"])?)?;
        let expected = if verb == "preview" { "# Target\n" } else { "" };
        assert_eq!(fs::read_to_string(project.path(file))?, expected);
        assert_eq!(
            fs::read_to_string(project.path(".ardent/config.yaml"))?,
            config
        );
    }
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
fn deleting_a_calculated_target_reports_errors_in_unchanged_files() -> TestResult {
    let project = Project::new()?;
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
        project.write("other.md", "# Target\n")?;
        for verb in ["preview", "run"] {
            successful(action(&project, &[verb, "other.md#Target", "delete-node"])?)?;
        }
        let report = project.sync()?;
        report.assert_success();
        let warnings = report.stderr();
        assert!(
            warnings.contains("notes.md#Referrer: review.link"),
            "{warnings}"
        );
        assert_eq!(
            warnings.contains("Expected a valid link"),
            !rule.is_empty(),
            "{warnings}"
        );
        assert_eq!(
            fs::read_to_string(project.path("notes.md"))?,
            "# Referrer\n"
        );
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
