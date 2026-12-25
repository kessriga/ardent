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
    if let Some(digest) = digest {
        args.extend(["--digest", digest]);
    }
    args.extend(["create-node", "rust.field"]);
    args.extend_from_slice(bindings);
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
    format!("--{declaration}={value}")
}

#[test]
fn explicit_optional_fields_follow_existing_inputs_and_never_become_questions() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties: {note: string, priority: integer}
    requires: [review.priority]
tag-extensions:
  rust.field: {tags: [review]}
"#,
    )?;
    project.write(FILE, SOURCE)?;
    let start = json_preview(create(&project, "preview", None, &[], None)?)?;
    let scope = Some(start["scope"].as_str().ok_or("missing scope")?);
    let properties = start["properties"].as_array().ok_or("missing properties")?;
    assert_eq!(properties.len(), 2);
    assert!(
        properties
            .iter()
            .all(|p| p["stored"] == false && p["required"] == true)
    );
    let name = binding("name", "count");
    let ty = binding("declared-type", "u32");
    let note = binding("review.note", "kept");
    let preview = json_preview(create(
        &project,
        "preview",
        scope,
        &[&name, &ty, &note],
        None,
    )?)?;
    assert_eq!(preview["status"], "complete");
    assert!(!project.path(SIDECAR).exists());
    successful(action(
        &project,
        &[
            "run",
            PARENT,
            "create-node",
            "rust.field",
            "--name",
            "count",
            "--declared-type",
            "u32",
            "--priority",
            "3",
            "--note",
            "kept",
        ],
    )?)?;
    project.sync()?.assert_success();
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(
        view.entries[0].fields["review.priority"],
        FieldValue::Integer(3)
    );
    assert_eq!(
        view.entries[0].fields["review.note"],
        FieldValue::Text("kept".into())
    );
    Ok(())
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
    let name = binding("name", "count");
    let ty = binding("declared-type", "u32");
    let priority = binding("review.priority", "2");
    let incomplete = [name.as_str(), ty.as_str()];
    let partial = json_preview(preview(Some(scope), &incomplete)?)?;
    assert_eq!(partial["status"], "complete");
    assert_eq!(partial["node_path"], FIELD);
    assert!(partial.get("notes").is_none());
    unchanged(&original)?;

    let complete = [name.as_str(), ty.as_str(), priority.as_str()];
    rejected(run(&[&name], None)?);
    let invalid = binding("review.priority", "3");
    assert!(rejected(preview(Some(scope), &[&name, &ty, &invalid])?).contains("permitted"));
    assert!(rejected(preview(Some("different-scope"), &complete)?).contains("different preview"));
    unchanged(&original)?;

    let ready = json_preview(preview(Some(scope), &complete)?)?;
    assert_eq!(ready["status"], "complete");
    assert_eq!(ready["node_path"], FIELD);
    assert_eq!(
        ready["notes"],
        json!([format!("store review.priority = 2 on {FIELD:?}")])
    );
    let other = json_preview(preview(Some(scope), &[&name, &ty, "--priority=1"])?)?;
    assert_eq!(other["replacements"], ready["replacements"]);
    assert_eq!(
        other["notes"],
        json!([format!("store review.priority = 1 on {FIELD:?}")])
    );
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
                "--name",
                "count",
                "--declared-type",
                "usize",
                "--related",
                related,
                "--category",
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
    properties:
      total: {type: integer, formula: 'children[0].properties["review.priority"] + 1'}
    requires: [counted.total]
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
        "--name",
        "U",
        "--field-name",
        "count",
        "--declared-type",
        "u32",
    ];
    let draft = json_preview(action(&project, &args)?)?;
    assert_eq!(draft["status"], "complete");

    let mut run = args.to_vec();
    run[0] = "run";
    run.extend(["--count/review.priority", "3"]);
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
fn swapping_identical_remote_nodes_expires_only_creations_that_link_to_them() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      note: string
      person: reference
      people: {type: list<reference>}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    project.write("notes.md", "# Notes\n")?;
    project.write("b.md", "# Existing\n")?;
    let create = ["create-node", "markdown.heading", "--name"];
    successful(action(
        &project,
        &[
            &["run", "b.md"][..],
            &create,
            &["Existing", "--note", "Alice"],
        ]
        .concat(),
    )?)?;
    let original = fs::read(project.path("b.md"))?;
    let preview = |values: &[&str]| -> io::Result<String> {
        let args = [&["preview", "notes.md"][..], &create, &["Author"], values].concat();
        let result = json_preview(action(&project, &args)?)?;
        result["digest"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| io::Error::other("missing digest"))
    };
    let inputs = [
        ["--person", "@[b.md#Existing.2]"],
        ["--note", "See @[b.md#Existing.2]"],
        ["--people", r#"["@[b.md#Existing.1]","@[b.md#Existing.2]"]"#],
    ];
    let digests = inputs
        .iter()
        .map(|args| preview(args))
        .collect::<io::Result<Vec<_>>>()?;
    let plain = preview(&[])?;
    successful(action(
        &project,
        &[
            "run",
            "b.md#Existing.2",
            "move-node",
            "before",
            "b.md#Existing.1",
        ],
    )?)?;
    assert_eq!(fs::read(project.path("b.md"))?, original);
    let remote = fs::read_to_string(project.path(".ardent/views/b.md/@tags.yaml"))?;
    assert!(remote.contains("b.md#Existing.1") && remote.contains("Alice"));
    assert_eq!(preview(&[])?, plain);
    for (values, digest) in inputs.iter().zip(digests) {
        assert_ne!(preview(values)?, digest);
        let args = [
            &["run", "notes.md", "--digest", digest.as_str()][..],
            &create,
            &["Author"],
            values,
        ]
        .concat();
        let error = rejected(action(&project, &args)?);
        assert!(error.contains("verified edit changed"), "{error}");
    }
    assert_eq!(fs::read_to_string(project.path("notes.md"))?, "# Notes\n");
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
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
    let name = binding("name", "count");
    let ty = binding("declared-type", "u32");
    let partial = json_preview(create(&project, "preview", scope, &[&name, &ty], None)?)?;
    assert_eq!(partial["status"], "complete");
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
    assert_eq!(missing["status"], "complete");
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
    let offer = json_preview(create(&project, "preview", None, &[], None)?)?;
    let scope = Some(offer["scope"].as_str().ok_or("missing scope")?);
    let partial = |text| {
        create(
            &project,
            "preview",
            scope,
            &[&binding("review.due", text)],
            None,
        )
    };
    assert_eq!(
        json_preview(partial("2027-02-29")?)?["status"],
        "outstanding"
    );
    let valid = json_preview(partial("2028-02-29")?)?;
    assert_eq!(valid["status"], "outstanding");
    assert_eq!(valid["scope"], offer["scope"]);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    let run = |date| {
        action(
            &project,
            &[
                "run",
                PARENT,
                "create-node",
                "rust.field",
                "--name",
                "count",
                "--declared-type",
                "usize",
                "--due",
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
    configure_score(project, formula, "    requires: [review.score]\n")
}

fn configure_score(project: &Project, formula: &str, requirement: &str) -> io::Result<()> {
    project.write(".ardent/config.yaml", &format!(
        "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    properties:\n      score: {{type: integer, formula: '{formula}'}}\n{requirement}tag-extensions:\n  markdown.heading: {{tags: [review]}}\n"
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
        let mut args = vec![
            verb,
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ];
        args.extend_from_slice(values);
        action(&project, &args)
    };
    configure(r#"{type: reference, formula: 'this.value == null ? null : "@[other.md]"'}"#)?;
    for values in [&[][..], &["--link", "@[notes.md]"][..]] {
        assert_eq!(
            json_preview(create("preview", values)?)?["status"],
            "complete"
        );
    }
    configure(r#"{type: list<reference>, formula: '["@[notes.md]", "@[other.md]"]'}"#)?;
    assert_eq!(json_preview(create("preview", &[])?)?["status"], "complete");
    successful(create("run", &[])?)?;
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    let check = |missing: bool| -> TestResult {
        let result = project.sync()?;
        result.assert_success();
        let warnings = result.stderr();
        assert_eq!(warnings.contains("@[other.md]"), missing, "{warnings}");
        Ok(())
    };
    check(true)?;
    project.write("other.md", "")?;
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
                    "--name",
                    "New",
                ],
            )
        };
        assert_eq!(json_preview(preview()?)?["status"], "complete");
        let sync = project.sync()?;
        sync.assert_success();
        assert!(!sync.stderr().contains("review.link"), "{}", sync.stderr());
        fs::remove_file(project.path("other.md"))?;
        assert_eq!(json_preview(preview()?)?["status"], "complete");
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
        let mut args = vec![
            verb,
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ];
        args.extend_from_slice(answers);
        action(&project, &args)
    };
    for kind in ["reference", "list<reference>"] {
        configure(kind, "this.value == null ? null : this.value")?;
        assert_eq!(json_preview(create("preview", &[])?)?["status"], "complete");
    }
    configure(
        "reference",
        r#"this.value == null ? "@[notes.md#New]" : this.value"#,
    )?;
    assert_eq!(json_preview(create("preview", &[])?)?["status"], "complete");
    rejected(create("run", &["--link", "@[notes.md#New]"])?);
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
        &[
            "run",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ],
    )?)?;
    assert!(fs::read_to_string(project.path("notes.md"))?.contains("# New"));
    Ok(())
}

#[test]
fn repeated_map_size_checks_fit_the_creation_budget() -> TestResult {
    use std::fmt::Write;

    let project = Project::new()?;
    project.write("notes.md", "")?;
    let mut properties = String::new();
    let mut fields = String::new();
    for i in 0..140 {
        writeln!(properties, "      item{i:04}: integer")?;
        writeln!(fields, "      review.item{i:04}: {i}")?;
    }
    project.write(
        ".ardent/config.yaml",
        &format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      answer:
        type: boolean
        formula: 'node.properties.all(k, size(k) < size(node.properties))'
{properties}    fields:
{fields}    requires: [review.answer]
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
        ),
    )?;
    let draft = json_preview(action(
        &project,
        &[
            "preview",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ],
    )?)?;
    assert_eq!(draft["status"], "complete");
    Ok(())
}

#[test]
fn explicit_string_survives_creation_and_map_membership() -> TestResult {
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
        let mut args = vec![
            verb,
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ];
        args.extend_from_slice(answers);
        action(&project, &args)
    };
    let pending = json_preview(create("preview", &[])?)?;
    assert_eq!(pending["status"], "complete");
    assert_eq!(
        json_preview(create("preview", &["--color", "green"])?)?["status"],
        "complete"
    );
    successful(create("run", &["--color", "yes"])?)?;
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
fn creation_accepts_a_short_name_supplied_by_another_tag() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {first: integer}
    requires: [review.first]
  other:
    properties:
      second: {type: integer, formula: 'node.properties.first * 2'}
    requires: [other.second]
tag-extensions:
  markdown.heading: {tags: [review, other]}
"#,
    )?;
    let mut args = vec![
        "preview",
        "notes.md",
        "create-node",
        "markdown.heading",
        "--name",
        "New",
    ];
    let draft = json_preview(action(&project, &args)?)?;
    assert_eq!(draft["status"], "complete");
    args.extend(["--first", "3"]);
    assert_eq!(
        json_preview(action(&project, &args)?)?["status"],
        "complete"
    );
    Ok(())
}

#[test]
fn approval_includes_every_ancestor_contributing_to_a_list() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let configure = |value: &str| {
        project.write(
            ".ardent/config.yaml",
            &r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      labels: {type: list<integer>, formula: 'union(this).filter(n, n > 0)'}
    fields: {review.labels: [VALUE]}
  urgent:
    tags: [review]
    fields: {review.labels: [2]}
tag-extensions:
  markdown.heading: {tags: [urgent]}
"#
            .replace("VALUE", value),
        )
    };
    let preview = |values: &[&str]| {
        let mut args = vec!["preview", "notes.md", "create-node", "markdown.heading"];
        args.extend_from_slice(values);
        json_preview(action(&project, &args)?)
    };
    configure("1")?;
    let pending = preview(&[])?;
    let ready = preview(&["--name", "New", "--labels", "[3]"])?;
    configure("7")?;
    assert_ne!(pending["scope"], preview(&[])?["scope"]);
    assert_ne!(
        ready["digest"],
        preview(&["--name", "New", "--labels", "[3]"])?["digest"]
    );
    rejected(action(
        &project,
        &[
            "run",
            "notes.md",
            "--digest",
            ready["digest"].as_str().ok_or("missing approval")?,
            "create-node",
            "markdown.heading",
            "--name",
            "New",
            "--labels",
            "[3]",
        ],
    )?);
    assert_eq!(fs::read(project.path("notes.md"))?, b"");
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn duplicate_heading_keeps_the_approved_target_and_its_tag_child_after_sync() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Existing\n")?;
    let config = ".ardent/config.yaml";
    let sidecar = ".ardent/views/notes.md/@tags.yaml";
    project.write(
        config,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  approved: {children: [reviewer]}
  review:
    properties:
      target: {type: reference, target-tag: approved}
      choices: {type: list<reference>, allowed-values: ['@[notes.md#Existing]']}
      person: reference
      note: string
      literal: {type: string, allowed-values: ['@[notes.md#Existing]']}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    project.write(
        sidecar,
        r#"schema: 1
entries:
  - anchor: {path: 'notes.md#Existing', fingerprint: '71c2da85dbcc1b10', status: confirmed}
    fields: {tags: [approved]}
"#,
    )?;
    project.sync()?.assert_success();
    let original = "@[notes.md#Existing]";
    let child = "@[notes.md#Existing/reviewer]";
    let args = [
        "create-node",
        "markdown.heading",
        "--name",
        "Existing",
        "--person",
        child,
        "--target",
        original,
        "--literal",
        original,
        "--choices",
        r#"["@[notes.md#Existing]","@[notes.md#Existing]"]"#,
        "--note",
        "See @[notes.md#Existing/reviewer]",
    ];
    let before = fs::read(project.path(sidecar))?;
    let preview = json_preview(action(
        &project,
        &[&["preview", "notes.md"][..], &args].concat(),
    )?)?;
    assert_eq!(preview["node_path"], "notes.md#Existing.2");
    let notes = preview["notes"].to_string();
    assert!(notes.contains("notes.md#Existing.1/reviewer"), "{notes}");
    assert_eq!(fs::read(project.path(sidecar))?, before);
    let digest = preview["digest"].as_str().ok_or("missing approval")?;
    successful(action(
        &project,
        &[&["run", "notes.md", "--digest", digest][..], &args].concat(),
    )?)?;
    let read = || -> TestResult {
        let view = ViewFile::from_yaml(&fs::read_to_string(project.path(sidecar))?)?;
        assert_eq!(view.entries.len(), 2);
        let entry = |path: &str| {
            view.entries
                .iter()
                .find(|row| row.anchor.link.path == path)
                .ok_or_else(|| format!("Missing entry at {path}"))
        };
        let first = entry("notes.md#Existing.1")?;
        assert_eq!(first.assigned_tags(), ["approved"]);
        let second = entry("notes.md#Existing.2")?;
        let fields = &second.fields;
        let relocated = "@[notes.md#Existing.1]";
        assert_eq!(fields["review.target"], FieldValue::Text(relocated.into()));
        assert_eq!(
            fields["review.choices"],
            FieldValue::Texts(vec![relocated.into(); 2])
        );
        assert_eq!(
            fields["review.person"],
            FieldValue::Text("@[notes.md#Existing.1/reviewer]".into())
        );
        assert_eq!(
            fields["review.note"],
            FieldValue::Text("See @[notes.md#Existing.1/reviewer]".into())
        );
        assert_eq!(fields["review.literal"], FieldValue::Text(original.into()));
        assert_eq!(second.refs.len(), 2);
        let text = fs::read_to_string(project.path(config))?;
        assert!(text.contains(relocated), "{text}");
        assert!(text.contains(original), "{text}");
        Ok(())
    };
    read()?;
    project.sync()?.assert_success();
    read()?;
    for (flag, value) in [
        ("--target", "@[notes.md#Existing.2]"),
        ("--choices", r#"["@[notes.md#Existing.2]"]"#),
    ] {
        rejected(action(
            &project,
            &[
                "preview",
                "notes.md",
                "create-node",
                "markdown.heading",
                "--name",
                "Other",
                flag,
                value,
            ],
        )?);
    }
    Ok(())
}

#[test]
fn creating_a_duplicate_heading_relocates_markers_in_free_text_only() -> TestResult {
    for links in [None, Some("[]")] {
        let project = Project::new()?;
        project.write("notes.md", "# Existing\n")?;
        project.write(
            ".ardent/config.yaml",
            r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      fixed: {type: string, allowed-values: ['See @[notes.md#Existing]']}
      note: string
      targets: {type: list<reference>}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
        )?;
        let text = "See @[notes.md#Existing]";
        let mut args = vec![
            "run",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "Existing",
            "--fixed",
            text,
            "--note",
            text,
        ];
        if let Some(links) = links {
            args.extend(["--targets", links]);
        }
        successful(action(&project, &args)?)?;
        project.sync()?.assert_success();
        let view = ViewFile::from_yaml(&fs::read_to_string(
            project.path(".ardent/views/notes.md/@tags.yaml"),
        )?)?;
        let entry = &view.entries[0];
        assert_eq!(entry.fields["review.fixed"], FieldValue::Text(text.into()));
        assert_eq!(
            entry.fields["review.note"],
            FieldValue::Text("See @[notes.md#Existing.1]".into())
        );
        assert_eq!(entry.refs.len(), 1);
        assert_eq!(entry.refs[0].path, "notes.md#Existing.1");
        assert_eq!(
            entry.fields.get("review.targets"),
            links.map(|_| FieldValue::Texts(vec![])).as_ref()
        );
    }
    Ok(())
}

#[test]
fn named_priority_preserves_an_inherited_estimate() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      estimate: {type: integer, required: true}
      priority: {type: integer, required: true}
    fields: {review.estimate: 5}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let preview = |args: &[&str]| {
        let mut command = vec!["preview", "notes.md"];
        command.extend_from_slice(args);
        json_preview(action(&project, &command)?)
    };
    let create = ["create-node", "markdown.heading"];
    let draft = preview(&create)?;
    let named = preview(&[
        "--scope",
        draft["scope"].as_str().ok_or("missing scope")?,
        "create-node",
        "markdown.heading",
        &binding("name", "New"),
        &binding("review.priority", "3"),
    ])?;
    let short_flags = preview(&[
        "create-node",
        "markdown.heading",
        "--name",
        "New",
        "--priority",
        "3",
    ])?;
    assert_eq!(short_flags["digest"], named["digest"]);
    successful(action(
        &project,
        &[
            "run",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
            "--priority",
            "3",
        ],
    )?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(
        project.path(".ardent/views/notes.md/@tags.yaml"),
    )?)?;
    let fields = &view.entries[0].fields;
    assert_eq!(fields.len(), 1);
    assert_eq!(fields["review.priority"], FieldValue::Integer(3));
    Ok(())
}

#[test]
fn a_changed_named_default_expires_both_scope_and_approval() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let configure = |value: &str| {
        project.write(
            ".ardent/config.yaml",
            &r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties:
      priority: {type: list<integer>, required: true, formula: 'union(this)'}
  planned:
    children: [body]
    child-defaults: {body: {review.priority: [VALUE]}}
tag-extensions:
  rust.fn: {tags: [planned]}
  rust.body: {tags: [review]}
"#
            .replace("VALUE", value),
        )
    };
    configure("5")?;
    let draft = || {
        json_preview(action(
            &project,
            &["preview", FILE, "create-node", "rust.fn"],
        )?)
    };
    let initial = draft()?;
    let scope = initial["scope"].as_str().ok_or("missing scope")?;
    let name = binding("name", "answer");
    let priority = binding("body/review.priority", "[2]");
    let preview = |scope: &str| {
        action(
            &project,
            &[
                "preview",
                FILE,
                "--scope",
                scope,
                "create-node",
                "rust.fn",
                &name,
                &priority,
            ],
        )
    };
    let ready = json_preview(preview(scope)?)?;
    let digest = ready["digest"].as_str().ok_or("missing approval")?;
    configure("9")?;
    let next = draft()?;
    let current = next["scope"].as_str().ok_or("missing new scope")?;
    assert_ne!(scope, current);
    rejected(preview(scope)?);
    assert_ne!(json_preview(preview(current)?)?["digest"], digest);
    rejected(action(
        &project,
        &[
            "run",
            FILE,
            "--scope",
            current,
            "--digest",
            digest,
            "create-node",
            "rust.fn",
            &name,
            &priority,
        ],
    )?);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    Ok(())
}

fn parent_with_estimate(project: &Project, estimate: &str) -> io::Result<()> {
    named_estimate(project, "rust.struct", "rust.field", "count", estimate)
}

fn named_estimate(
    project: &Project,
    parent: &str,
    child: &str,
    name: &str,
    estimate: &str,
) -> io::Result<()> {
    project.write(
        ".ardent/config.yaml",
        &r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties:
      estimate: {type: integer, required: true}
      priority: {type: integer, required: true}
  planned:
    children: ['NAME']
    child-defaults: {'NAME': {review.estimate: VALUE}}
tag-extensions:
  PARENT: {tags: [planned]}
  CHILD: {tags: [review]}
"#
        .replace("PARENT", parent)
        .replace("CHILD", child)
        .replace("NAME", name)
        .replace("VALUE", estimate),
    )
}

#[test]
fn a_nested_default_expires_the_scope_before_the_format_knows_the_field_name() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let configure = |value| named_estimate(&project, "rust.union", "rust.field", "count", value);
    let pending = |values: &[&str]| {
        let mut args = vec!["preview", FILE, "create-node", "rust.union"];
        args.extend_from_slice(values);
        json_preview(action(&project, &args)?)
    };
    configure("5")?;
    let start = pending(&[])?;
    let scope = start["scope"].as_str().ok_or("missing scope")?;
    assert_eq!(
        pending(&["--name", "U", "--field-name", "count"])?["scope"],
        scope
    );
    let complete = pending(&[
        "--name",
        "U",
        "--field-name",
        "count",
        "--declared-type",
        "u32",
    ])?;
    configure("8")?;
    assert_ne!(
        pending(&["--name", "U", "--field-name", "count"])?["scope"],
        scope
    );
    assert_ne!(
        pending(&[
            "--name",
            "U",
            "--field-name",
            "count",
            "--declared-type",
            "u32"
        ])?["digest"],
        complete["digest"]
    );
    let error = rejected(action(
        &project,
        &[
            "run",
            FILE,
            "--scope",
            scope,
            "create-node",
            "rust.union",
            "--name",
            "U",
            "--field-name",
            "count",
            "--declared-type",
            "u32",
        ],
    )?);
    assert!(error.contains("different preview"), "{error}");
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    Ok(())
}

#[test]
fn named_priority_uses_the_outline_name_of_each_written_owner() -> TestResult {
    for (parent, ty, name, args) in [
        (
            "rust.union",
            "rust.field",
            "count",
            &[
                "rust.union",
                "--name",
                "U",
                "--field-name",
                "count",
                "--declared-type",
                "u32",
                "--count/priority",
                "3",
            ][..],
        ),
        (
            "rust.file",
            "rust.fn",
            "fn count",
            &["rust.fn", "--name", "count", "--priority", "3"][..],
        ),
    ] {
        let project = Project::new()?;
        project.write(FILE, SOURCE)?;
        named_estimate(&project, parent, ty, name, "5")?;
        let mut create = vec!["run", FILE, "create-node"];
        create.extend_from_slice(args);
        successful(action(&project, &create)?)?;
        let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
        assert_eq!(view.entries.len(), 1);
        let entry = &view.entries[0];
        assert!(entry.anchor.link.path.ends_with(name));
        assert_eq!(entry.fields.len(), 1);
        assert_eq!(entry.fields["review.priority"], FieldValue::Integer(3));
        project.sync()?.assert_success();
    }
    Ok(())
}

#[test]
fn an_existing_parent_supplies_the_estimate_with_short_or_qualified_flags() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    parent_with_estimate(&project, "5")?;
    let pending = json_preview(create(&project, "preview", None, &[], None)?)?;
    let scope = pending["scope"].as_str().ok_or("missing scope")?;
    let name = binding("name", "count");
    let ty = binding("declared-type", "u32");
    let priority = binding("review.priority", "3");
    let named = json_preview(create(
        &project,
        "preview",
        Some(scope),
        &[&name, &ty, &priority],
        None,
    )?)?;
    let short_flags = [
        "preview",
        PARENT,
        "create-node",
        "rust.field",
        "--name",
        "count",
        "--declared-type",
        "u32",
        "--priority",
        "3",
    ];
    let result = json_preview(action(&project, &short_flags)?)?;
    assert_eq!(result["digest"], named["digest"]);
    let mut run = short_flags;
    run[0] = "run";
    successful(action(&project, &run)?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    let fields = &view.entries[0].fields;
    assert_eq!(fields.len(), 1);
    assert_eq!(fields["review.priority"], FieldValue::Integer(3));
    Ok(())
}

#[test]
fn approval_is_independent_of_flag_order_and_qualification() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    parent_with_estimate(&project, "5")?;
    let pending = json_preview(create(&project, "preview", None, &[], None)?)?;
    let scope = pending["scope"].as_str().ok_or("missing scope")?;
    let preview = json_preview(action(
        &project,
        &[
            "preview",
            PARENT,
            "create-node",
            "rust.field",
            "--name",
            "count",
            "--declared-type",
            "u32",
            "--priority",
            "3",
            "--estimate",
            "8",
        ],
    )?)?;
    let digest = preview["digest"].as_str().ok_or("missing digest")?;
    successful(create(
        &project,
        "run",
        Some(scope),
        &[
            &binding("name", "count"),
            &binding("declared-type", "u32"),
            &binding("review.priority", "3"),
            &binding("review.estimate", "8"),
        ],
        Some(digest),
    )?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    let fields = &view.entries[0].fields;
    assert_eq!(fields["review.priority"], FieldValue::Integer(3));
    assert_eq!(fields["review.estimate"], FieldValue::Integer(8));
    Ok(())
}

#[test]
fn an_existing_parent_default_expires_a_partial_preview() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let preview = || {
        json_preview(action(
            &project,
            &[
                "preview",
                PARENT,
                "create-node",
                "rust.field",
                "--name",
                "count",
            ],
        )?)
    };
    parent_with_estimate(&project, "5")?;
    let pending = preview()?;
    let scope = pending["scope"].as_str().ok_or("missing scope")?;
    parent_with_estimate(&project, "8")?;
    assert_ne!(pending["scope"], preview()?["scope"]);
    let name = binding("name", "count");
    let ty = binding("declared-type", "u32");
    rejected(create(&project, "run", Some(scope), &[&name, &ty], None)?);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    Ok(())
}

#[test]
fn approval_includes_only_the_default_for_the_written_child() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let configure = |value: &str| {
        project.write(
            ".ardent/config.yaml",
            &r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties: {score: {type: integer, required: true}}
  planned:
    children: [count]
    child-defaults: {count: {review.score: VALUE}}
tag-extensions:
  rust.struct: {tags: [planned]}
  rust.field: {tags: [review]}
"#
            .replace("VALUE", value),
        )
    };
    let preview = |name: &str| {
        json_preview(action(
            &project,
            &[
                "preview",
                PARENT,
                "create-node",
                "rust.field",
                "--name",
                name,
                "--declared-type",
                "u32",
            ],
        )?)
    };
    configure("5")?;
    let count = preview("count")?;
    let other = preview("other")?;
    configure("8")?;
    assert_eq!(other["digest"], preview("other")?["digest"]);
    assert_ne!(count["digest"], preview("count")?["digest"]);
    rejected(action(
        &project,
        &[
            "run",
            PARENT,
            "--digest",
            count["digest"].as_str().ok_or("missing approval")?,
            "create-node",
            "rust.field",
            "--name",
            "count",
            "--declared-type",
            "u32",
        ],
    )?);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    Ok(())
}

#[test]
fn changing_a_required_formula_invalidates_creation_inputs_and_approval() -> TestResult {
    check_formula_revision("    requires: [review.score]\n")
}

#[test]
fn changing_an_optional_formula_invalidates_creation_inputs_and_approval() -> TestResult {
    check_formula_revision("")
}

fn check_formula_revision(requirement: &str) -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let configure = |formula: &str| configure_score(&project, formula, requirement);
    configure("this.value + 1")?;
    let preview = |values: &[&str]| {
        let mut args = vec!["preview", "notes.md", "create-node", "markdown.heading"];
        args.extend_from_slice(values);
        json_preview(action(&project, &args)?)
    };
    let pending = preview(&[])?;
    let scope = pending["scope"].as_str().ok_or("missing scope")?;
    let ready = preview(&["--name", "New", "--score", "2"])?;
    let digest = ready["digest"].as_str().ok_or("missing digest")?;
    configure("this.value * 50")?;
    assert_ne!(preview(&[])?["scope"], scope);
    assert_ne!(
        preview(&["--name", "New", "--score", "2"])?["digest"],
        digest
    );
    rejected(action(
        &project,
        &[
            "preview",
            "notes.md",
            "--scope",
            scope,
            "create-node",
            "markdown.heading",
            &binding("name", "New"),
            &binding("review.score", "2"),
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
            "--name",
            "New",
            "--score",
            "2",
        ],
    )?);
    assert_eq!(fs::read(project.path("notes.md"))?, b"");
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn rename_reports_a_new_required_calculation_error_after_publication() -> TestResult {
    let project = scoring_project("10 / (size(node.properties.name) - 3)")?;
    project.write("notes.md", "# Open\n\n# Bad\n")?;
    for (before, after) in [("Open", "New"), ("New", "Good")] {
        successful(action(
            &project,
            &[
                "run",
                &format!("notes.md#{before}"),
                "set-property",
                "name",
                after,
            ],
        )?)?;
        let sync = project.sync()?;
        sync.assert_success();
        assert_eq!(
            sync.stderr().contains("notes.md#New: review.score"),
            after == "New",
            "{}",
            sync.stderr()
        );
        assert!(
            sync.stderr().contains("notes.md#Bad: review.score"),
            "{}",
            sync.stderr()
        );
    }
    assert_eq!(
        fs::read_to_string(project.path("notes.md"))?,
        "# Good\n\n# Bad\n"
    );
    Ok(())
}

#[test]
fn an_unsatisfiable_formula_allows_creation_reopen_and_repair() -> TestResult {
    let project = scoring_project("node.name == \"New\" ? 1 / 0 : 7")?;
    let args = [
        "run",
        "notes.md",
        "create-node",
        "markdown.heading",
        "--name",
        "New",
    ];
    successful(action(&project, &args)?)?;
    assert!(fs::read_to_string(project.path("notes.md"))?.contains("# New"));
    assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    for _ in 0..2 {
        let report = project.sync()?;
        report.assert_success();
        assert!(
            report.stderr().contains("notes.md#New: review.score"),
            "{}",
            report.stderr()
        );
        assert!(report.stderr().contains("zero"), "{}", report.stderr());
    }
    set_formula(&project, "7")?;
    for _ in 0..2 {
        let report = project.sync()?;
        report.assert_success();
        assert!(
            !report.stderr().contains("review.score"),
            "{}",
            report.stderr()
        );
    }
    Ok(())
}

#[test]
fn creation_uses_only_the_selected_choice_and_executed_dependencies() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    let configure = |properties: &str| {
        project.write(".ardent/config.yaml", &format!(
            "schema: 1\nformats: {{markdown: {{}}}}\ntag-definitions:\n  review:\n    properties:\n{properties}\n    requires: [review.answer]\ntag-extensions:\n  markdown.heading: {{tags: [review]}}\n"
        ))
    };
    let preview = |answers: &[&str]| {
        let mut args = vec![
            "preview",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
        ];
        args.extend_from_slice(answers);
        action(&project, &args)
    };
    let check = || -> TestResult {
        let draft = json_preview(preview(&[])?)?;
        assert_eq!(draft["status"], "complete");
        assert_eq!(
            json_preview(preview(&["--answer", "2"])?)?["status"],
            "complete"
        );
        Ok(())
    };
    for choices in ["1, 2", "2, 1"] {
        configure(&format!(
            "      answer: {{type: integer, allowed-values: [{choices}], formula: 'this.value == 1 ? node.properties.answer : this.value'}}"
        ))?;
        check()?;
        assert_eq!(
            json_preview(preview(&["--answer", "1"])?)?["status"],
            "complete"
        );
    }
    let answer = r#"      answer: {type: integer, formula: 'this.value == null ? null : node.properties["to" + "tal"] + this.value'}"#;
    let total = r#"      total: {type: integer, formula: 'node.properties["se" + "ed"]'}"#;
    for (first, second) in [(answer, total), (total, answer)] {
        configure(&format!(
            "{first}\n{second}\n      seed: {{type: integer, formula: '3'}}"
        ))?;
        check()?;
    }
    successful(action(
        &project,
        &[
            "run",
            "notes.md",
            "create-node",
            "markdown.heading",
            "--name",
            "New",
            "--answer",
            "2",
        ],
    )?)?;
    let sync = project.sync()?;
    sync.assert_success();
    let warnings = sync.stderr();
    assert!(
        warnings.contains("README.md#Readme: review.answer: required value is missing"),
        "{warnings}"
    );
    assert!(!warnings.contains("#review: review.answer"), "{warnings}");
    assert!(
        !warnings.contains("notes.md#New: review.answer"),
        "{warnings}"
    );
    Ok(())
}

#[test]
fn conditional_formulas_do_not_change_creation_questions() -> TestResult {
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
                "--name",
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
        assert_eq!(preview(formula)?["status"], "complete", "{formula}");
        successful(action(
            &project,
            &[
                "preview",
                "notes.md",
                "create-node",
                "markdown.heading",
                "--name",
                "New",
                "--score",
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

#[test]
fn stored_flags_use_the_actual_field_and_reject_duplicate_and_read_only_writes() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let config = r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties:
      estimate: {type: integer, required: true}
      priority: {type: integer, required: true}
  planned:
    children: [count]
    child-defaults: {count: {review.estimate: 5}}
  calculated:
    tags: [review]
    computed: {review.priority: {formula: "5"}}
tag-extensions:
  rust.union: {tags: [planned]}
  system.node: {tags: [review]}
  rust.field: {tags: [calculated]}
"#;
    let settings = ".ardent/config.yaml";
    project.write(settings, config)?;
    let run = |values: &[&str]| {
        let mut args = vec![
            "run",
            FILE,
            "create-node",
            "rust.union",
            "--name",
            "U",
            "--field-name",
            "count",
            "--declared-type",
            "u32",
        ];
        args.extend_from_slice(values);
        action(&project, &args)
    };
    for (flag, reason) in [
        ("--count/review.priority", "read-only"),
        ("--first-field/review.priority", "unknown created node"),
        ("--missing/priority", "unknown created node"),
    ] {
        let error = rejected(run(&[flag, "12"])?);
        assert!(error.contains(reason), "{error}");
        assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
        assert!(!project.path(SIDECAR).exists());
    }
    project.write(
        settings,
        &config.replace("  rust.field: {tags: [calculated]}\n", ""),
    )?;
    for (root, child, path) in [
        ("bad", "3", "state.rs#union U"),
        ("3", "bad", "state.rs#union U/count"),
    ] {
        let error = rejected(run(&["--priority", root, "--count/priority", child])?);
        assert!(
            error.contains(&format!("review.priority on {path}:")),
            "{error}"
        );
        assert!(error.contains("permitted Integer"), "{error}");
        assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
        assert!(!project.path(SIDECAR).exists());
    }
    let error = rejected(run(&[
        "--count/review.priority",
        "12",
        "--count/priority",
        "13",
    ])?);
    assert!(error.contains("duplicate"), "{error}");
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    successful(run(&[
        "--priority",
        "11",
        "--count/estimate",
        "13",
        "--estimate",
        "10",
        "--count/review.priority",
        "12",
    ])?)?;
    project.sync()?.assert_success();
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(view.entries.len(), 2);
    for (path, estimate, priority) in [
        ("state.rs#union U", 10, 11),
        ("state.rs#union U/count", 13, 12),
    ] {
        let entry = view
            .entries
            .iter()
            .find(|e| e.anchor.link.path == path)
            .ok_or("missing stored node")?;
        assert_eq!(entry.fields.len(), 2);
        assert_eq!(
            entry.fields["review.estimate"],
            FieldValue::Integer(estimate)
        );
        assert_eq!(
            entry.fields["review.priority"],
            FieldValue::Integer(priority)
        );
    }
    Ok(())
}

#[test]
fn escaped_equals_in_creation_paths_are_distinct_from_parent_assignments() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "")?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    children: ['note=ops']
    properties: {note: string}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let create_heading = |command: &str, digest: Option<&str>, flags: &[&str]| {
        let mut args = vec![command, "notes.md"];
        if let Some(digest) = digest {
            args.extend(["--digest", digest]);
        }
        args.extend(["create-node", "markdown.heading", "--name", "Topic"]);
        args.extend_from_slice(flags);
        action(&project, &args)
    };
    let note = r"--note=a=b/c\=d";
    let preview = json_preview(create_heading(
        "preview",
        None,
        &[r"--note\=ops/system.root.show-when-empty=true", note],
    )?)?;
    assert_eq!(
        preview["notes"],
        json!([
            r##"store review.note = "a=b/c\\=d" on "notes.md#Topic""##,
            r##"store system.root.show-when-empty = true on "notes.md#Topic/note=ops""##,
        ])
    );
    let digest = preview["digest"].as_str().ok_or("missing approval")?;
    successful(create_heading(
        "run",
        Some(digest),
        &[note, r"--note\=ops/system.root.show-when-empty", "true"],
    )?)?;
    project.sync()?.assert_success();
    let view = ViewFile::from_yaml(&fs::read_to_string(
        project.path(".ardent/views/notes.md/@tags.yaml"),
    )?)?;
    assert_eq!(view.entries.len(), 2);
    for (path, property, value) in [
        (
            "notes.md#Topic",
            "review.note",
            FieldValue::Text(r"a=b/c\=d".into()),
        ),
        (
            "notes.md#Topic/note=ops",
            "system.root.show-when-empty",
            FieldValue::Flag(true),
        ),
    ] {
        let entry = view
            .entries
            .iter()
            .find(|e| e.anchor.link.path == path)
            .ok_or("missing node")?;
        assert_eq!(entry.fields.len(), 1);
        assert_eq!(entry.fields[property], value);
    }
    Ok(())
}

#[test]
fn field_flags_are_named_unambiguous_and_order_independent() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  stats:
    properties: {count: integer, note: string, priority: integer}
  review:
    properties: {priority: integer}
tag-extensions:
  rust.field: {tags: [review, stats]}
"#,
    )?;
    let preview = |values: &[&str]| create(&project, "preview", None, values, None);
    let partial = json_preview(preview(&["--count", "32"])?)?;
    assert_eq!(partial["status"], "outstanding");
    assert_eq!(partial["properties"][0]["input"], "name");
    assert_eq!(partial["properties"][1]["input"], "declared-type");
    for values in [
        &["count", "u32"][..],
        &["--name", "--declared-type", "u32"],
        &[
            "--name",
            "count",
            "--declared-type",
            "u32",
            "--unknown",
            "1",
        ],
        &["--name", "count", "--system.root.name", "other"],
        &[
            "--name",
            "count",
            "--declared-type",
            "u32",
            "--count",
            "1",
            "--stats.count",
            "2",
        ],
    ] {
        rejected(preview(values)?);
    }
    let ambiguous = rejected(preview(&[
        "--name",
        "count",
        "--declared-type",
        "u32",
        "--priority",
        "3",
    ])?);
    assert!(
        ambiguous.contains("review.priority") && ambiguous.contains("stats.priority"),
        "{ambiguous}"
    );
    let ready = json_preview(preview(&[
        "--count",
        "32",
        "--name",
        "count",
        "--declared-type",
        "u32",
        "--review.priority",
        "3",
        "--note=--literal",
    ])?)?;
    let digest = ready["digest"].as_str().ok_or("missing approval")?;
    let flags = [
        "--review.priority=3",
        "--declared-type=u32",
        "--name=count",
        "--stats.note=--literal",
        "--stats.count=32",
    ];
    let mut changed = flags;
    changed[4] = "--count=33";
    rejected(create(&project, "run", None, &changed, Some(digest))?);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    assert!(!project.path(SIDECAR).exists());
    successful(create(&project, "run", None, &flags, Some(digest))?)?;
    project.sync()?.assert_success();
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(
        view.entries[0].fields["stats.count"],
        FieldValue::Integer(32)
    );
    assert_eq!(
        view.entries[0].fields["stats.note"],
        FieldValue::Text("--literal".into())
    );
    Ok(())
}

#[test]
fn a_source_only_creation_tracks_parent_membership_and_tag_view_edits() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {properties: {priority: integer}}\n")?;
    project.sync()?.assert_success();
    let partial = || {
        json_preview(create(
            &project,
            "preview",
            None,
            &["--name", "count"],
            None,
        )?)
    };
    let initial = partial()?;
    let old = initial["scope"].as_str().ok_or("missing scope")?;
    let structure = Structure::from_yaml(&project.structure(FILE)?)?;
    let node = structure
        .outline
        .nodes
        .iter()
        .find(|node| node.path == PARENT)
        .ok_or("missing struct")?;
    project.write(SIDECAR, &format!(
        "schema: 1\nentries:\n- anchor: {{path: '{PARENT}', fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review]}}\n", node.fingerprint
    ))?;
    project.sync()?.assert_success();
    let current = partial()?;
    assert_ne!(initial["scope"], current["scope"]);
    let flags = ["--name", "count", "--declared-type", "u32"];
    let reason = rejected(create(&project, "run", Some(old), &flags, None)?);
    assert!(reason.contains("different preview"), "{reason}");
    let ready = json_preview(create(&project, "preview", None, &flags, None)?)?;
    let digest = ready["digest"].as_str().ok_or("missing approval")?;
    let changed = format!(
        "# author note\n{}",
        fs::read_to_string(project.path(SIDECAR))?
    );
    project.write(SIDECAR, &changed)?;
    assert_eq!(current["scope"], partial()?["scope"]);
    let error = rejected(create(&project, "run", None, &flags, Some(digest))?);
    assert!(error.contains("verified edit changed"), "{error}");
    assert_eq!(fs::read_to_string(project.path(SIDECAR))?, changed);
    let stale = changed.replace(&node.fingerprint, "aaaaaaaaaaaaaaaa");
    project.write(SIDECAR, &stale)?;
    let actions = successful(action(&project, &["list", PARENT])?)?;
    assert!(actions.contains("create-node rust.field"), "{actions}");
    let error = rejected(create(&project, "run", None, &flags, None)?);
    assert!(error.contains("stale or unconfirmed"), "{error}");
    assert_eq!(fs::read_to_string(project.path(SIDECAR))?, stale);
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    Ok(())
}

#[test]
fn optional_system_properties_are_writable_and_participate_in_short_name_resolution() -> TestResult
{
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {properties: {description: string}}
tag-extensions:
  rust.fn:
    tags: [review]
    child-defaults: {body: {system.root.show-when-empty: false}}
"#,
    )?;
    let run = |values: &[&str]| {
        let mut args = vec!["run", FILE, "create-node", "rust.fn", "--name", "reset"];
        args.extend_from_slice(values);
        action(&project, &args)
    };
    let ambiguous = rejected(run(&["--description", "ambiguous"])?);
    assert!(
        ambiguous.contains("review.description") && ambiguous.contains("system.root.description"),
        "{ambiguous}"
    );
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    successful(run(&[
        "--system.root.description",
        "Summary",
        "--review.description",
        "Review",
        "--body/system.root.show-when-empty",
        "true",
    ])?)?;
    project.sync()?.assert_success();
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    let fields = |path: &str| {
        view.entries
            .iter()
            .find(|e| e.anchor.link.path == path)
            .map(|e| &e.fields)
            .ok_or("missing stored node")
    };
    let root = fields("state.rs#fn reset")?;
    assert_eq!(
        root["system.root.description"],
        FieldValue::Text("Summary".into())
    );
    assert_eq!(
        root["review.description"],
        FieldValue::Text("Review".into())
    );
    assert_eq!(
        fields("state.rs#fn reset/body")?["system.root.show-when-empty"],
        FieldValue::Flag(true)
    );
    Ok(())
}

#[test]
fn missing_union_inputs_show_the_flags_that_complete_creation() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    let mut args = vec!["run", FILE, "create-node", "rust.union", "--name", "Bits"];
    let error = rejected(action(&project, &args)?);
    assert!(
        error.contains("--field-name (system.root.name on first-field)")
            && error.contains("--declared-type (rust.field.declared-type on first-field)")
            && !error.contains("--name "),
        "{error}"
    );
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    args.extend(["--field-name", "count", "--declared-type", "u32"]);
    successful(action(&project, &args)?)?;
    assert!(fs::read_to_string(project.path(FILE))?.contains("union Bits { count: u32 }"));
    Ok(())
}

#[test]
fn format_roles_are_not_relative_paths_or_alternate_input_names() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    for (flag, expected) in [
        ("--first-field/system.root.name", "--field-name"),
        ("--first-field/rust.field.declared-type", "--declared-type"),
        ("--system.root.name", "--name"),
    ] {
        let error = rejected(action(
            &project,
            &["preview", FILE, "create-node", "rust.union", flag, "count"],
        )?);
        assert!(error.contains(expected), "{error}");
    }
    assert_eq!(fs::read_to_string(project.path(FILE))?, SOURCE);
    Ok(())
}

#[test]
fn help_is_a_property_only_after_the_child_type() -> TestResult {
    let project = Project::new()?;
    project.write(FILE, SOURCE)?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {properties: {help: string}}
tag-extensions:
  rust.field: {tags: [review]}
"#,
    )?;
    let help = successful(action(&project, &["run", PARENT, "create-node", "--help"])?)?;
    assert!(help.contains("Usage:"), "{help}");
    let flags = [
        "--help",
        "docs",
        "--name",
        "count",
        "--declared-type",
        "u32",
    ];
    let preview = |values: &[&str]| json_preview(create(&project, "preview", None, values, None)?);
    let ready = preview(&flags)?;
    let digest = ready["digest"].as_str().ok_or("missing approval")?;
    for other in [
        &["--help=docs", "--name=count", "--declared-type=u32"][..],
        &[
            "--name",
            "count",
            "--declared-type",
            "u32",
            "--help",
            "docs",
        ],
    ] {
        assert_eq!(preview(other)?["digest"], digest);
    }
    successful(create(&project, "run", None, &flags, Some(digest))?)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(SIDECAR))?)?;
    assert_eq!(
        view.entries[0].fields["review.help"],
        FieldValue::Text("docs".into())
    );
    Ok(())
}
