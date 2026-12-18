use super::super::predicates::{self, Invocation, Phase};
use super::*;
use crate::sync::{self, Project, Run};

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
            arguments.property != 'task.task.frequency' || arguments.value > 2
          message: Too low
tag-extensions:
  markdown.heading: {tags: [task.recurring]}
"#;

fn document(config: &str) -> TestResult<Document> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(dir.join("config.yaml"), config)?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, SOURCE)?;
    Ok(open_document(
        root,
        FILE,
        &mut DocumentPlugins::new(vec![markdown]),
        |_| {},
    )?)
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
        "node.name.all(c, true)",
        "arguments.property + 3 > 0",
        "[node.name.startsWith(2)][0]",
        r#"{"ok":node.name.startsWith(2)}.ok"#,
        "node.properties.name",
        "node.properties.frequency",
        r#"node.properties["system.root.name"]"#,
    ] {
        let text = TASK.replace(
            "arguments.property != 'task.task.frequency' || arguments.value > 2",
            formula,
        );
        let config = Config::from_yaml(&text)?;
        let error = predicates::validate_declarations(&config.tag_definitions, &report)
            .expect_err("invalid rule");
        assert!(error.contains("Too low"), "{formula}: {error}");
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
            "unknown function badFunction",
        ),
        (
            "size(arguments) == 2 && arguments.typo == 10",
            "unknown argument typo",
        ),
        (
            "size(node.name, arguments.value) == 1",
            "invalid argument count for size",
        ),
        (
            "arguments.property.startsWith()",
            "invalid argument count for startsWith",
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
    let mut check = |id, arguments: &[String], phase, clock| {
        predicates::check_at(
            &doc,
            &mut context,
            HEADING,
            Invocation { id, arguments },
            phase,
            clock,
        )
    };
    for phase in [Phase::Discovery, Phase::Execution] {
        let error = check("task.markDone", &[], phase, &before)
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
        check("task.markDone", &[], phase, &start)?;
    }
    let args = ["task.task.frequency".to_string(), "2".to_string()];
    check("set-property", &args[..1], Phase::Discovery, &start)?;
    assert!(
        check("set-property", &args, Phase::Execution, &start)
            .expect_err("too low")
            .to_string()
            .contains("Too low")
    );
    assert!(check("set-property", &args[..1], Phase::Execution, &start).is_err());
    check(
        "set-property",
        &[args[0].clone(), "3".into()],
        Phase::Execution,
        &start,
    )?;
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
            .any(|(_, e)| e.contains(HEADING) && e.contains("Check frequency")),
        "{:?}",
        bad.diagnostics
    );
    predicates::validate_change(
        &bad.invariant_failures,
        &bad.invariant_failures,
        Some("unrelated"),
    )?;
    assert!(
        predicates::validate_change(
            &bad.invariant_failures,
            &bad.invariant_failures,
            Some(HEADING)
        )
        .is_err()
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
            .any(|(_, error)| error.contains("progress.count") && error.contains("Check count")),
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
            Invocation {
                id: "set-property",
                arguments: &["window.span".into(), value.into()],
            },
            Phase::Execution,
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
