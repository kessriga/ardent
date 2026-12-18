use super::{Project, format_project};
use ardent_core::actions::{ActionPreview, DraftProperty, PropertyBinding};
use std::{fs, io};

fn sample(field: &DraftProperty) -> &'static str {
    match field.declaration.as_str() {
        "rust.generic.declaration" => "U: Send",
        "rust.where-predicate.declaration" => "T: Copy",
        "system.root.name" if field.owner == "first-field" => "first",
        "system.root.name" => "Fresh",
        "rust.trait-impl.trait" => "Display",
        "rust.receiver.receiver-form" => "&mut self",
        "rust.attribute.meta" => "allow(unused)",
        "system.node.content" => "title: Notes",
        "rust.extern.abi" => "C",
        "markdown.code.code" => "first\r\nsecond",
        key if key.ends_with(".declared-type") => "u32",
        key if key.ends_with(".initializer") => "0",
        key if key.starts_with("markdown.") => "Sample",
        _ => "",
    }
}

fn check_offers(project: &Project, path: &str, errors: &mut Vec<String>) -> io::Result<usize> {
    let mut selected = project.select(path, None, None)?;
    let offers = selected.collect_offers(path, &|| true)?.create;
    let count = offers.len();
    for offer in offers {
        let values = offer
            .properties
            .iter()
            .map(|p| sample(p).to_owned())
            .collect::<Vec<_>>();
        let request = selected.positional_create(path, &offer.child_type, &values, &|| true)?;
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
        let request = selected.positional_create(parent, ty, &values, &|| true)?;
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
      score: {type: integer, required: true, allowed-values: [1, 2]}
tag-extensions:
  rust.mod: {tags: [{tag: review, required: true}]}
  rust.fn: {tags: [{tag: review, required: true}]}
"##,
    )?;
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let tagfile = metadata.join("views/a.rs/@tags.yaml");
    fs::create_dir_all(metadata.join("views/a.rs"))?;
    let original = format!(
        "schema: 1\nentries:\n- id: 8m2tw4g6kp\n  created: 2026-11-30T00:00:00Z\n  anchor: {{path: a.rs, fingerprint: '{}', status: confirmed}}\n  fields: {{system.root.description: keep}}\n",
        outline.nodes[0].fingerprint
    );
    fs::write(&tagfile, &original)?;
    let steps = json!({"steps":[
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.mod","fresh","2"]},
        {"reason":"User request","verb":"create-node","target":{"step":1},"arguments":["rust.fn","run","1"]}
    ]});
    let review = |steps: &serde_json::Value| -> io::Result<_> {
        let mut observed = BTreeMap::from([("a.rs".into(), revision.clone())]);
        let plan = serde_json::from_value::<Plan>(steps.clone())?.review(
            &project,
            &mut observed,
            &|| true,
        )?;
        Ok((plan, observed))
    };

    let (plan, observed) = review(&steps)?;
    assert_eq!(fs::read_to_string(&tagfile)?, original);
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    let error = plan
        .execute(&project, observed, &|| true, &|_, _| {
            let mut contents = fs::read_to_string(&tagfile).expect("first step wrote tag view");
            contents.push_str("# concurrent editor note\n");
            fs::write(&tagfile, contents).expect("external edit");
        })
        .expect_err("second step must reject an external edit");
    assert!(
        error
            .to_string()
            .contains("Step 2 rejected after 1 completed"),
        "{error}"
    );
    assert!(fs::read_to_string(&tagfile)?.ends_with("# concurrent editor note\n"));
    assert!(!fs::read_to_string(dir.path().join("a.rs"))?.contains("fn run"));

    fs::write(dir.path().join("a.rs"), source)?;
    fs::write(&tagfile, &original)?;
    let (plan, observed) = review(&steps)?;
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    let tags = ViewFile::from_yaml(&fs::read_to_string(&tagfile)?).map_err(io::Error::other)?;
    let entries: BTreeMap<_, _> = tags
        .entries
        .iter()
        .map(|entry| (entry.anchor.link.path.as_str(), entry))
        .collect();
    assert_ne!(
        entries["a.rs"].anchor.link.fingerprint,
        outline.nodes[0].fingerprint
    );
    assert_eq!(
        entries["a.rs#mod fresh"].fields["review.score"],
        FieldValue::Integer(2)
    );
    assert_eq!(
        entries["a.rs#mod fresh/fn run"].fields["review.score"],
        FieldValue::Integer(1)
    );
    // A source-only step also runs sync, which moves an existing tag entry to the renamed module.
    fs::write(dir.path().join("a.rs"), source)?;
    let module = outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "rust.mod")
        .expect("module");
    let original = original
        .replace("path: a.rs,", &format!("path: '{}',", module.path))
        .replace(&outline.nodes[0].fingerprint, &module.fingerprint);
    fs::write(&tagfile, original)?;
    let rename = json!({"steps":[
        {"reason":"User request","verb":"set-property","target":{"node_path":module.path},"arguments":["name","renamed"]},
        {"reason":"User request","verb":"create-node","target":{"step":1},"arguments":["rust.fn","run","1"]}
    ]});
    let (plan, observed) = review(&rename)?;
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    let tags = ViewFile::from_yaml(&fs::read_to_string(&tagfile)?).map_err(io::Error::other)?;
    assert!(
        tags.entries
            .iter()
            .any(|e| e.id.as_deref() == Some("8m2tw4g6kp")
                && e.anchor.link.path == "a.rs#mod renamed")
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
      reason: {type: string, required: true, allowed-values: ['']}
  estimate:
    color: '#456789'
    properties:
      score: {type: integer, required: true, allowed-values: []}
tag-extensions:
  rust.fn: {tags: [{tag: review, required: true}]}
  rust.mod: {tags: [{tag: estimate, required: true}]}
"##,
    )?;
    let (available, choices) = project.agent_action_choices("a.rs", &|| true)?;
    let revision = available.revision.clone();
    assert!(available.create.iter().any(|s| s.child_type == "rust.mod"));
    assert!(available.create.iter().all(|s| s.child_type != "rust.fn"));
    {
        let mut selected = project.select("a.rs", None, None)?;
        let values = ["fresh".into(), "37".into()];
        let request = selected.positional_create("a.rs", "rust.mod", &values, &|| true)?;
        assert!(matches!(
            selected.public_preview("a.rs", &request, &|| true)?,
            ActionPreview::Complete { .. }
        ));
    }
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
            .is_some_and(|s| s.contains("review.reason"))
    );
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.fn","fresh"]}
    ]}))?;
    let error = plan
        .review(
            &project,
            &mut BTreeMap::from([("a.rs".into(), revision)]),
            &|| true,
        )
        .expect_err("unavailable");
    assert!(error.to_string().contains("review.reason"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn a_named_field_uses_the_selected_parents_default_without_storing_an_override() -> io::Result<()> {
    let source = b"struct S {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  layout:
    color: '#123456'
    children: [count]
    child-defaults: {count: {review.score: 2}}
  review:
    color: '#123457'
    properties: {score: {type: integer, required: true}}
tag-extensions:
  rust.field: {tags: [{tag: review, required: true}]}
"##,
    )?;
    let parent = "a.rs#struct S";
    let (outline, _) = project.agent_outline("a.rs", source, &|| true)?;
    let owner = outline
        .nodes
        .iter()
        .find(|n| n.path == parent)
        .expect("struct");
    let view_dir = metadata.join("views/a.rs");
    fs::create_dir_all(&view_dir)?;
    let sidecar = view_dir.join("@tags.yaml");
    fs::write(
        &sidecar,
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{parent}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [layout]}}\n",
            owner.fingerprint,
        ),
    )?;
    let ty = "rust.field";
    let mut selected = project.select(parent, None, None)?;
    let other =
        selected.positional_create(parent, ty, &["other".into(), "u32".into()], &|| true)?;
    assert!(
        matches!(selected.public_preview(parent, &other, &||true)?, ActionPreview::Outstanding { properties, .. } if properties.len() == 1 && properties[0].declaration == "review.score")
    );
    drop(selected);
    project.execute(parent, None, ty, &["count".into(), "u32".into()])?;
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains("count: u32"));
    let view = ardent_core::view::ViewFile::from_yaml(&fs::read_to_string(sidecar)?)
        .map_err(io::Error::other)?;
    assert_eq!(view.entries.len(), 1);
    assert_eq!(view.entries[0].anchor.link.path, parent);
    assert!(!view.entries[0].fields.contains_key("review.score"));
    Ok(())
}

#[test]
fn source_only_creation_refuses_to_adopt_assignments_on_the_new_subtree() -> io::Result<()> {
    let source = b"fn run<T>() {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#123456'
    properties: {score: {type: integer, required: true}}
"##,
    )?;
    let (candidate, _) = project.agent_outline(
        "a.rs",
        b"fn run<T, #[cfg(unix)] const N: usize>() {}\n",
        &|| true,
    )?;
    let parent = "a.rs#fn run/generic-params";
    let values = ["#[cfg(unix)] const N: usize".into()];
    let preview = || -> io::Result<ActionPreview> {
        let mut selected = project.select(parent, None, None)?;
        let request = selected.positional_create(parent, "rust.generic", &values, &|| true)?;
        selected.public_preview(parent, &request, &|| true)
    };
    let root = candidate
        .nodes
        .iter()
        .find(|n| n.path.ends_with("/N"))
        .expect("generic N");
    let attribute = candidate
        .nodes
        .iter()
        .find(|n| n.type_tag == "rust.attribute")
        .expect("generated attribute");
    for (file, path, fingerprint) in [
        ("a.rs", root.path.as_str(), root.fingerprint.as_str()),
        (
            "a.rs",
            attribute.path.as_str(),
            attribute.fingerprint.as_str(),
        ),
        ("old.rs", "old.rs#gone", attribute.fingerprint.as_str()),
    ] {
        let directory = metadata.join("views").join(file);
        fs::create_dir_all(&directory)?;
        let sidecar = directory.join("@tags.yaml");
        let original = format!(
            "schema: 1\nentries:\n- anchor: {{path: '{path}', fingerprint: '{fingerprint}', status: orphan}}\n  fields: {{tags: [review]}}\n"
        );
        fs::write(&sidecar, &original)?;
        let error = preview().expect_err("existing assignment would acquire a new owner");
        assert!(error.to_string().contains("tag"), "{error}");
        assert!(
            project
                .execute(parent, None, "rust.generic", &values)
                .is_err()
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
        assert_eq!(fs::read_to_string(&sidecar)?, original);
        assert!(!metadata.join(".pending-create.yaml").exists());
        fs::remove_file(sidecar)?;
    }
    assert!(matches!(preview()?, ActionPreview::Complete { .. }));
    Ok(())
}

#[test]
fn a_generated_attribute_requires_its_own_typed_value_after_the_first_preview() -> io::Result<()> {
    use ardent_core::view::{FieldValue, ViewFile};
    let source = b"fn run<T>() {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let metadata = dir.path().join(".ardent");
    fs::write(
        metadata.join("config.yaml"),
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#123456'
    properties: {score: {type: integer, required: true, allowed-values: [1, 2]}}
tag-extensions:
  rust.attribute: {tags: [{tag: review, required: true}]}
"##,
    )?;
    let parent = "a.rs#fn run/generic-params";
    let ty = "rust.generic";
    let declaration = "#[cfg(unix)] const N: usize";
    let mut selected = project.select(parent, None, None)?;
    let mut request = selected.positional_create(parent, ty, &[declaration.into()], &|| true)?;
    let initial_scope = request.scope.clone();
    let ActionPreview::Outstanding { scope, properties } =
        selected.public_preview(parent, &request, &|| true)?
    else {
        return Err(io::Error::other("expected an attribute requirement"));
    };
    assert_eq!(properties.len(), 1);
    assert_eq!(properties[0].declaration, "review.score");
    assert_ne!(properties[0].owner, ".");
    assert_ne!(Some(&scope), initial_scope.as_ref());
    request.initialization.push(PropertyBinding {
        owner: properties[0].owner.clone(),
        declaration: "review.score".into(),
        value: "2".into(),
    });
    assert!(selected.public_preview(parent, &request, &|| true).is_err());
    request.scope = Some(scope);
    assert!(matches!(
        selected.public_preview(parent, &request, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    request.initialization[0].value = "#[cfg(test)] const N: usize".into();
    assert!(selected.public_preview(parent, &request, &|| true).is_err());
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    let sidecar = metadata.join("views/a.rs/@tags.yaml");
    assert!(!sidecar.exists());
    drop(selected);
    project.execute(parent, None, ty, &[declaration.into(), "2".into()])?;
    let view = ViewFile::from_yaml(&fs::read_to_string(sidecar)?).map_err(io::Error::other)?;
    assert_eq!(view.entries.len(), 1);
    assert_eq!(
        view.entries[0].anchor.link.path,
        "a.rs#fn run/generic-params/N/attribute.1"
    );
    assert_eq!(
        view.entries[0].fields["review.score"],
        FieldValue::Integer(2)
    );
    Ok(())
}

#[test]
fn required_reference_targets_are_read_when_the_matching_creation_is_requested() -> io::Result<()> {
    use ardent_core::view::FieldValue;

    let source = b"struct State {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review:\n    color: '#123456'\n    properties:\n      source: {type: reference, required: true, target-tag: rust.struct}\ntag-extensions:\n  rust.field: {tags: [review]}\n",
    )?;
    let other = dir.path().join("other.rs");
    fs::write(&other, "struct Before;\n")?;
    let parent = "a.rs#struct State";
    let mut selection = project.select(parent, None, None)?;
    assert!(!selection.available_properties()?.is_empty());
    fs::write(other, "struct After;\n")?;
    let request = selection.positional_create(parent, "rust.field", &[], &|| true)?;
    let ActionPreview::Outstanding { properties, .. } =
        selection.public_preview(parent, &request, &|| true)?
    else {
        return Err(io::Error::other("expected missing field inputs"));
    };
    let allowed = properties
        .iter()
        .find(|property| property.declaration == "review.source")
        .and_then(|property| property.allowed_values.as_ref())
        .ok_or_else(|| io::Error::other("missing reference choices"))?;
    assert!(allowed.contains(&FieldValue::Text("@[other.rs#struct After]".into())));
    assert!(!allowed.contains(&FieldValue::Text("@[other.rs#struct Before]".into())));
    Ok(())
}

#[test]
fn rust_field_creation_offers_one_suggestion_and_checks_the_derived_result() -> io::Result<()> {
    check_score_preview("formula: '10 / node.properties.priority'")
}

#[test]
fn rust_field_creation_reports_failed_calculations_before_suggesting_defaults() -> io::Result<()> {
    check_score_preview(
        "default: 5, formula: 'this.value == null ? 10 / node.properties.priority : this.value'",
    )
}

fn check_score_preview(score: &str) -> io::Result<()> {
    let source = b"struct S {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    let config = dir.path().join(".ardent/config.yaml");
    fs::write(
        &config,
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, default: 5}
      score: {type: integer, SCORE}
      fallback: {type: integer, formula: 'this.value == null ? 7 : this.value'}
    requires: [review.priority, review.score, review.fallback]
  extra: {base: review, requires: [review.priority]}
tag-extensions:
  rust.field:
    tags: [extra, review]
    invariants:
      - {name: score-limit, formula: 'node.properties["review.score"] <= 2', message: Score too high}
"#
        .replace("SCORE", score),
    )?;
    let parent = "a.rs#struct S";
    let mut selected = project.select(parent, None, None)?;
    let mut request = selected.positional_create(
        parent,
        "rust.field",
        &["count".into(), "u32".into()],
        &|| true,
    )?;
    let ActionPreview::Outstanding { properties, scope } =
        selected.public_preview(parent, &request, &|| true)?
    else {
        return Err(io::Error::other("expected an explicit priority"));
    };
    assert_eq!(properties.len(), 1);
    let field = &properties[0];
    assert_eq!(field.declaration, "review.priority");
    assert_eq!(field.suggestion.as_deref(), Some("5"));
    request.scope = Some(scope);
    request.initialization.push(PropertyBinding {
        owner: field.owner.clone(),
        declaration: field.declaration.clone(),
        value: "0".into(),
    });
    let failure = selected
        .public_preview(parent, &request, &|| true)
        .expect_err("division by zero");
    assert!(failure.to_string().contains("review.score"), "{failure}");
    request.initialization.last_mut().expect("priority").value = "2".into();
    let failure = selected
        .public_preview(parent, &request, &|| true)
        .expect_err("score above limit");
    assert!(failure.to_string().contains("Score too high"), "{failure}");
    request.initialization.last_mut().expect("priority").value = "5".into();
    assert!(matches!(
        selected.public_preview(parent, &request, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    assert!(!dir.path().join(".ardent/views/a.rs/@tags.yaml").exists());
    Ok(())
}
