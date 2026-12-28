mod heading;
mod initialization;
mod relocation;
mod workspace;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use ardent_core::actions::ActionId;
use ardent_core::actions::{ActionPreview, PreviewRequest, PropertyBinding, SourceActions};
use ardent_core::structure;
use serde_json::{Value, json};

use super::{Plan, Step};
use crate::sync::{self, Project};

fn create() -> Value {
    json!({"reason":"User request","verb":"create-node","target":{"node_path":"a.rs#impl Engine"},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"reset"}]})
}

fn set_property(step: usize, property: &str) -> Value {
    json!({"reason":"User request","verb":"set-property","target":{"step":step},"arguments":[property,"value"]})
}

#[test]
fn chained_properties_can_repair_a_violation_on_the_created_function() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {rust: {}}
tag-extensions:
  rust.fn:
    invariants:
      - {name: naming, formula: 'node.name != "reset"', message: Choose a different name}
"#,
    )?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[create(),
        {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["return-type","u32"]},
        {"reason":"User request","verb":"set-property","target":{"step":2},"arguments":["name","clear"]},
        {"reason":"User request","verb":"set-property","target":{"step":3},"arguments":["visibility","pub"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let review = plan.review_steps();
    assert!(review[2].details.contains(&"using: step 1, step 2".into()));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read_to_string(dir.path().join("a.rs"))?,
        "impl Engine {\n    pub fn clear() -> u32 {}\n}\n"
    );
    let report = sync::run(dir.path()).map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert!(
        !report
            .warnings
            .iter()
            .any(|m| m.contains("Choose a different name")),
        "{:?}",
        report.warnings
    );
    Ok(())
}

#[test]
fn review_and_apply_a_complete_function_implementation() -> io::Result<()> {
    let source = b"fn existing() {}\n";
    let (dir, project) = rust_project(source)?;
    let file = dir.path().join("a.rs");
    let body = "\n    (1..=n).try_fold(1_u64, |acc, i| acc.checked_mul(i))\n";
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"factorial"}]},
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs#fn factorial/params"},"arguments":["rust.parameter"],"initialization":[{"owner":".","declaration":"system.root.name","value":"n"}, {"owner":".","declaration":"rust.parameter.declared-type","value":"u64"}]},
        {"reason":"Return None when multiplication overflows.","verb":"set-property","target":{"step":1},"arguments":["return-type","Option<u64>"]},
        {"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#fn factorial/body"},"arguments":["system.node.content",body]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let reviewed = plan.review(&project, &mut revisions, &|| true)?;
    let steps = reviewed.review_steps();
    assert_eq!(
        steps.iter().map(|s| s.summary.as_str()).collect::<Vec<_>>(),
        [
            "Create function factorial",
            "Add parameter n: u64 to factorial",
            "Set return type to Option<u64> on factorial",
            "Set body of factorial"
        ]
    );
    assert!(
        steps[2]
            .details
            .contains(&"target: a.rs#fn factorial".into())
    );
    assert!(steps[2].details.contains(&"using: step 1".into()));
    assert_eq!(
        steps[2].reason,
        "Return None when multiplication overflows."
    );
    assert_eq!(steps[1].initialized_type.as_deref(), Some("rust.parameter"));
    assert_eq!(
        steps[3].arguments,
        [("system.node.content".into(), body.into())]
    );
    assert!(
        steps[1]
            .arguments
            .contains(&("system.root.name".into(), "n".into()))
    );
    assert!(
        steps[1]
            .details
            .iter()
            .all(|line| !line.starts_with("Scope:"))
    );
    assert_eq!(fs::read(&file)?, source);
    std::thread::scope(|scope| {
        reviewed.execute(&project, revisions, &|| true, &|message, _| {
            if message.starts_with("Step 1 completed:") {
                let lock = sync::lock(&dir.path().join(".ardent"))
                    .map_err(|error| error.to_string())
                    .expect("watcher takes project lock");
                scope.spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                    drop(lock);
                });
            }
        })
    })?;
    let written = fs::read_to_string(file)?;
    assert!(
        written.contains(&format!("fn factorial(n: u64) -> Option<u64> {{{body}}}")),
        "{written}"
    );
    assert!(written.contains("fn existing() {}"));
    Ok(())
}

#[test]
fn previews_the_properties_of_the_created_field_before_writing() -> io::Result<()> {
    let source = b"struct Counters { total: usize }\nstruct Tuple(u8);\n";
    let (dir, project) = rust_project(source)?;
    let metadata = dir.path().join(".ardent");
    let config = fs::read(metadata.join("config.yaml"))?;
    let propose = |parent, args, property, value| -> io::Result<Plan> {
        Ok(serde_json::from_value(json!({"steps":[
            {"reason":"User request","verb":"create-node","target":{"node_path":parent},"arguments":["rust.field"],"initialization":args},
            {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":[property,value]}
        ]}))?)
    };
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let tuple = propose(
        "a.rs#struct Tuple",
        json!([{"owner":".","declaration":"rust.field.declared-type","value":"u32"}]),
        "system.root.name",
        "count",
    )?;
    assert!(tuple.review(&project, &mut revisions, &|| true).is_err());
    let named = propose(
        "a.rs#struct Counters",
        json!([{"owner":".","declaration":"system.root.name","value":"count"}, {"owner":".","declaration":"rust.field.declared-type","value":"u32"}]),
        "declared-type",
        "u64",
    )?;
    let approved = named.review(&project, &mut revisions, &|| true)?;
    let path = dir.path().join("a.rs");
    assert_eq!(fs::read(&path)?, source);
    assert_eq!(fs::read(metadata.join("config.yaml"))?, config);
    assert!(
        !metadata
            .join(ardent_core::layout::structure_path("a.rs"))
            .exists()
    );
    assert!(!metadata.join("views/a.rs/@tags.yaml").exists());
    approved.execute(&project, revisions, &|| true, &|_, _| {})?;
    let written = fs::read_to_string(path)?;
    assert!(
        written.contains("count: u64") && written.contains("total: usize"),
        "{written}"
    );
    Ok(())
}

#[test]
fn a_union_preview_keeps_owner_qualified_values_and_commits_only_the_reviewed_result()
-> io::Result<()> {
    let source = b"mod nested {}\n";
    let (dir, mut project) = rust_project(source)?;
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let file = &outline.nodes[0].path;
    let mut request = PreviewRequest {
        verb: ActionId::CreateNode,
        arguments: vec!["rust.union".into()],
        scope: None,
        initialization: vec![],
    };
    let ActionPreview::Outstanding { scope, properties } =
        project.preview(file, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("expected initialization"));
    };
    let slots: Vec<_> = properties
        .iter()
        .map(|p| (p.owner.as_str(), p.declaration.as_str()))
        .collect();
    assert_eq!(
        slots,
        [
            (".", "system.root.name"),
            ("first-field", "system.root.name"),
            ("first-field", "rust.field.declared-type")
        ]
    );
    let bind = |owner: &str, key: &str, value: &str| PropertyBinding {
        owner: owner.into(),
        declaration: key.into(),
        value: value.into(),
    };
    request
        .initialization
        .push(bind(".", "system.root.name", "Word"));
    assert!(
        project
            .preview(file, &revision, &request, &|| true)
            .is_err()
    );
    request.scope = Some(scope.clone());
    let ActionPreview::Outstanding { properties, .. } =
        project.preview(file, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("expected field initialization"));
    };
    assert_eq!(properties.len(), 2);
    assert!(properties.iter().all(|p| p.owner == "first-field"));
    assert!(
        project
            .preview("a.rs#mod nested", &revision, &request, &|| true)
            .is_err()
    );
    request.initialization.extend([
        bind("first-field", "system.root.name", "bits"),
        bind("first-field", "rust.field.declared-type", "u32"),
    ]);
    let ActionPreview::Complete {
        node_path, digest, ..
    } = project.preview(file, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("incomplete union"));
    };
    let mut invalid = request.clone();
    invalid
        .initialization
        .push(bind("first-field", "system.root.name", "duplicate"));
    assert!(
        project
            .preview(file, &revision, &invalid, &|| true)
            .is_err()
    );
    invalid.initialization.pop();
    invalid
        .initialization
        .push(bind("foreign", "review.note", "value"));
    assert!(
        project
            .preview(file, &revision, &invalid, &|| true)
            .is_err()
    );
    invalid = request.clone();
    invalid.initialization[0].value = "Other".into();
    assert!(
        project
            .execute_preview(file, &revision, &invalid, &digest)
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    let plan = serde_json::from_value::<Plan>(json!({"steps":[{
        "reason":"User request","verb":"create-node","target":{"node_path":file},"arguments":["rust.union"],
        "scope":scope,"initialization":request.initialization
    }]}))?;
    let mut observed = BTreeMap::from([("a.rs".into(), revision.clone())]);
    let approved = plan.review(&project, &mut observed, &|| true)?;
    assert!(
        approved.review_steps()[0]
            .arguments
            .iter()
            .any(|(label, _)| label == "first-field system.root.name")
    );
    let changed = project.execute_preview(file, &revision, &request, &digest)?;
    assert_eq!(changed.node_path, node_path);
    assert!(
        approved
            .execute(&project, observed, &|| true, &|_, _| {})
            .is_err()
    );
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains("bits: u32"));
    Ok(())
}

#[test]
fn a_previewed_checkbox_exposes_its_qualified_boolean_property() -> io::Result<()> {
    let source = b"- keep\r\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let (outline, revision) = project.agent_outline("a.md", source, &|| true)?;
    let list = outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "markdown.list")
        .expect("list")
        .path
        .as_str();
    let proposal = json!({"steps":[
        {"reason":"User request","verb":"create-node","target":{"node_path":list},"arguments":["markdown.checkbox"],"initialization":[{"owner":".","declaration":"system.node.content","value":"review"}]},
        {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["markdown.checkbox.checked","true"]}
    ]});
    let mut revisions = BTreeMap::from([("a.md".into(), revision)]);
    let plan =
        serde_json::from_value::<Plan>(proposal)?.review(&project, &mut revisions, &|| true)?;
    let path = dir.path().join("a.md");
    assert_eq!(fs::read(&path)?, source);
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    let written = fs::read_to_string(path)?;
    assert!(
        written.contains("- [x] review") && written.contains("- keep\r\n"),
        "{written:?}"
    );
    Ok(())
}

#[test]
fn a_generic_bound_can_be_added_then_replaced_on_the_result() -> io::Result<()> {
    let source = b"// retained \xff\nfn run<T>() {}\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#fn run/generic-params/T"},"arguments":["rust.generic.bound","Copy"]},
        {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["bound","Clone + Send"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    approved.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read(dir.path().join("a.rs"))?,
        b"// retained \xff\nfn run<T: Clone + Send>() {}\n"
    );
    Ok(())
}

#[test]
fn cancellation_after_creation_reports_the_committed_step_and_skips_its_follow_up() -> io::Result<()>
{
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[create(),
        {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["return-type","u32"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    let running = std::cell::Cell::new(true);
    let error = approved
        .execute(&project, revisions, &|| running.get(), &|_, _| {
            running.set(false)
        })
        .expect_err("cancelled after the first edit");
    assert!(error.to_string().contains("after 1 completed"), "{error}");
    let written = fs::read_to_string(dir.path().join("a.rs"))?;
    assert!(
        written.contains("fn reset() {}") && !written.contains("u32"),
        "{written}"
    );
    Ok(())
}

#[test]
fn rejects_invalid_result_steps_actions_and_properties() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let mut extra = set_property(1, "visibility");
    extra["arguments"] = json!(["visibility", "pub", "extra"]);
    let mut wrong_verb = set_property(1, "visibility");
    wrong_verb["verb"] = json!("create-node");
    for action in [
        set_property(0, "visibility"),
        set_property(2, "visibility"),
        set_property(1, "declared-type"),
        extra,
        wrong_verb,
    ] {
        let plan = serde_json::from_value::<Plan>(json!({"steps":[create(),action]}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
        assert!(plan.review(&project, &mut revisions, &|| true).is_err());
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn rejects_mixed_target_forms_and_unknown_fields() {
    let mut extra_step = create();
    extra_step["command"] = json!("unexpected");
    let mut extra_node = create();
    extra_node["target"]["child"] = json!("return");
    let mut legacy_step = set_property(1, "visibility");
    legacy_step["verb"] = json!("set");
    let mut extra_result = set_property(1, "visibility");
    extra_result["target"]["node_path"] = json!("a.rs#fn reset");
    let mut child_target = set_property(1, "return-type");
    child_target["target"]["child"] = json!("return");
    for value in [
        json!({"steps":[create(), child_target]}),
        json!({"steps":[create()],"extra":true}),
        json!({"steps":[extra_step]}),
        json!({"steps":[extra_node]}),
        json!({"steps":[create(), extra_result]}),
        json!({"steps":[create(), legacy_step]}),
    ] {
        assert!(serde_json::from_value::<Plan>(value).is_err());
    }
}

#[test]
fn review_rejects_changed_source_and_unavailable_properties() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let package = dir.path().join(".ardent/plugins/rust");
    fs::create_dir_all(&package)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats:\n  rust: {}\nviews: {}\nexclude: []\n",
    )?;
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust");
    for file in ["plugin.yaml", "format.wasm"] {
        fs::copy(bundled.join(file), package.join(file))?;
    }
    let file = dir.path().join("a.rs");
    let initial = b"fn reset() {}\n";
    fs::write(&file, initial)?;
    let project = Project::new(dir.path());
    let mut revisions = BTreeMap::from([("a.rs".to_owned(), structure::content_hash(initial))]);
    let proposal = |property, value| {
        serde_json::from_value::<Plan>(json!({"steps":[
            {"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#fn reset"},"arguments":[property, value]}
        ]}))
    };
    let return_type = || proposal("return-type", "u32");
    assert_eq!(
        return_type()?
            .review(&project, &mut revisions, &|| true)?
            .review_steps()
            .len(),
        1
    );
    let unavailable = proposal("declared-type", "u32")?
        .review(&project, &mut revisions, &|| true)
        .expect_err("function has no declared-type action");
    assert!(
        unavailable.to_string().contains("unavailable"),
        "{unavailable}"
    );
    let changed = b"fn reset() { let x = 1; }\n";
    fs::write(&file, changed)?;
    let stale = return_type()?
        .review(&project, &mut revisions, &|| true)
        .expect_err("revision changed after discovery");
    assert!(stale.to_string().contains("Source changed"), "{stale}");
    assert_eq!(fs::read(&file)?, changed);
    fs::write(&file, initial)?;
    let component = package.join("format.wasm");
    let mut rebuilt = fs::read(&component)?;
    rebuilt.extend_from_slice(&[0, 1, 0]);
    fs::write(&component, rebuilt)?;
    let saved = revisions.get("a.rs").expect("reviewed revision");
    let rejected = project
        .set_property_at("a.rs#fn reset", Some(saved), "return-type", "u32")
        .expect_err("changed format");
    assert!(
        rejected.to_string().contains("Source changed"),
        "{rejected}"
    );
    assert!(
        return_type()?
            .review(&project, &mut revisions, &|| true)
            .is_err()
    );
    assert_eq!(fs::read(&file)?, initial);
    Ok(())
}

#[test]
fn navigates_a_tag_child_without_offering_it_a_source_edit() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let package = dir.path().join(".ardent/plugins/rust");
    fs::create_dir_all(&package)?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["plugin.yaml", "format.wasm"] {
        fs::copy(repo.join("plugins/rust").join(name), package.join(name))?;
    }
    let file = "rust/gauge.rs";
    let view = ".ardent/views/rust/gauge.rs/@tags.yaml";
    for path in [file, view] {
        let dest = dir.path().join(path);
        fs::create_dir_all(dest.parent().expect("fixture parent"))?;
        fs::copy(repo.join("examples").join(path), dest)?;
    }
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {color: '#0000ff', children: [review], properties: {reviewer: {type: string}}}\n",
    )?;
    let project = Project::new(dir.path());
    let bytes = fs::read(dir.path().join(file))?;
    let (outline, _) = project.agent_outline(file, &bytes, &|| true)?;
    let node = "rust/gauge.rs#mod gauge/impl Observe for Gauge/fn observe/review";
    assert!(outline.nodes.iter().any(|n| n.path == node));
    assert!(project.discover_properties(node, None)?.is_empty());
    assert!(project.discover(node, None)?.is_empty());
    Ok(())
}

#[test]
fn approved_node_edits_follow_a_rename_and_preserve_requested_body_text() -> io::Result<()> {
    let source = b"fn sample(old: u8) {}\n";
    let (dir, project) = rust_project(source)?;
    let file = dir.path().join("a.rs");
    let original = "a.rs#fn sample/params/old";
    let rename = json!({"reason":"User request","verb":"set-property","target":{"node_path":original},"arguments":["name","fresh"]});
    let body = "\n    fn nested() {}\n";
    let edit = json!({"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#fn sample/body"},"arguments":["system.node.content",body]});
    let set_type = json!({"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["declared-type","u32"]});
    let function = json!({"node_path":"a.rs#fn sample"});
    let visibility = json!({"reason":"User request","verb":"set-property","target":function,"arguments":["visibility","pub"]});
    let return_type = json!({"reason":"User request","verb":"set-property","target":function,"arguments":["return-type","u32"]});
    let steps = json!({"steps":[rename,set_type,visibility,return_type,edit]});
    let reviews = || BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let mut revisions = reviews();
    let plan = serde_json::from_value::<Plan>(steps.clone())?;
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let summary = plan.review_steps();
    assert_eq!(summary.len(), 5);
    assert_eq!(fs::read(&file)?, source);
    assert!(
        plan.execute(&project, revisions, &|| false, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(&file)?, source);
    let stale = serde_json::from_value::<Plan>(json!({"steps":[rename,rename]}))?;
    assert!(stale.review(&project, &mut reviews(), &|| true).is_err());
    let refused = serde_json::from_value::<Plan>(
        json!({"steps":[{"reason":"User request","verb":"set-property","target":{"node_path":original},"arguments":["system.node.content","wrong"]}]}),
    )?;
    assert!(refused.review(&project, &mut reviews(), &|| true).is_err());
    let mut revisions = reviews();
    let plan = serde_json::from_value::<Plan>(steps)?;
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read_to_string(&file)?,
        format!("pub fn sample(fresh: u32) -> u32 {{{body}}}\n")
    );
    Ok(())
}

#[test]
fn replacing_contents_invalidates_nested_targets_in_any_namespace() -> io::Result<()> {
    let source = b"fn sample() { fn inner() { old(); } }\nfn sibling() {}\n";
    for namespace in ["rust", "syntax"] {
        let (dir, project) = rust_project(source)?;
        let manifest = dir.path().join(".ardent/plugins/rust/plugin.yaml");
        let yaml = fs::read_to_string(&manifest)?;
        fs::write(
            &manifest,
            yaml.replace("namespace: \"rust\"", &format!("namespace: {namespace}")),
        )?;
        let outer = "a.rs#fn sample/body";
        let inner = "a.rs#fn sample/body/fn inner/body";
        let change = |path: &str, body: &str| {
            json!({
                "reason":"User request", "verb":"set-property", "target":{"node_path":path},
                "arguments":["system.node.content",body]
            })
        };
        let review = |next| -> io::Result<super::ReviewedPlan> {
            let plan: Plan = serde_json::from_value(json!({"steps":[
                change(outer," fn inner() { fresh(); } "), change(next,"later();")
            ]}))?;
            let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
            plan.review(&project, &mut revisions, &|| true)
        };
        let error = review(inner).expect_err("the replacement reuses the old path");
        assert!(error.to_string().contains("prior action"), "{error}");
        let steps = review("a.rs#fn sibling/body")?.review_steps();
        assert_eq!(steps[1].arguments[0].1, "\n    later();\n");
        assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    }
    Ok(())
}

#[test]
fn reviewed_rust_body_uses_the_enclosing_layout_and_preserves_literals() -> io::Result<()> {
    let source = b"mod log {\r\n\tfn sample() {}\r\n}\r\n";
    let target = "a.rs#mod log/fn sample/body";
    let (dir, project) = rust_project(source)?;
    let file = dir.path().join("a.rs");
    for (code, expected) in [
        ("work();", "\r\n\t\twork();\r\n\t"),
        ("// TODO", "\r\n\t\t// TODO\r\n\t"),
        (
            "if ready {\n\tlet s = r#\"first\n  literal\nlast\"#;\n}\n",
            "\r\n\t\tif ready {\r\n\t\t\tlet s = r#\"first\n  literal\nlast\"#;\r\n\t\t}\r\n\t",
        ),
        (
            "\r\n  already_framed();\r\n ",
            "\r\n  already_framed();\r\n ",
        ),
    ] {
        let before = fs::read_to_string(&file)?;
        let mut revisions = BTreeMap::from([(
            "a.rs".into(),
            project.agent_action_choices(target, &|| true)?.0.revision,
        )]);
        let request = PreviewRequest {
            verb: ActionId::SetProperty,
            arguments: vec!["system.node.content".into(), code.into()],
            initialization: vec![],
            scope: None,
        };
        assert!(matches!(
            project.preview_agent_action(target, &revisions["a.rs"], request, &|| true)?,
            (ActionPreview::Complete { .. }, _)
        ));
        let plan: Plan = serde_json::from_value(json!({"steps":[{
            "reason":"Implement the requested body","verb":"set-property",
            "target":{"node_path":target},"arguments":["system.node.content",code]
        }]}))?;
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        assert_eq!(reviewed.review_steps()[0].arguments[0].1, expected);
        assert_eq!(fs::read_to_string(&file)?, before);
        reviewed.execute(&project, revisions, &|| true, &|_, _| {})?;
        assert_eq!(
            fs::read_to_string(&file)?,
            format!("mod log {{\r\n\tfn sample() {{{expected}}}\r\n}}\r\n")
        );
    }
    Ok(())
}

fn rust_project(source: &[u8]) -> io::Result<(tempfile::TempDir, Project)> {
    format_project("rust", "a.rs", source)
}

fn install_deadline(metadata: &Path, node: &str) -> io::Result<()> {
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
    for (name, wasm) in [("markdown-task", "view.wasm"), ("datetime", "value.wasm")] {
        let installed = metadata.join("plugins").join(name);
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", wasm] {
            fs::copy(release.join(name).join(file), installed.join(file))?;
        }
    }
    let views = metadata.join("views/a.md");
    fs::create_dir_all(&views)?;
    let view = include_str!("../../../../../examples/.ardent/views/notes.md/markdown-task.yaml")
        .replace("notes.md#list.1/item.2", node);
    fs::write(views.join("markdown-task.yaml"), view)?;
    Ok(())
}

fn format_project(
    format: &str,
    file: &str,
    source: &[u8],
) -> io::Result<(tempfile::TempDir, Project)> {
    let dir = tempfile::tempdir()?;
    let package = dir.path().join(".ardent/plugins").join(format);
    fs::create_dir_all(&package)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        format!("schema: 1\nformats: {{{format}: {{}}}}\n"),
    )?;
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins")
        .join(format);
    for name in ["plugin.yaml", "format.wasm"] {
        fs::copy(bundled.join(name), package.join(name))?;
    }
    fs::write(dir.path().join(file), source)?;
    let project = Project::new(dir.path());
    Ok((dir, project))
}

#[test]
fn replacing_a_type_invalidates_descendant_targets_and_preserves_siblings() -> io::Result<()> {
    let source = b"fn outer(original: [u8; { fn inner(nested: u8) {} 1 }], sibling: u8) {}\n";
    let (dir, project) = rust_project(source)?;
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let parameter = |label| {
        outline
            .nodes
            .iter()
            .find(|node| node.type_tag == "rust.parameter" && node.label == label)
            .map(|n| n.path.as_str())
            .ok_or_else(|| io::Error::other(format!("missing {label} parameter")))
    };
    let outer = parameter("original")?;
    let inner = parameter("nested")?;
    let sibling = parameter("sibling")?;
    let change_type = json!({"reason":"User request","verb":"set-property","target":{"node_path":outer},"arguments":["declared-type","u32"]});
    let rename = |path| json!({"reason":"User request","verb":"set-property","target":{"node_path":path},"arguments":["name","renamed"]});
    let use_result = json!({"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["name","again"]});
    let review = |steps| -> io::Result<Vec<ardent_tui::PlanStep>> {
        let plan = serde_json::from_value::<Plan>(json!({"steps":steps}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision.clone())]);
        Ok(plan
            .review(&project, &mut revisions, &|| true)?
            .review_steps())
    };
    for invalid in [
        json!([change_type, rename(inner)]),
        json!([rename(inner), change_type, use_result]),
    ] {
        let error =
            review(invalid).expect_err("type replacement invalidates the contained parameter");
        assert!(error.to_string().contains("prior action"), "{error}");
    }
    assert_eq!(review(json!([change_type, rename(sibling)]))?.len(), 2);
    assert_eq!(review(json!([change_type, rename(outer)]))?.len(), 2);
    let body = json!({"reason":"User request","verb":"set-property", "target":{"node_path":"a.rs#fn outer/body"}, "arguments":["system.node.content"," 1 "]});
    for (field, value) in [("visibility", "pub"), ("return-type", "u8")] {
        let signature = json!({"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#fn outer"},"arguments":[field,value]});
        assert_eq!(review(json!([signature, rename(sibling), body]))?.len(), 3);
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn approved_plan_rejects_a_different_declaration_with_the_same_local_name() -> io::Result<()> {
    let source = b"fn reset() {}\n";
    let (dir, project) = rust_project(source)?;
    let path = "a.rs#fn reset";
    let mut offers = project.available_actions(path, None, None)?;
    let revisions = BTreeMap::from([("a.rs".into(), offers.revision.clone())]);
    let proposal = json!({"reason":"User request","verb":"set-property","target":{"node_path":path},"arguments":["visibility","pub"]});
    // Model the offer from another grant on the same node at review time.
    let visibility = offers
        .set_property
        .iter_mut()
        .find(|offer| offer.node_path == path && offer.property == "visibility")
        .expect("fixture offers visibility");
    visibility.declaration = "demo.item.visibility".into();
    let mut step: Step = serde_json::from_value(proposal.clone())?;
    step.bind_property(&offers.set_property, path)?;
    let plan = super::ReviewedPlan {
        tag_revisions: Default::default(),
        positions: Default::default(),
        steps: vec![super::ReviewedStep {
            replacements: Vec::new(),
            notes: Vec::new(),
            workspace: None,
            replaces_body: false,
            target_path: path.into(),
            action: step,
            path: path.into(),
            hash: String::new(),
            deletion_id: None,
            heading_metadata: None,
        }],
    };
    assert!(
        plan.review_steps()[0]
            .arguments
            .contains(&("argument".into(), "demo.item.visibility".into()))
    );
    let error = plan
        .execute(&project, revisions.clone(), &|| true, &|_, _| {})
        .expect_err("same local name cannot substitute for the approved declaration");
    assert!(error.to_string().contains("declaration changed"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);

    let mut revisions = revisions;
    let plan: Plan = serde_json::from_value(json!({"steps":[proposal]}))?;
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    assert!(
        approved.review_steps()[0]
            .arguments
            .contains(&("argument".into(), "rust.vis-item.visibility".into()))
    );
    approved.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(fs::read(dir.path().join("a.rs"))?, b"pub fn reset() {}\n");
    Ok(())
}

#[test]
fn disabling_a_reviewed_action_prevents_its_execution_on_unchanged_source() -> io::Result<()> {
    let source = b"fn reset() {}\n";
    let (dir, project) = rust_project(source)?;
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let function = outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "rust.fn")
        .ok_or_else(|| io::Error::other("missing fixture function"))?;
    let request = json!({"steps":[{"reason":"User request","verb":"set-property","target":{"node_path":function.path},"arguments":["visibility","pub"]}]});
    let plan = serde_json::from_value::<Plan>(request.clone())?;
    let mut observed = BTreeMap::from([("a.rs".into(), revision.clone())]);
    let plan = plan.review(&project, &mut observed, &|| true)?;
    let sidecar = dir.path().join(".ardent/views/a.rs");
    fs::create_dir_all(&sidecar)?;
    fs::write(
        sidecar.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n    fields: {{disabled-actions: ['set-property rust.fn.visibility']}}\n",
            function.path, function.fingerprint,
        ),
    )?;
    let (available, choices) = project.agent_action_choices(&function.path, &|| true)?;
    let groups = super::super::action_signatures(&function.path, available, choices);
    let properties = groups
        .iter()
        .find(|group| group["verb"] == "set-property")
        .and_then(|g| g["offers"].as_array())
        .expect("property choices");
    let visibility = properties
        .iter()
        .find(|choice| choice["declaration"] == "rust.vis-item.visibility")
        .expect("disabled visibility remains inspectable");
    assert_eq!(visibility["enabled"], false);
    assert_eq!(visibility["node_path"], function.path);
    assert_eq!(visibility["granted-by"], json!(["rust.vis-item"]));
    let selector = &groups
        .iter()
        .find(|g| g["verb"] == "set-property")
        .expect("action")["parameters"][0];
    assert_eq!(selector["type"], "Property");
    assert!(
        selector["allowed-values"]
            .as_array()
            .expect("references")
            .contains(&json!("rust.vis-item.visibility"))
    );
    let set_property = groups
        .iter()
        .find(|g| g["verb"] == "set-property")
        .expect("action");
    assert_eq!(
        set_property["parameters"][1]["description"],
        "The new value of the selected property."
    );
    assert_eq!(
        visibility["parameters"][0]["description"],
        "The visibility modifier written on the declaration."
    );
    assert_eq!(visibility["parameters"][0]["name"], "value");
    assert!(visibility["parameters"][0]["constraint"].is_string());
    assert!(
        properties
            .iter()
            .any(|choice| choice["declaration"] == "rust.fn.return-type"
                && choice["enabled"] == true)
    );
    assert!(
        plan.execute(&project, observed, &|| true, &|_, _| {})
            .is_err()
    );
    let mut current = BTreeMap::from([("a.rs".into(), revision)]);
    assert!(
        serde_json::from_value::<Plan>(request)?
            .review(&project, &mut current, &|| true)
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn grouped_create_choice_preserves_every_grantor_and_argument() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  make: {color: '#112233', actions: [[create, rust.fn]]}\n",
    )?;
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let node = outline
        .nodes
        .iter()
        .find(|n| n.path == "a.rs#impl Engine")
        .expect("impl");
    let sidecar = dir.path().join(".ardent/views/a.rs");
    fs::create_dir_all(&sidecar)?;
    fs::write(
        sidecar.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [make]}}\n",
            node.path, node.fingerprint,
        ),
    )?;
    let (available, choices) = project.agent_action_choices(&node.path, &|| true)?;
    assert_eq!(available.revision, revision);
    let groups = super::super::action_signatures(&node.path, available, choices);
    let types = groups
        .iter()
        .find(|group| group["verb"] == "create-node")
        .and_then(|g| g["offers"].as_array())
        .expect("child type choices");
    let choice = types
        .iter()
        .find(|offer| offer["declaration"] == "rust.fn")
        .expect("function offer");
    assert_eq!(choice["declaration"], "rust.fn");
    assert_eq!(choice["node_path"], node.path);
    assert_eq!(choice["granted-by"], json!(["rust.inherent-impl", "make"]));
    assert_eq!(choice["enabled"], true);
    assert_eq!(choice["parameters"], json!([]));
    let request = PreviewRequest {
        verb: ActionId::CreateNode,
        arguments: vec!["rust.fn".into()],
        scope: None,
        initialization: vec![],
    };
    let (ActionPreview::Outstanding { properties, .. }, _) =
        project.preview_agent_action(&node.path, &revision, request, &|| true)?
    else {
        return Err(io::Error::other("missing function name"));
    };
    let name = &properties[0];
    assert_eq!(name.owner, ".");
    assert_eq!(name.declaration, "system.root.name");
    assert!(name.required());
    assert_eq!(
        name.description.as_deref(),
        Some("The name of the function")
    );
    assert!(name.constraint.is_some());
    let selector = &groups
        .iter()
        .find(|g| g["verb"] == "create-node")
        .expect("action")["parameters"][0];
    assert_eq!(selector["name"], "child-type");
    assert_eq!(selector["type"], "Tag");
    assert_eq!(
        selector["allowed-values"]
            .as_array()
            .expect("references")
            .iter()
            .filter(|v| *v == "rust.fn")
            .count(),
        1
    );
    Ok(())
}

#[test]
fn source_free_children_list_their_grants_but_cannot_execute_them() -> io::Result<()> {
    use crate::sync::{self, Run};
    use ardent_core::actions::SourceActions;

    let source = b"fn checked<T>() {}\n";
    let (dir, mut project) = rust_project(source)?;
    fs::write(dir.path().join("b.rs"), source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {color: '#112233', children: [comment]}\n  make: {color: '#223344', actions: [[create-node, rust.fn]]}\n",
    )?;
    for file in ["a.rs", "b.rs"] {
        let sidecar = dir.path().join(".ardent/views").join(file);
        fs::create_dir_all(&sidecar)?;
        let parent = format!("{file}#fn checked");
        fs::write(
            sidecar.join("@tags.yaml"),
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{parent}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{tags: [review]}}\n- anchor: {{path: '{parent}/comment', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}\n  fields: {{tags: [make]}}\n- anchor: {{path: '{parent}/generic-params/T', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}\n  fields: {{tags: [make]}}\n"
            ),
        )?;
    }
    let report =
        sync::run_at(&project, Run::Once).map_err(|error| io::Error::other(error.to_string()))?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    for file in ["a.rs", "b.rs"] {
        let (outline, revision) = project.agent_outline(file, source, &|| true)?;
        let child = outline
            .nodes
            .iter()
            .find(|node| node.source_range().is_none())
            .expect("project child");
        let generic = outline
            .nodes
            .iter()
            .find(|node| node.type_tag == "rust.generic")
            .expect("source generic");
        assert_eq!(child.fingerprint, generic.fingerprint);
        let (_, source_choices) = project.agent_action_choices(&generic.path, &|| true)?;
        let (_, picker_choices) = project.action_choices(&generic.path, &revision, &|| true)?;
        assert_eq!(source_choices, picker_choices);
        assert!(
            source_choices
                .iter()
                .any(|choice| choice.node_path == generic.path
                    && choice.declaration.target == "rust.fn"
                    && choice.declaration.granted_by == ["make"]
                    && !choice.enabled)
        );
        let (available, choices) = project.agent_action_choices(&child.path, &|| true)?;
        let (_, picker) = project.action_choices(&child.path, &revision, &|| true)?;
        assert_eq!(picker, choices);
        assert!(available.create.is_empty() && available.set_property.is_empty());
        for (target, grantor) in [("system.root.name", "system.root"), ("rust.fn", "make")] {
            let choice = choices
                .iter()
                .find(|choice| choice.declaration.target == target)
                .expect("declared choice");
            assert!(!choice.enabled);
            assert_eq!(choice.node_path, child.path);
            assert_eq!(choice.declaration.granted_by, [grantor]);
        }
        let error = project
            .execute(
                &child.path,
                Some(&revision),
                "rust.fn",
                &["--name".into(), "example".into()],
            )
            .expect_err("a project child has no source insertion point");
        assert!(error.to_string().contains("not permitted"), "{error}");
        assert_eq!(fs::read(dir.path().join(file))?, source);
    }
    Ok(())
}

#[test]
fn inherited_visibility_on_a_trait_impl_method_is_inspectable_but_cannot_run() -> io::Result<()> {
    let source = b"impl Reset for Engine { fn reset() {} }\n";
    let (dir, project) = rust_project(source)?;
    let path = "a.rs#impl Reset for Engine/fn reset";
    let (available, choices) = project.agent_action_choices(path, &|| true)?;
    let visibility = choices
        .iter()
        .find(|choice| {
            choice.node_path == path && choice.declaration.target == "rust.vis-item.visibility"
        })
        .expect("inherited visibility choice");
    assert!(!visibility.enabled);
    assert_eq!(visibility.declaration.granted_by, ["rust.vis-item"]);
    assert_eq!(visibility.arguments[1].name, "value");
    assert!(visibility.arguments[1].constraint.is_none());
    assert!(
        project
            .set_property_at(path, Some(&available.revision), "visibility", "pub")
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn a_changed_read_only_observation_prevents_structural_execution() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let notes = dir.path().join("notes.txt");
    fs::write(&notes, b"before")?;
    let mut observed = BTreeMap::from([
        ("notes.txt".into(), structure::content_hash(b"before")),
        ("a.rs".into(), structure::content_hash(source)),
    ]);
    let plan: Plan = serde_json::from_value(json!({"steps":[create()]}))?;
    let reviewed = plan.review(&project, &mut observed, &|| true)?;
    fs::write(notes, b"after")?;
    let error = reviewed
        .execute(&project, observed, &|| true, &|_, _| {})
        .expect_err("changed observed source");
    assert!(error.to_string().contains("notes.txt"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn approved_actions_require_readable_ignore_rules_at_execution() -> io::Result<()> {
    let source = b"impl Engine { fn reset() {} }\n";
    let (dir, project) = rust_project(source)?;
    let mut plans = Vec::new();
    for step in [
        json!({"reason":"User request","verb":"create-node","target":{"node_path":"a.rs#impl Engine"},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"fresh"}]}),
        json!({"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#impl Engine/fn reset"},"arguments":["visibility","pub"]}),
        json!({"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#impl Engine/fn reset/body"},"arguments":["system.node.content"," 1 "]}),
        json!({"reason":"User request","verb":"delete-node","target":{"node_path":"a.rs#impl Engine/fn reset"},"arguments":[]}),
    ] {
        let plan = serde_json::from_value::<Plan>(json!({"steps":[step]}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
        let plan = plan.review(&project, &mut revisions, &|| true)?;
        plans.push((plan, revisions));
    }
    fs::create_dir(dir.path().join(".gitignore"))?;
    for (plan, revisions) in plans {
        let error = plan
            .execute(&project, revisions, &|| true, &|_, _| {})
            .expect_err("unreadable ignore rules");
        assert!(
            error.to_string().contains("rejected after 0 completed"),
            "{error}"
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    }
    Ok(())
}

#[test]
fn approved_deletion_returns_the_parent_to_the_next_step() -> io::Result<()> {
    let source = b"impl Engine {\n    fn old() {}\n}\n";
    let (dir, project) = rust_project(source)?;
    let target = "a.rs#impl Engine/fn old";
    let (available, choices) = project.agent_action_choices(target, &|| true)?;
    let offers = super::super::action_signatures(target, available, choices);
    assert!(offers.contains(&json!({
        "verb": "delete-node", "node_path": target, "description": ardent_core::actions::DELETE_NODE_DESCRIPTION, "parameters": []
    })));
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"delete-node","target":{"node_path":target},"arguments":[]},
        {"reason":"User request","verb":"create-node","target":{"step":1},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"fresh"}]}
    ]}))?;
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let review = plan.review_steps();
    assert_eq!(
        review[0].summary,
        format!("Delete subtree {target} and all its descendants")
    );
    let file = dir.path().join("a.rs");
    assert_eq!(fs::read(&file)?, source);
    let parents = std::cell::RefCell::new(Vec::new());
    plan.execute(&project, revisions, &|| true, &|_, parent| {
        parents.borrow_mut().push(parent.map(str::to_owned));
    })?;
    assert_eq!(
        parents.into_inner(),
        [Some("a.rs#impl Engine".into()), None]
    );
    let current = fs::read(file)?;
    let (outline, _) = project.agent_outline("a.rs", &current, &|| true)?;
    assert!(!outline.nodes.iter().any(|n| n.path == target));
    assert!(
        outline
            .nodes
            .iter()
            .any(|n| n.path == "a.rs#impl Engine/fn fresh")
    );
    Ok(())
}

#[test]
fn review_rejects_excess_delete_arguments_and_reassigned_sibling_paths() -> io::Result<()> {
    let source = b"fn twin(a: u8) {}\nfn twin(b: u8) {}\nfn twin(c: u8) {}\n";
    let (dir, project) = rust_project(source)?;
    let first = "a.rs#fn twin.1";
    let delete = |target, arguments: Value| json!({"reason":"User request","verb":"delete-node","target":{"node_path":target},"arguments":arguments});
    let review = |steps| -> io::Result<Vec<ardent_tui::PlanStep>> {
        let plan = serde_json::from_value::<Plan>(json!({"steps":steps}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
        Ok(plan
            .review(&project, &mut revisions, &|| true)?
            .review_steps())
    };
    assert!(review(json!([delete(first, json!(["extra"]))])).is_err());
    for path in [first, "a.rs#fn twin.1/params/a", "a.rs#fn twin.2"] {
        let error = review(json!([delete(first, json!([])), delete(path, json!([]))]))
            .expect_err("the first deletion invalidates the reviewed path");
        assert!(error.to_string().contains("prior action"), "{error}");
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn approved_plan_changes_the_receiver_and_binding_on_separate_parameters() -> io::Result<()> {
    let source = b"impl Gauge { fn read(&self, out: &mut Vec<u8>) {} }\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#impl Gauge/fn read/params/self"},"arguments":["receiver-form","&mut self"]},
        {"reason":"User request","verb":"set-property","target":{"node_path":"a.rs#impl Gauge/fn read/params/out"},"arguments":["binding-mutable","true"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(plan.review_steps().len(), 2);
    let path = dir.path().join("a.rs");
    assert_eq!(fs::read(&path)?, source);
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read(path)?,
        b"impl Gauge { fn read(&mut self, mut out: &mut Vec<u8>) {} }\n"
    );
    Ok(())
}

#[test]
fn a_reviewed_sibling_move_binds_the_neighbor_and_returns_the_moved_field() -> io::Result<()> {
    let source = b"struct Pair { left: u8, right: u16 }\n";
    let (dir, project) = rust_project(source)?;
    let path = dir.path().join("a.rs");
    let left = "a.rs#struct Pair/left";
    let right = "a.rs#struct Pair/right";
    let request = json!({"steps":[
        {"reason":"User request","verb":"move-node","target":{"node_path":right},"arguments":["before",left]},
        {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["name","front"]}
    ]});
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let review = |revisions: &mut BTreeMap<String, String>| {
        serde_json::from_value::<Plan>(request.clone())?.review(&project, revisions, &|| true)
    };
    let dismissed = review(&mut revisions)?;
    assert_eq!(
        dismissed.review_steps()[0].details,
        [format!("target: {right}"), "action: @move-node".into()]
    );
    assert_eq!(
        dismissed.review_steps()[0].arguments,
        [
            ("argument".into(), "before".into()),
            ("argument".into(), left.into())
        ]
    );
    drop(dismissed);
    assert_eq!(fs::read(&path)?, source);
    let mut edited = review(&mut revisions)?;
    edited.steps[0].action.arguments[0] = "after".into();
    assert!(
        edited
            .execute(&project, revisions.clone(), &|| true, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(&path)?, source);
    let stale = review(&mut revisions)?;
    fs::write(&path, "struct Changed;\n")?;
    assert!(
        stale
            .execute(&project, revisions.clone(), &|| true, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read_to_string(&path)?, "struct Changed;\n");
    fs::write(&path, source)?;
    review(&mut revisions)?.execute(&project, revisions, &|| true, &|_, _| {})?;
    let written = fs::read_to_string(&path)?;
    assert!(
        written
            .find("front: u16")
            .zip(written.find("left: u8"))
            .is_some_and(|(first, last)| first < last),
        "{written}"
    );
    Ok(())
}

#[test]
fn later_agent_steps_cannot_use_an_old_positional_move_destination() -> io::Result<()> {
    let source = b"struct Triple(u8, u16, u32);\n";
    let (dir, project) = rust_project(source)?;
    let source_path = "a.rs#struct Triple/field.1";
    let sibling = "a.rs#struct Triple/field.2";
    let untouched = "a.rs#struct Triple/field.3";
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"move-node","target":{"node_path":source_path},"arguments":["after",sibling]},
        {"reason":"User request","verb":"move-node","target":{"node_path":untouched},"arguments":["before",source_path]}
    ]}))?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let error = plan
        .review(&project, &mut revisions, &|| true)
        .expect_err("old destination path");
    assert!(
        error
            .to_string()
            .contains("prior action changes this move destination"),
        "{error}"
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn hosted_discovery_and_approval_preserve_the_restricted_tuple_field() -> io::Result<()> {
    let source = b"struct Triple(u8, u16, u32);\n";
    let (dir, project) = rust_project(source)?;
    let first = "a.rs#struct Triple/field.1";
    let second = "a.rs#struct Triple/field.2";
    let third = "a.rs#struct Triple/field.3";
    let (outline, original_revision) = project.agent_outline("a.rs", source, &|| true)?;
    let field = outline
        .nodes
        .iter()
        .find(|n| n.path == first)
        .expect("first field");
    let sidecar = dir.path().join(".ardent/views/a.rs/@tags.yaml");
    fs::create_dir_all(sidecar.parent().expect("view directory"))?;
    fs::write(
        &sidecar,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{first}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: [move-node]}}\n",
            field.fingerprint
        ),
    )?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    assert_ne!(revision, original_revision);
    let offer = |target| -> io::Result<Option<Value>> {
        let (available, choices) = project.agent_action_choices(target, &|| true)?;
        Ok(super::super::action_signatures(target, available, choices)
            .into_iter()
            .find(|s| s["verb"] == "move-node"))
    };
    assert!(offer(first)?.is_none());
    let permitted = offer(second)?.expect("middle tuple field offers movement");
    assert_eq!(
        permitted["parameters"][0]["allowed-values"],
        json!(["before", "after"])
    );
    assert_eq!(
        permitted["parameters"][1],
        json!({"name":"sibling", "type":"NodePath", "required":true})
    );
    let placements = permitted["placements"]
        .as_array()
        .expect("concrete placements");
    for neighbor in [first, third] {
        for direction in ["before", "after"] {
            assert!(placements.contains(&json!({"direction":direction, "sibling":neighbor})));
        }
    }

    let review = |direction: &str, sibling| {
        let mut revisions = BTreeMap::from([("a.rs".into(), revision.clone())]);
        let plan: Plan = serde_json::from_value(json!({"steps":[
            {"reason":"User request","verb":"move-node","target":{"node_path":second},"arguments":[direction,sibling]}
        ]}))?;
        let approved = plan.review(&project, &mut revisions, &|| true)?;
        Ok::<_, io::Error>((approved, revisions))
    };
    // These placements produce identical source and positions. Their approvals still differ.
    let (mut original, revisions) = review("before", third)?;
    original.steps[0].action.arguments = vec!["after".into(), first.into()];
    assert!(
        original
            .execute(&project, revisions, &|| true, &|_, _| {})
            .is_err()
    );
    let (approved, revisions) = review("before", first)?;
    let request = PreviewRequest {
        verb: ActionId::MoveNode,
        arguments: vec!["before".into(), first.into()],
        initialization: vec![],
        scope: None,
    };
    let (preview, _) = project.preview_agent_action(second, &revision, request, &|| true)?;
    let public = serde_json::to_value(preview)?;
    assert_eq!(public["status"], "complete");
    assert_eq!(public["node_path"], first);
    assert_eq!(public["digest"].as_str().map(str::len), Some(64));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);

    let result = std::cell::RefCell::new(None);
    approved.execute(&project, revisions, &|| true, &|message, selection| {
        result.replace(Some((message, selection.map(str::to_owned))));
    })?;
    let bytes = fs::read(dir.path().join("a.rs"))?;
    assert_eq!(bytes, b"struct Triple(u16, u8, u32);\n");
    let (_, new_revision) = project.agent_outline("a.rs", &bytes, &|| true)?;
    let (message, selection) = result.into_inner().expect("reported move result");
    assert_eq!(selection.as_deref(), Some(first));
    assert!(message.contains(&new_revision), "{message}");
    assert!(offer(second)?.is_none());
    assert!(offer(first)?.is_some());
    Ok(())
}

#[test]
fn an_agent_can_chain_its_own_identical_moves_but_cannot_replay_an_older_approval() -> io::Result<()>
{
    let source = b"- [ ] Same\n- [ ] Same\n- [ ] Same\n";
    let (dir, project) = format_project("markdown", "twins.md", source)?;
    let first = "twins.md#list.1/item.1";
    let second = "twins.md#list.1/item.2";
    let third = "twins.md#list.1/item.3";
    let folder = dir.path().join(".ardent/views/twins.md");
    fs::create_dir_all(&folder)?;
    let view = folder.join("deadlines.yaml");
    fs::write(
        &view,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{first}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{deadline: early}}\n"
        ),
    )?;
    let (_, revision) = project.agent_outline("twins.md", source, &|| true)?;
    let revisions = BTreeMap::from([("twins.md".into(), revision)]);
    let moving = json!({"reason":"User request","verb":"move-node", "target":{"node_path":first}, "arguments":["after",second]});
    let review = |steps| -> io::Result<_> {
        let plan: Plan = serde_json::from_value(json!({"steps":steps}))?;
        plan.review(&project, &mut revisions.clone(), &|| true)
    };
    let stale = review(json!([moving]))?;
    let current = review(json!([moving,
        {"reason":"User request","verb":"move-node", "target":{"step":1}, "arguments":["after",third]}
    ]))?;
    current.execute(&project, revisions.clone(), &|| true, &|_, _| {})?;
    let after = fs::read_to_string(&view)?;
    assert!(after.contains(third), "{after}");
    assert_eq!(fs::read(dir.path().join("twins.md"))?, source);
    let error = stale
        .execute(&project, revisions, &|| true, &|_, _| {})
        .expect_err("old approval");
    assert!(error.to_string().contains("Source changed"), "{error}");
    assert_eq!(fs::read_to_string(view)?, after);
    Ok(())
}

#[test]
fn rule_rejection_stops_a_projected_step_and_rechecks_after_each_commit() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let path = dir.path().join(".ardent/config.yaml");
    let config = fs::read_to_string(&path)?;
    let restricted = config.clone()
        + r#"tag-extensions:
  rust.fn:
    preconditions:
      set-property:
        - {name: locked, formula: 'node.name != "reset"', message: Finish review first}
"#;
    let propose = || {
        serde_json::from_value::<Plan>(json!({"steps":[create(),
            {"reason":"User request","verb":"set-property","target":{"step":1},"arguments":["return-type","u32"]}
        ]}))
    };
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    fs::write(&path, &restricted)?;
    let err = propose()?
        .review(&project, &mut revisions, &|| true)
        .expect_err("projected function has a restriction");
    assert!(err.to_string().contains("Finish review first"), "{err}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    fs::write(&path, &config)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let reviewed = propose()?.review(&project, &mut revisions, &|| true)?;
    fs::write(&path, &restricted)?;
    let early = reviewed
        .execute(&project, revisions.clone(), &|| true, &|_, _| {})
        .expect_err("restriction before publication");
    assert!(early.to_string().contains("after 0 completed"), "{early}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    fs::write(&path, &config)?;
    let approved = propose()?.review(&project, &mut revisions, &|| true)?;
    let err = approved
        .execute(&project, revisions, &|| true, &|_, _| {
            fs::write(&path, &restricted).expect("change after creation")
        })
        .expect_err("second step is no longer available");
    assert!(err.to_string().contains("after 1 completed"), "{err}");
    let written = fs::read_to_string(dir.path().join("a.rs"))?;
    assert!(
        written.contains("fn reset() {}") && !written.contains("u32"),
        "{written}"
    );
    Ok(())
}

#[test]
fn deletion_keeps_existing_failures_with_their_surviving_siblings() -> io::Result<()> {
    for first in ["[ ]", "[x]"] {
        let source = format!("- {first} First\n- [ ] Second\n- [x] Third\n- [ ] Fourth\n");
        let (dir, project) = format_project("markdown", "a.md", source.as_bytes())?;
        fs::write(
            dir.path().join(".ardent/config.yaml"),
            r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.checkbox:
    invariants:
      - {name: finished, formula: 'node.properties.checked', message: Must be checked}
"#,
        )?;
        let mut selected = project.select("a.md#list.1/item.1", None, Some(&|| true))?;
        let edit = selected.prepare_delete()?;
        selected.finish_review()?;
        assert_eq!(edit.bytes, b"- [ ] Second\n- [x] Third\n- [ ] Fourth\n");
    }
    Ok(())
}

#[test]
fn forbidden_creation_skips_initialization_and_the_child_picker() -> io::Result<()> {
    let source = b"# A\n";
    let (dir, mut project) = format_project("markdown", "a.md", source)?;
    let parent = "a.md#A";
    let child = "markdown.heading";
    assert!(
        project
            .discover(parent, None)?
            .iter()
            .any(|c| c.child_type == child)
    );
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      create-node:
        - name: locked
          formula: arguments["child-type"] != tag("markdown.heading")
          message: Cannot create headings
"#,
    )?;
    let (_, revision) = project.agent_outline("a.md", source, &|| true)?;
    let choices = project.list(parent, &revision)?;
    assert!(choices.iter().all(|c| c.child_type != child));
    assert!(choices.iter().any(|c| c.child_type == "markdown.paragraph"));
    let request = PreviewRequest {
        verb: ActionId::CreateNode,
        arguments: vec![child.into()],
        scope: None,
        initialization: vec![],
    };
    let error = project
        .preview(parent, &revision, &request, &|| true)
        .expect_err("blocked before title prompt")
        .to_string();
    assert!(error.contains("Cannot create headings"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.md"))?, source);
    Ok(())
}

#[test]
fn discovery_checks_whole_argument_maps_when_complete() -> io::Result<()> {
    let source = b"# A\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    preconditions:
      create-node:
        - {name: deny, formula: 'arguments.size() == 0', message: No children}
      delete-node:
        - {name: deny, formula: 'arguments.size() > 0', message: Keep heading}
      set-property:
        - {name: value, formula: 'arguments.size() == 2', message: Need a value}
"#,
    )?;
    let path = "a.md#A";
    assert!(project.discover(path, None)?.is_empty());
    let mut selected = project.select(path, None, Some(&|| true))?;
    let offers = selected.listed_actions(path, &|| true)?;
    assert!(offers.delete.is_none());
    assert!(offers.blocked[path]["delete-node"].contains("Keep heading"));
    assert!(!offers.set_property.is_empty());
    assert!(
        selected
            .prepare_delete()
            .err()
            .expect("blocked deletion")
            .to_string()
            .contains("Keep heading")
    );
    selected.finish_review()?;
    assert_eq!(fs::read(dir.path().join("a.md"))?, source);
    Ok(())
}

#[test]
fn conflicting_tags_cannot_remove_a_delete_precondition() -> io::Result<()> {
    let source = b"# Stop\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    preconditions:
      delete-node:
        - {name: frozen, formula: 'false', message: Locked}
"#,
    )?;
    let path = "a.md#Stop";
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let fingerprint = &outline.nodes[1].fingerprint;
    let entry = format!(
        "- anchor: {{path: '{path}', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
    );
    let views = root.join(".ardent/views/a.md");
    fs::create_dir_all(&views)?;
    for (count, reason) in [(1, "Locked"), (2, "Multiple @tags.yaml entries")] {
        fs::write(
            views.join("@tags.yaml"),
            format!("schema: 1\nentries:\n{}", entry.repeat(count)),
        )?;
        let mut selected = project.select(path, None, Some(&|| true))?;
        let error = selected
            .prepare_delete()
            .err()
            .expect("unverified deletion")
            .to_string();
        assert!(error.contains(reason), "{error}");
        selected.finish_review()?;
    }
    assert_eq!(fs::read(root.join("a.md"))?, source);
    Ok(())
}

#[test]
fn parent_delete_cannot_treat_conflicting_child_tags_as_missing() -> io::Result<()> {
    let source = b"# Other\n# Parent\n## Child\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {locked: boolean}
    fields: {review.locked: true}
tag-extensions:
  markdown.heading:
    preconditions:
      delete-node:
        - name: protected
          formula: 'children.all(c, !("review.locked" in c.properties) || !c.properties["review.locked"])'
          message: Locked child
"#,
    )?;
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let fingerprint = &outline.nodes[3].fingerprint;
    let views = root.join(".ardent/views/a.md");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    let entry = format!(
        "- anchor: {{path: 'a.md#Parent/Child', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
    );
    for (count, reason) in [(1, "Locked child"), (2, "Multiple @tags.yaml entries")] {
        let saved = format!("schema: 1\nentries:\n{}", entry.repeat(count));
        fs::write(&tags, &saved)?;
        let error = project
            .delete_at("a.md#Parent", None, None)
            .expect_err("protected child")
            .to_string();
        assert!(error.contains(reason), "{error}");
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read_to_string(&tags)?, saved);
    }

    fs::write(root.join("b.md"), "# Remote\n")?;
    let remote = root.join(".ardent/views/b.md");
    fs::create_dir_all(&remote)?;
    let locked = format!("schema: 1\nentries:\n{entry}");
    let empty = locked.replace("[review]", "[]");
    fs::write(&tags, &empty)?;
    fs::write(remote.join("@tags.yaml"), &locked)?;
    for path in ["a.md#Parent", "a.md#Parent/Child"] {
        let error = project
            .delete_at(path, None, None)
            .expect_err("conflicting assignment");
        assert!(
            error.to_string().contains("Multiple @tags.yaml entries"),
            "{error}"
        );
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read_to_string(&tags)?, empty);
        assert_eq!(fs::read_to_string(remote.join("@tags.yaml"))?, locked);
    }

    fs::remove_file(&tags)?;
    let moved = locked.replace("a.md#Parent/Child", "b.md#Remote/Child");
    fs::write(remote.join("@tags.yaml"), &moved)?;
    for path in ["a.md#Parent", "a.md#Parent/Child"] {
        let error = project
            .delete_at(path, None, None)
            .expect_err("unsynced move");
        assert!(error.to_string().contains("Run sync"), "{error}");
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read_to_string(remote.join("@tags.yaml"))?, moved);
    }
    Ok(())
}

#[test]
fn delete_rules_read_tag_ids_as_a_list() -> io::Result<()> {
    let source = b"# Other\n# Stop\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {}
  second: {}
tag-extensions:
  markdown.heading:
    preconditions:
      delete-node:
        - {name: two, formula: 'node.properties["system.root.tags"].size() > 1', message: Need two tags}
        - {name: ids, formula: 'node.properties.tags == ["review", "second"]', message: Expected tag IDs}
"#,
    )?;
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let fingerprint = &outline.nodes[2].fingerprint;
    let views = root.join(".ardent/views/a.md");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    let entry = format!(
        "schema: 1\nentries:\n- anchor: {{path: 'a.md#Stop', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
    );
    fs::write(&tags, &entry)?;
    let error = project
        .delete_at("a.md#Stop", None, None)
        .expect_err("only one tag");
    assert!(error.to_string().contains("Need two tags"), "{error}");
    assert_eq!(fs::read(root.join("a.md"))?, source);
    fs::write(&tags, entry.replace("[review]", "[review, second]"))?;
    project.delete_at("a.md#Stop", None, None)?;
    assert_eq!(fs::read(root.join("a.md"))?, b"# Other\n");
    Ok(())
}

#[test]
fn inserting_and_deleting_before_an_invalid_heading_preserves_its_format_result() -> io::Result<()>
{
    let source = b"# First\n# Second\n## Bad\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-extensions:
  markdown.heading:
    invariants:
      - {name: top, formula: 'markdown.headingLevel(node) == 1', message: Top level only}
"#,
    )?;
    project.execute(
        "a.md#First",
        None,
        "markdown.paragraph",
        &["--content".into(), "body".into()],
    )?;
    project.delete_at("a.md#First", None, None)?;
    assert_eq!(fs::read(dir.path().join("a.md"))?, b"# Second\n## Bad\n");
    Ok(())
}

#[test]
fn approved_plan_rejects_tag_view_changes_even_without_stored_inputs() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let plan = serde_json::from_value::<Plan>(json!({"steps":[create()]}))?.review(
        &project,
        &mut revisions,
        &|| true,
    )?;
    let view = dir.path().join(".ardent/views/a.rs/@tags.yaml");
    fs::create_dir_all(dir.path().join(".ardent/views/a.rs"))?;
    let changed = "# new view\nschema: 1\nentries: []\n";
    fs::write(&view, changed)?;
    let error = plan
        .execute(&project, revisions, &|| true, &|_, _| {})
        .expect_err("view appeared after approval");
    assert!(error.to_string().contains("tag view changed"), "{error}");
    assert_eq!(fs::read_to_string(view)?, changed);
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}
