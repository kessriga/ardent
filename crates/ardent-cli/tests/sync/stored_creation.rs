use std::{fs, io, process::Output};

use ardent_core::outline;
use ardent_core::structure::{self, Structure};
use ardent_core::view::{FieldValue, ViewFile};
use serde_json::{Value, json};

use super::super::{Project, TestResult, common};

const FILE: &str = "state.rs";
const PARENT: &str = "state.rs#struct State";
const FIELD: &str = "state.rs#struct State/count";
const SOURCE: &str = "struct Other;\nstruct State {}\n";
const SIDECAR: &str = ".ardent/views/state.rs/@tags.yaml";

fn action(project: &Project, args: &[&str]) -> io::Result<Output> {
    common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .arg("action")
        .args(args)
        .current_dir(project.root())
        .output()
}

fn create(
    project: &Project,
    command: &str,
    scope: Option<&str>,
    bindings: &[&str],
    digest: Option<&str>,
) -> io::Result<Output> {
    let mut args = vec![command, PARENT];
    if let Some(scope) = scope {
        args.extend(["--scope", scope]);
    }
    for binding in bindings {
        args.extend(["--initialize", binding]);
    }
    if let Some(digest) = digest {
        args.extend(["--digest", digest]);
    }
    args.extend(["create-node", "rust.field"]);
    action(project, &args)
}

fn successful(output: Output) -> io::Result<String> {
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    String::from_utf8(output.stdout).map_err(io::Error::other)
}

fn json_preview(output: Output) -> io::Result<Value> {
    serde_json::from_str(&successful(output)?).map_err(io::Error::other)
}

fn rejected(output: Output) -> String {
    assert!(
        !output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn binding(declaration: &str, value: &str) -> String {
    json!({"owner": ".", "declaration": declaration, "value": value}).to_string()
}

#[test]
fn preview_and_publish_a_rust_field_with_a_required_stored_integer() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#112233'
    properties:
      priority: {type: integer, required: true, allowed-values: [1, 2]}
tag-extensions:
  rust.field:
    tags: [review]
"##,
    )?;
    project.write(FILE, SOURCE)?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure(FILE)?)?;
    let other = structure
        .outline
        .nodes
        .iter()
        .find(|n| n.path == "state.rs#struct Other")
        .ok_or("missing Other")?;
    let original = format!(
        "schema: 1\nentries:\n- id: 8m2tw4g6kp\n  created: 2026-11-30T00:00:00Z\n  anchor: {{path: 'state.rs#struct Other', fingerprint: '{}', status: confirmed}}\n  fields: {{system.root.description: untouched}}\n",
        other.fingerprint
    );
    project.write(SIDECAR, &original)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(project.path(FILE), fs::Permissions::from_mode(0o640))?;
        fs::set_permissions(project.path(SIDECAR), fs::Permissions::from_mode(0o600))?;
    }
    let unchanged = |sidecar: &str| -> TestResult {
        assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
        assert_eq!(fs::read_to_string(project.path(SIDECAR))?, sidecar);
        assert!(!project.path(".ardent/.pending-create.yaml").exists());
        Ok(())
    };

    let preview =
        |scope: Option<&str>, bindings: &[&str]| create(&project, "preview", scope, bindings, None);
    let start = json_preview(preview(None, &[])?)?;
    assert_eq!(start["status"], "outstanding");
    let scope = start["scope"].as_str().ok_or("missing preview scope")?;
    let run = |bindings: &[&str], digest: Option<&str>| {
        create(&project, "run", Some(scope), bindings, digest)
    };
    let name = binding("system.root.name", "count");
    let ty = binding("rust.field.declared-type", "u32");
    let priority = binding("review.priority", "2");
    let incomplete = [name.as_str(), ty.as_str()];
    let partial = json_preview(preview(Some(scope), &incomplete)?)?;
    assert_eq!(partial["status"], "outstanding");
    let missing = partial["properties"]
        .as_array()
        .ok_or("missing requirements")?;
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0]["owner"], ".");
    assert_eq!(missing[0]["declaration"], "review.priority");
    assert_eq!(missing[0]["value_type"], "integer");
    assert_eq!(missing[0]["allowed_values"], json!([1, 2]));
    assert_eq!(missing[0]["required"], true);
    unchanged(&original)?;

    let complete = [name.as_str(), ty.as_str(), priority.as_str()];
    rejected(run(&incomplete, None)?);
    let invalid = binding("review.priority", "3");
    assert!(rejected(preview(Some(scope), &[&name, &ty, &invalid])?).contains("permitted"));
    assert!(rejected(preview(Some("different-scope"), &complete)?).contains("different preview"));
    unchanged(&original)?;

    let ready = json_preview(preview(Some(scope), &complete)?)?;
    assert_eq!(ready["status"], "complete");
    assert_eq!(ready["node_path"], FIELD);
    let digest = Some(ready["digest"].as_str().ok_or("missing digest")?);
    unchanged(&original)?;
    for changed in [
        original.replace("untouched", "edited elsewhere"),
        format!("# concurrent editor note\n{original}"),
        original.replace("8m2tw4g6kp", "8m2tw4g6kq"),
    ] {
        project.write(SIDECAR, &changed)?;
        rejected(run(&complete, digest)?);
        unchanged(&changed)?;
    }

    project.write(SIDECAR, &original)?;
    let saved = project.path(".ardent/original-tags");
    fs::rename(project.path(SIDECAR), &saved)?;
    let absent = json_preview(preview(Some(scope), &complete)?)?;
    let empty = "schema: 1\nentries: []\n";
    project.write(SIDECAR, empty)?;
    rejected(run(
        &complete,
        Some(absent["digest"].as_str().ok_or("missing digest")?),
    )?);
    unchanged(empty)?;
    fs::remove_file(project.path(SIDECAR))?;
    fs::rename(&saved, project.path(SIDECAR))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let sidecar = project.path(SIDECAR);
        let original_mode = fs::metadata(&sidecar)?.permissions();
        fs::set_permissions(&sidecar, fs::Permissions::from_mode(0o444))?;
        let result = run(&complete, digest);
        fs::set_permissions(&sidecar, original_mode)?;
        assert!(rejected(result?).contains("@tags.yaml"));
        unchanged(&original)?;
    }
    #[cfg(target_os = "macos")]
    for (flag, clear) in [("uchg", "nouchg"), ("nodump", "dump")] {
        use std::process::Command;
        let sidecar = project.path(SIDECAR);
        assert!(
            Command::new("chflags")
                .arg(flag)
                .arg(&sidecar)
                .status()?
                .success()
        );
        let result = run(&complete, digest);
        assert!(
            Command::new("chflags")
                .arg(clear)
                .arg(&sidecar)
                .status()?
                .success()
        );
        assert!(rejected(result?).contains("@tags.yaml"));
        unchanged(&original)?;
    }
    let old_source = "struct Old { count: u32 }\n";
    project.write("old.rs", old_source)?;
    project.sync()?.assert_success();
    let old = Structure::from_yaml(&project.structure("old.rs")?)?;
    let fingerprint = &old
        .outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "rust.field")
        .ok_or("missing old field")?
        .fingerprint;
    project.write(".ardent/views/old.rs/@tags.yaml", &format!(
        "schema: 1\nentries:\n- anchor: {{path: 'old.rs#struct Old/count', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{system.root.description: old note}}\n"
    ))?;
    project.write("old.rs", "struct Old {}\n")?;
    project.sync()?.assert_success();
    assert!(rejected(preview(Some(scope), &complete)?).contains("may have moved"));
    rejected(run(&complete, digest)?);
    unchanged(&original)?;
    project.write("old.rs", old_source)?;
    project.sync()?.assert_success();

    assert_eq!(successful(run(&complete, digest)?)?.trim(), FIELD);
    let after = fs::read_to_string(project.path(FILE))?;
    assert_eq!(after.matches("count: u32").count(), 1, "{after}");
    let sidecar = fs::read_to_string(project.path(SIDECAR))?;
    let entries = ViewFile::from_yaml(&sidecar)?.entries;
    assert_eq!(entries.len(), 2);
    assert!(entries.contains(&ViewFile::from_yaml(&original)?.entries[0]));
    let entry = entries
        .iter()
        .find(|e| e.anchor.link.path == FIELD)
        .ok_or("missing stored field")?;
    assert_eq!(entry.fields.len(), 1);
    assert_eq!(entry.fields["review.priority"], FieldValue::Integer(2));
    assert!(entry.id.is_some() && entry.created.is_some());
    assert!(!project.path(".ardent/.pending-create.yaml").exists());
    // Reopen the project in the state left by an interruption between the two file replacements.
    let pending = ".ardent/.pending-create.yaml";
    let receipt = json!({
        "schema": 1, "file": FILE, "source-before": structure::content_hash(SOURCE.as_bytes()),
        "source-after": structure::content_hash(after.as_bytes()), "view-before": structure::content_hash(original.as_bytes()),
        "view-after": structure::content_hash(sidecar.as_bytes()), "additions": [entry],
    });
    project.write(pending, &ardent_core::yaml::to_string(&receipt)?)?;
    project.write(SIDECAR, &original)?;
    assert!(rejected(preview(None, &[])?).contains("ardent sync"));
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(FILE))?, after);
    assert_eq!(fs::read_to_string(project.path(SIDECAR))?, sidecar);
    assert!(!project.path(pending).exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(project.path(FILE))?.permissions().mode() & 0o777,
            0o640
        );
        assert_eq!(
            fs::metadata(project.path(SIDECAR))?.permissions().mode() & 0o777,
            0o600
        );
    }
    assert!(rejected(run(&complete, digest)?).contains("different preview"));
    assert_eq!(fs::read_to_string(project.path(FILE))?, after);
    assert_eq!(fs::read_to_string(project.path(SIDECAR))?, sidecar);
    successful(action(
        &project,
        &["run", FIELD, "set-property", "declared-type", "u64"],
    )?)?;
    assert_eq!(
        fs::read_to_string(project.path(FILE))?,
        after.replace("count: u32", "count: u64")
    );
    project.sync()?.assert_success();
    let reopened = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(reopened.entries.len(), 2);
    assert!(
        reopened
            .entries
            .iter()
            .any(|reopened| reopened.id == entry.id
                && reopened.anchor.link.path == FIELD
                && reopened.fields == entry.fields)
    );
    Ok(())
}

#[test]
fn creation_checks_tag_values_against_enabled_formats_and_the_declared_choices() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r##"schema: 1
formats: {rust: {}, markdown: {}}
tag-definitions:
  review:
    color: '#112233'
    properties:
      related: {type: tag, required: true}
      category: {type: tag, required: true, allowed-values: [review, rust.fn]}
tag-extensions:
  rust.field: {tags: [review]}
"##,
    )?;
    project.write(FILE, SOURCE)?;
    project.sync()?.assert_success();
    let run = |related, category| {
        action(
            &project,
            &[
                "run",
                PARENT,
                "create-node",
                "rust.field",
                "count",
                "usize",
                related,
                category,
            ],
        )
    };
    for (related, category) in [
        ("markdown.missing", "review"),
        ("markdown.heading", "system.root"),
    ] {
        rejected(run(related, category)?);
        assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
        assert!(!project.path(SIDECAR).exists());
    }
    successful(run("markdown.heading", "rust.fn")?)?;
    let tags = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(
        tags.entries[0].fields["review.related"],
        FieldValue::Text("markdown.heading".into())
    );
    assert_eq!(
        tags.entries[0].fields["review.category"],
        FieldValue::Text("rust.fn".into())
    );
    Ok(())
}

#[test]
fn written_union_field_satisfies_a_named_child_and_keeps_its_required_properties() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  counted:
    color: '#112233'
    children: [count]
  review:
    color: '#223344'
    properties:
      priority: {type: integer, required: true}
tag-extensions:
  rust.union: {tags: [counted]}
  rust.field: {tags: [review]}
"##,
    )?;
    project.write(FILE, SOURCE)?;
    project.sync()?.assert_success();

    let args = [
        "preview",
        FILE,
        "create-node",
        "rust.union",
        "U",
        "count",
        "u32",
    ];
    let draft = json_preview(action(&project, &args)?)?;
    assert_eq!(draft["status"], "outstanding");
    let missing = draft["properties"].as_array().ok_or("missing fields")?;
    assert_eq!(missing.len(), 1);
    assert_eq!(missing[0]["owner"], "first-field");
    assert_eq!(missing[0]["declaration"], "review.priority");

    let mut run = args.to_vec();
    run[0] = "run";
    run.push("3");
    let path = successful(action(&project, &run)?)?;
    project.sync()?.assert_success();
    let stored = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(stored.entries.len(), 1);
    assert_eq!(
        stored.entries[0].anchor.link.path,
        format!("{}/count", path.trim())
    );
    assert_eq!(
        stored.entries[0].fields["review.priority"],
        FieldValue::Integer(3)
    );
    Ok(())
}

#[test]
fn required_reference_uses_other_formats_before_sync_and_rechecks_at_submission() -> TestResult {
    let project = Project::new()?;
    let config = r##"schema: 1
formats: {rust: {}, markdown: {}}
tag-definitions:
  approved: {color: '#112233'}
  urgent: {color: '#112233', tags: [approved]}
  review:
    color: '#112233'
    properties:
      source: {type: reference, required: true, target-tag: approved, allowed-values: ['@[state.rs]', '@[guide.md]']}
tag-extensions:
  rust.field: {tags: [review]}
  markdown.file: {tags: [urgent]}
"##;
    let settings = ".ardent/config.yaml";
    project.write(settings, config)?;
    project.write(FILE, SOURCE)?;
    let guide = "# Guide\n";
    project.write("guide.md", guide)?;
    let start = json_preview(create(&project, "preview", None, &[], None)?)?;
    let scope = Some(start["scope"].as_str().ok_or("missing scope")?);
    let name = binding("system.root.name", "count");
    let ty = binding("rust.field.declared-type", "u32");
    let partial = json_preview(create(&project, "preview", scope, &[&name, &ty], None)?)?;
    assert_eq!(partial["properties"][0]["declaration"], "review.source");
    assert_eq!(
        partial["properties"][0]["allowed_values"],
        json!(["@[guide.md]"])
    );
    let invalid = binding("review.source", "@[state.rs]");
    rejected(create(
        &project,
        "preview",
        scope,
        &[&name, &ty, &invalid],
        None,
    )?);
    let valid = binding("review.source", "@[guide.md]");
    let values = [name.as_str(), ty.as_str(), valid.as_str()];
    let ready = json_preview(create(&project, "preview", scope, &values, None)?)?;
    let digest = Some(ready["digest"].as_str().ok_or("missing digest")?);
    project.write(
        settings,
        &config.replace("  markdown.file: {tags: [urgent]}\n", ""),
    )?;
    rejected(create(&project, "run", scope, &values, digest)?);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    let inherited = config.replace(
        "    properties:",
        "    fields: {review.source: '@[guide.md]'}\n    properties:",
    );
    let preview_without_reference =
        |configuration: &str| -> Result<Value, Box<dyn std::error::Error>> {
            project.write(settings, configuration)?;
            let start = json_preview(create(&project, "preview", None, &[], None)?)?;
            let current = Some(start["scope"].as_str().ok_or("missing scope")?);
            Ok(json_preview(create(
                &project,
                "preview",
                current,
                &[&name, &ty],
                None,
            )?)?)
        };
    assert_eq!(preview_without_reference(&inherited)?["status"], "complete");
    let stale = inherited.replace(
        "fields: {review.source: '@[guide.md]'}",
        "fields: {review.source: '@[state.rs]'}",
    );
    let missing = preview_without_reference(&stale)?;
    assert_eq!(missing["status"], "outstanding");
    assert_eq!(
        missing["properties"][0]["allowed_values"],
        json!(["@[guide.md]"])
    );
    assert_eq!(fs::read_to_string(project.path(settings))?, stale);

    project.write(settings, config)?;
    successful(create(&project, "run", scope, &values, digest)?)?;
    let stored = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    let entry = stored.entries.first().ok_or("missing created field")?;
    let [reference] = entry.refs.as_slice() else {
        return Err("expected one reference on the created field before sync".into());
    };
    assert_eq!(reference.path, "guide.md");
    assert_eq!(
        reference.fingerprint,
        outline::fingerprint(guide.as_bytes(), 0..guide.len(), &[])
    );
    Ok(())
}

#[test]
fn creation_checks_required_dates_before_publishing_source_or_tags() -> TestResult {
    let project = Project::new()?;
    super::install_task(&project)?;
    let config = "schema: 1
formats: {rust: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      due: {type: datetime.DateTime, required: true}
tag-extensions:
  rust.field: {tags: [review]}
";
    project.write(".ardent/config.yaml", config)?;
    project.write(FILE, SOURCE)?;
    project.sync()?.assert_success();
    let run = |date| {
        action(
            &project,
            &[
                "run",
                PARENT,
                "create-node",
                "rust.field",
                "count",
                "usize",
                date,
            ],
        )
    };
    project.write(
        ".ardent/config.yaml",
        &config.replace("value_plugins: {datetime: {}}\n", ""),
    )?;
    let disabled = rejected(run("2028-02-29")?);
    assert!(disabled.contains("datetime.DateTime"), "{disabled}");
    project.write(".ardent/config.yaml", config)?;
    let error = rejected(run("2027-02-29")?);
    assert!(error.contains("review.due"), "{error}");
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    successful(run("2028-02-29")?)?;
    assert!(fs::read_to_string(project.path(SIDECAR))?.contains("2028-02-29"));
    Ok(())
}

fn scoring_project(formula: &str) -> Result<Project, Box<dyn std::error::Error>> {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    set_formula(&project, formula)?;
    Ok(project)
}

fn set_formula(project: &Project, formula: &str) -> io::Result<()> {
    project.write(".ardent/config.yaml", &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    properties:\n      score: {{type: integer, formula: '{formula}'}}\n    requires: [review.score]\ntag-extensions:\n  markdown.heading: {{tags: [review]}}\n"
    ))
}

#[test]
fn computed_references_follow_targets_during_creation_and_cached_sync() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let configure = |property: &str| {
        project.write(
            ".ardent/config.yaml",
            &format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      link: {property}
    requires: [review.link]
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )
    };
    let create = |verb: &str, values: &[&str]| {
        let mut args = vec![verb, "notes.md", "create-node", "markdown.heading", "New"];
        args.extend_from_slice(values);
        action(&project, &args)
    };
    configure(r#"{type: reference, formula: 'this.value == null ? null : "@[other.md]"'}"#)?;
    for (verb, values) in [("preview", &[][..]), ("run", &["@[notes.md]"][..])] {
        let error = rejected(create(verb, values)?);
        assert!(error.contains("review.link"), "{error}");
    }
    configure(
        r#"{type: reference, allowed-values: ["@[notes.md]", "@[other.md]"], formula: 'this.value == "@[other.md]" ? "@[notes.md]" : null'}"#,
    )?;
    assert!(rejected(create("preview", &[])?).contains("review.link"));
    project.write("other.md", "")?;
    assert_eq!(
        json_preview(create("preview", &[])?)?["status"],
        "outstanding"
    );
    assert_eq!(
        json_preview(create("preview", &["@[other.md]"])?)?["status"],
        "complete"
    );
    fs::remove_file(project.path("other.md"))?;
    configure(r#"{type: list<reference>, formula: '["@[notes.md]", "@[other.md]"]'}"#)?;
    for verb in ["preview", "run"] {
        let error = rejected(create(verb, &[])?);
        assert!(error.contains("@[other.md]"), "{error}");
    }
    assert!(fs::read(project.path("notes.md"))?.is_empty());
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    project.write("other.md", "")?;
    successful(create("run", &[])?)?;
    let check = |missing: bool| -> TestResult {
        let result = project.sync()?;
        result.assert_success();
        let warnings = result.stderr();
        assert_eq!(warnings.contains("@[other.md]"), missing, "{warnings}");
        Ok(())
    };
    check(false)?;
    fs::remove_file(project.path("other.md"))?;
    check(true)?;
    check(true)?;
    project.write("other.md", "")?;
    check(false)?;
    Ok(())
}

#[test]
fn computed_declarations_use_the_same_live_targets_as_inline_formulas() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Referrer\n")?;
    for (kind, formula) in [
        ("reference", r#""@[other.md]""#),
        ("list<reference>", r#"["@[other.md]"]"#),
    ] {
        project.write("other.md", "")?;
        project.write(
            ".ardent/config.yaml",
            &format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties: {{link: {kind}}}
    computed:
      review.link: {{formula: '{formula}'}}
    requires: [review.link]
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )?;
        let preview = || {
            action(
                &project,
                &[
                    "preview",
                    "notes.md",
                    "create-node",
                    "markdown.heading",
                    "New",
                ],
            )
        };
        assert_eq!(json_preview(preview()?)?["status"], "complete");
        let sync = project.sync()?;
        sync.assert_success();
        assert!(!sync.stderr().contains("review.link"), "{}", sync.stderr());
        fs::remove_file(project.path("other.md"))?;
        assert!(rejected(preview()?).contains("@[other.md]"));
        let sync = project.sync()?;
        sync.assert_success();
        assert!(sync.stderr().contains("@[other.md]"), "{}", sync.stderr());
    }
    Ok(())
}

#[test]
fn the_first_heading_can_calculate_a_self_reference_but_cannot_supply_it_as_an_answer() -> TestResult
{
    let project = Project::new()?;
    project.write("README.md", "")?;
    project.write("docs/spec.md", "")?;
    project.write("notes.md", "")?;
    let configure = |kind: &str, formula: &str| {
        project.write(
            ".ardent/config.yaml",
            &format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      link: {{type: {kind}, target-tag: markdown.heading, formula: '{formula}'}}
    requires: [review.link]
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )
    };
    let create = |verb: &str, answers: &[&str]| {
        let mut args = vec![verb, "notes.md", "create-node", "markdown.heading", "New"];
        args.extend_from_slice(answers);
        action(&project, &args)
    };
    for kind in ["reference", "list<reference>"] {
        configure(kind, "this.value == null ? null : this.value")?;
        assert!(rejected(create("preview", &[])?).contains("review.link"));
    }
    configure(
        "reference",
        r#"this.value == null ? "@[notes.md#New]" : this.value"#,
    )?;
    assert_eq!(json_preview(create("preview", &[])?)?["status"], "complete");
    rejected(create("run", &["@[notes.md#New]"])?);
    assert!(fs::read(project.path("notes.md"))?.is_empty());
    successful(create("run", &[])?)?;
    assert!(fs::read_to_string(project.path("notes.md"))?.contains("# New"));
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    let sync = project.sync()?;
    sync.assert_success();
    assert!(!sync.stderr().contains("review.link"), "{}", sync.stderr());
    Ok(())
}

#[test]
fn an_optional_empty_result_does_not_run_the_unanswered_branch() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let items = "[1,1,1,1,1,1,1,1,1,1,1,1,1,1,1,1]";
    project.write(".ardent/config.yaml", &format!(r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      score:
        type: integer
        formula: 'this.value != null && {items}.exists(i, {items}.exists(j, {items}.exists(k, i+j+k == 4))) ? 1 : null'
tag-extensions:
  markdown.heading:
    tags: [review]
    invariants:
      - {{name: score, formula: '!has(node.properties.score)', message: Unexpected score}}
"#))?;
    successful(action(
        &project,
        &["run", "notes.md", "create-node", "markdown.heading", "New"],
    )?)?;
    assert!(fs::read_to_string(project.path("notes.md"))?.contains("# New"));
    Ok(())
}

#[test]
fn map_membership_requests_a_string_that_survives_creation() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      color: {type: string, formula: 'this.value in {"green": 1, "yes": 2} ? this.value : ""'}
    requires: [review.color]
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let create = |verb: &str, answers: &[&str]| {
        let mut args = vec![verb, "notes.md", "create-node", "markdown.heading", "New"];
        args.extend_from_slice(answers);
        action(&project, &args)
    };
    let pending = json_preview(create("preview", &[])?)?;
    assert_eq!(pending["properties"][0]["declaration"], "review.color");
    assert_eq!(
        json_preview(create("preview", &["green"])?)?["status"],
        "complete"
    );
    successful(create("run", &["yes"])?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(
        project.path(".ardent/views/notes.md/@tags.yaml"),
    )?)?;
    assert_eq!(
        view.entries[0].fields["review.color"],
        FieldValue::Text("yes".into())
    );
    Ok(())
}

#[test]
fn creation_reports_independent_failures_before_collecting_answers() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let configure = |first: &str, second: &str| {
        project.write(
            ".ardent/config.yaml",
            &format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      first: {first}
      width: {{type: integer, formula: 'size(node.name)'}}
      second: {{type: integer, formula: '{second}'}}
    requires: [review.first, review.width, review.second]
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )
    };
    let preview = |values: &[&str]| {
        let mut args = vec![
            "preview",
            "notes.md",
            "create-node",
            "markdown.heading",
            "New",
        ];
        args.extend_from_slice(values);
        action(&project, &args)
    };
    for first in ["{type: integer, formula: 'this.value'}", "integer"] {
        for formula in [
            "10 / (size(node.name) - 3)",
            "10 / (node.properties.width - 3)",
            r#"node.name == "New" ? 10 / 0 : node.properties.first"#,
        ] {
            configure(first, formula)?;
            let error = rejected(preview(&[])?);
            assert!(
                error.contains("review.second") && error.contains("zero"),
                "{error}"
            );
        }
        configure(
            first,
            r#"node.name == "New" ? null : node.properties.first"#,
        )?;
        let error = rejected(preview(&[])?);
        assert!(
            error.contains("review.second") && error.contains("missing"),
            "{error}"
        );
        configure(first, "node.properties.first * 2")?;
        let pending = json_preview(preview(&[])?)?;
        assert_eq!(pending["properties"][0]["declaration"], "review.first");
        assert_eq!(json_preview(preview(&["3"])?)?["status"], "complete");

        configure(
            first,
            "this.value == null ? null : node.properties.first * this.value",
        )?;
        for (answers, field) in [(&[][..], "review.first"), (&["3"][..], "review.second")] {
            let pending = json_preview(preview(answers)?)?;
            assert_eq!(pending["properties"][0]["declaration"], field);
        }
        assert_eq!(json_preview(preview(&["3", "4"])?)?["status"], "complete");
    }
    assert!(fs::read(project.path("notes.md"))?.is_empty());
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn changing_a_required_formula_invalidates_creation_inputs_and_approval() -> TestResult {
    let project = scoring_project("this.value + 1")?;
    let preview = |values: &[&str]| {
        let mut args = vec!["preview", "notes.md", "create-node", "markdown.heading"];
        args.extend_from_slice(values);
        json_preview(action(&project, &args)?)
    };
    let pending = preview(&["New"])?;
    let scope = pending["scope"].as_str().ok_or("missing scope")?;
    let ready = preview(&["New", "2"])?;
    let digest = ready["digest"].as_str().ok_or("missing digest")?;
    set_formula(&project, "this.value * 50")?;
    assert_ne!(preview(&["New"])?["scope"], scope);
    assert_ne!(preview(&["New", "2"])?["digest"], digest);
    rejected(action(
        &project,
        &[
            "preview",
            "notes.md",
            "--scope",
            scope,
            "--initialize",
            &binding("system.root.name", "New"),
            "--initialize",
            &binding("review.score", "2"),
            "create-node",
            "markdown.heading",
        ],
    )?);
    rejected(action(
        &project,
        &[
            "run",
            "notes.md",
            "--digest",
            digest,
            "create-node",
            "markdown.heading",
            "New",
            "2",
        ],
    )?);
    assert_eq!(fs::read(project.path("notes.md"))?, b"");
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn rename_rejects_a_new_required_calculation_error_before_publication() -> TestResult {
    let project = scoring_project("10 / (size(node.properties.name) - 3)")?;
    let original = "# Open\n\n# Bad\n";
    project.write("notes.md", original)?;
    for verb in ["preview", "run"] {
        let message = rejected(action(
            &project,
            &[verb, "notes.md#Open", "set-property", "name", "New"],
        )?);
        assert!(message.contains("review.score"), "{message}");
        assert_eq!(fs::read_to_string(project.path("notes.md"))?, original);
    }
    successful(action(
        &project,
        &["run", "notes.md#Open", "set-property", "name", "Good"],
    )?)?;
    assert_eq!(
        fs::read_to_string(project.path("notes.md"))?,
        "# Good\n\n# Bad\n"
    );
    Ok(())
}

#[test]
fn a_required_result_without_a_writable_input_rejects_creation() -> TestResult {
    let project = scoring_project("this.value")?;
    for formula in [
        r#"node.name == "New" ? null : this.value"#,
        r#"this.value == null ? null : (node.name == "New" ? null : this.value)"#,
        r#"node.name == "New" ? null : (this.value == null ? null : this.value)"#,
        r#"this.value == null || node.name == "New" ? null : this.value"#,
        r#"node.name == "New" || this.value == null ? null : this.value"#,
        r#"[this.value, null][node.name == "New" ? 1 : 0]"#,
        r#"this["union"] * 2"#,
        r#"this[node.name == "New" ? "union" : "value"] * 2"#,
    ] {
        set_formula(&project, formula)?;
        for verb in ["preview", "run"] {
            let error = rejected(action(
                &project,
                &[verb, "notes.md", "create-node", "markdown.heading", "New"],
            )?);
            assert!(error.contains("review.score"), "{formula}: {error}");
            assert!(
                !error.contains("formula needs a value"),
                "{formula}: {error}"
            );
        }
        assert!(fs::read(project.path("notes.md"))?.is_empty());
        assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    }
    Ok(())
}

#[test]
fn conditional_creation_requests_only_mandatory_local_inputs() -> TestResult {
    let project = scoring_project("this.value > 0 ? this.value : -this.value")?;
    let preview = |formula: &str| {
        set_formula(&project, formula)?;
        json_preview(action(
            &project,
            &[
                "preview",
                "notes.md",
                "create-node",
                "markdown.heading",
                "New",
            ],
        )?)
    };
    for formula in [
        "this.value > 0 ? this.value : -this.value",
        "this.value == 1 ? 2 : this.value + 5",
        "true ? this.value + 1 : 0",
        "this.value == null ? null : this.value",
        r#"this == {"value":null,"replace":null} ? null : this.value"#,
        r#"this in [{"value":null,"replace":null}] ? null : this.value"#,
        "int(string(this.value))",
        "replace(this) * 2",
        r#"this["value"] * 2"#,
    ] {
        let pending = preview(formula)?;
        assert_eq!(
            pending["properties"][0]["declaration"], "review.score",
            "{formula}"
        );
        successful(action(
            &project,
            &[
                "preview",
                "notes.md",
                "create-node",
                "markdown.heading",
                "New",
                "2",
            ],
        )?)?;
    }
    for formula in [
        "this.value == null ? 7 : this.value + 1",
        "this.value != null ? this.value + 1 : 7",
    ] {
        assert_eq!(preview(formula)?["status"], "complete", "{formula}");
    }
    Ok(())
}
