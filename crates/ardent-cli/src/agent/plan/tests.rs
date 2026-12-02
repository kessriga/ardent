use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use ardent_core::structure;
use serde_json::{Value, json};

use super::{Plan, Step, Target};
use crate::sync::Project;

fn create() -> Value {
    json!({"verb":"create","target":{"node_path":"a.rs#impl Engine"},"arguments":["rust.fn","reset"]})
}

fn set(step: usize, child: &str, property: &str) -> Value {
    json!({"verb":"set","target":{"step":step,"child":child},"arguments":[property,"value"]})
}

fn review_result(previous: &[Step], value: Value) -> io::Result<String> {
    let action: Step = serde_json::from_value(value)?;
    let Target::Result { step, child } = &action.target else {
        return Err(io::Error::other("expected a result target"));
    };
    action.validate_result(previous, *step, child)?;
    Ok(action.describe())
}

#[test]
fn targets_the_actual_created_function_and_its_return() -> io::Result<()> {
    let previous = [serde_json::from_value(create())?];
    let actual = "a.rs#impl Engine/fn reset.2";
    for (child, property, description, expected) in [
        ("", "visibility", "the result of step 1", actual.to_owned()),
        (
            "return",
            "declared-type",
            "the return child of the result of step 1",
            format!("{actual}/return"),
        ),
    ] {
        let value = set(1, child, property);
        assert!(review_result(&previous, value.clone())?.ends_with(description));
        let action: Step = serde_json::from_value(value)?;
        assert_eq!(action.target.resolve(&[actual.to_owned()])?, expected);
    }
    Ok(())
}

#[test]
fn rejects_invalid_result_steps_actions_and_properties() -> io::Result<()> {
    let prior = [serde_json::from_value(create())?];
    let mut extra = set(1, "", "visibility");
    extra["arguments"] = json!(["visibility", "pub", "extra"]);
    let mut wrong_verb = set(1, "", "visibility");
    wrong_verb["verb"] = json!("create");
    for action in [
        set(0, "", "visibility"),
        set(2, "return", "declared-type"),
        set(1, "", "declared-type"),
        set(1, "return", "visibility"),
        set(1, "body", "visibility"),
        extra,
        wrong_verb,
    ] {
        assert!(review_result(&prior, action).is_err());
    }
    let mut other_kind = create();
    other_kind["arguments"] = json!(["rust.mod", "reset"]);
    for source in [other_kind, set(1, "", "visibility")] {
        assert!(
            review_result(&[serde_json::from_value(source)?], set(1, "", "visibility")).is_err()
        );
    }
    Ok(())
}

#[test]
fn rejects_mixed_target_forms_and_unknown_fields() {
    let mut extra_step = create();
    extra_step["command"] = json!("unexpected");
    let mut extra_node = create();
    extra_node["target"]["child"] = json!("return");
    let mut extra_result = set(1, "", "visibility");
    extra_result["target"]["node_path"] = json!("a.rs#fn reset");
    for value in [
        json!({"steps":[create()],"extra":true}),
        json!({"steps":[extra_step]}),
        json!({"steps":[extra_node]}),
        json!({"steps":[create(), extra_result]}),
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
    let proposal = |property| {
        serde_json::from_value::<Plan>(json!({"steps":[
            {"verb":"set","target":{"node_path":"a.rs#fn reset"},"arguments":[property, "pub"]}
        ]}))
    };
    let visibility = proposal("visibility")?;
    assert_eq!(
        visibility.review(&project, &mut revisions, &|| true)?.len(),
        1
    );
    let unavailable = proposal("declared-type")?
        .review(&project, &mut revisions, &|| true)
        .expect_err("function has no declared-type action");
    assert!(
        unavailable.to_string().contains("unavailable"),
        "{unavailable}"
    );
    let changed = b"fn reset() { let x = 1; }\n";
    fs::write(&file, changed)?;
    let stale = visibility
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
        .set_at("a.rs#fn reset", Some(saved), "visibility", "pub")
        .expect_err("changed format");
    assert!(
        rejected.to_string().contains("Source changed"),
        "{rejected}"
    );
    assert!(
        visibility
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
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {base: [tag], color: '#0000ff', children: [review], properties: {reviewer: {value-type: string}}}\n",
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
