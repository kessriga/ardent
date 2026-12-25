use super::{Project, format_project, install_deadline};
use ardent_core::actions::{
    ActionId, ActionPreview, DraftProperty, PreviewRequest, PropertyBinding,
};
use std::{fs, io, path::Path};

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
    let offers = selected.listed_actions(path, &|| true)?.create;
    let count = offers.len();
    for offer in offers {
        let values = offer
            .properties
            .iter()
            .flat_map(|p| {
                [
                    format!("--{}", p.input().expect("format input")),
                    sample(p).to_owned(),
                ]
            })
            .collect::<Vec<_>>();
        let request = selected.named_create(path, &offer.child_type, &values)?;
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
fn named_creation_preview_stays_disabled_after_inspection() -> io::Result<()> {
    let source = b"# A\n";
    let (dir, project) = format_project("markdown", "a.md", source)?;
    let parent = "a.md#A";
    let child = "markdown.heading";
    let (outline, _) = project.agent_outline("a.md", source, &|| true)?;
    let heading = outline
        .nodes
        .iter()
        .find(|node| node.path == parent)
        .expect("fixture heading");
    let views = dir.path().join(".ardent/views/a.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{parent}', fingerprint: '{}', status: confirmed}}\n    fields: {{disabled-actions: ['create-node {child}']}}\n",
            heading.fingerprint,
        ),
    )?;

    let mut selected = project.select(parent, None, None)?;
    let listed = selected.listed_actions(parent, &|| true)?;
    assert!(!listed.create.iter().any(|offer| offer.child_type == child));
    let error = selected
        .named_create(parent, child, &[])
        .expect_err("disabled after inspection");
    assert_eq!(
        error.to_string(),
        format!("create-node {child} is not permitted on {parent}")
    );
    Ok(())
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
            &[
                "--name",
                "r#type",
                "--declared-type",
                "Option<Result<&'static str, (u8, u16)>>",
            ],
        ),
        (
            "a.rs#fn run/generic-params",
            "rust.generic",
            &["--declaration", "#[cfg(unix)] const N: usize"],
        ),
        (
            "a.rs#fn run/where",
            "rust.where-predicate",
            &[
                "--declaration",
                "for<'a> &'a T: IntoIterator<Item = &'a str>",
            ],
        ),
        (
            "a.rs",
            "rust.trait-impl",
            &["--trait", "std::fmt::Display", "--declared-type", "Record"],
        ),
    ];
    for (parent, ty, values) in cases {
        let mut selected = project.select(parent, None, None)?;
        let values = values.iter().map(|v| v.to_string()).collect::<Vec<_>>();
        let request = selected.named_create(parent, ty, &values)?;
        let preview = selected
            .public_preview(parent, &request, &|| true)
            .map_err(|e| io::Error::other(format!("{ty}: {e}")))?;
        assert!(matches!(preview, ActionPreview::Complete { .. }), "{ty}");
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    Ok(())
}

#[test]
fn dependent_creation_previews_see_relocated_choices_before_any_writes() -> io::Result<()> {
    use super::super::Plan;
    use ardent_core::view::{FieldValue, ViewFile};
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"# Existing\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let config = dir.path().join(".ardent/config.yaml");
    fs::write(
        &config,
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      target: {type: reference, allowed-values: ['@[notes.md#Existing]']}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let (_, revision) = project.agent_outline("notes.md", source, &|| true)?;
    let mut observed = BTreeMap::from([("notes.md".into(), revision)]);
    let steps = json!({"steps":[
        {"reason":"Duplicate heading","verb":"create-node","target":{"node_path":"notes.md"},
         "arguments":["markdown.heading"], "initialization":[
            {"owner":".","declaration":"system.root.name","value":"Existing"}]},
        {"reason":"Link to original","verb":"create-node","target":{"node_path":"notes.md"},
         "arguments":["markdown.heading"], "initialization":[
            {"owner":".","declaration":"system.root.name","value":"Other"},
            {"owner":".","declaration":"review.target","value":"@[notes.md#Existing.1]"}]}
    ]});
    let review = |steps, observed: &mut BTreeMap<_, _>| {
        serde_json::from_value::<Plan>(steps)?.review(&project, observed, &|| true)
    };
    let mut stale = steps.clone();
    stale["steps"][0]["scope"] = json!("stale");
    assert!(review(stale, &mut observed).is_err());
    let original = fs::read_to_string(&config)?;
    let previous = review(steps.clone(), &mut observed)?;
    fs::write(
        &config,
        original.replace("  review:", "  extra: {}\n  review:"),
    )?;
    previous
        .execute(&project, observed.clone(), &|| true, &|_, _| {})
        .expect_err("a changed catalog must invalidate an automatically scoped step");
    fs::write(&config, original)?;
    let plan = review(steps, &mut observed)?;
    assert_eq!(fs::read(dir.path().join("notes.md"))?, source);
    assert!(fs::read_to_string(&config)?.contains("@[notes.md#Existing]"));
    assert!(
        plan.review_steps()[1]
            .details
            .iter()
            .any(|note| note.contains("@[notes.md#Existing.1]"))
    );
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    let tags = fs::read_to_string(dir.path().join(".ardent/views/notes.md/@tags.yaml"))?;
    let view = ViewFile::from_yaml(&tags).map_err(io::Error::other)?;
    let entry = &view.entries[0];
    assert_eq!(entry.anchor.link.path, "notes.md#Other");
    assert_eq!(
        entry.fields["review.target"],
        FieldValue::Text("@[notes.md#Existing.1]".into())
    );
    assert!(fs::read_to_string(config)?.contains("@[notes.md#Existing.1]"));
    Ok(())
}

#[test]
fn named_creation_preview_and_plan_expire_when_an_identical_child_changes_parent() -> io::Result<()>
{
    use super::super::Plan;
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"# Notes\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let other = root.join("b.md");
    let sections = |first, second| {
        format!("# Existing\n{first}\n## Summary\n\n# Existing\n{second}\n## Summary\n")
    };
    fs::write(&other, sections("Alice", "Bob"))?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {properties: {person: reference, note: string, people: {type: list<reference>}}}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let (_, revision) = project.agent_outline("notes.md", source, &|| true)?;
    let mut observed = BTreeMap::from([("notes.md".into(), revision)]);
    let link = "@[b.md#Existing.2/Summary]";
    let plan = serde_json::from_value::<Plan>(json!({"steps":[{
        "reason":"Link Bob's summary","verb":"create-node","target":{"node_path":"notes.md"},
        "arguments":["markdown.heading"], "initialization":[
            {"owner":".","declaration":"system.root.name","value":"Author"},
            {"owner":".","declaration":"review.person","value":link}]
    }]}))?
    .review(&project, &mut observed, &|| true)?;
    let previews = || -> io::Result<_> {
        let mut selected = project.select("notes.md", None, None)?;
        let mut digests = Vec::new();
        for (flag, value) in [
            ("--person", link.to_owned()),
            ("--note", format!("See {link}")),
            ("--people", json!([link]).to_string()),
        ] {
            let args = ["--name".into(), "Author".into(), flag.into(), value];
            let request = selected.named_create("notes.md", "markdown.heading", &args)?;
            let ActionPreview::Complete { digest, .. } =
                selected.public_preview("notes.md", &request, &|| true)?
            else {
                return Err(io::Error::other("expected a complete preview"));
            };
            digests.push(digest);
        }
        selected.finish_review()?;
        Ok(digests)
    };
    let before = previews()?;
    fs::write(root.join("unrelated.md"), "# Elsewhere\n")?;
    assert_eq!(before, previews()?);
    let mut selected = project.select("notes.md", None, None)?;
    let args = [
        "--name".into(),
        "Author".into(),
        "--person".into(),
        link.into(),
    ];
    let request = selected.named_create("notes.md", "markdown.heading", &args)?;
    let result = selected.commit(&project, |selected| {
        let edit = selected.confirmed_action("notes.md", &request, &before[0], &|| true)?;
        fs::write(&other, sections("Bob", "Alice"))?;
        Ok(edit)
    });
    let error = result.expect_err("the selected parent changed after preparation");
    assert!(error.to_string().contains("b.md"), "{error}");
    crate::sync::creation_store::require_settled(root)?;
    for (old, new) in before.into_iter().zip(previews()?) {
        assert_ne!(old, new);
    }
    plan.execute(&project, observed, &|| true, &|_, _| {})
        .expect_err("the link now selects Alice");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    assert!(!root.join(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn named_creation_preview_rechecks_source_only_inputs_before_publication() -> io::Result<()> {
    let source = b"# Existing\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let config = root.join(".ardent/config.yaml");
    let original = "schema: 1\nformats: {markdown: {}}\ntag-definitions: {approved: {}}\n";
    fs::write(&config, original)?;
    let views = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    let added = "schema: 1\nentries:\n- anchor: {path: 'notes.md#Author', fingerprint: '71c2da85dbcc1b10', status: confirmed}\n  fields: {tags: [approved]}\n";
    for (path, text) in [
        (&config, "schema: 1\nformats: {markdown: {}}\n"),
        (&tags, added),
        (&tags, "schema: 1\nentries: []\n# changed\n"),
    ] {
        let mut selected = project.select("notes.md", None, None)?;
        let args = ["--name".into(), "Author".into()];
        let request = selected.named_create("notes.md", "markdown.heading", &args)?;
        let ActionPreview::Complete { digest, notes, .. } =
            selected.public_preview("notes.md", &request, &|| true)?
        else {
            return Err(io::Error::other("expected a complete preview"));
        };
        assert!(notes.is_empty());
        let error = selected
            .commit(&project, |selected| {
                let edit = selected.confirmed_action("notes.md", &request, &digest, &|| true)?;
                fs::write(path, text)?;
                Ok(edit)
            })
            .expect_err("the destination changed after preparation");
        assert!(
            error.to_string().contains(if path == &config {
                "config.yaml"
            } else {
                "@tags.yaml"
            }),
            "{error}"
        );
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        assert_eq!(fs::read_to_string(path)?, text);
        crate::sync::creation_store::require_settled(root)?;
        fs::write(&config, original)?;
        if path == &tags {
            fs::write(&tags, "schema: 1\nentries: []\n")?;
        }
    }
    Ok(())
}

#[test]
fn named_creation_preview_checks_live_owners_when_the_cache_is_stale() -> io::Result<()> {
    let source = b"# Notes\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let other = root.join("other.md");
    fs::write(&other, "# Existing\n")?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions: {approved: {}}\n",
    )?;
    let views = root.join(".ardent/views/other.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        "schema: 1\nentries:\n- anchor: {path: 'other.md#Existing', fingerprint: '71c2da85dbcc1b10', status: confirmed}\n  fields: {tags: [approved]}\n",
    )?;
    crate::sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
    let args = ["--name".into(), "Author".into()];
    let preview = || -> io::Result<_> {
        let mut selected = project.select("notes.md", None, Some(&|| true))?;
        let request = selected.named_create("notes.md", "markdown.heading", &args)?;
        let result = selected.public_preview("notes.md", &request, &|| true)?;
        selected.finish_review()?;
        Ok(result)
    };
    let approved = preview()?;
    let config = root.join(".ardent/config.yaml");
    let original = fs::read_to_string(&config)?;
    fs::write(&config, format!("{original}\nexclude: ['other.md']\n"))?;
    let error = preview().expect_err("an excluded source cannot own the cached assignment");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    let error = project
        .execute("notes.md", None, "markdown.heading", &args)
        .expect_err("a direct creation must reject the same assignment");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    crate::sync::creation_store::require_settled(root)?;
    fs::write(&config, original)?;
    fs::write(&other, "# Existing\n# Unrelated\n")?;
    assert_eq!(preview()?, approved);
    let ActionPreview::Complete { digest, .. } = approved else {
        return Err(io::Error::other("expected a complete preview"));
    };
    let mut selected = project.select("notes.md", None, None)?;
    let request = selected.named_create("notes.md", "markdown.heading", &args)?;
    let error = selected
        .commit(&project, |selected| {
            let edit = selected.confirmed_action("notes.md", &request, &digest, &|| true)?;
            fs::write(&other, "# Renamed\n")?;
            Ok(edit)
        })
        .expect_err("the tag owner disappeared after preparation");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    let error = preview().expect_err("the original owner is missing");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    fs::write(&other, "# Existing\n# Unrelated\n")?;
    project.execute("notes.md", None, "markdown.heading", &args)?;
    assert!(fs::read_to_string(root.join("notes.md"))?.contains("# Author"));
    assert!(!root.join(".ardent/views/notes.md/@tags.yaml").exists());
    Ok(())
}

#[test]
fn named_creation_preview_rechecks_only_references_read_by_preconditions() -> io::Result<()> {
    let source = b"# Parent\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    for file in ["a.md", "unused.md"] {
        fs::write(root.join(file), "# Target\n")?;
    }
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[a.md#Target]"'}
      unused: {type: reference, formula: '"@[unused.md#Target]"'}
      ready: {type: boolean, formula: 'has(entity.properties.link)'}
    invariants:
      - {name: separate, formula: 'has(entity.properties.unused)', message: Missing secondary link}
    preconditions:
      create-node:
        - name: active
          formula: 'entity.properties.ready || has(entity.properties.unused)'
          message: Need a live target
tag-extensions:
  markdown.heading:
    tags: [review]
"#,
    )?;
    let parent = "notes.md#Parent";
    let args = ["--name".into(), "Created".into()];
    let attempt = |changed: &str| -> io::Result<()> {
        let mut selected = project.select(parent, None, None)?;
        let request = selected.named_create(parent, "markdown.heading", &args)?;
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview(parent, &request, &|| true)?
        else {
            return Err(io::Error::other("expected a complete preview"));
        };
        selected
            .commit(&project, |selected| {
                let edit = selected.confirmed_action(parent, &request, &digest, &|| true)?;
                let reads = edit
                    .references()
                    .expect("prepared creation")
                    .observations()
                    .map(|(file, _)| file)
                    .collect::<Vec<_>>();
                assert_eq!(reads, ["a.md"]);
                fs::write(root.join(changed), "# Gone\n")?;
                Ok(edit)
            })
            .map(drop)
    };
    let error = attempt("a.md").expect_err("the rule's indirect reference changed");
    assert!(error.to_string().contains("a.md"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    crate::sync::creation_store::require_settled(root)?;
    fs::write(root.join("a.md"), "# Target\n")?;
    attempt("unused.md")?;
    assert!(fs::read_to_string(root.join("notes.md"))?.contains("## Created"));
    Ok(())
}

#[test]
fn named_creation_preview_rechecks_the_original_parents_tag_owner_without_rules() -> io::Result<()>
{
    let source = b"# Parent\n\noriginal body\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let other = root.join("other.md");
    let owner = "# Existing\n\noriginal body\n";
    fs::write(&other, owner)?;
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {}}\n",
    )?;
    let views = root.join(".ardent/views/other.md");
    fs::create_dir_all(&views)?;
    let assignment = views.join("@tags.yaml");
    fs::write(
        &assignment,
        r#"schema: 1
entries:
  - anchor: {path: 'other.md#Existing', fingerprint: '83008d7b096438aa', status: confirmed}
    fields: {tags: [review]}
"#,
    )?;
    crate::sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
    let original = fs::read(&assignment)?;
    let parent = "notes.md#Parent";
    let attempt = |changed: &str| -> io::Result<()> {
        let mut selected = project.select(parent, None, None)?;
        let args = ["--name".into(), "Created".into()];
        let request = selected.named_create(parent, "markdown.heading", &args)?;
        selected
            .commit(&project, |selected| {
                let edit = selected
                    .preview_action(parent, &request, &|| true)?
                    .require_complete()?;
                fs::write(&other, changed)?;
                Ok(edit)
            })
            .map(drop)
    };
    let error = attempt("# Renamed\n\nother\n").expect_err("the parent's matching owner vanished");
    assert!(error.to_string().contains("tag assignment"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    assert_eq!(fs::read(&assignment)?, original);
    crate::sync::creation_store::require_settled(root)?;
    fs::write(&other, owner)?;
    attempt(&format!("{owner}\n# Unrelated\n"))?;
    assert!(fs::read_to_string(root.join("notes.md"))?.contains("## Created"));
    Ok(())
}

#[test]
fn named_creation_preview_reloads_stored_inputs_for_properties_and_raw_views() -> io::Result<()> {
    for condition in [
        r#"descendants.all(d, !has(d.properties.deadline) || d.properties.deadline.date < "2027-01-01")"#,
        r#"descendants.all(d, !("markdown-task" in d.views) || d.views["markdown-task"].all(e, e.deadline < "2027-01-01"))"#,
    ] {
        let source = b"- [ ] Send the report\n";
        let (dir, project) = format_project("markdown", "a.md", source)?;
        let root = dir.path();
        let metadata = root.join(".ardent");
        install_deadline(&metadata, "a.md#list.1/item.1")?;
        fs::write(
            metadata.join("config.yaml"),
            format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
views: {{markdown-task: {{}}}}
tag-definitions:
  review:
    properties: {{note: string}}
tag-extensions:
  markdown.heading:
    tags: [review]
  markdown.file:
    preconditions:
      create-node:
        - name: active
          formula: '{condition}'
          message: Deadline changed
"#
            ),
        )?;
        let view = metadata.join("views/a.md/markdown-task.yaml");
        let before = fs::read_to_string(&view)?;
        let attempt = |after: &str| -> io::Result<()> {
            let mut selected = project.select("a.md", None, None)?;
            let args = ["--name", "Created", "--note", "review"].map(str::to_owned);
            let request = selected.named_create("a.md", "markdown.heading", &args)?;
            let ActionPreview::Complete { digest, .. } =
                selected.public_preview("a.md", &request, &|| true)?
            else {
                return Err(io::Error::other("expected a complete preview"));
            };
            selected
                .commit(&project, |selected| {
                    let edit = selected.confirmed_action("a.md", &request, &digest, &|| true)?;
                    fs::write(&view, after)?;
                    Ok(edit)
                })
                .map(drop)
        };
        let denied = before.replace("2026-12-01", "2027-01-03");
        let error = attempt(&denied).expect_err("the same view entry now blocks creation");
        assert!(error.to_string().contains("Deadline changed"), "{error}");
        assert_eq!(fs::read(root.join("a.md"))?, source);
        assert_eq!(fs::read_to_string(&view)?, denied);
        assert!(!metadata.join("views/a.md/@tags.yaml").exists());
        assert!(!metadata.join(".pending-reorder.yaml").exists());
        crate::sync::creation_store::require_settled(root)?;
        fs::write(&view, &before)?;
        attempt(&before.replace("2026-12-01", "2026-12-02"))?;
        assert!(fs::read_to_string(root.join("a.md"))?.contains("# Created"));
        assert!(fs::read_to_string(&view)?.contains("2026-12-02"));
    }
    Ok(())
}

#[test]
fn named_creation_preview_rechecks_the_clock_before_publishing_stored_values() -> io::Result<()> {
    use ardent_eval::predicates::TEST_CLOCK;
    let source = b"# Parent\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      note: string
tag-extensions:
  markdown.heading:
    tags: [review]
    preconditions:
      create-node:
        - name: window
          formula: 'now < "2026-12-18T00:00:00+00:00"'
          message: Creation window closed
"#,
    )?;
    let parent = "notes.md#Parent";
    let args = ["--name", "Created", "--note", "review"].map(str::to_owned);
    let mut selected = project.select(parent, None, None)?;
    let request = selected.named_create(parent, "markdown.heading", &args)?;
    TEST_CLOCK.set(Some(
        "2026-12-17T23:59:59+00:00[UTC]".parse().expect("before"),
    ));
    let result = selected.commit(&project, |selected| {
        let edit = selected
            .preview_action(parent, &request, &|| true)?
            .require_complete()?;
        TEST_CLOCK.set(Some(
            "2026-12-18T00:00:00+00:00[UTC]".parse().expect("deadline"),
        ));
        Ok(edit)
    });
    TEST_CLOCK.set(None);
    let error = result.expect_err("the creation window closed after preparation");
    assert!(
        error.to_string().contains("Creation window closed"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    assert!(!root.join(".ardent/views/notes.md/@tags.yaml").exists());
    crate::sync::creation_store::require_settled(root)?;
    assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
    Ok(())
}

#[test]
fn named_creation_preview_discards_the_reorder_if_stored_values_cannot_be_staged() -> io::Result<()>
{
    let source = b"# Existing\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      note: string
      target: {type: reference, allowed-values: ['@[notes.md#Existing]']}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(root.join(".ardent/config.yaml"), config)?;
    let views = root.join(".ardent/views/notes.md");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    let external = "schema: 1\nentries: []\n";
    let mut selected = project.select("notes.md", None, None)?;
    let args = [
        "--name".into(),
        "Existing".into(),
        "--note".into(),
        "test".into(),
    ];
    let request = selected.named_create("notes.md", "markdown.heading", &args)?;
    let ActionPreview::Complete { digest, .. } =
        selected.public_preview("notes.md", &request, &|| true)?
    else {
        return Err(io::Error::other("expected a complete preview"));
    };
    let error = selected
        .commit(&project, |selected| {
            let edit = selected.confirmed_action("notes.md", &request, &digest, &|| true)?;
            assert!(!edit.remapped.is_empty());
            fs::write(&tags, external)?;
            Ok(edit)
        })
        .expect_err("the destination appeared after preparation");
    assert!(error.to_string().contains("tag view changed"), "{error}");
    crate::sync::creation_store::require_settled(root)?;
    assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    assert_eq!(fs::read_to_string(tags)?, external);
    assert_eq!(
        fs::read_to_string(root.join(".ardent/config.yaml"))?,
        config
    );
    Ok(())
}

#[test]
fn named_creation_preview_rechecks_only_the_selected_tag_assignments() -> io::Result<()> {
    let source = b"# Notes\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  approved: {children: [reviewer]}
  review:
    properties:
      person: reference
      target: {type: reference, target-tag: approved}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let tags = |file: &str| root.join(".ardent/views").join(file).join("@tags.yaml");
    for file in ["b.md", "other.md"] {
        fs::write(root.join(file), "# Existing\n")?;
        fs::create_dir_all(root.join(".ardent/views").join(file))?;
        fs::write(
            tags(file),
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{file}#Existing', fingerprint: '71c2da85dbcc1b10', status: confirmed}}\n  fields: {{tags: [approved]}}\n"
            ),
        )?;
    }
    crate::sync::run(root).map_err(|error| io::Error::other(error.to_string()))?;
    let approved = fs::read(tags("b.md"))?;
    let create = |flag: &str, link: &str, changed: &Path, replacement: &str| -> io::Result<_> {
        fs::write(tags("b.md"), &approved)?;
        let mut selected = project.select("notes.md", None, None)?;
        let args = ["--name".into(), "Author".into(), flag.into(), link.into()];
        let request = selected.named_create("notes.md", "markdown.heading", &args)?;
        let ActionPreview::Complete { digest, .. } =
            selected.public_preview("notes.md", &request, &|| true)?
        else {
            return Err(io::Error::other("expected a complete preview"));
        };
        selected.commit(&project, |selected| {
            let edit = selected.confirmed_action("notes.md", &request, &digest, &|| true)?;
            fs::write(changed, replacement)?;
            Ok(edit)
        })
    };
    let config = root.join(".ardent/config.yaml");
    let original = fs::read_to_string(&config)?;
    let without_child = original.replace("{children: [reviewer]}", "{}");
    let empty = "schema: 1\nentries: []\n";
    let child = "@[b.md#Existing/reviewer]";
    for (flag, link, path, text) in [
        ("--person", child, tags("b.md"), empty),
        ("--target", "@[b.md#Existing]", tags("b.md"), empty),
        ("--person", child, config.clone(), without_child.as_str()),
    ] {
        let error =
            create(flag, link, &path, text).expect_err("the input supplying the link changed");
        assert!(
            error.to_string().contains(if path == config {
                "config.yaml"
            } else {
                "b.md"
            }),
            "{error}"
        );
        assert_eq!(fs::read(root.join("notes.md"))?, source);
        assert!(!tags("notes.md").exists());
        assert_eq!(fs::read_to_string(path)?, text);
        crate::sync::creation_store::require_settled(root)?;
        assert!(!root.join(".ardent/.pending-reorder.yaml").exists());
    }
    fs::write(&config, original)?;
    create("--person", child, &tags("other.md"), empty)?;
    assert!(fs::read_to_string(tags("notes.md"))?.contains("@[b.md#Existing/reviewer]"));
    Ok(())
}

#[test]
fn named_creation_preview_and_tag_preview_observe_only_the_selected_sources() -> io::Result<()> {
    use super::super::Plan;
    use crate::agent::{PreviewCall, tags::Creation};
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"# Notes\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {properties: {person: reference, note: string}}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(root.join(".ardent/config.yaml"), config)?;
    let other = root.join("b.md");
    let original = b"# Existing\nAlice\n\n# Existing\nBob\n";
    fs::write(&other, original)?;
    fs::write(root.join("named.md"), "# Topic\n")?;
    fs::write(root.join("unrelated.md"), "# Unrelated\n")?;
    let views = root.join(".ardent/views/b.md");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("comments.yaml"),
        "schema: 1\nentries:\n- anchor: {path: 'b.md#Existing.2', fingerprint: '71c2da85dbcc1b10', status: confirmed}\n  fields: {note: Bob}\n",
    )?;
    let (_, revision) = project.agent_outline("notes.md", source, &|| true)?;
    let (_, linked) = project.agent_outline("b.md", original, &|| true)?;
    let field = json!({"declaration":"review.person","value":"@[b.md#Existing.2]"});
    let tag = || {
        serde_json::from_value::<Creation>(
            json!({"name":"linked","base":"review","fields":[field]}),
        )
    };
    let mut binding = field.clone();
    binding["owner"] = json!(".");
    let values = json!([
        {"owner":".","declaration":"system.root.name","value":"Author"},
        {"owner":".","declaration":"review.note","value":"Read @[named.md#Topic]"},
        binding
    ]);
    let call: PreviewCall = serde_json::from_value(json!({
        "node_path":"notes.md","revision":revision,"verb":"create-node",
        "arguments":["markdown.heading"], "initialization":values
    }))?;
    let plan = || {
        serde_json::from_value::<Plan>(json!({"steps":[{
            "reason":"Link Bob","verb":"create-node","target":{"node_path":"notes.md"},
            "arguments":["markdown.heading"],"initialization":values
        }]}))
    };
    let mut node_reads = BTreeMap::new();
    let mut tag_reads = BTreeMap::new();
    assert!(matches!(
        call.check(&project, &mut node_reads, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    tag()?.check(&project, &mut tag_reads, &|| true)?;
    assert_eq!(
        node_reads["named.md"],
        project.readable_revision("named.md", &|| true)?
    );
    assert!(!tag_reads.contains_key("named.md"));
    for reads in [&node_reads, &tag_reads] {
        assert_eq!(reads.get("b.md"), Some(&linked));
        assert!(!reads.contains_key("unrelated.md"));
    }
    fs::write(root.join("unrelated.md"), "# Edited\n")?;
    let approved = plan()?.review(&project, &mut node_reads, &|| true)?;
    let reviewed = tag()?.check(&project, &mut tag_reads, &|| true)?;
    fs::write(other, "# Existing\nBob\n\n# Existing\nAlice\n")?;
    let error = plan()?
        .review(&project, &mut node_reads, &|| true)
        .expect_err("stale node preview");
    assert!(error.to_string().contains("b.md"), "{error}");
    assert!(tag()?.check(&project, &mut tag_reads, &|| true).is_err());
    approved
        .execute(&project, node_reads, &|| true, &|_, _| {})
        .expect_err("stale plan");
    reviewed
        .execute(&project, &tag_reads, &|| true)
        .expect_err("stale tag");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    assert_eq!(
        fs::read_to_string(root.join(".ardent/config.yaml"))?,
        config
    );
    Ok(())
}

#[test]
fn plan_advances_its_own_cross_file_positions_but_rejects_an_outside_change() -> io::Result<()> {
    use super::super::Plan;
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"# Notes\n";
    let twins = b"# Existing\n\n# Existing\n";
    let (dir, project) = format_project("markdown", "notes.md", source)?;
    let root = dir.path();
    fs::write(root.join("b.md"), twins)?;
    fs::write(
        root.join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {person: reference}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let author = json!({
        "reason":"Link to the first heading","verb":"create-node","target":{"node_path":"notes.md"},
        "arguments":["markdown.heading"], "initialization":[
            {"owner":".","declaration":"system.root.name","value":"Author"},
            {"owner":".","declaration":"review.person","value":"@[b.md#Existing.1]"}]
    });
    let (_, notes) = project.agent_outline("notes.md", source, &|| true)?;
    let (_, other) = project.agent_outline("b.md", twins, &|| true)?;
    let mut observed = BTreeMap::from([("notes.md".to_owned(), notes)]);
    let link_only = serde_json::from_value::<Plan>(json!({"steps":[author]}))?.review(
        &project,
        &mut observed,
        &|| true,
    )?;
    let views = root.join(".ardent/views/b.md");
    fs::create_dir_all(&views)?;
    let external = views.join("comments.yaml");
    let comment = "schema: 1\nentries:\n- anchor: {path: 'b.md#Existing.2', fingerprint: '71c2da85dbcc1b10', status: confirmed}\n  fields: {note: Alice}\n";
    fs::write(&external, comment)?;
    let error = link_only
        .execute(&project, observed.clone(), &|| true, &|_, _| {})
        .expect_err("the referenced file was never a step target");
    assert!(error.to_string().contains("b.md"), "{error}");
    assert_eq!(fs::read(root.join("notes.md"))?, source);
    fs::remove_file(&external)?;

    observed.insert("b.md".into(), other);
    let scope = project
        .select("b.md", None, None)?
        .named_create(
            "b.md",
            "markdown.heading",
            &["--name".into(), "Other".into()],
        )?
        .scope;
    assert!(scope.is_some());
    let steps = json!({"steps":[author, {
        "reason":"Add an independent heading","verb":"create-node","target":{"node_path":"b.md"},
        "arguments":["markdown.heading"], "scope":scope, "initialization":[
            {"owner":".","declaration":"system.root.name","value":"Other"}]
    }]});
    let plan =
        serde_json::from_value::<Plan>(steps.clone())?.review(&project, &mut observed, &|| true)?;
    let error = plan
        .execute(&project, observed.clone(), &|| true, &|_, _| {
            fs::create_dir_all(&views).expect("view directory");
            fs::write(&external, comment).expect("external edit");
        })
        .expect_err("step two must still check external changes");
    assert!(
        error
            .to_string()
            .contains("Step 2 rejected after 1 completed"),
        "{error}"
    );
    assert_eq!(fs::read(root.join("b.md"))?, twins);
    let tags = root.join(".ardent/views/notes.md/@tags.yaml");
    assert!(fs::read_to_string(&tags)?.contains("b.md#Existing.1"));
    fs::remove_file(external)?;
    fs::remove_file(&tags)?;
    fs::write(root.join("notes.md"), source)?;
    let plan = serde_json::from_value::<Plan>(steps)?.review(&project, &mut observed, &|| true)?;
    plan.execute(&project, observed, &|| true, &|_, _| {})?;
    assert!(fs::read_to_string(root.join("b.md"))?.ends_with("# Other\n"));
    assert!(fs::read_to_string(tags)?.contains("b.md#Existing.1"));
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
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.mod"],"initialization":[{"owner":".","declaration":"system.root.name","value":"fresh"}, {"owner":".","declaration":"review.score","value":"2"}]},
        {"reason":"User request","verb":"create-node","target":{"step":1},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"run"}, {"owner":".","declaration":"review.score","value":"1"}]}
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
    let review_rows = plan.review_steps();
    assert!(
        review_rows[0]
            .details
            .contains(&"store review.score = 2 on \"a.rs#mod fresh\"".into())
    );
    assert!(
        review_rows[1]
            .details
            .contains(&"store review.score = 1 on \"a.rs#mod fresh/fn run\"".into())
    );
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
        {"reason":"User request","verb":"create-node","target":{"step":1},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"run"}, {"owner":".","declaration":"review.score","value":"1"}]}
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
fn impossible_domain_choices_do_not_block_creation_or_review() -> io::Result<()> {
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
    assert!(available.create.iter().any(|s| s.child_type == "rust.fn"));
    {
        let mut selected = project.select("a.rs", None, None)?;
        let values = [
            "--name".into(),
            "fresh".into(),
            "--score".into(),
            "37".into(),
        ];
        let request = selected.named_create("a.rs", "rust.mod", &values)?;
        assert!(matches!(
            selected.public_preview("a.rs", &request, &|| true)?,
            ActionPreview::Complete { .. }
        ));
    }
    let groups = crate::agent::action_signatures("a.rs", available, choices);
    let offers = groups
        .iter()
        .find(|g| g["verb"] == "create-node")
        .and_then(|g| g["offers"].as_array())
        .expect("creation offers");
    assert!(
        offers
            .iter()
            .any(|offer| offer["declaration"] == "rust.fn" && offer["enabled"] != false)
    );
    let plan = serde_json::from_value::<Plan>(json!({"steps":[
        {"reason":"User request","verb":"create-node","target":{"node_path":"a.rs"},"arguments":["rust.fn"],"initialization":[{"owner":".","declaration":"system.root.name","value":"fresh"}]}
    ]}))?;
    plan.review(
        &project,
        &mut BTreeMap::from([("a.rs".into(), revision)]),
        &|| true,
    )?;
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
    let other = selected.named_create(
        parent,
        ty,
        &[
            "--name".into(),
            "other".into(),
            "--declared-type".into(),
            "u32".into(),
        ],
    )?;
    assert!(matches!(
        selected.public_preview(parent, &other, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    drop(selected);
    project.execute(
        parent,
        None,
        ty,
        &[
            "--name".into(),
            "count".into(),
            "--declared-type".into(),
            "u32".into(),
        ],
    )?;
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains("count: u32"));
    let view = ardent_core::view::ViewFile::from_yaml(&fs::read_to_string(sidecar)?)
        .map_err(io::Error::other)?;
    assert_eq!(view.entries.len(), 1);
    assert_eq!(view.entries[0].anchor.link.path, parent);
    assert!(!view.entries[0].fields.contains_key("review.score"));
    Ok(())
}

#[test]
fn named_creation_preview_refuses_to_adopt_assignments_on_the_new_subtree() -> io::Result<()> {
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
    let values = ["--declaration".into(), "#[cfg(unix)] const N: usize".into()];
    let preview = || -> io::Result<ActionPreview> {
        let mut selected = project.select(parent, None, None)?;
        let request = selected.named_create(parent, "rust.generic", &values)?;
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
fn a_generated_attribute_adds_no_domain_questions() -> io::Result<()> {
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
    let request =
        selected.named_create(parent, ty, &["--declaration".into(), declaration.into()])?;
    assert!(matches!(
        selected.public_preview(parent, &request, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    drop(selected);
    project.execute(
        parent,
        None,
        ty,
        &["--declaration".into(), declaration.into()],
    )?;
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains(declaration));
    assert!(!metadata.join("views/a.rs/@tags.yaml").exists());
    Ok(())
}

#[test]
fn listing_actions_and_child_types_skips_optional_reference_scans() -> io::Result<()> {
    use crate::sync::actions::REFERENCE_SCANS;

    let (dir, project) = format_project("markdown", "notes.md", b"")?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {link: reference}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let path = "notes.md";
    REFERENCE_SCANS.set(0);
    assert!(!project.discover(path, None)?.is_empty());
    assert_eq!(REFERENCE_SCANS.get(), 0);
    assert!(
        !project
            .available_actions(path, None, None)?
            .create
            .is_empty()
    );
    assert_eq!(REFERENCE_SCANS.get(), 0);
    use ardent_core::actions::SourceActions;
    let mut browser = project.clone();
    let revision = project.available_actions(path, None, None)?.revision;
    let offers = browser.available(path, &revision, &|| true)?;
    assert!(
        offers
            .create
            .iter()
            .flat_map(|s| &s.properties)
            .all(|p| p.declaration != "review.link" && !p.stored())
    );
    assert_eq!(REFERENCE_SCANS.get(), 0);
    Ok(())
}

#[test]
fn listing_actions_and_child_types_skip_empty_reference_contributions() -> io::Result<()> {
    use crate::sync::actions::{PROPOSED_TARGET_MAPS, REFERENCE_SCANS};
    let (dir, project) = format_project("markdown", "notes.md", b"# Existing\n")?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      fixed: {type: string, allowed-values: ['@[notes.md#Existing]']}
      links: {type: list<reference>}
      note: string
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    for (links, note, scans) in [
        ("[]", "plain", 0),
        (r#"["@[notes.md#Existing]"]"#, "plain", 1),
        ("[]", "See @[notes.md#Existing]", 1),
    ] {
        let mut selection = project.select("notes.md", None, None)?;
        REFERENCE_SCANS.set(0);
        PROPOSED_TARGET_MAPS.set(0);
        let values = [
            "--name",
            "New",
            "--fixed",
            "@[notes.md#Existing]",
            "--links",
            links,
            "--note",
            note,
        ]
        .map(str::to_owned);
        let request = selection.named_create("notes.md", "markdown.heading", &values)?;
        let ActionPreview::Complete { .. } =
            selection.public_preview("notes.md", &request, &|| true)?
        else {
            return Err(io::Error::other("expected complete creation"));
        };
        assert_eq!(request.initialization[2].declaration, "links");
        assert_eq!(REFERENCE_SCANS.get(), scans);
        assert_eq!(PROPOSED_TARGET_MAPS.get(), 0);
    }
    Ok(())
}

#[test]
fn listing_actions_and_child_types_only_loads_references_for_live_results() -> io::Result<()> {
    use crate::browse::CANDIDATE_SESSIONS;
    use crate::sync::actions::REFERENCE_SCANS;

    let (dir, project) = format_project("markdown", "notes.md", b"")?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: 'this.value'}
    preconditions:
      delete-node: [{name: allowed, formula: '!has(entity.properties.link)', message: linked}]
      add-property: [{name: adding, formula: 'false', message: locked}]
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    REFERENCE_SCANS.set(0);
    CANDIDATE_SESSIONS.set(0);
    assert!(!project.discover("notes.md", None)?.is_empty());
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert_eq!(REFERENCE_SCANS.get(), 0);
    fs::write(dir.path().join("notes.md"), "# Open\n")?;
    let path = "notes.md#Open";
    assert!(!project.discover(path, None)?.is_empty());
    assert_eq!(CANDIDATE_SESSIONS.get(), 0);
    assert!(
        project
            .available_actions(path, None, None)?
            .delete
            .is_some()
    );
    assert_eq!(CANDIDATE_SESSIONS.get(), 1);
    assert_eq!(REFERENCE_SCANS.get(), 0);
    fs::write(dir.path().join("other.md"), "# Target\n")?;
    let config = dir.path().join(".ardent/config.yaml");
    fs::write(
        &config,
        fs::read_to_string(&config)?.replace("this.value", r#""@[other.md]""#),
    )?;
    assert!(
        project
            .available_actions(path, None, None)?
            .delete
            .is_none()
    );
    assert_eq!(REFERENCE_SCANS.get(), 1);
    Ok(())
}

#[test]
fn required_reference_targets_are_read_when_the_matching_creation_is_requested() -> io::Result<()> {
    use crate::sync::actions::{PROPOSED_TARGET_MAPS, REFERENCE_SCANS};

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
    REFERENCE_SCANS.set(0);
    PROPOSED_TARGET_MAPS.set(0);
    let request = selection.named_create(parent, "rust.field", &[])?;
    let ActionPreview::Outstanding { properties, scope } =
        selection.public_preview(parent, &request, &|| true)?
    else {
        return Err(io::Error::other("expected missing field inputs"));
    };
    assert!(properties.iter().all(|p| !p.stored()));
    fs::write(other, "struct After;\n")?;
    let offers = selection.listed_actions(parent, &|| true)?;
    let field = offers
        .create
        .iter()
        .find(|s| s.child_type == "rust.field")
        .ok_or_else(|| io::Error::other("missing field creation"))?;
    assert_eq!(field.scope(parent, &offers.revision)?, scope);
    assert_eq!(REFERENCE_SCANS.get(), 0);
    let mut request = selection.named_create(
        parent,
        "rust.field",
        &[
            "--name".into(),
            "count".into(),
            "--declared-type".into(),
            "u32".into(),
        ],
    )?;
    request.initialization.push(PropertyBinding {
        owner: ".".into(),
        declaration: "review.source".into(),
        value: "@[other.rs#struct After]".into(),
    });
    assert!(matches!(
        selection.public_preview(parent, &request, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    request.initialization.last_mut().expect("source").value = "@[other.rs#struct Before]".into();
    assert_eq!(PROPOSED_TARGET_MAPS.get(), 1);
    assert!(
        selection
            .public_preview(parent, &request, &|| true)
            .is_err()
    );
    assert_eq!(REFERENCE_SCANS.get(), 1);
    Ok(())
}

#[test]
fn rust_field_creation_allows_a_failed_calculation() -> io::Result<()> {
    check_score_preview("formula: '10 / node.properties.priority'")
}

#[test]
fn rust_field_creation_leaves_missing_inputs_inherited() -> io::Result<()> {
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
    let mut request = selected.named_create(
        parent,
        "rust.field",
        &[
            "--name".into(),
            "count".into(),
            "--declared-type".into(),
            "u32".into(),
        ],
    )?;
    assert!(matches!(
        selected.public_preview(parent, &request, &|| true)?,
        ActionPreview::Complete { .. }
    ));
    request.initialization.push(PropertyBinding {
        owner: ".".into(),
        declaration: "review.priority".into(),
        value: "0".into(),
    });
    for value in ["0", "2", "5"] {
        request.initialization.last_mut().expect("priority").value = value.into();
        assert!(matches!(
            selected.public_preview(parent, &request, &|| true)?,
            ActionPreview::Complete { .. }
        ));
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    assert!(!dir.path().join(".ardent/views/a.rs/@tags.yaml").exists());
    Ok(())
}

#[test]
fn named_creation_preview_and_plan_accept_the_same_inputs() -> io::Result<()> {
    use super::super::Plan;
    use serde_json::json;
    use std::collections::BTreeMap;

    let source = b"struct State {}\n";
    let (dir, project) = format_project("rust", "a.rs", source)?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\ntag-definitions:\n  review: {properties: {priority: integer}}\ntag-extensions:\n  rust.field: {tags: [review]}\n",
    )?;
    let parent = "a.rs#struct State";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut request = PreviewRequest {
        verb: ActionId::CreateNode,
        arguments: vec!["rust.field".into()],
        scope: None,
        initialization: vec![],
    };
    let (ActionPreview::Outstanding { scope, .. }, _) =
        project.preview_agent_action(parent, &revision, request.clone(), &|| true)?
    else {
        return Err(io::Error::other("expected construction inputs"));
    };
    request.scope = Some(scope);
    request.initialization = [
        ("system.root.name", "count"),
        ("rust.field.declared-type", "u32"),
    ]
    .map(|(key, value)| PropertyBinding {
        owner: ".".into(),
        declaration: key.into(),
        value: value.into(),
    })
    .into();
    let review = |request: &PreviewRequest| {
        let plan = serde_json::from_value::<Plan>(json!({"steps":[{
            "reason":"Add a counter", "verb":"create-node", "target":{"node_path":parent},
            "arguments":request.arguments, "scope":request.scope, "initialization":request.initialization
        }]}))?;
        let mut observed = BTreeMap::from([("a.rs".into(), revision.clone())]);
        let result = plan.review(&project, &mut observed, &|| true)?;
        Ok::<_, io::Error>((result, observed))
    };
    request.arguments.push("3".into());
    assert!(
        project
            .preview_agent_action(parent, &revision, request.clone(), &|| true)
            .is_err()
    );
    assert!(review(&request).is_err());
    request.arguments.pop();
    request.initialization.push(PropertyBinding {
        owner: ".".into(),
        declaration: "review.priority".into(),
        value: "3".into(),
    });
    assert!(matches!(
        project.preview_agent_action(parent, &revision, request.clone(), &|| true)?,
        (ActionPreview::Complete { .. }, _)
    ));
    let (approved, observed) = review(&request)?;
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    approved.execute(&project, observed, &|| true, &|_, _| {})?;
    assert!(
        fs::read_to_string(dir.path().join(".ardent/views/a.rs/@tags.yaml"))?
            .contains("review.priority: 3")
    );
    Ok(())
}
