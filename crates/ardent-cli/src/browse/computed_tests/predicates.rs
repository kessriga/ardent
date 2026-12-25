use super::super::predicates::{self, Invocation};
use super::*;
use crate::sync::{self, Project, Run};
use ardent_core::tags::{RequiredValueError, Source, ValueType};
use ardent_core::view::FieldValue;

const TASK: &str = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  task.markDone: {base: system.action}
  task.task:
    properties: {count: integer, frequency: integer, active: boolean, start: string}
    fields: {task.task.count: 2, task.task.frequency: 3, task.task.active: true, task.task.start: '2026-12-18'}
    invariants:
      - name: valid-progress
        formula: >-
          !has(entity.properties.frequency) || !entity.properties.active ||
          entity.properties.count < entity.properties.frequency
        message: Check frequency
  task.recurring:
    base: task.task
    preconditions:
      task.markDone:
        - name: period-started
          formula: today >= entity.properties.start && now.startsWith(today)
          message: Wait
      set-property:
        - name: enough
          formula: >-
            arguments.property != property(task.task.frequency) || arguments.value > 2
          message: Too low
tag-extensions:
  markdown.heading: {tags: [task.recurring]}
"#;

fn integer_change(key: &str, n: i64) -> Invocation<'static> {
    Invocation::set_property(key, ValueType::Integer, &FieldValue::Integer(n))
}

fn document(config: &str) -> TestResult<ardent_eval::ResolvedFile> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(dir.join("config.yaml"), config)?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, SOURCE)?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    plugins.tag_definitions = Config::from_yaml(config)?.tag_definitions;
    Ok(super::super::load_candidate(root, FILE, &mut plugins, |_| {}, None)?.file)
}

#[test]
fn opening_rust_uses_the_project_catalog_for_markdown_declarations() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    install(&metadata, "rust", "format.wasm")?;
    install(&metadata, "markdown", "format.wasm")?;
    fs::write(root.join("lib.rs"), "fn ping() {}")?;
    fs::write(root.join("notes.md"), "# Heading")?;
    fs::write(
        metadata.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}, rust: {}}
tag-definitions:
  review:
    properties: {score: integer}
    computed:
      review.score: {formula: 'node.name + 1'}
"#,
    )?;
    let report = sync::run_at(&Project::new(root), Run::Browse { verify: None })
        .map_err(|error| error.to_string())?;
    let mut plugins = DocumentPlugins::for_candidates(&report, &report.tag_definitions);
    for path in ["lib.rs", "notes.md", "lib.rs"] {
        let doc = load(root, path, &mut plugins, |_| {})?;
        let errors = doc.declaration_errors;
        assert_eq!(errors.len(), 1, "{path}: {errors:?}");
        assert!(errors[0].contains("review.score"), "{path}: {errors:?}");
    }
    Ok(())
}

#[test]
fn failed_properties_only_break_reads_that_reach_them() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      pick: string
      target: {type: integer, formula: '3'}
      broken: {type: integer, formula: '1 / 0'}
      selected: {type: integer, formula: 'node.properties[node.properties.pick]'}
    fields: {review.pick: target}
    invariants:
      - {name: lookup, formula: 'entity.properties[entity.properties.pick] == 3', message: Wrong target}
      - {name: branch, formula: 'entity.properties.pick == "target" ? entity.properties.target == 3 : entity.properties.broken == 3', message: Wrong branch}
      - {name: broken, formula: 'entity.properties.broken == 3', message: Failed read}
      - {name: guard, formula: '!("broken" in entity.properties)', message: Failed guard}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let tags = predicates::tag_failures(&doc.tag_definitions, &sync::Report::default())?;
    let mut tags = tags;
    let broken = tags
        .remove(&("review".into(), "review.broken".into()))
        .expect("declaration error");
    assert!(broken.contains("Division by zero"), "{broken}");
    for failures in [&tags, &doc.invariant_failures] {
        assert!(failures.values().any(|msg| msg.contains("Failed read")));
        assert!(failures.values().any(|msg| msg.contains("Failed guard")));
        for message in failures.values() {
            assert!(
                message.contains("Failed read") || message.contains("Failed guard"),
                "{message}"
            );
            assert!(
                message.contains("review.broken") && message.contains("Division by zero"),
                "{message}"
            );
        }
    }
    assert_eq!(
        doc.property(1, "review.selected")?
            .ok_or("missing selected")?
            .required()?,
        &FieldValue::Integer(3)
    );
    Ok(())
}

#[test]
fn dynamic_formulas_preserve_text_on_tags_and_nodes() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      code: {type: dyn, formula: 'this.value == null ? replace(this) : this.value'}
      word: {type: value, formula: 'this.value == null ? replace(this) : this.value'}
      flag: {type: value, formula: '"false"'}
    fields: {review.code: "3", review.word: "hello"}
    invariants:
      - name: text
        formula: 'entity.properties.code == "3" && entity.properties.word == "hello" && entity.properties.flag == "false"'
        message: Expected text
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let tags = predicates::tag_failures(&doc.tag_definitions, &sync::Report::default())?;
    assert!(tags.is_empty(), "{tags:?}");
    assert!(doc.invariant_failures.is_empty(), "{:?}", doc.diagnostics);
    Ok(())
}

#[test]
fn whole_floats_keep_their_type_in_tag_and_node_rules() -> TestResult {
    for choices in ["", ", allowed-values: [3]", ", allowed-values: [3.0]"] {
        let mut doc = document(
            &r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      score: {type: numberCHOICES}
      exact: {type: numberCHOICES, formula: '3.0'}
    fields: {review.score: 3.0}
    invariants:
      - {name: score, formula: 'entity.properties.score / 2.0 == 1.5', message: Wrong score}
      - {name: exact, formula: 'entity.properties.exact / 2.0 == 1.5', message: Wrong result}
tag-extensions:
  markdown.heading: {tags: [review]}
"#
            .replace("CHOICES", choices),
        )?;
        let tags = predicates::tag_failures(&doc.tag_definitions, &sync::Report::default())?;
        assert!(tags.is_empty(), "{tags:?}");
        assert!(doc.invariant_failures.is_empty(), "{:?}", doc.diagnostics);
        let slot = doc
            .property_slot(1, "review.score")?
            .ok_or("missing score")?;
        assert_eq!(doc.text(slot).as_deref(), Some("3"));
        let value = FieldValue::Number(3.0);
        assert_eq!(
            doc.at(slot).ok_or("missing inherited score")?.required()?,
            &value
        );
        doc.bind(
            slot,
            "review.score".into(),
            Some(Some(value.clone())),
            Some("3"),
        );
        assert_eq!(
            doc.at(slot).ok_or("missing local score")?.required()?,
            &value
        );
    }
    Ok(())
}

#[test]
fn templates_distinguish_failed_and_absent_calculations() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      broken: {type: integer, formula: '1 / 0'}
      absent: {type: integer, formula: 'null'}
      score: {type: integer, formula: '3'}
      failed: string
      missing: string
      copied: string
    computed:
      review.failed: {template: '$broken'}
      review.missing: {template: '$absent'}
      review.copied: {template: '$score'}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let value = |key| {
        doc.property(1, key)?
            .ok_or(RequiredValueError::Missing)?
            .required()
    };
    let failed = value("review.failed")
        .expect_err("failed dependency")
        .to_string();
    assert!(
        failed.contains("review.broken") && failed.contains("Division by zero"),
        "{failed}"
    );
    let missing = value("review.missing")
        .expect_err("absent dependency")
        .to_string();
    assert!(missing.contains("missing property \"absent\""), "{missing}");
    assert_eq!(value("review.copied")?, &FieldValue::Text("3".into()));
    Ok(())
}

#[test]
fn required_tags_and_commands_name_their_contributing_prototypes() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {}
tag-extensions:
  markdown.heading:
    tags: [{tag: review, required: true}]
"#,
    )?;
    for (key, owner) in [
        ("system.root.tags", "markdown.heading"),
        ("system.root.commands", "system.node"),
    ] {
        let slot = doc.property_slot(1, key)?.ok_or("missing property")?;
        let property = doc.at(slot).ok_or("missing value")?;
        assert!(property.local.is_none());
        property.required()?;
        let origin = doc.origin(slot).ok_or("missing origin")?;
        assert!(
            origin.sources.contains(&Source::Entity(owner)),
            "{key}: {origin:?}"
        );
    }
    Ok(())
}

#[test]
fn a_description_does_not_supply_an_empty_tag_list() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review: {properties: {priority: integer}}
tag-extensions:
  markdown.heading:
    invariants:
      - {name: guarded, formula: '!has(entity.properties.tags) || "review" in entity.properties.tags', message: Expected review}
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, "# First\n")?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    plugins.tag_definitions = Config::from_yaml(config)?.tag_definitions;
    let mut open = || super::super::load_candidate(root, FILE, &mut plugins, |_| {}, None);
    let initial = open()?.file;
    assert!(initial.invariant_failures.is_empty());
    let fingerprint = &initial.outline.nodes[1].fingerprint;
    for (fields, tags) in [
        ("system.root.description: Hello", None),
        ("tags: []", Some(vec![])),
        ("tags: [review]", Some(vec!["review".to_owned()])),
    ] {
        let yaml = format!(
            "schema: 1\nentries:\n- anchor: {{path: 'notes.md#First', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{{fields}}}\n"
        );
        layout::write_atomic(&dir, "views/notes.md/@tags.yaml", yaml.as_bytes())?;
        let doc = open()?.file;
        assert_eq!(
            !doc.invariant_failures.is_empty(),
            tags.as_ref().is_some_and(Vec::is_empty),
            "{fields}: {:?}",
            doc.diagnostics
        );
        let property = doc
            .property(1, "system.root.tags")?
            .ok_or("missing tags property")?;
        let expected = tags.map(FieldValue::Texts);
        assert_eq!(property.effective, Ok(expected.clone()), "{fields}");
        assert_eq!(property.contribution(), expected.map(Some), "{fields}");
        let slot = doc.property_slot(1, "system.root.tags")?.ok_or("tags")?;
        let origin = doc.origin(slot).ok_or("missing origin")?;
        assert_eq!(
            origin.sources.contains(&Source::Entity("notes.md#First")),
            property.local.is_some()
        );
    }
    Ok(())
}

#[test]
fn declared_name_shadows_the_short_property_but_not_the_source_name() -> TestResult {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      name: integer
      total: {type: integer, formula: 'node.properties.name + 1'}
      caption: string
    fields: {review.name: 3}
    computed:
      review.caption: {template: '$name'}
    requires: [review.name, review.total, review.caption]
    invariants:
      - {name: short, formula: 'entity.properties.name == 3', message: Expected three}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    let defs = Config::from_yaml(config)?.tag_definitions;
    ardent_eval::inherited::validate_requirements(&defs, &defs)?;
    let doc = document(config)?;
    assert!(doc.invariant_failures.is_empty(), "{:?}", doc.diagnostics);
    assert_eq!(
        doc.property(1, "review.total")?
            .ok_or("missing total")?
            .required()?,
        &FieldValue::Integer(4)
    );
    assert_eq!(
        doc.property(1, "review.caption")?
            .ok_or("missing caption")?
            .required()?,
        &FieldValue::Text("Installation steps".into())
    );
    Ok(())
}

#[test]
fn browsing_cannot_certify_unchecked_formulas_for_sync() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  issue:\n    properties:\n      count: {type: integer, formula: 'node.name'}\n";
    fs::write(dir.join("config.yaml"), config)?;
    fs::write(root.join(FILE), SOURCE)?;
    let session = Project::new(root);
    let run = |mode| sync::run_at(&session, mode).map_err(|e| e.to_string());
    for with_view in [false, true] {
        if with_view {
            let path = dir.join("views").join(FILE);
            fs::create_dir_all(&path)?;
            fs::write(path.join("@tags.yaml"), "schema: 1\nentries: []\n")?;
        }
        let browse = run(Run::Browse { verify: None })?;
        assert!(browse.errors.is_empty(), "{:?}", browse.errors);
        for _ in 0..2 {
            let errors = run(Run::Once)?.errors;
            assert!(
                errors.iter().any(|e| e.contains("issue.count")),
                "{errors:?}"
            );
        }
    }
    fs::write(
        dir.join("config.yaml"),
        config.replace("node.name", "node.name.size()"),
    )?;
    assert!(run(Run::Once)?.errors.is_empty());
    Ok(())
}

#[test]
fn sync_rechecks_optional_calculations_when_the_first_child_arrives() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      valid: {type: boolean, formula: "children.all(c, c.name.matches(true ? 3 : 'F'))"}
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let project = Project::new(root);
    for (source, count) in [
        ("# First\n", 0),
        ("# First\n\n## Child\n", 1),
        ("# First\n", 0),
    ] {
        fs::write(root.join(FILE), source)?;
        for _ in 0..2 {
            let report = sync::run_at(&project, Run::Once).map_err(|e| e.to_string())?;
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert_eq!(
                report
                    .warnings
                    .iter()
                    .filter(|w| w.contains("review.valid"))
                    .count(),
                count,
                "{:?}",
                report.warnings
            );
        }
    }
    Ok(())
}

#[test]
fn sync_accepts_format_functions_in_preconditions() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        TASK.replace(
            "arguments.value > 2",
            r#"markdown.headingLevel(node) > 0 &&
            children.all(c, markdown.headingLevel(c) > 0 && c.name.startsWith("A")) &&
            children.map(c, c.name).all(v, v.startsWith("A"))"#,
        ),
    )?;
    fs::write(root.join(FILE), SOURCE)?;
    let report = sync::run_at(&Project::new(root), Run::Once).map_err(|e| e.to_string())?;
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let mut accepted = Vec::new();
    for formula in [
        "markdown.headingLevel(node)",
        "markdown.headingLevel(node.name) == 1",
        "markdown.headingLevel(arguments) == 1",
        "children.all(c, markdown.headingLevel(c.name) == 1)",
        "children.all(c, c.name)",
        "children.filter(c, true).all(c, c.name)",
        "children.map(c, c.name).all(v, v)",
        "children.all(c, c.name.startsWith(2))",
        "descendants.exists(d, d.name.startsWith(2))",
        "[node.name][0]",
        r#"{"ok":node.name}.ok"#,
        r#"{"ok":node.name}["ok"]"#,
        "children.map(c, c.name)[0]",
        "children.all(c, c.name.size())",
        "arguments.property + 3 > 0",
        "[node.name.startsWith(2)][0]",
        r#"{"ok":node.name.startsWith(2)}.ok"#,
        "node.properties.name",
        "node.properties.frequency",
    ] {
        let text = TASK.replace(
            "arguments.property != property(task.task.frequency) || arguments.value > 2",
            formula,
        );
        let config = Config::from_yaml(&text)?;
        match predicates::validate_declarations(&config.tag_definitions, &report) {
            Err(error) => assert!(error.contains("Too low"), "{formula}: {error}"),
            Ok(()) => accepted.push(formula),
        }
    }
    assert!(accepted.is_empty(), "unexpectedly accepted {accepted:?}");
    for formula in [
        "node.name.all(c, true)",
        r#"node.properties["system.root.name"]"#,
    ] {
        let doc = document(&TASK.replace(
            "arguments.property != property(task.task.frequency) || arguments.value > 2",
            formula,
        ))?;
        let error = predicates::check(
            &doc,
            &mut predicates::ActionContext::default(),
            HEADING,
            integer_change("task.task.frequency", 4),
        )
        .expect_err(formula);
        assert!(error.to_string().contains("Too low"), "{formula}: {error}");
    }
    Ok(())
}

#[test]
fn invalid_calls_fail_before_any_action_is_invoked() -> TestResult {
    for (formula, reason) in [
        (
            "node.name.startsWith(2)",
            "invalid argument type for startsWith",
        ),
        (
            "badFunction(arguments.value)",
            "undeclared reference to 'badFunction'",
        ),
        (
            "size(arguments) == 2 && arguments.typo == 10",
            "unknown argument typo",
        ),
        (
            "size(node.name, arguments.value) == 1",
            "'size' expects exactly 1 argument, got 2",
        ),
        (
            "arguments.property.startsWith()",
            "'startsWith' expects exactly 1 argument, got 0",
        ),
    ] {
        let config = Config::from_yaml(&TASK.replace("arguments.value > 2", formula))?;
        let error =
            predicates::validate_declarations(&config.tag_definitions, &sync::Report::default())
                .expect_err("invalid rule");
        assert!(
            error.contains(reason) && error.contains("Too low"),
            "{error}"
        );
    }
    Ok(())
}

#[test]
fn inherited_tag_rules_use_only_unique_fallback_names() -> TestResult {
    let config = Config::from_yaml(
        r#"schema: 1
tag-definitions:
  policy:
    invariants:
      - {name: valid, formula: '!has(entity.properties.priority) || entity.properties.priority == 2', message: Wrong priority}
  details: {properties: {priority: integer}, fields: {details.priority: 1}}
  other: {properties: {priority: integer}, fields: {other.priority: 3}}
  review: {tags: [policy, details]}
  ambiguous: {tags: [policy, details, other]}
"#,
    )?;
    let failures = predicates::tag_failures(&config.tag_definitions, &sync::Report::default())?;
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures.contains_key(&("review".into(), "#policy.valid".into())),
        "{failures:?}"
    );
    Ok(())
}

#[test]
fn node_rules_read_the_same_child_and_action_members_as_tags() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    children: [approval]
    invariants:
      - {name: children, formula: '"approval" in entity.properties["system.tag.children"]', message: Expected approval}
      - {name: actions, formula: '"@set-property" in entity.properties["system.tag.actions"]', message: Expected action}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    assert!(
        doc.invariant_failures.is_empty(),
        "{:?}",
        doc.invariant_failures
    );
    assert_eq!(
        doc.property(1, "system.tag.children")?
            .ok_or("missing children")?
            .required()?,
        &FieldValue::Texts(vec!["approval".into()])
    );
    Ok(())
}

#[test]
fn tag_rules_read_inherited_children_and_actions_and_local_finality() -> TestResult {
    let config = Config::from_yaml(
        r#"schema: 1
tag-definitions:
  review.approve: {base: system.action}
  parent:
    base: system.node
    children: [approval]
    actions: [[workspace, review.approve], [set-property, system.node.content]]
  review:
    base: parent
    final: true
    invariants:
      - name: metadata
        formula: >-
          entity.properties["system.tag.final"] &&
          entity.properties["system.tag.children"] == ["approval"] &&
          "@review.approve" in entity.properties["system.tag.actions"] &&
          "@create-node" in entity.properties["system.tag.actions"] &&
          entity.properties["system.tag.actions"].filter(a, a == "@set-property").size() == 1
        message: Wrong metadata
"#,
    )?;
    let failures = predicates::tag_failures(&config.tag_definitions, &sync::Report::default())?;
    assert!(failures.is_empty(), "{failures:?}");
    Ok(())
}

#[test]
fn tag_rules_read_the_declared_base_tags_and_description() -> TestResult {
    let config = Config::from_yaml(
        r#"schema: 1
tag-definitions:
  parent: {}
  locked: {}
  review:
    base: parent
    tags: [locked]
    description: My description
    invariants:
      - name: metadata
        formula: >-
          entity.properties.base == "parent" && entity.properties["system.root.tags"] == ["locked"] &&
          entity.properties["system.root.description"] == "My description"
        message: Wrong metadata
      - {name: unlocked, formula: '!has(entity.properties.tags) || !("locked" in entity.properties.tags)', message: Locked}
"#,
    )?;
    let failures = predicates::tag_failures(&config.tag_definitions, &sync::Report::default())?;
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(
        failures.contains_key(&("review".into(), "#review.unlocked".into())),
        "{failures:?}"
    );
    Ok(())
}

#[test]
fn action_checks_bind_the_argument_to_its_declaring_owner() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {count: integer}
  task:
    properties: {count: integer}
    preconditions:
      set-property:
        - name: nonnegative
          formula: >-
            (arguments.property != property(task.count) || arguments.value >= 0)
            && tag('task').name == 'task' && action('set-property').name == 'set-property'
          message: Negative count
  recurring:
    base: task
tag-extensions:
  markdown.heading: {tags: [recurring, review]}
"#,
    )?;
    let mut context = predicates::ActionContext::default();
    for (name, value, allowed) in [
        ("task.count", -1, false),
        ("task.count", 0, true),
        ("review.count", -1, true),
    ] {
        let result = predicates::check(&doc, &mut context, HEADING, integer_change(name, value));
        assert_eq!(result.is_ok(), allowed, "{name} = {value}: {result:?}");
    }
    Ok(())
}

#[test]
fn one_set_property_rule_receives_the_type_of_each_proposal() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      label: string
      category: tag
      selection: property
      next: action
      actionsList: list<action>
    preconditions:
      set-property:
        - name: exact
          formula: >-
            (arguments.property == property(review.label) && arguments.value == "review") ||
            (arguments.property == property(review.category) && arguments.value == tag("review")) ||
            (arguments.property == property(review.selection) && arguments.value == property(review.label)) ||
            (arguments.property == property(review.next) && arguments.value == action("set-property")) ||
            (arguments.property == property(review.actionsList) && arguments.value == [action("set-property")])
          message: Wrong proposed value
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    let mut context = predicates::ActionContext::default();
    for (key, kind, value) in [
        (
            "review.category",
            ValueType::Tag,
            FieldValue::Text("review".into()),
        ),
        (
            "review.label",
            ValueType::String,
            FieldValue::Text("review".into()),
        ),
        (
            "review.selection",
            ValueType::Property,
            FieldValue::Text("review.label".into()),
        ),
        (
            "review.next",
            ValueType::Action,
            FieldValue::Text("@set-property system.root.name".into()),
        ),
        (
            "review.actionsList",
            ValueType::ActionList,
            FieldValue::Texts(vec!["@set-property".into()]),
        ),
        (
            "review.actionsList",
            ValueType::ActionList,
            FieldValue::Texts(vec!["@set-property system.node.content".into()]),
        ),
    ] {
        predicates::check(
            &doc,
            &mut context,
            HEADING,
            Invocation::set_property(key, kind, &value),
        )?;
    }
    Ok(())
}

#[test]
fn action_checks_share_one_clock_and_recheck_typed_arguments() -> TestResult {
    let granted = TASK.replace(
        "  task.task:\n",
        "  task.task:\n    actions: [[workspace, task.markDone]]\n",
    );
    let doc = document(&granted)?;
    let actions = doc
        .tag_definitions
        .action_declarations("markdown.heading", &[])?;
    assert!(
        actions
            .iter()
            .any(|a| a.target == "task.markDone" && a.granted_by == ["task.task"])
    );
    let ungranted = document(TASK)?;
    assert!(
        ungranted
            .tag_definitions
            .action_declarations("markdown.heading", &[])?
            .iter()
            .all(|a| a.target != "task.markDone")
    );
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    let mut context = predicates::ActionContext::default();
    let before = "2026-12-17T23:59:59+00:00[UTC]".parse()?;
    let start = "2026-12-18T00:00:00+00:00[UTC]".parse()?;
    let mut check = |call, clock| predicates::check_at(&doc, &mut context, HEADING, call, clock);
    let mark_done = || Invocation::discover(&doc.tag_definitions, "task.markDone", None);
    let error = check(mark_done(), &before)
        .expect_err("too early")
        .to_string();
    for part in [
        HEADING,
        "#task.recurring.@task.markDone.period-started",
        "Wait",
        "false",
    ] {
        assert!(error.contains(part), "{error}");
    }
    check(mark_done(), &start)?;
    let key = "task.task.frequency";
    check(
        Invocation::discover(&doc.tag_definitions, "set-property", Some(key)),
        &start,
    )?;
    assert!(
        check(integer_change(key, 2), &start)
            .expect_err("too low")
            .to_string()
            .contains("Too low")
    );
    check(integer_change(key, 3), &start)?;
    Ok(())
}

#[test]
fn discovery_only_waits_for_arguments_the_rule_reads() -> TestResult {
    let key = "task.task.frequency";
    let mut context = predicates::ActionContext::default();
    for (condition, blocked) in [
        (
            "arguments.property == property(task.task.frequency) ? false : arguments.value > 2",
            true,
        ),
        (
            "arguments.property != property(task.task.frequency) && arguments.size() == 2",
            true,
        ),
        (
            "arguments['prop'+'erty'] != property(task.task.frequency)",
            true,
        ),
        ("arguments.value > 2", false),
        ("has(arguments.value)", false),
        ("'value' in arguments", false),
        ("arguments['val'+'ue'] > 2", false),
        ("arguments.size() == 2", false),
        ("arguments.exists(k, k == 'value')", false),
        (
            "arguments == {'property': property(task.task.frequency), 'value': 3}",
            false,
        ),
    ] {
        let doc = document(&TASK.replace(
            "arguments.property != property(task.task.frequency) || arguments.value > 2",
            condition,
        ))?;
        let mut check = |call| predicates::check(&doc, &mut context, HEADING, call);
        let result = check(Invocation::discover(
            &doc.tag_definitions,
            "set-property",
            Some(key),
        ));
        assert_eq!(result.is_err(), blocked, "{condition}: {result:?}");
        if blocked {
            assert!(
                result
                    .expect_err(condition)
                    .to_string()
                    .contains("condition is false"),
                "{condition}"
            );
        } else {
            check(integer_change(key, 3))?;
        }
    }
    Ok(())
}

#[test]
fn compare_complete_results_and_replay_only_invariant_warnings() -> TestResult {
    let invalid = TASK.replace("frequency: 3", "frequency: 2");
    let completed = invalid
        .replace("active: true", "active: false")
        .replace("count: 2", "count: 3");
    let done = document(&completed)?;
    assert!(done.invariant_failures.is_empty(), "{:?}", done.diagnostics);
    let guarded = document(&TASK.replace("task.task.frequency: 3, ", ""))?;
    assert!(
        guarded.invariant_failures.is_empty(),
        "{:?}",
        guarded.diagnostics
    );
    let bad = document(&invalid)?;
    assert!(
        bad.invariant_failures
            .values()
            .any(|e| e.contains(HEADING) && e.contains("Check frequency")),
        "{:?}",
        bad.diagnostics
    );
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(dir.join("config.yaml"), &invalid)?;
    fs::write(root.join(FILE), SOURCE)?;
    let session = Project::new(root);
    for _ in 0..2 {
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains(HEADING) && w.contains("Check frequency")),
            "{:?}",
            report.warnings
        );
        assert!(!report.warnings.iter().any(|w| w.contains("Wait")));
    }
    assert_eq!(fs::read_to_string(dir.join("config.yaml"))?, invalid);
    assert_eq!(fs::read_to_string(root.join(FILE))?, SOURCE);
    Ok(())
}

#[test]
fn sync_evaluates_only_the_edited_file_and_replays_the_other_fifty() -> TestResult {
    use super::super::FILE_EVALUATIONS;
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: '1'}
    requires: [review.score]
tag-extensions:
  markdown.heading:
    tags: [review]
    invariants:
      - {name: score, formula: 'node.properties.score >= 2', message: Too low}
"#,
    )?;
    for i in 0..51 {
        fs::write(root.join(format!("{i}.md")), "# First\n")?;
    }
    let session = Project::new(root);
    let sync = |expected| -> TestResult<Vec<String>> {
        FILE_EVALUATIONS.set(0);
        let report = sync::run_at(&session, Run::Once).map_err(|e| e.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(FILE_EVALUATIONS.get(), expected);
        Ok(report.warnings)
    };
    let cold = sync(51)?;
    assert_eq!(
        cold.iter()
            .filter(|warning| warning.contains("Too low"))
            .count(),
        51
    );
    assert_eq!(sync(0)?, cold);
    let browse = || -> TestResult {
        let report =
            sync::run_at(&session, Run::Browse { verify: None }).map_err(|e| e.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(report.warnings.is_empty(), "{:?}", report.warnings);
        Ok(())
    };
    browse()?;
    assert_eq!(sync(0)?, cold);
    fs::write(root.join("17.md"), "# Edited\n")?;
    browse()?;
    let edited = sync(1)?;
    assert!(
        edited
            .iter()
            .any(|warning| warning.contains("17.md#Edited"))
    );
    fs::remove_file(dir.join("cache/verified/views/project.yaml"))?;
    assert_eq!(sync(51)?, edited);
    Ok(())
}

#[test]
fn calculated_values_qualified_keys_and_ordered_children() -> TestResult {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  other: {properties: {count: integer}, fields: {other.count: 2}}
  progress:
    properties: {count: integer}
    computed:
      progress.count: {formula: "children.size()"}
tag-extensions:
  markdown.file:
    tags: [progress, other]
    invariants:
      - name: ordered
        formula: >-
          entity.properties["progress.count"] == 3 && node.properties["other.count"] == 2 &&
          children[0].name == "Installation steps" && descendants[1].kind == "list"
        message: Wrong order
"#;
    let doc = document(config)?;
    assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    for condition in [
        "entity.properties.missing",
        "entity.properties[\"other.count\"]",
        "node.name",
    ] {
        let invalid = config.replace("entity.properties[\"progress.count\"] == 3", condition);
        assert!(
            !document(&invalid)?.invariant_failures.is_empty(),
            "{condition}"
        );
    }
    Ok(())
}

#[test]
fn child_short_names_require_a_unique_declaration_or_an_explicit_binding() -> TestResult {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  left: {properties: {priority: integer}, fields: {left.priority: 1}}
  right: {properties: {priority: integer}, fields: {right.priority: 2}}
tag-extensions:
  markdown.heading: {tags: [ORDER]}
  markdown.file:
    invariants:
      - name: priorities
        formula: >-
          !has(children[0].properties.priority) &&
          children[0].properties["left.priority"] == 1 &&
          children[0].properties["right.priority"] == 2
        message: Ambiguous priority
"#;
    for order in ["left, right", "right, left"] {
        let config = config.replace("ORDER", order);
        let doc = document(&config)?;
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let scoped = config
            .replace("  markdown.file:", "  markdown.file:\n    tags: [left]")
            .replace(
                "!has(children[0].properties.priority)",
                "children[0].properties.priority == 1",
            );
        let doc = document(&scoped)?;
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
    }
    Ok(())
}

#[test]
fn a_read_cycle_cannot_authorize_deletion() -> TestResult {
    for (formula, blocked) in [
        ("node.properties.answer || true", true),
        ("node.properties.other || true", true),
        ("true || node.properties.answer", false),
    ] {
        let doc = document(&format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      answer: {{type: boolean, formula: '{formula}'}}
      other: {{type: boolean, formula: 'node.properties.answer'}}
    requires: [review.answer]
    preconditions:
      delete-node:
        - {{name: ready, formula: 'node.properties.answer', message: Check answer}}
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
        ))?;
        let result = predicates::check(
            &doc,
            &mut predicates::ActionContext::default(),
            HEADING,
            Invocation::delete(),
        );
        if blocked {
            let error = result.expect_err(formula).to_string();
            assert!(
                error.contains("cyclic property reference"),
                "{formula}: {error}"
            );
        } else {
            result?;
        }
    }
    Ok(())
}

#[test]
fn failed_calculations_cannot_pass_a_guard_for_an_absent_property() -> TestResult {
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  progress:
    properties: {count: integer}
    computed:
      progress.count: {formula: "1 / 0"}
    invariants:
      - {name: valid, formula: '!has(entity.properties.count) || entity.properties.count > 0', message: Check count}
tag-extensions:
  markdown.file: {tags: [progress]}
"#;
    let doc = document(config)?;
    assert!(
        doc.invariant_failures
            .values()
            .any(|error| error.contains("progress.count") && error.contains("Check count")),
        "{:?}",
        doc.diagnostics
    );
    Ok(())
}

#[test]
fn ranges_expose_endpoints_on_tags_nodes_and_action_arguments() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  window:
    properties: {span: range}
    fields: {window.span: '2..5'}
    invariants:
      - name: width
        formula: 'entity.properties.span.end - entity.properties.span.start == 3'
        message: Wrong length
    preconditions:
      set-property:
        - name: width
          formula: 'arguments.value.end - arguments.value.start == 3'
          message: Wrong argument length
tag-extensions:
  markdown.heading: {tags: [window]}
"#,
    )?;
    let failures = predicates::tag_failures(&doc.tag_definitions, &sync::Report::default())?;
    assert!(failures.is_empty(), "{failures:?}");
    assert!(doc.invariant_failures.is_empty(), "{:?}", doc.diagnostics);
    let mut context = predicates::ActionContext::default();
    let mut set = |value: &str| {
        predicates::check(
            &doc,
            &mut context,
            HEADING,
            Invocation::set_property(
                "window.span",
                ValueType::Range,
                &ValueType::Range
                    .parse(value)
                    .ok_or_else(|| std::io::Error::other("invalid range"))?,
            ),
        )
    };
    set("4..7")?;
    let error = set("4..6").expect_err("wrong width").to_string();
    assert!(
        error.contains("Wrong argument length") && error.contains("false"),
        "{error}"
    );
    assert!(set("7..4").is_err());
    Ok(())
}

#[test]
fn failed_optional_declarations_survive_a_guard_and_do_not_hide_independent_values() -> TestResult {
    let doc = document(
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      count: {type: integer, formula: 'node.name'}
      other: {type: integer, formula: 'node.label'}
      broken: {type: integer, formula: "1 +\n (3 + )"}
      direct: {type: integer, formula: 'union(this)'}
      nested: {type: integer, formula: 'union(this).size()'}
      good: {type: integer, formula: '7'}
    preconditions:
      set-property:
        - {name: protect, message: Locked, formula: '!has(entity.properties.count) || entity.properties.count > 0'}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    for key in ["review.count", "review.other"] {
        let error = doc
            .property(1, key)?
            .ok_or("missing property")?
            .required()
            .expect_err("static failure");
        assert!(error.to_string().contains("String"), "{error}");
    }
    for key in ["review.direct", "review.nested"] {
        let error = doc
            .property(1, key)?
            .ok_or("missing property")?
            .required()
            .expect_err("scalar union")
            .to_string();
        assert!(
            error.contains("line 1") && error.contains("union"),
            "{error}"
        );
    }
    let syntax = doc
        .property(1, "review.broken")?
        .ok_or("broken")?
        .required()
        .expect_err("syntax error")
        .to_string();
    assert!(
        syntax.contains("line 2, column 7: Syntax error"),
        "{syntax}"
    );
    assert_eq!(
        doc.property(1, "review.good")?.ok_or("good")?.required()?,
        &FieldValue::Integer(7)
    );
    let mut context = predicates::ActionContext::default();
    let error = predicates::check(
        &doc,
        &mut context,
        HEADING,
        integer_change("review.good", 9),
    )
    .expect_err("failed presence check");
    assert!(error.to_string().contains("review.count"), "{error}");
    Ok(())
}
