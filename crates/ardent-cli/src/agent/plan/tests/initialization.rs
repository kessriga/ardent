use super::{Project, format_project};
use ardent_core::actions::{ActionPreview, DraftProperty};
use std::{fs, io};

fn sample(field: &DraftProperty) -> &'static str {
    match field.declaration.as_str() {
        "rust.generic.declaration" => "U: Send",
        "rust.where-predicate.declaration" => "T: Copy",
        "root.name" if field.owner == "first-field" => "first",
        "root.name" => "Fresh",
        "rust.trait-impl.trait" => "Display",
        "rust.receiver.receiver-form" => "&mut self",
        "rust.attribute.meta" => "allow(unused)",
        "rust.doc-comment.text" => "Documentation.",
        "rust.extern.abi" => "C",
        "markdown.front_matter.text" => "title: Notes",
        "markdown.code.code" => "first\r\nsecond",
        key if key.ends_with(".declared-type") => "u32",
        key if key.ends_with(".initializer") => "0",
        key if key.starts_with("markdown.") => "Sample",
        _ => "",
    }
}

fn check_offers(project: &Project, path: &str, errors: &mut Vec<String>) -> io::Result<usize> {
    let mut selected = project.select(path, None, None)?;
    let offers = selected.collect_offers(path)?.create;
    let count = offers.len();
    for offer in offers {
        let values = offer
            .properties
            .iter()
            .map(|p| sample(p).to_owned())
            .collect::<Vec<_>>();
        let request = selected.positional_create(path, &offer.child_type, &values)?;
        match selected.public_preview(path, &request, &|| true) {
            Ok(ActionPreview::Complete { .. }) => {}
            Ok(ActionPreview::Outstanding { properties, .. }) => errors.push(format!(
                "{path} -> {} still needs {properties:?}",
                offer.child_type
            )),
            Err(error) => errors.push(format!("{path} -> {}: {error}", offer.child_type)),
        }
    }
    Ok(count)
}

#[test]
fn every_packaged_rust_creation_round_trips_its_initialization_through_the_host() -> io::Result<()>
{
    let cases = [
        ("file", "fn old() {}", "a.rs"),
        ("mod", "mod m { fn old() {} }", "a.rs#mod m"),
        (
            "body",
            "fn f() { #![allow(unused)] /// keep\n fn old() {} 42 }",
            "a.rs#fn f/body",
        ),
        ("inherent-impl", "impl S { fn old(){} }", "a.rs#impl S"),
        ("trait-impl", "impl Trait for S {}", "a.rs#impl Trait for S"),
        ("trait", "trait T { type Existing; }", "a.rs#trait T"),
        (
            "extern",
            "unsafe extern \"C\" { fn old(); }",
            "a.rs#extern \"C\"",
        ),
        (
            "struct",
            "struct S { #[a] existing: usize }",
            "a.rs#struct S",
        ),
        ("struct", "struct S(#[a] pub usize);", "a.rs#struct S"),
        (
            "field",
            "struct S(#[a] pub usize);",
            "a.rs#struct S/field.1",
        ),
        (
            "field",
            "struct S { #[a] existing: usize }",
            "a.rs#struct S/existing",
        ),
        ("enum", "enum E { A }", "a.rs#enum E"),
        ("union", "union U { f: usize }", "a.rs#union U"),
        ("variant", "enum E { V { f: usize } }", "a.rs#enum E/V"),
        ("variant", "enum E { V(usize) }", "a.rs#enum E/V"),
        (
            "params",
            "impl S { fn f(a: usize) {} }",
            "a.rs#impl S/fn f/params",
        ),
        ("where", "fn f<T>() {}", "a.rs#fn f/where"),
        ("where", "fn f<T>() where T: Clone {}", "a.rs#fn f/where"),
        ("generic-params", "fn f() {}", "a.rs#fn f/generic-params"),
        ("generic-params", "fn f<T>() {}", "a.rs#fn f/generic-params"),
        ("fn", "#[x] fn f() {}", "a.rs#fn f"),
        ("parameter", "fn f(t: usize) {}", "a.rs#fn f/params/t"),
        ("generic", "fn f<T>() {}", "a.rs#fn f/generic-params/T"),
        ("const", "const C: u8 = 0;", "a.rs#const C"),
        ("static", "static C: u8 = 0;", "a.rs#static C"),
        ("type", "type C = u8;", "a.rs#type C"),
        (
            "macro",
            "macro_rules! m { () => {} }",
            "a.rs#macro_rules! m",
        ),
    ];

    let (dir, project) = format_project("rust", "a.rs", b"")?;
    let mut errors = Vec::new();
    for (_, source, parent) in cases {
        fs::write(dir.path().join("a.rs"), source)?;
        assert!(
            check_offers(&project, parent, &mut errors)? > 0,
            "missing offers on {parent}"
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, source.as_bytes());
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[test]
fn every_packaged_markdown_creation_round_trips_its_initialization_through_the_host()
-> io::Result<()> {
    let cases = [
        ("markdown.file", "Intro\n\n# Section\n"),
        ("markdown.file", ""),
        (
            "markdown.heading",
            "## Parent\n\nBody\n\n### Child\n\nText\n\n## Next\n",
        ),
        ("markdown.quote", "> Original\n"),
        ("markdown.item", "- First\n- Second\n"),
        ("markdown.checkbox", "- [x] First\n- Second\n"),
        ("markdown.list", "> 1) First\r\n> 2) Second\r\n"),
    ];
    let (dir, project) = format_project("markdown", "a.md", b"")?;
    let mut errors = Vec::new();
    for (ty, source) in cases {
        fs::write(dir.path().join("a.md"), source)?;
        let (outline, _) = project.agent_outline("a.md", source.as_bytes(), &|| true)?;
        let node = outline
            .nodes
            .iter()
            .find(|n| n.type_tag == ty)
            .expect("fixture node");
        assert!(
            check_offers(&project, &node.path, &mut errors)? > 0,
            "missing offers on {}",
            node.path
        );
        assert_eq!(fs::read(dir.path().join("a.md"))?, source.as_bytes());
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    Ok(())
}

#[test]
fn complex_rust_initializers_survive_verified_preview() -> io::Result<()> {
    let source = b"struct Record { old: u8 }\nfn run<T>() {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "a.rs#struct Record",
            "rust.field",
            &["r#type", "Option<Result<&'static str, (u8, u16)>>"],
        ),
        (
            "a.rs#fn run/generic-params",
            "rust.generic",
            &["#[cfg(unix)] const N: usize"],
        ),
        (
            "a.rs#fn run/where",
            "rust.where-predicate",
            &["for<'a> &'a T: IntoIterator<Item = &'a str>"],
        ),
        ("a.rs", "rust.trait-impl", &["std::fmt::Display", "Record"]),
    ];
    for (parent, ty, values) in cases {
        let mut selected = project.select(parent, None, None)?;
        let values = values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        let request = selected.positional_create(parent, ty, &values)?;
        let preview = selected
            .public_preview(parent, &request, &|| true)
            .map_err(|e| io::Error::other(format!("{ty}: {e}")))?;
        assert!(matches!(preview, ActionPreview::Complete { .. }), "{ty}");
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn dependent_creation_previews_stage_stored_properties_until_approval() -> io::Result<()> {
    use super::super::Plan;
    use ardent_core::view::{FieldValue, ViewFile};
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"mod nested {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      score: {value-type: integer, required: true, allowed-values: [1, 2]}
tag-extensions:
  rust.mod: {tag-applications: [{tag: review, required: true}]}
  rust.fn: {tag-applications: [{tag: review, required: true}]}
"##,
    )?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut observed = BTreeMap::from([("a.rs".into(), revision)]);
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.mod","fresh","2"]},
        {"verb":"create-node","target":{"step":1},"arguments":["rust.fn","run","1"]}
    ]}))?
    .review(&project, &mut observed, &|| true)?;
    let tagfile = metadata.join("views/a.rs/@tags.yaml");
    assert!(!tagfile.exists());
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    let tags = ViewFile::from_yaml(&fs::read_to_string(tagfile)?).map_err(io::Error::other)?;
    let entries: BTreeMap<_, _> = tags
        .entries
        .iter()
        .map(|entry| {
            (
                entry.anchor.link.path.as_str(),
                entry.fields.get("review.score"),
            )
        })
        .collect();
    assert_eq!(
        entries.get("a.rs#mod fresh"),
        Some(&Some(&FieldValue::Integer(2)))
    );
    assert_eq!(
        entries.get("a.rs#mod fresh/fn run"),
        Some(&Some(&FieldValue::Integer(1)))
    );
    Ok(())
}

#[test]
fn rejected_creation_explains_the_property_and_keeps_valid_sibling_offers() -> io::Result<()> {
    use super::super::Plan;
    use serde_json::json;
    use std::collections::BTreeMap;
    let source = b"mod nested {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      score: {value-type: integer, required: true, allowed-values: []}
tag-extensions:
  rust.fn: {tag-applications: [{tag: review, required: true}]}
"##,
    )?;
    let (available, choices) = project.agent_action_choices("a.rs", &|| true)?;
    let revision = available.revision.clone();
    assert!(available.create.iter().any(|s| s.child_type == "rust.mod"));
    assert!(available.create.iter().all(|s| s.child_type != "rust.fn"));
    let groups = crate::agent::action_signatures("a.rs", available, choices);
    let rejected = groups
        .iter()
        .find(|g| g["verb"] == "create-node")
        .and_then(|g| g["offers"].as_array())
        .and_then(|offers| {
            offers
                .iter()
                .find(|offer| offer["declaration"] == "rust.fn")
        })
        .expect("rejected offer");
    assert_eq!(rejected["enabled"], false);
    assert!(
        rejected["reason"]
            .as_str()
            .is_some_and(|s| s.contains("review.score"))
    );
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.fn","fresh"]}
    ]}))?;
    let error = plan
        .review(
            &project,
            &mut BTreeMap::from([("a.rs".into(), revision)]),
            &|| true,
        )
        .expect_err("unavailable");
    assert!(error.to_string().contains("review.score"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}
