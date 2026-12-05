mod initialization;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use ardent_core::actions::{ActionPreview, PreviewRequest, PropertyBinding, SourceActions};
use ardent_core::structure;
use ardent_core::tags::ActionVerb;
use serde_json::{Value, json};

use super::{Plan, Step};
use crate::sync::Project;

fn create() -> Value {
    json!({"verb":"create-node","target":{"node_path":"a.rs#impl Engine"},"arguments":["rust.fn","reset"]})
}

fn set_property(step: usize, property: &str) -> Value {
    json!({"verb":"set-property","target":{"step":step},"arguments":[property,"value"]})
}

#[test]
fn chained_properties_follow_the_function_created_by_the_approved_plan() -> io::Result<()> {
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[create(),
        {"verb":"set-property","target":{"step":1},"arguments":["return-type","u32"]},
        {"verb":"set-property","target":{"step":2},"arguments":["name","clear"]},
        {"verb":"set-property","target":{"step":3},"arguments":["visibility","pub"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let review = plan.descriptions();
    assert!(review[2].ends_with("on the result of step 2"));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read_to_string(dir.path().join("a.rs"))?,
        "impl Engine {\n    pub fn clear() -> u32 {}\n}\n"
    );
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
            {"verb":"create-node","target":{"node_path":parent},"arguments":args},
            {"verb":"set-property","target":{"step":1},"arguments":[property,value]}
        ]}))?)
    };
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let tuple = propose(
        "a.rs#struct Tuple",
        json!(["rust.field", "u32"]),
        "root.name",
        "count",
    )?;
    assert!(tuple.review(&project, &mut revisions, &|| true).is_err());
    let named = propose(
        "a.rs#struct Counters",
        json!(["rust.field", "count", "u32"]),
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
        verb: ActionVerb::CreateNode,
        arguments: vec!["rust.union".into()],
        scope: None,
        initialization: vec![],
    };
    let ActionPreview::Outstanding { scope, properties } =
        project.preview(file, &revision, &request)?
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
            (".", "root.name"),
            ("first-field", "root.name"),
            ("first-field", "rust.field.declared-type")
        ]
    );
    let bind = |owner: &str, key: &str, value: &str| PropertyBinding {
        owner: owner.into(),
        declaration: key.into(),
        value: value.into(),
    };
    request.initialization.push(bind(".", "root.name", "Word"));
    assert!(project.preview(file, &revision, &request).is_err());
    request.scope = Some(scope.clone());
    let ActionPreview::Outstanding { properties, .. } =
        project.preview(file, &revision, &request)?
    else {
        return Err(io::Error::other("expected field initialization"));
    };
    assert_eq!(properties.len(), 2);
    assert!(properties.iter().all(|p| p.owner == "first-field"));
    assert!(
        project
            .preview("a.rs#mod nested", &revision, &request)
            .is_err()
    );
    request.initialization.extend([
        bind("first-field", "root.name", "bits"),
        bind("first-field", "rust.field.declared-type", "u32"),
    ]);
    let ActionPreview::Complete { node_path, digest } =
        project.preview(file, &revision, &request)?
    else {
        return Err(io::Error::other("incomplete union"));
    };
    let mut invalid = request.clone();
    invalid
        .initialization
        .push(bind("first-field", "root.name", "duplicate"));
    assert!(project.preview(file, &revision, &invalid).is_err());
    invalid.initialization.pop();
    invalid.initialization[0].owner = "foreign".into();
    assert!(project.preview(file, &revision, &invalid).is_err());
    invalid = request.clone();
    invalid.initialization[0].value = "Other".into();
    assert!(
        project
            .execute_preview(file, &revision, &invalid, &digest)
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    let plan = serde_json::from_value::<Plan>(json!({"steps":[{
        "verb":"create-node","target":{"node_path":file},"arguments":["rust.union"],
        "scope":scope,"initialization":request.initialization
    }]}))?;
    let mut observed = BTreeMap::from([("a.rs".into(), revision.clone())]);
    let approved = plan.review(&project, &mut observed, &|| true)?;
    assert!(approved.descriptions()[0].contains("first-field root.name"));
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
        {"verb":"create-node","target":{"node_path":list},"arguments":["markdown.checkbox","review"]},
        {"verb":"set-property","target":{"step":1},"arguments":["markdown.checkbox.checked","true"]}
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
    let source = b"fn run<T>() {}\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"verb":"set-property","target":{"node_path":"a.rs#fn run/generic-params/T"},"arguments":["rust.generic.bound","Copy"]},
        {"verb":"set-property","target":{"step":1},"arguments":["bound","Clone + Send"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    approved.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read(dir.path().join("a.rs"))?,
        b"fn run<T: Clone + Send>() {}\n"
    );
    Ok(())
}

#[test]
fn cancellation_after_creation_reports_the_committed_step_and_skips_its_follow_up() -> io::Result<()>
{
    let source = b"impl Engine {}\n";
    let (dir, project) = rust_project(source)?;
    let plan = serde_json::from_value::<Plan>(json!({"steps":[create(),
        {"verb":"set-property","target":{"step":1},"arguments":["return-type","u32"]}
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
            {"verb":"set-property","target":{"node_path":"a.rs#fn reset"},"arguments":[property, value]}
        ]}))
    };
    let return_type = || proposal("return-type", "u32");
    assert_eq!(
        return_type()?
            .review(&project, &mut revisions, &|| true)?
            .descriptions()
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
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {color: '#0000ff', children: [review], properties: {reviewer: {value-type: string}}}\n",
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
    let rename =
        json!({"verb":"set-property","target":{"node_path":original},"arguments":["name","fresh"]});
    let body = "\n    fn nested() {}\n";
    let edit = json!({"verb":"set-contents","target":{"node_path":"a.rs#fn sample/body"},"arguments":[body]});
    let set_type =
        json!({"verb":"set-property","target":{"step":1},"arguments":["declared-type","u32"]});
    let function = json!({"node_path":"a.rs#fn sample"});
    let visibility =
        json!({"verb":"set-property","target":function,"arguments":["visibility","pub"]});
    let return_type =
        json!({"verb":"set-property","target":function,"arguments":["return-type","u32"]});
    let steps = json!({"steps":[rename,set_type,visibility,return_type,edit]});
    let reviews = || BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let mut revisions = reviews();
    let plan = serde_json::from_value::<Plan>(steps.clone())?;
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let summary = plan.descriptions();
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
        json!({"steps":[{"verb":"set-contents","target":{"node_path":original},"arguments":["wrong"]}]}),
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

fn rust_project(source: &[u8]) -> io::Result<(tempfile::TempDir, Project)> {
    format_project("rust", "a.rs", source)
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
    let change_type = json!({"verb":"set-property","target":{"node_path":outer},"arguments":["declared-type","u32"]});
    let rename = |path| json!({"verb":"set-property","target":{"node_path":path},"arguments":["name","renamed"]});
    let use_result =
        json!({"verb":"set-property","target":{"step":1},"arguments":["name","again"]});
    let review = |steps| -> io::Result<Vec<String>> {
        let plan = serde_json::from_value::<Plan>(json!({"steps":steps}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision.clone())]);
        Ok(plan
            .review(&project, &mut revisions, &|| true)?
            .descriptions())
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
    let body = json!({"verb":"set-contents", "target":{"node_path":"a.rs#fn outer/body"}, "arguments":[" 1 "]});
    for (field, value) in [("visibility", "pub"), ("return-type", "u8")] {
        let signature = json!({"verb":"set-property","target":{"node_path":"a.rs#fn outer"},"arguments":[field,value]});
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
    let proposal =
        json!({"verb":"set-property","target":{"node_path":path},"arguments":["visibility","pub"]});
    // Model the offer from another grant on the same node at review time.
    let visibility = offers
        .set_property
        .iter_mut()
        .find(|offer| offer.node_path == path && offer.property == "visibility")
        .expect("fixture offers visibility");
    visibility.declaration = "demo.item.visibility".into();
    let mut step: Step = serde_json::from_value(proposal.clone())?;
    step.bind_offer(&offers, path)?;
    let plan = super::ReviewedPlan {
        tag_revisions: Default::default(),
        steps: vec![super::ReviewedStep {
            action: step,
            path: path.into(),
            hash: String::new(),
        }],
    };
    assert!(plan.descriptions()[0].contains("demo.item.visibility"));
    let error = plan
        .execute(&project, revisions.clone(), &|| true, &|_, _| {})
        .expect_err("same local name cannot substitute for the approved declaration");
    assert!(error.to_string().contains("declaration changed"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);

    let mut revisions = revisions;
    let plan: Plan = serde_json::from_value(json!({"steps":[proposal]}))?;
    let approved = plan.review(&project, &mut revisions, &|| true)?;
    assert!(approved.descriptions()[0].contains("rust.vis-item.visibility"));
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
    let request = json!({"steps":[{"verb":"set-property","target":{"node_path":function.path},"arguments":["visibility","pub"]}]});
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
        verb: ActionVerb::CreateNode,
        arguments: vec!["rust.fn".into()],
        scope: None,
        initialization: vec![],
    };
    let ActionPreview::Outstanding { properties, .. } =
        project.preview_action_at(&node.path, Some(&revision), &request, Some(&|| true))?
    else {
        return Err(io::Error::other("missing function name"));
    };
    let name = &properties[0];
    assert_eq!(name.owner, ".");
    assert_eq!(name.declaration, "root.name");
    assert!(name.required);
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
        for (target, grantor) in [("root.name", "root"), ("rust.fn", "make")] {
            let choice = choices
                .iter()
                .find(|choice| choice.declaration.target == target)
                .expect("declared choice");
            assert!(!choice.enabled);
            assert_eq!(choice.node_path, child.path);
            assert_eq!(choice.declaration.granted_by, [grantor]);
        }
        assert!(
            project
                .execute(&child.path, Some(&revision), "rust.fn", &["example".into()])
                .is_err()
        );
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
fn approved_actions_require_readable_ignore_rules_at_execution() -> io::Result<()> {
    let source = b"impl Engine { fn reset() {} }\n";
    let (dir, project) = rust_project(source)?;
    let mut plans = Vec::new();
    for step in [
        json!({"verb":"create-node","target":{"node_path":"a.rs#impl Engine"},"arguments":["rust.fn","fresh"]}),
        json!({"verb":"set-property","target":{"node_path":"a.rs#impl Engine/fn reset"},"arguments":["visibility","pub"]}),
        json!({"verb":"set-contents","target":{"node_path":"a.rs#impl Engine/fn reset/body"},"arguments":[" 1 "]}),
        json!({"verb":"delete-node","target":{"node_path":"a.rs#impl Engine/fn reset"},"arguments":[]}),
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
        {"verb":"delete-node","target":{"node_path":target},"arguments":[]},
        {"verb":"create-node","target":{"step":1},"arguments":["rust.fn","fresh"]}
    ]}))?;
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    let review = plan.descriptions();
    assert_eq!(
        review[0],
        format!("delete-node {target:?} and all its descendants")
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
    let delete = |target, arguments: Value| json!({"verb":"delete-node","target":{"node_path":target},"arguments":arguments});
    let review = |steps| -> io::Result<Vec<String>> {
        let plan = serde_json::from_value::<Plan>(json!({"steps":steps}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
        Ok(plan
            .review(&project, &mut revisions, &|| true)?
            .descriptions())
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
        {"verb":"set-property","target":{"node_path":"a.rs#impl Gauge/fn read/params/self"},"arguments":["receiver-form","&mut self"]},
        {"verb":"set-property","target":{"node_path":"a.rs#impl Gauge/fn read/params/out"},"arguments":["binding-mutable","true"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let plan = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(plan.descriptions().len(), 2);
    let path = dir.path().join("a.rs");
    assert_eq!(fs::read(&path)?, source);
    plan.execute(&project, revisions, &|| true, &|_, _| {})?;
    assert_eq!(
        fs::read(path)?,
        b"impl Gauge { fn read(&mut self, mut out: &mut Vec<u8>) {} }\n"
    );
    Ok(())
}
