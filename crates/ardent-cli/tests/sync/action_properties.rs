use std::fs;

use super::super::{Project, TestResult, common};

#[test]
fn an_invariant_does_not_block_previews_when_its_inputs_change() -> TestResult {
    let project = Project::new()?;
    project.write("README.md", "# Good\n# Bad\n## Child\n")?;
    for (target, condition) in [
        ("Good", "node.name != \"Bad\""),
        (
            "Good",
            "node.name != \"Bad\" || sourceRange(node).start < 0",
        ),
        (
            "Bad/Child",
            r#"node.name != "Bad" || !("name" in children[0].properties)"#,
        ),
        (
            "Bad/Child",
            r#"node.name != "Bad" || children[0].properties.name == """#,
        ),
    ] {
        project.write(
            ".ardent/config.yaml",
            &format!(
                r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    invariants:
      - name: valid
        formula: 'type(entity) == ardent.Tag || {condition}'
        message: Name must change
tag-extensions:
  markdown.heading: {{tags: [review]}}
"#
            ),
        )?;
        let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args([
                "action",
                "preview",
                &format!("README.md#{target}"),
                "set-property",
                "name",
                "Fine!",
            ])
            .current_dir(project.root())
            .output()?;
        let error = String::from_utf8(output.stderr)?;
        assert!(output.status.success(), "{condition}: {error}");
    }
    Ok(())
}

#[test]
fn published_writes_report_the_local_property_name_on_sync() -> TestResult {
    use ardent_core::structure::Structure;

    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    project.write("README.md", "# One\n")?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure("README.md")?)?;
    let fingerprint = &structure.outline.nodes[1].fingerprint;
    project.write(
        ".ardent/views/README.md/@tags.yaml",
        &format!(
            r#"schema: 1
entries:
- id: 4k2m9qx7tb
  anchor: {{path: 'README.md#One', fingerprint: '{fingerprint}', status: confirmed}}
  properties: {{priority: {{type: integer, formula: 'node.name == "One" ? 3 : 1 / 0'}}}}
  fields: {{}}
  requires: [self.priority]
"#
        ),
    )?;
    project.sync()?.assert_success();
    for mode in ["preview", "run"] {
        let result = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args([
                "action",
                mode,
                "README.md#One",
                "set-property",
                "name",
                "New",
            ])
            .current_dir(project.root())
            .output()?;
        let error = String::from_utf8(result.stderr)?;
        assert!(result.status.success(), "{error}");
        let expected = if mode == "preview" {
            "# One\n"
        } else {
            "# New\n"
        };
        assert_eq!(fs::read_to_string(project.path("README.md"))?, expected);
    }
    let report = project.sync()?;
    report.assert_success();
    let warnings = report.stderr();
    assert!(
        warnings.contains("self.priority: Division by zero"),
        "{warnings}"
    );
    assert!(!warnings.contains("4k2m9qx7tb"), "{warnings}");
    Ok(())
}

#[test]
fn a_tag_child_restriction_stays_on_that_child_when_source_fingerprints_match() -> TestResult {
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {rust: {}}\ntag-definitions: {review: {color: '#112233', children: [comment]}}\n",
    )?;
    for file in ["local.rs", "remote.rs"] {
        project.write(file, "fn checked<T>() {}\n")?;
    }
    project.write(
        ".ardent/views/local.rs/@tags.yaml",
        "schema: 1
entries:
- anchor: {path: 'local.rs#fn checked', fingerprint: '0000000000000000', status: confirmed}
  fields: {tags: [review]}
- anchor: {path: 'local.rs#fn checked/comment', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}
  fields: {disabled-actions: [set-property system.root.name]}
",
    )?;
    project.sync()?.assert_success();
    for file in ["local.rs", "remote.rs"] {
        let target = format!("{file}#fn checked/generic-params/T");
        let action = |args: &[&str]| {
            common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
                .arg("action")
                .args(args)
                .current_dir(project.root())
                .output()
        };
        let offered = action(&["list", &target])?;
        assert!(
            offered.status.success(),
            "{}",
            String::from_utf8_lossy(&offered.stderr)
        );
        assert!(
            String::from_utf8(offered.stdout)?
                .contains(&format!("set-property name <value> on {target}"))
        );
        let applied = action(&["run", &target, "set-property", "name", "U"])?;
        assert!(
            applied.status.success(),
            "{}",
            String::from_utf8_lossy(&applied.stderr)
        );
        assert_eq!(
            fs::read_to_string(project.path(file))?,
            "fn checked<U>() {}\n"
        );
    }
    Ok(())
}

#[test]
fn edit_function_properties_incrementally_through_the_project_host() -> TestResult {
    let project = Project::new()?;
    let file = "src/engine.rs";
    let parent = "src/engine.rs#impl Engine";
    project.write(file, "impl Engine {}\n")?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let pending = action(&["preview", parent, "create-node", "rust.fn"])?;
    assert!(
        pending.status.success(),
        "{}",
        String::from_utf8_lossy(&pending.stderr)
    );
    let pending: serde_json::Value = serde_json::from_slice(&pending.stdout)?;
    assert_eq!(pending["status"], "outstanding");
    let name = &pending["properties"][0];
    assert_eq!(name["declaration"], "system.root.name");
    let scope = pending["scope"].as_str().expect("scope");
    assert_eq!(name["input"], "name");
    let ready = action(&[
        "preview",
        parent,
        "--scope",
        scope,
        "create-node",
        "rust.fn",
        "--name",
        "reset",
    ])?;
    assert!(
        ready.status.success(),
        "{}",
        String::from_utf8_lossy(&ready.stderr)
    );
    let ready: serde_json::Value = serde_json::from_slice(&ready.stdout)?;
    assert_eq!(ready["status"], "complete");
    assert!(
        !action(&[
            "run",
            parent,
            "--scope",
            scope,
            "--digest",
            "different",
            "create-node",
            "rust.fn",
            "--name",
            "reset"
        ])?
        .status
        .success()
    );
    assert_eq!(fs::read_to_string(project.path(file))?, "impl Engine {}\n");
    let created = action(&[
        "run",
        parent,
        "--scope",
        scope,
        "--digest",
        ready["digest"].as_str().expect("digest"),
        "create-node",
        "rust.fn",
        "--name",
        "reset",
    ])?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let function = String::from_utf8(created.stdout)?.trim().to_owned();
    let legacy = action(&["run", &function, "set", "return-type", "u32"])?;
    assert!(!legacy.status.success());
    assert!(String::from_utf8_lossy(&legacy.stderr).contains("unrecognized subcommand"));
    let listed = action(&["list", "--with-revision", &function])?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let actions = String::from_utf8(listed.stdout)?;
    assert!(actions.contains(&format!("set-property return-type <value> on {function}")));
    assert!(actions.contains(&format!("set-property visibility <value> on {function}")));
    let revision = actions
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("revision "))
        .expect("revision");
    let guarded = action(&[
        "run",
        "--revision",
        revision,
        &function,
        "set-property",
        "return-type",
        "u32",
    ])?;
    assert!(
        guarded.status.success(),
        "{}",
        String::from_utf8_lossy(&guarded.stderr)
    );
    assert_eq!(String::from_utf8(guarded.stdout)?.trim(), function);
    let before = fs::read(project.path(file))?;
    for (node, args) in [
        (function.as_str(), ["set-property", "visibility", "pub"]),
        (parent, ["create-node", "rust.fn", "--name=stale"]),
    ] {
        let rejected = action(&[
            "run",
            "--revision",
            revision,
            node,
            args[0],
            args[1],
            args[2],
        ])?;
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("Source changed"));
        assert_eq!(fs::read(project.path(file))?, before);
    }
    for (node, property, value) in [
        (function.as_str(), "visibility", "pub"),
        (function.as_str(), "visibility", "pub(crate)"),
        (function.as_str(), "return-type", "Result<u32, E>"),
    ] {
        let out = action(&["run", node, "set-property", property, value])?;
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(String::from_utf8(out.stdout)?.trim(), node);
    }
    let bytes = fs::read(project.path(file))?;
    assert!(String::from_utf8_lossy(&bytes).contains("pub(crate) fn reset() -> Result<u32, E> {}"));
    for (node, property, value) in [
        (&function, "declared-type", "u32"),
        (&format!("{function}/return"), "return-type", "u32"),
        (&function, "return-type", "u32; fn other()"),
    ] {
        assert!(
            !action(&["run", node, "set-property", property, value])?
                .status
                .success()
        );
        assert_eq!(fs::read(project.path(file))?, bytes);
    }
    project.write(file, "pub(crate)fn reset<T>() -> (u8)where T: Copy { 0 }\n")?;
    let node = "src/engine.rs#fn reset";
    for (property, value) in [
        ("visibility", "pub"),
        ("return-type", "u32"),
        (
            "return-type",
            "[u8; { const fn count() -> usize { 4 } count() }]",
        ),
        ("return-type", "u8"),
    ] {
        let result = action(&["run", node, "set-property", property, value])?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        "pub fn reset<T>() -> u8 where T: Copy { 0 }\n"
    );
    Ok(())
}

#[test]
fn edits_the_visibility_inherited_by_the_gauge_static() -> TestResult {
    let project = Project::new()?;
    let file = "gauge.rs";
    let source = include_str!("../../../../examples/rust/gauge.rs");
    project.write(file, source)?;
    let target = "gauge.rs#mod gauge/static EAST_LADDER";
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let list = action(&["list", target])?;
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    assert!(
        String::from_utf8(list.stdout)?
            .contains(&format!("set-property visibility <value> on {target}"))
    );
    let changed = action(&["run", target, "set-property", "visibility", "pub(crate)"])?;
    assert!(
        changed.status.success(),
        "{}",
        String::from_utf8_lossy(&changed.stderr)
    );
    assert_eq!(String::from_utf8(changed.stdout)?.trim(), target);
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        source.replace("pub static EAST_LADDER", "pub(crate) static EAST_LADDER")
    );
    Ok(())
}

#[test]
fn edit_a_parameter_and_a_body_through_revision_bound_actions() -> TestResult {
    let project = Project::new()?;
    let file = "src/example.rs";
    let parameter = "src/example.rs#fn sample/params/old";
    let body = "src/example.rs#fn sample/body";
    let initial = "fn sample(old: u8, kept: u8) {}\nfn untouched() {}\n";
    project.write(file, initial)?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let list = action(&["list", "--with-revision", parameter])?;
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let listing = String::from_utf8(list.stdout)?;
    assert!(listing.contains("set-property name <value>"));
    assert!(listing.contains("parameter identifier"));
    let revision = listing
        .lines()
        .find_map(|s| s.strip_prefix("revision "))
        .expect("revision");
    let conflict = action(&["run", parameter, "set-property", "name", "kept"])?;
    assert!(!conflict.status.success());
    assert_eq!(fs::read_to_string(project.path(file))?, initial);
    let renamed = action(&[
        "run",
        "--revision",
        revision,
        parameter,
        "set-property",
        "name",
        "new_name",
    ])?;
    assert!(
        renamed.status.success(),
        "{}",
        String::from_utf8_lossy(&renamed.stderr)
    );
    assert_eq!(
        String::from_utf8(renamed.stdout)?.trim(),
        "src/example.rs#fn sample/params/new_name"
    );
    assert!(
        !action(&[
            "run",
            "--revision",
            revision,
            body,
            "set-property",
            "content",
            "stale"
        ])?
        .status
        .success()
    );
    let offered = action(&["list", body])?;
    assert!(offered.status.success());
    let offered = String::from_utf8(offered.stdout)?;
    assert!(
        offered.contains("set-property content <value>"),
        "{offered}"
    );
    assert!(!offered.contains("edit-contents") && !offered.contains("set-contents"));
    for alias in ["set-content", "edit-contents", "set-contents"] {
        let preview = action(&["preview", body, alias, "42"])?;
        assert!(
            !preview.status.success(),
            "{alias}: {}",
            String::from_utf8_lossy(&preview.stderr)
        );
    }
    let text = "\n    fn nested() {}\n    let x = 1;\n";
    let changed = action(&["run", body, "set-property", "system.node.content", text])?;
    assert!(
        changed.status.success(),
        "{}",
        String::from_utf8_lossy(&changed.stderr)
    );
    assert_eq!(String::from_utf8(changed.stdout)?.trim(), body);
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        format!("fn sample(new_name: u8, kept: u8) {{{text}}}\nfn untouched() {{}}\n")
    );
    let cleared = action(&["run", body, "set-property", "content", ""])?;
    assert!(
        cleared.status.success(),
        "{}",
        String::from_utf8_lossy(&cleared.stderr)
    );
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        initial.replace("old:", "new_name:")
    );
    Ok(())
}

#[test]
fn disabling_an_instance_action_hides_its_offer_and_blocks_direct_writes() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fmt::Write;

    let project = Project::new()?;
    let file = "engine.rs";
    let source = "impl Engine { fn reset(n: u32) {} fn stop() {} }\n";
    project.write(file, source)?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure(file)?)?;
    let mut tag_view = String::from("schema: 1\nentries:\n");
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "engine.rs#impl Engine",
            "create rust.fn",
            &["create-node", "rust.fn", "--name=unexpected"],
        ),
        (
            "engine.rs#impl Engine/fn reset",
            "set rust.fn.visibility",
            &["set-property", "visibility", "pub"],
        ),
        (
            "engine.rs#impl Engine/fn reset/params/n",
            "set-property system.root.name",
            &["set-property", "name", "unexpected"],
        ),
        (
            "engine.rs#impl Engine/fn reset/body",
            "edit-contents",
            &["set-property", "content", "42"],
        ),
    ];
    for &(path, key, _) in cases {
        let node = structure
            .outline
            .nodes
            .iter()
            .find(|node| node.path == path)
            .expect("fixture node");
        writeln!(
            tag_view,
            "  - anchor: {{path: '{path}', fingerprint: '{}', status: confirmed}}\n    fields: {{disabled-actions: ['{key}']}}",
            node.fingerprint
        )?;
    }
    project.write(".ardent/views/engine.rs/@tags.yaml", &tag_view)?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    for &(path, _, args) in cases {
        let listed = action(&["list", path])?;
        assert!(
            listed.status.success(),
            "{}",
            String::from_utf8_lossy(&listed.stderr)
        );
        let offered = String::from_utf8(listed.stdout)?;
        let verb = args[..args.len() - 1].join(" ");
        assert!(
            !offered.lines().any(|offer| offer.starts_with(&verb)),
            "{offered}"
        );
        let mut run = vec!["run", path];
        run.extend_from_slice(args);
        let rejected = action(&run)?;
        assert!(!rejected.status.success(), "{path} allowed {args:?}");
    }
    let sibling = action(&["list", "engine.rs#impl Engine/fn stop"])?;
    assert!(sibling.status.success());
    assert!(String::from_utf8(sibling.stdout)?.contains("set-property visibility <value>"));
    assert_eq!(fs::read_to_string(project.path(file))?, source);

    let sidecar = ".ardent/views/engine.rs/@tags.yaml";
    let mut view = ardent_core::view::ViewFile::from_yaml(&tag_view)?;
    view.entries
        .retain(|entry| entry.anchor.link.path == "engine.rs#impl Engine/fn reset");
    project.write(sidecar, &ardent_core::yaml::to_string(&view)?)?;
    let renamed = source.replace(
        "fn reset(n: u32) {}",
        "fn first(n: u32) {} fn second(n: u32) {}",
    );
    project.write(file, &renamed)?;
    project.write("other.rs", "impl Engine { fn third(n: u32) {} }\n")?;
    project.sync()?.assert_success();
    let read_entry = || -> Result<_, Box<dyn std::error::Error>> {
        let view =
            ardent_core::view::ViewFile::from_yaml(&fs::read_to_string(project.path(sidecar))?)?;
        Ok(view
            .entries
            .into_iter()
            .next()
            .expect("pending restriction"))
    };
    let candidates = [
        "engine.rs#impl Engine/fn first",
        "engine.rs#impl Engine/fn second",
        "other.rs#impl Engine/fn third",
    ];
    let entry = read_entry()?;
    assert_eq!(
        entry.anchor.link.status,
        ardent_core::view::Status::Unconfirmed
    );
    assert_eq!(
        entry
            .disabled_action_candidates
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        candidates
    );

    let edited = renamed
        .replace("first(n: u32)", "first(n: u8)")
        .replace("second(n: u32)", "second(n: u16)");
    project.write(file, &edited)?;
    let other = "impl Engine { fn third(n: u64) {} fn later(n: u32) {} }\n";
    project.write("other.rs", other)?;
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    let offered = |candidate: &str| -> Result<bool, Box<dyn std::error::Error>> {
        let listed = action(&["list", candidate])?;
        assert!(
            listed.status.success(),
            "{}",
            String::from_utf8_lossy(&listed.stderr)
        );
        Ok(String::from_utf8(listed.stdout)?.contains("set-property visibility <value>"))
    };
    for candidate in candidates {
        assert!(
            !offered(candidate)?,
            "{candidate} regained its disabled action"
        );
    }
    assert!(offered("other.rs#impl Engine/fn later")?);
    project.sync()?.assert_success();
    project.sync()?.assert_success();
    assert_eq!(
        read_entry()?.disabled_action_candidates,
        entry.disabled_action_candidates
    );
    for candidate in candidates {
        let rejected = action(&["run", candidate, "set-property", "visibility", "pub"])?;
        assert!(
            !rejected.status.success(),
            "{candidate} regained its disabled action"
        );
    }
    assert_eq!(fs::read_to_string(project.path(file))?, edited);
    assert_eq!(fs::read_to_string(project.path("other.rs"))?, other);

    let mut view =
        ardent_core::view::ViewFile::from_yaml(&fs::read_to_string(project.path(sidecar))?)?;
    let link = &mut view.entries[0].anchor.link;
    link.status = ardent_core::view::Status::Confirmed;
    link.was = None;
    let confirmed = link.path.clone();
    project.write(sidecar, &ardent_core::yaml::to_string(&view)?)?;
    project.sync()?.assert_success();
    assert!(read_entry()?.disabled_action_candidates.is_empty());
    for candidate in candidates {
        assert_eq!(offered(candidate)?, candidate != confirmed);
    }
    Ok(())
}

#[test]
fn edit_a_receiver_and_a_binding_through_their_property_actions() -> TestResult {
    let project = Project::new()?;
    let file = "gauge.rs";
    let args = "gauge.rs#impl Gauge/fn observe/params";
    let receiver = format!("{args}/self");
    let binding = format!("{args}/buffer");
    let source = |receiver: &str, binding: &str| {
        format!(
            "impl Gauge {{ fn observe<'a>(#[cfg(test)] {receiver}, {binding}: &mut Vec<u8>) {{ self.log(buffer); }} }}\n"
        )
    };
    project.write(file, &source("&self", "buffer"))?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let offers = action(&["list", &receiver])?;
    assert!(
        offers.status.success(),
        "{}",
        String::from_utf8_lossy(&offers.stderr)
    );
    let offers = String::from_utf8(offers.stdout)?;
    assert!(offers.contains(&format!("set-property receiver-form <value> on {receiver}")));
    assert!(
        !offers.contains("set-property name") && !offers.contains("set-property binding-mutable")
    );
    let set = |path: &str, property: &str, value: &str| -> TestResult {
        let saved = action(&["run", path, "set-property", property, value])?;
        assert!(
            saved.status.success(),
            "{}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert_eq!(String::from_utf8(saved.stdout)?.trim(), path);
        Ok(())
    };
    for form in [
        "self",
        "mut self",
        "&mut self",
        "&'a mut self",
        "self: Box<[Self; { fn inside() {} 1 }]>",
        "self: Box<Self>",
    ] {
        set(&receiver, "receiver-form", form)?;
        assert_eq!(
            fs::read_to_string(project.path(file))?,
            source(form, "buffer")
        );
    }
    for (enabled, spelling) in [("true", "mut buffer"), ("false", "buffer")] {
        set(&binding, "binding-mutable", enabled)?;
        assert_eq!(
            fs::read_to_string(project.path(file))?,
            source("self: Box<Self>", spelling)
        );
    }
    for (path, property, invalid) in [
        (&receiver, "receiver-form", "&self, other: u8"),
        (&receiver, "name", "this"),
        (&receiver, "binding-mutable", "true"),
        (&binding, "binding-mutable", "mut"),
        (&binding, "receiver-form", "self"),
    ] {
        assert!(
            !action(&["run", path, "set-property", property, invalid])?
                .status
                .success()
        );
    }
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        source("self: Box<Self>", "buffer")
    );
    Ok(())
}

#[test]
fn create_then_check_a_markdown_task_and_keep_heading_depth() -> TestResult {
    let project = Project::new()?;
    let file = "notes.md";
    let heading = "notes.md#Notes";
    let list = "notes.md#Notes/list.1";
    let before = "## Notes\r\n\r\n- Existing\r\n";
    project.write(file, before)?;
    project.write(".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {color: '#123456', actions: [[set-property, markdown.heading.level]]}\n")?;
    project.write(".ardent/views/notes.md/@tags.yaml",
        "schema: 1\nentries:\n- anchor: {path: 'notes.md#Notes', fingerprint: '0000000000000000', status: confirmed}\n  fields: {tags: [review]}\n")?;
    let run = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let result = run(&[
        "run",
        list,
        "create-node",
        "markdown.checkbox",
        "--content",
        "Send notes",
    ])?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let path = String::from_utf8(result.stdout)?.trim().to_owned();
    assert_eq!(path, format!("{list}/item.2"));
    for (requested, marker) in [("true", "[x]"), ("false", "[ ]")] {
        let saved = run(&["run", &path, "set-property", "checked", requested])?;
        assert!(
            saved.status.success(),
            "{}",
            String::from_utf8_lossy(&saved.stderr)
        );
        assert_eq!(String::from_utf8(saved.stdout)?.trim(), path);
        assert_eq!(
            fs::read_to_string(project.path(file))?,
            format!("{before}- {marker} Send notes\r\n")
        );
    }
    let before = fs::read(project.path(file))?;
    assert!(
        !run(&["run", heading, "set-property", "level", "1"])?
            .status
            .success()
    );
    assert_eq!(fs::read(project.path(file))?, before);
    let renamed = run(&["run", heading, "set-property", "name", "Tasks"])?;
    assert!(
        renamed.status.success(),
        "{}",
        String::from_utf8_lossy(&renamed.stderr)
    );
    assert_eq!(String::from_utf8(renamed.stdout)?.trim(), "notes.md#Tasks");
    assert_eq!(
        fs::read_to_string(project.path(file))?,
        "## Tasks\r\n\r\n- Existing\r\n- [ ] Send notes\r\n"
    );
    Ok(())
}

#[test]
fn edit_yaml_scalars_and_refuse_containers_and_aliases() -> TestResult {
    let dir = common::temp_dir()?;
    common::create_project(dir.path(), &["yaml"])?;
    let path = dir.path().join("services.yaml");
    let source = "services:\n  - port: 8080 # public\n    name: \"api\"\n    ports: [80]\nempty: {}\ndefaults: &cfg [80]\nshared: *cfg\n";
    fs::write(&path, source)?;
    let action = |args: &[&str]| {
        common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(dir.path())
            .output()
    };
    let port = "services.yaml#services/item.1/port";
    let preview = action(&["preview", port, "set-property", "content", "9090"])?;
    assert!(
        preview.status.success(),
        "{}",
        String::from_utf8_lossy(&preview.stderr)
    );
    assert_eq!(fs::read_to_string(&path)?, source);
    for (target, value) in [
        (port, "9090"),
        ("services.yaml#services/item.1/name", "web \"v2\""),
        ("services.yaml#services/item.1/ports/item.1", "443"),
    ] {
        let result = action(&["run", target, "set-property", "system.node.content", value])?;
        assert!(
            result.status.success(),
            "{target}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let saved = fs::read_to_string(&path)?;
    assert_eq!(
        saved,
        source
            .replace("8080", "9090")
            .replace("api", r#"web \"v2\""#)
            .replace("ports: [80]", "ports: [443]")
    );
    for target in ["services", "services/item.1", "empty", "shared"] {
        let target = format!("services.yaml#{target}");
        let list = action(&["list", &target])?;
        assert!(list.status.success());
        assert!(!String::from_utf8(list.stdout)?.contains("set-property content "));
        assert!(
            !action(&["run", &target, "set-property", "content", "x"])?
                .status
                .success()
        );
    }
    assert_eq!(fs::read_to_string(&path)?, saved);
    for eol in ["\n", "\r\n", "\r"] {
        for style in ["|", ">"] {
            fs::write(&path, format!("k: {style}{eol}  old{eol}next: keep{eol}"))?;
            for value in ["new", "new\n"] {
                let result = action(&["run", "services.yaml#k", "set-property", "content", value])?;
                assert!(
                    result.status.success(),
                    "{}",
                    String::from_utf8_lossy(&result.stderr)
                );
                assert!(
                    fs::read_to_string(&path)?.ends_with(&format!("  new{eol}next: keep{eol}"))
                );
            }
        }
        fs::write(&path, format!("k: | # retain{eol}  previous"))?;
        let result = action(&["run", "services.yaml#k", "set-property", "content", "a\n\n"])?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert_eq!(
            fs::read_to_string(&path)?,
            format!("k: |+ # retain{eol}  a{eol}{eol}")
        );
    }
    Ok(())
}

#[test]
fn renaming_one_repeated_heading_preserves_the_other_section_and_its_links() -> TestResult {
    for (selected, other) in [(1, 2), (2, 1)] {
        let project = Project::new()?;
        let source = "# Plan\n\nOne\n\n# Plan\n\nTwo\n";
        project.write("notes.md", source)?;
        let view = ".ardent/views/notes.md/comments.yaml";
        project.write(view,&format!(
            "schema: 1\nentries:\n  - anchor: {{path: 'notes.md#Plan.{other}/paragraph.1', fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{text: 'See @[notes.md#Plan.{selected}]'}}\n"
        ))?;
        project.sync()?.assert_success();
        let result = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(project.root())
            .args([
                "action",
                "run",
                &format!("notes.md#Plan.{selected}"),
                "set-property",
                "name",
                "Design",
            ])
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let expected = if selected == 1 {
            source.replacen("Plan", "Design", 1)
        } else {
            source.replace("Plan\n\nTwo", "Design\n\nTwo")
        };
        assert_eq!(fs::read_to_string(project.path("notes.md"))?, expected);
        project.sync()?.assert_success();
        let saved = fs::read_to_string(project.path(view))?;
        assert!(
            saved.contains("notes.md#Plan/paragraph.1") && saved.contains("@[notes.md#Design]"),
            "{saved}"
        );
    }
    Ok(())
}
