use super::{Project, SPEC_STRUCTURE, TestResult, snapshot, without_example_values};

#[path = "yaml_release.rs"]
mod yaml_release;

#[path = "reorder.rs"]
mod reorder;

#[path = "deletion.rs"]
mod deletion;

#[path = "action_writes.rs"]
mod action_writes;

#[path = "action_properties.rs"]
mod action_properties;

#[path = "reorder_views.rs"]
mod reorder_views;

#[path = "stored_creation.rs"]
mod stored_creation;

#[test]
fn packaged_format_tags_list_every_granted_property_and_child_type() -> TestResult {
    use ardent_core::tags::{ActionVerb, TagDefinitions};
    use ardent_format::FormatPlugin;
    use std::collections::BTreeSet;

    let project = crate::common::temp_dir()?;
    let formats = ["rust", "markdown", "yaml"];
    crate::common::create_project(project.path(), &formats)?;
    for format in formats {
        let mut plugin =
            FormatPlugin::load(&project.path().join(".ardent"), format)?.ok_or("missing format")?;
        let tags = plugin.tag_definitions()?;
        let mut definitions = TagDefinitions::default();
        definitions.resolve_formats(tags.clone(), Default::default())?;
        if matches!(format, "markdown" | "yaml") {
            for (id, property) in [
                ("utils.li", "utils.li.index"),
                ("utils.labeled", "utils.labeled.key-value"),
            ] {
                assert!(
                    !tags.contains_key(id),
                    "{format} supplies its own copy of {id}"
                );
                let mixin = definitions.inspect_tag(id).ok_or("missing mixin")?;
                assert_eq!(mixin.type_tag.as_deref(), Some("system.tag"), "{id}");
                assert!(mixin.properties.iter().any(|key| key == property), "{id}");
            }
            let item = format!("{format}.item");
            assert!(definitions.matches_tag(&item, &[], "utils.li"));
        }
        for id in tags.keys() {
            let tag = definitions.inspect_tag(id).ok_or("missing tag")?;
            let is_node = !matches!(
                id.as_str(),
                "rust.vis-item" | "rust.rename" | "lsp.rename" | "rust.move" | "lsp.move"
            );
            assert_eq!(
                tag.type_tag.as_deref(),
                Some(match id.as_str() {
                    "rust.rename" => "lsp.rename",
                    "rust.move" => "lsp.move",
                    "lsp.rename" | "lsp.move" => "system.action",
                    "rust.vis-item" => "system.tag",
                    _ => "system.node",
                }),
                "{id}"
            );
            for key in [
                "system.node.label",
                "system.node.content",
                "system.node.edit-action",
                ardent_core::tags::SOURCE_RANGE,
            ] {
                assert_eq!(
                    tag.properties.iter().any(|k| k == key),
                    is_node,
                    "{id}: {key}"
                );
            }
            assert!(tag.properties.iter().any(|k| k == "system.tag.actions"));
            let actions = tag.actions;
            let mut expected =
                BTreeSet::from([("set-property", "system.root.name", "system.root")]);
            if is_node {
                expected.extend([
                    ("move-node", "subtree", "system.node"),
                    ("delete-node", "subtree", "system.node"),
                ]);
            }
            for (owner, tag) in &tags {
                if definitions.is_format_type(id, owner) {
                    expected.extend(
                        tag.actions
                            .iter()
                            .map(|g| ("create-node", g.child_type(), owner.as_str())),
                    );
                    expected.extend(
                        tag.set_properties
                            .iter()
                            .map(|p| ("set-property", p.as_str(), owner.as_str())),
                    );
                    expected.extend(
                        tag.workspace_actions
                            .iter()
                            .map(|action| ("workspace", action.as_str(), owner.as_str())),
                    );
                }
            }
            let mut actual = BTreeSet::new();
            for action in &actions {
                let verb = match action.verb {
                    ActionVerb::CreateNode => "create-node",
                    ActionVerb::MoveNode => "move-node",
                    ActionVerb::DeleteNode => "delete-node",
                    ActionVerb::SetProperty => "set-property",
                    ActionVerb::Workspace => "workspace",
                    _ => continue,
                };
                for owner in &action.granted_by {
                    assert!(
                        actual.insert((verb, action.target.as_str(), owner.as_str())),
                        "{id}: duplicate grant"
                    );
                }
            }
            assert_eq!(actual, expected, "{id}");
        }
    }
    Ok(())
}

#[test]
fn rust_unset_ranges_preserve_adjacent_keywords_and_comments() -> TestResult {
    use ardent_format::FormatPlugin;
    let project = Project::new()?;
    let mut plugin =
        FormatPlugin::load(&project.path(".ardent"), "rust")?.ok_or("missing Rust format")?;
    let source = b"pub async fn f() -> bool { true }\nfn g() -> /* keep */ bool { true }";
    let outline = plugin.outline("a.rs", source)?;
    let offers = plugin.property_unsets(source, &outline)?;
    let mut actual = Vec::new();
    for ((_, key), unset) in offers {
        actual.push((key, &source[unset.removal], &source[unset.value]));
    }
    assert_eq!(
        actual,
        [
            (
                "rust.fn.return-type".into(),
                b" -> bool".as_slice(),
                b"bool".as_slice()
            ),
            (
                "rust.vis-item.visibility".into(),
                b"pub ".as_slice(),
                b"pub".as_slice()
            ),
        ]
    );
    Ok(())
}

#[test]
fn format_namespace_governs_catalog_outline_and_source_action_revisions() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;

    let project = Project::new()?;
    let file = "tasks.md";
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {tags: [markdown.checkbox], color: '#112233'}}\n";
    project.write(".ardent/config.yaml", config)?;
    project.write(file, "- [ ] Submit\n")?;
    project.sync()?.assert_success();
    let before = Structure::from_yaml(&project.structure(file)?)?;
    let checkbox = &before
        .outline
        .nodes
        .iter()
        .find(|node| node.type_tag == "markdown.checkbox")
        .ok_or("missing checkbox")?
        .path;
    let action = |args: &[&str]| {
        super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let listed = action(&["list", checkbox, "--with-revision"])?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let before_list = String::from_utf8(listed.stdout)?;
    let revision = before_list
        .lines()
        .find_map(|line| line.strip_prefix("revision "))
        .ok_or("missing revision")?;

    let manifest = ".ardent/plugins/markdown/plugin.yaml";
    let original = fs::read_to_string(project.path(manifest))?;
    project.write(
        manifest,
        &original.replace("namespace: \"markdown\"", "namespace: prose"),
    )?;
    project.write(
        ".ardent/config.yaml",
        &config.replace("markdown.checkbox", "prose.checkbox"),
    )?;
    project.sync()?.assert_success();
    let after = Structure::from_yaml(&project.structure(file)?)?;
    assert_eq!(after.stamp, before.stamp);
    assert_eq!(after.outline.format_namespace(), Some("prose"));
    assert!(
        after
            .outline
            .nodes
            .iter()
            .any(|node| node.path == *checkbox && node.type_tag == "prose.checkbox")
    );
    assert_ne!(before.action_revision(), after.action_revision());
    let cache = fs::read_to_string(project.path(".ardent/cache/verified/tags/markdown.yaml"))?;
    assert!(cache.contains("prose.checkbox"));
    let refused = action(&[
        "run",
        checkbox,
        "--revision",
        revision,
        "set-property",
        "prose.checkbox.checked",
        "true",
    ])?;
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("Review the action again"));
    assert_eq!(fs::read_to_string(project.path(file))?, "- [ ] Submit\n");
    let updated = action(&[
        "run",
        checkbox,
        "set-property",
        "prose.checkbox.checked",
        "true",
    ])?;
    assert!(
        updated.status.success(),
        "{}",
        String::from_utf8_lossy(&updated.stderr)
    );
    assert_eq!(fs::read_to_string(project.path(file))?, "- [x] Submit\n");
    Ok(())
}

#[test]
fn shared_scanner_namespace_checks_implicit_kinds_even_with_package_commands() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    project.install_probe()?;
    let probe_manifest = ".ardent/plugins/probe/plugin.yaml";
    let original = fs::read_to_string(project.path(probe_manifest))?;
    project.write(probe_manifest, &(original +
        "\nnamespace: markdown\nlanguage-server:\n  language: probe\n  executable: probe-server\n  commands:\n    rename: {base: lsp.rename, granted-by: [file]}\n"))?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}, probe: {}}\n",
    )?;
    project.write("a.probe", "first")?;
    project.write("b.probe", "second")?;
    project.sync()?.assert_success();

    // Model a scanner that declares one structural type and emits a second kind implicitly.
    let cache_path = project.path(".ardent/cache/verified/tags/probe.yaml");
    let mut cache: serde_json::Value =
        ardent_core::yaml::read(&fs::read_to_string(&cache_path)?, 1)?;
    cache["declarations"]["markdown.declared-only"] =
        serde_json::to_value(ardent_core::tags::FormatTag::default())?;
    fs::write(cache_path, ardent_core::yaml::to_string(&cache)?)?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {markdown: {}, probe: {}}\ntag-definitions: {custom: {tags: [markdown.declared-only]}}\n")?;
    project.sync()?.assert_success();

    let markdown_manifest = ".ardent/plugins/markdown/plugin.yaml";
    let original = fs::read_to_string(project.path(markdown_manifest))?;
    project.write(markdown_manifest, &(original +
        "\nlanguage-server:\n  language: markdown\n  executable: markdown-server\n  commands:\n    text: {base: lsp.rename, granted-by: [heading]}\n"))?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    for part in ["markdown.text", "\"markdown\"", "\"probe\""] {
        assert!(result.stderr().contains(part), "{}", result.stderr());
    }
    Ok(())
}

#[test]
fn shared_namespace_collision_names_both_packages_and_preserves_view_data() -> TestResult {
    use std::fs;

    let project = Project::new()?;
    install_task(&project)?;
    let manifest = ".ardent/plugins/markdown-task/plugin.yaml";
    let text = fs::read_to_string(project.path(manifest))?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-definitions: {review: {tags: [markdown.task], color: '#123456'}}
",
    )?;
    project.sync()?.assert_success();
    let entry = ".ardent/views/README.md/markdown-task.yaml";
    let original = "schema: 1
entries: []
";
    project.write(entry, original)?;
    project.write(manifest, &text.replace("\"task\":", "\"checkbox\":"))?;
    let bad = project.sync()?;
    assert_eq!(bad.code(), Some(1));
    for part in ["markdown.checkbox", "\"markdown-task\"", "\"markdown\""] {
        assert!(bad.stderr().contains(part), "{}", bad.stderr());
    }
    assert_eq!(fs::read_to_string(project.path(entry))?, original);
    Ok(())
}

#[test]
fn unavailable_cached_owner_blocks_discovery_and_create() -> TestResult {
    let project = Project::new()?;
    let source = "impl Engine {}\n";
    project.write("engine.md", source)?;
    assert_eq!(project.sync()?.code(), Some(0));
    let cached = project.structure("engine.md")?;
    project.write(".ardent/plugins/markdown/plugin.yaml", "invalid: [")?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}, rust: {files: ['*.md']}}\n",
    )?;
    let parent = "engine.md#impl Engine";
    for args in [
        vec!["list", parent],
        vec!["run", parent, "create-node", "rust.fn", "--name", "reset"],
    ] {
        let output = super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()?;
        assert!(!output.status.success());
        assert!(String::from_utf8(output.stderr)?.contains("format plugin is unavailable"));
        assert!(output.stdout.is_empty());
        assert_eq!(std::fs::read_to_string(project.path("engine.md"))?, source);
        assert_eq!(project.structure("engine.md")?, cached);
    }
    Ok(())
}

#[test]
fn create_a_free_function_in_an_example_module() -> TestResult {
    let project = Project::new()?;
    let source = include_str!("../../../../examples/rust/gauge.rs");
    let file = "gauge.rs";
    let parent = "gauge.rs#mod gauge";
    project.write(file, source)?;
    let action = |args: &[&str]| {
        super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let listed = action(&["list", parent])?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let visibility = format!(
        "set-property visibility <value> on {parent} (One written Rust visibility modifier, such as pub or pub(crate))"
    );
    let name = format!("set-property name <value> on {parent} (One Rust identifier)");
    let delete = format!("delete-node on {parent} (this node and all its descendants)");
    let output = String::from_utf8(listed.stdout)?;
    for expected in [
        "create-node rust.fn",
        visibility.as_str(),
        name.as_str(),
        delete.as_str(),
    ] {
        assert!(output.lines().any(|line| line == expected), "{output}");
    }
    let clash = action(&[
        "run",
        parent,
        "create-node",
        "rust.fn",
        "--name",
        "EAST_LADDER",
    ])?;
    assert!(!clash.status.success());
    assert_eq!(std::fs::read_to_string(project.path(file))?, source);
    let created = action(&[
        "run",
        parent,
        "create-node",
        "rust.fn",
        "--name",
        "calibrate",
    ])?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    assert_eq!(
        String::from_utf8(created.stdout)?.trim(),
        "gauge.rs#mod gauge/fn calibrate"
    );
    let module = source
        .find("pub mod gauge {")
        .ok_or("missing gauge module")?;
    let (before, gauge) = source.split_at(module);
    let expected = gauge.replacen("\n}\n", "\n    fn calibrate() {}\n}\n", 1);
    assert_eq!(
        std::fs::read_to_string(project.path(file))?,
        format!("{before}{expected}")
    );

    project.write(file, "mod gauge;\n")?;
    let listed = action(&["list", parent])?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    let output = String::from_utf8(listed.stdout)?;
    assert!(!output.contains("create-node rust.fn"), "{output}");
    for expected in [visibility, name, delete] {
        assert!(output.lines().any(|line| line == expected), "{output}");
    }
    assert!(
        !action(&[
            "run",
            parent,
            "create-node",
            "rust.fn",
            "--name",
            "calibrate"
        ])?
        .status
        .success()
    );
    assert_eq!(std::fs::read_to_string(project.path(file))?, "mod gauge;\n");
    Ok(())
}

#[test]
fn create_a_named_function_without_a_terminal() -> TestResult {
    let project = Project::new()?;
    let file = "src/engine#1.rs";
    let parent = r"src/engine\#1.rs#impl Engine";
    let other = r"src/engine\#1.rs#impl Default for Engine";
    let original = "impl Default for Engine {}\nimpl Engine {}\n";
    project.write(file, original)?;
    let action = |args: &[&str]| {
        super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .stdin(std::process::Stdio::null())
            .output()
    };
    let stored = ".ardent/views/docs/spec.md/@tags.yaml";
    let view = "schema: 1\nentries: []\n";
    project.write(stored, view)?;
    let list = action(&["list", parent])?;
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let output = String::from_utf8(list.stdout)?;
    assert!(
        output.lines().any(|line| line == "create-node rust.fn"),
        "{output}"
    );
    assert!(
        output.contains(&format!(
            "delete-node on {parent} (this node and all its descendants)"
        )),
        "{output}"
    );
    assert!(!project.structure_path(file).exists());
    assert!(!project.structure_path("docs/spec.md").exists());
    assert_eq!(std::fs::read_to_string(project.path(stored))?, view);
    let denied = action(&["list", other])?;
    assert!(denied.status.success());
    let output = String::from_utf8(denied.stdout)?;
    assert!(!output.contains("create-node rust.fn"), "{output}");
    assert!(
        output.contains(&format!(
            "delete-node on {other} (this node and all its descendants)"
        )),
        "{output}"
    );
    for (node, trailing, expected) in [
        (other, vec!["--name", "reset"], "not permitted"),
        (parent, vec![], "name"),
    ] {
        let mut args = vec!["run", node, "create-node", "rust.fn"];
        args.extend(trailing);
        let rejected = action(&args)?;
        assert!(!rejected.status.success());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains(expected));
        assert_eq!(std::fs::read(project.path(file))?, original.as_bytes());
    }
    let create = ["run", parent, "create-node", "rust.fn", "--name", "reset"];
    let result = action(&create)?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let child = format!("{parent}/fn reset");
    assert_eq!(String::from_utf8(result.stdout)?.trim(), child);
    let written = std::fs::read(project.path(file))?;
    assert_eq!(
        written,
        b"impl Default for Engine {}\nimpl Engine {\n    fn reset() {}\n}\n"
    );
    let structure = ardent_core::structure::Structure::from_yaml(&project.structure(file)?)?;
    assert!(
        structure
            .outline
            .nodes
            .iter()
            .any(|n| n.path == child && n.type_tag == "rust.fn")
    );
    assert!(!action(&create)?.status.success());
    assert_eq!(std::fs::read(project.path(file))?, written);
    project.write("src/unrelated.rs", "fn (")?;
    let result = action(&["run", parent, "create-node", "rust.fn", "--name", "start"])?;
    let diagnostic = String::from_utf8(result.stderr)?;
    assert!(!result.status.success());
    assert!(
        diagnostic.contains(&format!("Created {parent}/fn start. Sync failed")),
        "{diagnostic}"
    );
    assert!(diagnostic.contains("unrelated.rs"), "{diagnostic}");
    assert!(std::fs::read_to_string(project.path(file))?.contains("fn start() {}"));
    Ok(())
}

#[test]
fn unavailable_tag_children_preserve_anchors_and_references_through_repair() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1
formats: {markdown: {}}
tag-definitions: {review: {color: '#0000ff', children: [review]}}
",
    )?;
    let assignment = |file: &str| {
        format!(
            "  - anchor: {{path: '{file}#Hello', fingerprint: '0000000000000000', status: confirmed}}
    fields: {{tags: [review]}}
"
        )
    };
    for file in ["folder.yaml/one.md", "two.md"] {
        project.write(file, "# Hello\n")?;
        project.write(
            &format!(".ardent/views/{file}/@tags.yaml"),
            &format!("schema: 1\nentries:\n{}", assignment(file)),
        )?;
    }
    let note = ".ardent/views/folder.yaml/one.md/notes.yaml";
    project.write(note, "schema: 1
entries:
- anchor: {path: 'folder.yaml/one.md#Hello/review', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}
  fields: {text: 'See @[folder.yaml/one.md#Hello/review]'}
")?;
    project.sync()?.assert_success();
    let original = fs::read(project.path(note))?;
    let reference = ".ardent/views/README.md/bookmarks.yaml";
    project.write(
        reference,
        "schema: 1
entries:
- anchor: {path: README.md, fingerprint: '0000000000000000', status: confirmed}
  fields: {text: 'See @[folder.yaml/one.md#Hello/review]'}
",
    )?;
    project.sync()?.assert_success();
    let bookmark = fs::read_to_string(project.path(reference))?;
    assert_eq!(
        ardent_core::view::ViewFile::from_yaml(&bookmark)?.entries[0].refs[0].path,
        "folder.yaml/one.md#Hello/review"
    );
    let tags = ".ardent/views/folder.yaml/one.md/@tags.yaml";
    let good = fs::read_to_string(project.path(tags))?;
    for broken in [
        "[".into(),
        good.replace("review", "missing"),
        format!("{good}{}", assignment("folder.yaml/one.md")),
    ] {
        project.write(tags, &broken)?;
        assert_eq!(project.sync()?.code(), Some(1));
        assert_eq!(fs::read(project.path(note))?, original);
        assert_eq!(fs::read_to_string(project.path(reference))?, bookmark);
        assert!(!project.path(".ardent/views/two.md/notes.yaml").exists());
        project.write(tags, &good)?;
        project.sync()?.assert_success();
        assert_eq!(fs::read(project.path(note))?, original);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = project.path(".ardent/views/folder.yaml");
        let permissions = fs::metadata(&dir)?.permissions();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o000))?;
        let unreadable = fs::read_dir(&dir).is_err();
        let during = project.sync();
        fs::set_permissions(&dir, permissions)?;
        if unreadable {
            assert_eq!(during?.code(), Some(1));
            assert_eq!(fs::read_to_string(project.path(reference))?, bookmark);
        }
        project.sync()?.assert_success();
        assert_eq!(fs::read_to_string(project.path(reference))?, bookmark);
    }
    Ok(())
}

#[test]
fn predicate_rename_preserves_tag_children_and_their_references() -> TestResult {
    use ardent_core::view::{FieldValue, Status, ViewFile};
    use std::fs;

    let project = Project::new()?;
    project.write(".ardent/config.yaml", "schema: 1
formats: {rust: {}}
tag-definitions: {review: {color: '#0000ff', children: [review]}, signoff: {color: '#888888', children: [approval]}}
")?;
    let predicate = "lib.rs#fn f/where/T: Copy";
    let source = "fn f<T: Sized>() -> () where T: Copy {}";
    project.write("lib.rs", source)?;
    let tags = ".ardent/views/lib.rs/@tags.yaml";
    project.write(
        tags,
        &format!(
            "schema: 1
entries:
- anchor: {{path: '{predicate}', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}
  fields: {{tags: [review]}}
- anchor: {{path: '{predicate}/review', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}
  fields: {{tags: [signoff]}}
"
        ),
    )?;
    let note = ".ardent/views/lib.rs/notes.yaml";
    project.write(
        note,
        &format!(
            "schema: 1
entries:
- anchor: {{path: '{predicate}/review', fingerprint: 'af1349b9f5f9a1a6', status: confirmed}}
  fields: {{text: 'See @[{predicate}/review/approval]'}}
"
        ),
    )?;
    project.sync()?.assert_success();
    for (bound, rebuild, status) in [
        ("Send", false, Status::Confirmed),
        ("Sync", true, Status::Confirmed),
        ("Sync", false, Status::Confirmed),
        ("Clone", false, Status::Unconfirmed),
        ("Clone", false, Status::Unconfirmed),
    ] {
        if status == Status::Unconfirmed {
            project.write("other.rs", "fn other() {}")?;
        }
        project.write("lib.rs", &source.replace("Copy", bound))?;
        if rebuild {
            fs::remove_dir_all(project.path(".ardent/cache"))?;
        }
        project.sync()?.assert_success();
        let comments = ViewFile::from_yaml(&fs::read_to_string(project.path(note))?)?;
        let entry = &comments.entries[0];
        let child = format!("{}/review", predicate.replace("Copy", bound));
        assert_eq!(entry.anchor.link.path, child);
        assert_eq!(entry.anchor.link.status, status);
        assert_eq!(entry.refs[0].path, format!("{child}/approval"));
        assert_eq!(entry.refs[0].status, status);
        if status == Status::Unconfirmed {
            assert_eq!(
                entry.anchor.link.was.as_deref(),
                Some("lib.rs#fn f/where/T: Sync/review")
            );
            assert_eq!(
                entry.refs[0].was.as_deref(),
                Some("lib.rs#fn f/where/T: Sync/review/approval")
            );
        }
        assert!(fs::read_to_string(project.path(note))?.contains(&format!("@[{child}/approval]")));
        let assignments = ViewFile::from_yaml(&fs::read_to_string(project.path(tags))?)?;
        assert_eq!(assignments.entries.len(), 2);
        for (tag, path) in [
            ("review", predicate.replace("Copy", bound)),
            ("signoff", child),
        ] {
            let assignment = assignments.entries.iter().find(|entry|
                matches!(entry.fields.get("tags"), Some(FieldValue::Texts(tags)) if tags == &[tag])
            ).ok_or("missing tag assignment")?;
            assert_eq!(assignment.anchor.link.path, path);
            assert_eq!(assignment.anchor.link.status, status);
        }
    }
    Ok(())
}

#[test]
fn nested_tag_children_follow_a_renamed_parent_before_links_are_rewritten() -> TestResult {
    use ardent_core::view::ViewFile;
    use std::fs;

    let project = Project::new()?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {color: '#0000ff', children: [review]}\n  signoff: {color: '#0000ff', children: [approval]}\n")?;
    let tags = ".ardent/views/README.md/@tags.yaml";
    project.write(tags, "schema: 1\nentries:\n  - anchor: {path: README.md#Readme, fingerprint: '0000000000000000', status: confirmed}\n    fields: {tags: [review]}\n  - anchor: {path: README.md#Readme/review, fingerprint: 'af1349b9f5f9a1a6', status: confirmed}\n    fields: {tags: [signoff]}\n")?;
    let note = ".ardent/views/docs/spec.md/notes.yaml";
    project.write(note, "schema: 1\nentries:\n  - anchor: {path: docs/spec.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {text: 'See @[README.md#Readme/review/approval]'}\n")?;
    project.sync()?.assert_success();
    for heading in ["Readme", "Renamed"] {
        project.write("README.md", &format!("# {heading}\n\nRead me.\n"))?;
        project.sync()?.assert_success();
        let comments = ViewFile::from_yaml(&fs::read_to_string(project.path(note))?)?;
        assert_eq!(
            comments.entries[0].refs[0].path,
            format!("README.md#{heading}/review/approval")
        );
    }
    Ok(())
}

#[test]
fn rust_and_project_children_share_one_outline_after_warm_sync_and_rebuild() -> TestResult {
    use ardent_core::{config::Config, outline::parent_path, structure::Structure, view::ViewFile};
    use std::fs;

    const SOURCE: &str = include_str!("../../../../examples/rust/gauge.rs");
    const TAGS: &str = include_str!("../../../../examples/.ardent/views/rust/gauge.rs/@tags.yaml");
    const CONFIG: &str = include_str!("../../../../examples/.ardent/config.yaml");
    const FUNCTION: &str = "rust/gauge.rs#mod gauge/impl Observe for Gauge/fn observe";
    let config = Config::from_yaml(CONFIG)?;
    let tags = ViewFile::from_yaml(TAGS)?;
    let review = config.tag_definitions.assignment(&tags.entries[0].fields)?;
    assert!(review.properties.iter().any(|property| {
        property.key == "review.reviewer" && property.value == "Ada" && property.inline
    }));
    let project = Project::new()?;
    project.write("rust/gauge.rs", SOURCE)?;
    project.write(
        ".ardent/config.yaml",
        &CONFIG.replace("  markdown-task: {}", "  {}"),
    )?;
    let assignment = ".ardent/views/rust/gauge.rs/@tags.yaml";
    let note = ".ardent/views/README.md/comments.yaml";
    let path = format!("{FUNCTION}/review");
    let comment = format!(
        "schema: 1\nentries:\n  - anchor: {{path: README.md, fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{text: 'See @[{path}]'}}\n"
    );
    for (enabled, rebuild) in [(false, false), (true, false), (true, true), (false, false)] {
        if enabled {
            project.write(assignment, TAGS)?;
        } else if project.path(assignment).exists() {
            fs::remove_file(project.path(assignment))?;
        }
        if rebuild {
            fs::remove_dir_all(project.path(".ardent/cache"))?;
        }
        project.write(note, &comment)?;
        project.sync()?.assert_success();
        project.sync()?.assert_success();
        let comments = ViewFile::from_yaml(&fs::read_to_string(project.path(note))?)?;
        let references = &comments.entries[0].refs;
        assert_eq!(references.iter().any(|link| link.path == path), enabled);
        let structure = Structure::from_yaml(&project.structure("rust/gauge.rs")?)?;
        let children: Vec<_> = structure
            .outline
            .nodes
            .iter()
            .filter(|n| parent_path(&n.path) == Some(FUNCTION))
            .map(|n| n.label.as_str())
            .collect();
        assert_eq!(children, ["generic-params", "params", "where", "body"]);
        assert_eq!(fs::read(project.path("rust/gauge.rs"))?, SOURCE.as_bytes());
    }
    Ok(())
}

#[test]
fn rust_function_where_predicates_keep_their_source_and_outline_order() -> TestResult {
    use ardent_core::{outline, structure::Structure};

    let source = "pub fn parse<'a, T, U>()
where
    T: Clone
        + Send,
    U: IntoIterator<Item = (T, T)>,
    'a: 'static,
{}
fn plain() {}
struct Marker<T>(T);
impl<T> Marker<T> where T: Copy {}
";
    let project = Project::new()?;
    project.write("bounds.rs", source)?;
    project.sync()?.assert_success();

    let structure = Structure::from_yaml(&project.structure("bounds.rs")?)?;
    let nodes = &structure.outline.nodes;
    let group = "bounds.rs#fn parse/where";
    let predicates: Vec<_> = nodes
        .iter()
        .filter(|n| n.type_tag == "rust.where-predicate")
        .collect();
    let expected = [
        ("T: Clone + Send", "T: Clone\n        + Send"),
        (
            "U: IntoIterator<Item = (T, T)>",
            "U: IntoIterator<Item = (T, T)>",
        ),
        ("'a: 'static", "'a: 'static"),
    ];
    assert_eq!(predicates.len(), expected.len());
    for (node, (label, text)) in predicates.into_iter().zip(expected) {
        assert_eq!(outline::parent_path(&node.path), Some(group));
        assert_eq!(node.path, format!("{group}/{label}"));
        assert_eq!(node.label, label);
        assert_eq!(source.get(node.range.clone()), Some(text));
    }
    let empty = nodes
        .iter()
        .find(|n| n.path == "bounds.rs#fn plain/where")
        .expect("required where group");
    assert!(empty.range.is_empty());
    assert!(
        !nodes
            .iter()
            .any(|n| outline::parent_path(&n.path) == Some(&empty.path))
    );
    Ok(())
}

#[test]
fn unavailable_format_defers_only_entries_that_inherit_its_tags() -> TestResult {
    use ardent_core::view::ViewFile;
    use std::fs;

    let project = Project::new()?;
    let config = "schema: 1\nformats: {markdown: {}, probe: {}}\ntag-definitions:\n  external: {tags: [probe.text], color: '#123456'}\n  review: {tags: [external], color: '#0000ff', properties: {priority: integer}}\n";
    project.write(".ardent/config.yaml", config)?;
    let affected = ".ardent/views/README.md/@tags.yaml";
    let entry = "schema: 1\nentries:\n  - anchor: {path: README.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {tags: [review], review.priority: 4}\n";
    project.write(affected, entry)?;
    let independent = ".ardent/views/docs/spec.md/@tags.yaml";
    let description = entry.replace("README.md", "docs/spec.md").replace(
        "tags: [review], review.priority: 4",
        "system.root.description: Independent",
    );
    project.write(independent, &description)?;
    let waiting = project.sync()?;
    waiting.assert_success();
    assert!(waiting.stderr().contains("probe"));
    assert!(project.structure("README.md")?.contains("markdown.file"));
    assert_eq!(fs::read_to_string(project.path(affected))?, entry);
    assert!(
        ViewFile::from_yaml(&fs::read_to_string(project.path(independent))?)?.entries[0]
            .id
            .is_some()
    );

    project.install_probe()?;
    project.write("restart.probe", "existing")?;
    project.sync()?.assert_success();
    let resolved = ViewFile::from_yaml(&fs::read_to_string(project.path(affected))?)?;
    assert!(resolved.entries[0].id.is_some());
    assert_eq!(
        resolved.entries[0].fields,
        ViewFile::from_yaml(entry)?.entries[0].fields
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = project.path("hidden");
        fs::create_dir(&dir)?;
        fs::rename(project.path("restart.probe"), dir.join("restart.probe"))?;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o000))?;
        let inaccessible = fs::read_dir(&dir).is_err();
        let during = project.sync();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755))?;
        if inaccessible {
            let during = during?;
            assert_eq!(during.code(), Some(1));
            assert!(during.stderr().contains("hidden"), "{}", during.stderr());
            assert!(!during.stderr().contains("unknown format tag reference"));
        }
        fs::rename(dir.join("restart.probe"), project.path("restart.probe"))?;
    }
    project.write("restart.probe", "trap")?;
    let interrupted = project.sync()?;
    assert_eq!(interrupted.code(), Some(1));
    assert!(interrupted.stderr().contains("restart.probe"));
    assert!(
        !interrupted
            .stderr()
            .contains("unknown format tag reference")
    );
    project.write("restart.probe", "existing")?;
    project.write(
        ".ardent/config.yaml",
        &config.replace("probe.text", "probe.nonexistent"),
    )?;
    let invalid = project.sync()?;
    assert_eq!(invalid.code(), Some(1));
    assert!(invalid.stderr().contains("unknown format tag reference"));
    Ok(())
}

#[test]
fn deferred_assignment_keeps_its_id_when_a_writable_duplicate_sorts_first() -> TestResult {
    use ardent_core::view::ViewFile;
    use std::fs;

    let project = Project::new()?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {markdown: {}, probe: {}}\ntag-definitions:\n  review: {tags: [probe.text], color: '#0000ff'}\n")?;
    let entry = "schema: 1\nentries:\n  - id: 4k2m9qx7tb\n    anchor: {path: docs/spec.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {tags: [review]}\n";
    let deferred = ".ardent/views/docs/spec.md/@tags.yaml";
    let writable = ".ardent/views/README.md/@tags.yaml";
    project.write(deferred, entry)?;
    project.write(
        writable,
        &entry
            .replace("docs/spec.md", "README.md")
            .replace("tags: [review]", "system.root.description: Readme"),
    )?;
    let result = project.sync()?;
    result.assert_success();
    assert!(result.stderr().contains("duplicate entry"));
    let repaired = fs::read_to_string(project.path(writable))?;
    let parsed = ViewFile::from_yaml(&repaired)?;
    let id = parsed.entries[0].id.as_ref().ok_or("missing repaired ID")?;
    assert_ne!(id, "4k2m9qx7tb");
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(writable))?, repaired);
    assert_eq!(fs::read_to_string(project.path(deferred))?, entry);
    Ok(())
}

#[test]
fn unchanged_format_base_uses_the_verified_declarations() -> TestResult {
    use super::{Run, common};

    let project = Project::new()?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  review: {tags: [markdown.checkbox], color: '#0000ff'}\n")?;
    project.sync()?.assert_success();
    let empty_cache = common::temp_dir()?;
    let result = Run(common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .env("XDG_CACHE_HOME", empty_cache.path())
        .arg("sync")
        .current_dir(project.root())
        .output()?);
    result.assert_success();
    assert!(result.stdout().contains("0 scanned"));
    let files = snapshot(empty_cache.path())?;
    assert!(files.values().all(Option::is_none), "{files:?}");

    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    tags: [markdown.checkbox]
    properties:
      score: {type: integer, formula: '1'}
      rank: integer
    requires: [review.score]
"#;
    project.write(".ardent/config.yaml", config)?;
    project.sync()?.assert_success();
    project.write(
        ".ardent/config.yaml",
        &config.replace("'1'", "'node.properties.rank'"),
    )?;
    project.sync()?.assert_success();
    project.write(".ardent/config.yaml", &config.replace("'1'", "'node.name'"))?;
    let invalid = project.sync()?;
    assert_eq!(invalid.code(), Some(1));
    assert!(
        invalid.stderr().contains("review.score") && invalid.stderr().contains("String"),
        "{}",
        invalid.stderr()
    );
    Ok(())
}

#[test]
fn sync_checks_actual_local_and_combined_values_and_preserves_a_bad_declaration() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;

    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  task: {properties: {due: integer, start: integer}}
  recurring: {base: task, requires: [task.due]}
  scheduled: {base: task, requires: [task.start]}
  calculated:
    base: task
    computed:
      task.due: {formula: 'true ? 7 : node.properties.start'}
"#,
    )?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure("README.md")?)?;
    let path = ".ardent/views/README.md/@tags.yaml";
    let anchor = format!(
        "schema: 1\nentries:\n- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}\n",
        structure.outline.nodes[0].fingerprint
    );
    let local = "  properties: {start: integer, due: {type: integer, formula: 'node.properties.start + 1'}}\n  requires: ['self.due']\n  fields: {'self.start': 4}\n";
    for fields in [
        local,
        "  properties: {points: {type: integer, required: true}}\n  fields: {tags: [recurring, calculated], 'self.points': 4}\n",
    ] {
        project.write(path, &format!("{anchor}{fields}"))?;
        let valid = project.sync()?;
        valid.assert_success();
        assert!(!valid.stderr().contains("due:"), "{}", valid.stderr());
    }
    let invalid = format!(
        "{anchor}{}",
        local.replace("node.properties.start + 1", "node.name")
    );
    project.write(path, &invalid)?;
    let failed = project.sync()?;
    assert_eq!(failed.code(), Some(1), "{}", failed.stderr());
    assert!(
        failed.stderr().contains("self.due") && failed.stderr().contains("String"),
        "{}",
        failed.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(path))?, invalid);
    project.write(
        path,
        &format!(
            "{anchor}{}",
            local.replace("['self.due']", "['self.due', 'self.start']")
        ),
    )?;
    let valid = project.sync()?;
    valid.assert_success();
    assert!(!valid.stderr().contains("self.due"), "{}", valid.stderr());
    for (tags, input) in [
        ("", r#"node.properties["self.start"]"#),
        ("tags: [task], task.start: 12, ", "node.properties.start"),
    ] {
        let local = format!(
            r#"{anchor}  properties:
    due: {{type: integer, formula: '{input} == 8 ? 9 : null'}}
    start: {{type: integer, formula: 'this.value * 2'}}
  requires: ['self.due', 'self.start']
  fields: {{{tags}'self.start': 4}}
"#
        );
        project.write(path, &local)?;
        let valid = project.sync()?;
        valid.assert_success();
        assert!(!valid.stderr().contains("self."), "{}", valid.stderr());
    }
    let inherited = local
        .replace("start: integer, ", "")
        .replace("'self.start': 4", "tags: [scheduled], task.start: 4");
    project.write(path, &format!("{anchor}{inherited}"))?;
    let valid = project.sync()?;
    valid.assert_success();
    assert!(!valid.stderr().contains("self.due"), "{}", valid.stderr());
    Ok(())
}

#[test]
fn sync_checks_new_requirements_without_creating_tag_views() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# One\n")?;
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  issue: {properties: {due: string}, requires: [issue.due]}\ntag-extensions:\n  markdown.heading: {tags: [issue]}\n";
    project.write(".ardent/config.yaml", config)?;
    use super::{Run, common};

    let first = project.sync()?;
    first.assert_success();
    let index = project.path(".ardent/cache/backlinks.yaml");
    let original = std::fs::read(&index)?;
    std::fs::remove_file(&index)?;
    let empty_cache = common::temp_dir()?;
    let repeated = Run(common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .env("XDG_CACHE_HOME", empty_cache.path())
        .arg("sync")
        .current_dir(project.root())
        .output()?);
    let files = snapshot(empty_cache.path())?;
    assert!(files.values().all(Option::is_none), "{files:?}");
    assert_eq!(std::fs::read(index)?, original);
    for missing in [first, repeated] {
        missing.assert_success();
        assert!(
            missing
                .stderr()
                .contains("warning: notes.md#One: issue.due: required value is missing"),
            "{}",
            missing.stderr()
        );
        assert!(!project.path(".ardent/views/notes.md/@tags.yaml").exists());
    }
    project.write(
        ".ardent/config.yaml",
        &config.replace("requires:", "fields: {issue.due: Friday}, requires:"),
    )?;
    let fixed = project.sync()?;
    fixed.assert_success();
    assert!(!fixed.stderr().contains("issue.due"), "{}", fixed.stderr());
    Ok(())
}

#[test]
fn sync_preserves_absent_empty_and_cleared_values_after_an_external_requirement_edit() -> TestResult
{
    use ardent_core::structure::Structure;
    use std::fs;

    let project = Project::new()?;
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  issue: {properties: {note: string}}\n";
    project.write(".ardent/config.yaml", config)?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure("README.md")?)?;
    let fingerprint = &structure.outline.nodes[0].fingerprint;
    let path = ".ardent/views/README.md/@tags.yaml";
    for fields in [
        "fields: {tags: [issue]}",
        "fields: {tags: [issue], issue.note: ''}",
        "fields: {tags: [issue]}\n  owned-empty: [issue.note]",
    ] {
        project.write(".ardent/config.yaml", config)?;
        project.write(path, &format!("schema: 1\nentries:\n- anchor: {{path: README.md, fingerprint: '{fingerprint}', status: confirmed}}\n  {fields}\n"))?;
        project.sync()?.assert_success();
        let before = fs::read(project.path(path))?;
        project.write(
            ".ardent/config.yaml",
            &config.replace("properties:", "requires: [issue.note], properties:"),
        )?;
        for result in [project.sync()?, project.sync()?] {
            result.assert_success();
            assert!(
                result
                    .stderr()
                    .contains("warning: README.md: issue.note: required value is missing"),
                "{fields}: {}",
                result.stderr()
            );
        }
        assert_eq!(fs::read(project.path(path))?, before);
    }
    Ok(())
}

#[test]
fn sync_checks_project_tag_reference_values_against_current_targets() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;

    let project = Project::new()?;
    let config = r##"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    color: '#334455'
    children: [approval]
    properties:
      priority: integer
      reviewer: {type: reference, target-tag: review}
    fields: {review.reviewer: '@[README.md]'}
  ready: {tags: [review], color: '#445566'}
tag-extensions:
  markdown.heading: {tags: [review]}
"##;
    let settings = ".ardent/config.yaml";
    project.write(settings, config)?;
    // The vanished heading's type supplied review.priority. Its orphan is valid recovery data.
    project.write(
        ".ardent/views/docs/spec.md/@tags.yaml",
        "schema: 1\nentries:\n  - anchor: {path: 'docs/spec.md#gone', fingerprint: 'eeeeeeeeeeeeeeee', status: orphan}\n    fields: {review.priority: 4}\n",
    )?;
    let invalid = project.sync()?;
    assert_eq!(invalid.code(), Some(1));
    assert!(
        invalid.stderr().contains("tag-definitions.review.fields.review.reviewer: @[README.md]: target does not carry #review"),
        "{}",
        invalid.stderr()
    );
    let outline = Structure::from_yaml(&project.structure("README.md")?)?.outline;
    let sidecar = ".ardent/views/README.md/@tags.yaml";
    project.write(sidecar, &format!(
        "schema: 1\nentries:\n  - anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [ready]}}\n",
        outline.nodes[0].fingerprint,
    ))?;
    project.sync()?.assert_success();
    project.sync()?.assert_success();

    let removed = config.replace("@[README.md]", "@[missing.md]");
    project.write(settings, &removed)?;
    let missing = project.sync()?;
    assert_eq!(missing.code(), Some(1));
    assert!(
        missing
            .stderr()
            .contains("@[missing.md]: target is unavailable"),
        "{}",
        missing.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(settings))?, removed);
    Ok(())
}

#[test]
fn an_orphaned_project_tag_field_preserves_an_independent_target_rename() -> TestResult {
    use ardent_core::config::Config;
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, Status, ViewFile};
    use std::fs;

    let project = Project::new()?;
    let settings = ".ardent/config.yaml";
    let sidecar = ".ardent/views/README.md/@tags.yaml";
    project.write(
        settings,
        r##"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    color: '#334455'
    properties:
      reviewer: reference
      deputy: {type: reference, allowed-values: ['@[people.md#Grace]']}
    fields: {review.reviewer: '@[people.md#Ada]'}
"##,
    )?;
    project.write(
        "people.md",
        "# Ada\n\nAda's biography.\n\n# Grace\n\nGrace's biography.\n",
    )?;
    project.sync()?.assert_success();
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    project.write(sidecar, &format!(
        "schema: 1\nentries:\n- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review], review.deputy: '@[people.md#Grace]'}}\n",
        readme.outline.nodes[0].fingerprint,
    ))?;
    project.sync()?.assert_success();

    project.write("people.md", "# Grace Hopper\n\nGrace's biography.\n")?;
    project.sync()?.assert_success();
    project.sync()?.assert_success();
    let saved = Config::from_yaml(&fs::read_to_string(project.path(settings))?)?;
    assert!(
        saved
            .refs
            .iter()
            .any(|r| r.path == "people.md#Ada" && r.status == Status::Orphan)
    );
    assert!(
        saved
            .refs
            .iter()
            .any(|r| r.path == "people.md#Grace Hopper" && r.status == Status::Confirmed)
    );
    let choice = FieldValue::Text("@[people.md#Grace Hopper]".into());
    let definition = saved
        .tag_definitions
        .property_definition("review.deputy")
        .ok_or("missing deputy")?;
    assert_eq!(
        definition.choices.allowed(),
        Some(std::slice::from_ref(&choice))
    );
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(sidecar))?)?;
    assert_eq!(view.entries[0].fields["review.deputy"], choice);
    Ok(())
}

#[test]
fn selected_and_unselected_project_references_follow_a_file_move_after_a_cache_rebuild()
-> TestResult {
    use ardent_core::config::Config;
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, ViewFile};
    use std::fs;

    let project = Project::new()?;
    let settings = ".ardent/config.yaml";
    let assignment = ".ardent/views/README.md/@tags.yaml";
    project.write(
        settings,
        r##"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    color: '#334455'
    properties:
      reviewer: {type: reference, default: '@[people.md#Grace]', allowed-values: ['@[people.md#Ada]', '@[people.md#Grace]']}
      literal: {type: string, default: '@[people.md#Grace]', allowed-values: ['@[people.md#Grace]']}
    fields: {review.reviewer: '@[people.md#Ada]'} # default reviewer
  team:
    color: '#667788'
    children: [review]
    child-defaults: {review: {review.reviewer: '@[people.md#Ada]'}}
"##,
    )?;
    project.write(
        "people.md",
        "# Ada\n\nAda's biography.\n\n# Grace\n\nGrace's biography.\n",
    )?;
    project.sync()?.assert_success();
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    project.write(assignment, &format!(
        "schema: 1\nentries:\n- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}\n  fields: {{tags: [review], review.reviewer: '@[people.md#Ada]'}}\n",
        readme.outline.nodes[0].fingerprint,
    ))?;
    project.sync()?.assert_success();
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    fs::rename(project.path("people.md"), project.path("team.md"))?;
    project.sync()?.assert_success();

    let saved = fs::read_to_string(project.path(settings))?;
    assert!(saved.contains("# default reviewer"));
    let config = Config::from_yaml(&saved)?;
    let defs = &config.tag_definitions;
    let ada = FieldValue::Text("@[team.md#Ada]".into());
    let grace = FieldValue::Text("@[team.md#Grace]".into());
    let reviewer = defs
        .property_definition("review.reviewer")
        .ok_or("missing reviewer")?;
    assert_eq!(
        defs.property_default("review.reviewer", &reviewer, |marker| {
            assert_eq!(marker, "@[team.md#Grace]");
            Ok(())
        })?,
        Some(grace.clone())
    );
    let literal = defs
        .property_definition("review.literal")
        .ok_or("missing literal")?;
    assert_eq!(
        defs.property_default("review.literal", &literal, |_| Err(
            "unexpected context".into()
        ))?,
        Some(FieldValue::Text("@[people.md#Grace]".into()))
    );
    assert_eq!(
        reviewer.choices.into_allowed(),
        Some(vec![ada.clone(), grace])
    );
    assert_eq!(
        defs.local_tag_field("review", "review.reviewer").as_deref(),
        Some("@[team.md#Ada]")
    );
    assert_eq!(
        defs.effective_child_defaults("team", &[])?["review"]["review.reviewer"],
        ada
    );
    let view = ViewFile::from_yaml(&fs::read_to_string(project.path(assignment))?)?;
    assert_eq!(view.entries[0].fields["review.reviewer"], ada);
    project.sync()?.assert_success();
    assert_eq!(fs::read_to_string(project.path(settings))?, saved);
    Ok(())
}

#[test]
fn sync_rebuilds_commands_cached_with_tag_inheritance() -> TestResult {
    use ardent_core::{structure, yaml};
    use serde_json::{Value, json};
    use std::fs;

    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {rust: {}}\ntag-definitions: {custom: {base: rust.rename}}\n",
    )?;
    project.sync()?.assert_success();

    let path = project.path(".ardent/cache/verified/tags/rust.yaml");
    let current: Value = yaml::read(&fs::read_to_string(&path)?, 1)?;
    assert_eq!(current["declarations"]["rust.rename"]["base"], "lsp.rename");
    assert_eq!(
        current["declarations"]["rust.fn"]["commands"]["rust.rename"],
        "Rename"
    );
    assert_eq!(
        current["declarations"]["lsp.rename"]["base"],
        "system.action"
    );
    let mut old = current.clone();
    old["revision_hash"] =
        structure::content_hash(&fs::read(project.path(".ardent/cache/verified/rust.yaml"))?)
            .into();
    for (id, prototype) in [
        ("rust.rename", "lsp.rename"),
        ("lsp.rename", "system.action"),
    ] {
        let tag = old["declarations"][id]
            .as_object_mut()
            .ok_or("missing declaration")?;
        tag.remove("base");
        tag.insert("tags".into(), json!([prototype]));
    }
    fs::write(&path, yaml::to_string(&old)?)?;
    project.sync()?.assert_success();
    assert_eq!(yaml::read::<Value>(&fs::read_to_string(path)?, 1)?, current);
    Ok(())
}

#[test]
fn old_declaration_cache_cannot_grant_extensions_to_a_closed_format_tag() -> TestResult {
    use std::fs;

    let project = Project::new()?;
    let config = "schema: 1\nformats: {rust: {}}\ntag-definitions: {review: {tags: [rust.fn], color: '#123456'}}\n";
    project.write(".ardent/config.yaml", config)?;
    project.sync()?.assert_success();

    let cache = ".ardent/cache/verified/tags/rust.yaml";
    let current = fs::read_to_string(project.path(cache))?;
    let old = current
        .replacen("schema: 1", "schema: 9", 1)
        .replace("final: true", "final: false");
    assert_ne!(old, current);
    project.write(cache, &old)?;
    let extended = format!("{config}tag-extensions: {{rust.fn: {{children: [review]}}}}\n");
    project.write(".ardent/config.yaml", &extended)?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    assert!(
        result.stderr().contains("rust.fn") && result.stderr().contains("review"),
        "{}",
        result.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(cache))?, current);
    assert_eq!(
        fs::read_to_string(project.path(".ardent/config.yaml"))?,
        extended
    );
    Ok(())
}

#[test]
fn direct_plugin_assignment_reopens_without_a_configured_plugin_reference() -> TestResult {
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, ViewFile};
    use std::fs;

    let project = Project::new()?;
    let source = "# Review this\n";
    project.write("notes.md", source)?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\ntag-definitions: {urgent: {}}\n",
    )?;
    project.sync()?.assert_success();
    let before = Structure::from_yaml(&project.structure("notes.md")?)?;
    let root = before.outline.nodes.first().ok_or("missing file node")?;
    let entry = format!(
        "schema: 1\nentries:\n  - anchor: {{path: notes.md, fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [urgent, markdown.paragraph]}}\n",
        root.fingerprint
    );
    let path = ".ardent/views/notes.md/@tags.yaml";
    project.write(path, &entry)?;
    for _ in 0..2 {
        project.sync()?.assert_success();
        let view = ViewFile::from_yaml(&fs::read_to_string(project.path(path))?)?;
        assert_eq!(
            view.entries[0].fields["tags"],
            FieldValue::Texts(vec!["urgent".into(), "markdown.paragraph".into()])
        );
        assert!(view.entries[0].id.is_some());
        let reopened = Structure::from_yaml(&project.structure("notes.md")?)?;
        assert_eq!(reopened.outline.nodes[0].type_tag, root.type_tag);
        assert_eq!(fs::read_to_string(project.path("notes.md"))?, source);
    }
    Ok(())
}

#[test]
fn authored_tags_follow_the_anchor_and_survive_cache_loss() -> TestResult {
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, Status, ViewFile};
    use std::fs;

    let project = Project::new()?;
    let original = ".ardent/views/notes.md/@tags.yaml";
    let moved = ".ardent/views/plan.md/@tags.yaml";
    let tags = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml")
        .replace("    fields:", "    properties: {priority: integer, review-note: string}\n    fields:\n      audit.rank: 7\n      system.tag.final: true\n      'self.priority': 2");
    let config = include_str!("../../../../examples/.ardent/config.yaml").replace(
        "tag-definitions:",
        "tag-extensions:\n  markdown.checkbox: {tags: [audit]}\ntag-definitions:\n  audit: {color: '#888888', properties: {rank: integer}}",
    );
    project.write(".ardent/config.yaml", &config)?;
    project.write("notes.md", include_str!("../../../../examples/notes.md"))?;
    project.write(original, &tags)?;
    project.sync()?.assert_success();
    let first = ViewFile::from_yaml(&fs::read_to_string(project.path(original))?)?;
    project.write(
        ".ardent/config.yaml",
        &config.replace("type: integer", "type: boolean"),
    )?;
    let invalid = project.sync()?;
    assert_eq!(invalid.code(), Some(1));
    assert!(
        invalid.stderr().contains("issue.priority"),
        "{}",
        invalid.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(original))?, tags);
    project.write(".ardent/config.yaml", &config)?;

    fs::remove_dir_all(project.path(".ardent/cache"))?;
    fs::rename(project.path("notes.md"), project.path("plan.md"))?;
    project.sync()?.assert_success();
    let read = || -> Result<ViewFile, Box<dyn std::error::Error>> {
        Ok(ViewFile::from_yaml(&fs::read_to_string(
            project.path(moved),
        )?)?)
    };
    let after_move = read()?;
    assert!(!project.path(original).exists());
    assert_eq!(
        after_move.entries[0].properties,
        first.entries[0].properties
    );
    assert_eq!(after_move.entries[0].fields, first.entries[0].fields);
    assert_eq!(
        after_move.entries[0].fields["self.priority"],
        FieldValue::Integer(2)
    );
    assert!(after_move.entries[0].properties.contains_key("review-note"));
    assert_eq!(after_move.entries[0].id, first.entries[0].id);
    assert_eq!(
        after_move.entries[0].anchor.link.path,
        "plan.md#list.1/item.2"
    );
    project.write("plan.md", "# Nearby\n\nAn unrelated paragraph.\n")?;
    project.sync()?.assert_success();
    let orphan = read()?;
    assert_eq!(orphan.entries[0].anchor.link.status, Status::Orphan);
    assert_eq!(orphan.entries[0].properties, first.entries[0].properties);
    let siblings = Structure::from_yaml(&project.structure("plan.md")?)?;
    assert!(orphan.entries[0].anchor.target(&siblings.outline).is_none());
    project.write("plan.md", include_str!("../../../../examples/notes.md"))?;
    project.sync()?.assert_success();
    let recovered = read()?;
    assert_eq!(recovered.entries[0].anchor.link.status, Status::Confirmed);
    assert_eq!(recovered.entries[0].id, first.entries[0].id);
    assert_eq!(recovered.entries[0].properties, first.entries[0].properties);
    assert_eq!(recovered.entries[0].fields, first.entries[0].fields);
    Ok(())
}

#[test]
fn invalid_edit_declaration_preserves_its_entries_until_the_manifest_is_fixed() -> TestResult {
    let project = Project::new()?;
    let manifest = ".ardent/plugins/tasks/plugin.yaml";
    let stored = ".ardent/views/README.md/tasks.yaml";
    let before = ".ardent/views/README.md/notes.yaml";
    let after = ".ardent/views/README.md/todo.yaml";
    let consumer = ".ardent/views/README.md/test-view.yaml";
    let base = "schema: 1\nname: tasks\nversion: '1'\nkind: view\ncomponent: view.wasm\n";
    let entry = "schema: 1\nentries:\n  - anchor: {path: README.md, fingerprint: '0000000000000000', status: confirmed}\n    fields: {deadline: Friday}\n";
    project.write(
        manifest,
        &format!("{base}writable_fields: {{deadline: unknown}}\n"),
    )?;
    let duplicate = entry.replace("- anchor:", "- id: 4k2m9qx7tb\n    anchor:");
    let referring = duplicate.replace("Friday", "'See @[README.md#Readme]'");
    project.write(stored, &referring)?;
    project.write(
        ".ardent/plugins/test-view/plugin.yaml",
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        project.path(".ardent/plugins/test-view/view.wasm"),
    )?;
    project.write(
        consumer,
        &entry.replace("deadline: Friday", "target: 'README.md#Readme'"),
    )?;
    for (formats, views) in [
        ("{markdown: {}, tasks: {}}", "{test-view: {}}"),
        ("{markdown: {}}", "{tasks: {}, test-view: {}}"),
        ("{markdown: {}}", "{test-view: {}}"),
    ] {
        project.write(before, &duplicate)?;
        project.write(after, &duplicate)?;
        project.write(
            ".ardent/config.yaml",
            &format!("schema: 1\nformats: {formats}\nviews: {views}\n"),
        )?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1));
        assert!(result.stderr().contains("unknown"), "{}", result.stderr());
        assert_eq!(std::fs::read_to_string(project.path(stored))?, referring);
        for repaired in [before, after] {
            assert!(result.stderr().contains(repaired), "{}", result.stderr());
            let text = std::fs::read_to_string(project.path(repaired))?;
            let view = ardent_core::view::ViewFile::from_yaml(&text)?;
            assert!(view.entries[0].created.is_some());
            let id = view.entries[0].id.as_ref().ok_or("missing repaired ID")?;
            assert_ne!(id, "4k2m9qx7tb");
        }
        assert!(std::fs::read_to_string(project.path(consumer))?.contains("link-summary:"));
    }
    project.write(manifest, base)?;
    project.sync()?.assert_success();
    assert!(std::fs::read_to_string(project.path(stored))?.contains("created:"));
    Ok(())
}

#[test]
fn writes_the_markdown_example_of_the_spec() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    assert_eq!(
        without_example_values(&project.structure("docs/spec.md")?),
        without_example_values(SPEC_STRUCTURE)
    );
    Ok(())
}

#[test]
fn second_sync_scans_nothing_and_writes_nothing() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    let before = snapshot(&project.path(".ardent/cache/files"))?;
    let run = project.sync()?;
    run.assert_success();
    assert!(run.stdout().contains("0 scanned"), "{}", run.stdout());
    assert_eq!(snapshot(&project.path(".ardent/cache/files"))?, before);
    Ok(())
}

#[test]
fn edited_file_is_scanned_again() -> TestResult {
    let project = Project::new()?;
    project.sync()?.assert_success();
    project.write("README.md", "# Readme\n\nRead me.\n\n## Install\n")?;
    let run = project.sync()?;
    run.assert_success();
    assert!(run.stdout().contains("1 scanned"), "{}", run.stdout());
    let structure = project.structure("README.md")?;
    assert!(
        structure.contains("path: README.md#Readme/Install"),
        "{structure}"
    );
    Ok(())
}

#[test]
fn syntax_error_keeps_the_structure_of_the_last_scan() -> TestResult {
    let project = Project::new()?;
    project.write("src/lib.rs", "fn run() {}\n")?;
    project.sync()?.assert_success();
    let before = project.structure("src/lib.rs")?;
    project.write("src/lib.rs", "fn run() {}\nfn helper(\n")?;
    let run = project.sync()?;
    assert_eq!(run.code(), Some(1), "stderr: {}", run.stderr());
    assert!(
        run.stderr().contains("src/lib.rs: syntax error"),
        "{}",
        run.stderr()
    );
    assert_eq!(project.structure("src/lib.rs")?, before);
    project.write("src/lib.rs", "fn run() {}\nfn helper() {}\n")?;
    project.sync()?.assert_success();
    let after = project.structure("src/lib.rs")?;
    assert!(after.contains("path: src/lib.rs#fn helper\n"), "{after}");
    Ok(())
}

#[test]
fn computed_formulas_stop_at_their_budget_and_remain_independent() -> TestResult {
    use ardent_format::{CelEngine, CelError};

    let cache = super::common::test_home().join("cache/ardent/compiled/shared");
    let engine = CelEngine::new(Some(&cache))?;
    let mut count = engine.compile("descendants.filter(n, n == 1).size()")?;
    let small = r#"{"node":{},"descendants":[1,2,1]}"#;
    assert_eq!(count.evaluate(small)?, "2");
    assert!(matches!(engine.compile("node."), Err(CelError::Compile(_))));
    assert!(matches!(
        engine.compile("node.missing")?.evaluate(small),
        Err(CelError::Evaluation(_))
    ));
    assert!(matches!(
        engine.compile("descendants")?.evaluate(small),
        Err(CelError::UnsupportedResult)
    ));

    let large = serde_json::json!({"node": {}, "descendants": vec![1; 600]}).to_string();
    let mut nested = engine.compile("descendants.map(n, descendants.map(m, n + m)).size()")?;
    let mut remaining = 80_000_000;
    assert!(matches!(
        nested.evaluate_metered(&large, &mut remaining),
        Err(CelError::ExecutionLimit)
    ));
    assert!(remaining < 80_000_000);
    let before_count = remaining;
    assert_eq!(count.evaluate_metered(small, &mut remaining)?, "2");
    assert!(remaining < before_count);

    // Recovery also has to compile within the document's remaining allowance.
    let mut last_unit = 1;
    assert!(matches!(
        nested.evaluate_metered(small, &mut last_unit),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(last_unit, 0);
    assert!(matches!(
        count.evaluate_metered(small, &mut last_unit),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(nested.evaluate(small)?, "3");
    assert_eq!(count.evaluate(small)?, "2");
    Ok(())
}

#[test]
fn rename_a_trait_impl_method_without_changing_other_occurrences() -> TestResult {
    let project = Project::new()?;
    let source = "trait Observe { fn observe(&self); }\nimpl Observe for Gauge { fn observe(&self) { self.observe(); } }\n";
    project.write("gauge.rs", source)?;
    let method = "gauge.rs#impl Observe for Gauge/fn observe";
    let action = |args: &[&str]| {
        super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .arg("action")
            .args(args)
            .current_dir(project.root())
            .output()
    };
    let list = action(&["list", method])?;
    assert!(
        list.status.success(),
        "{}",
        String::from_utf8_lossy(&list.stderr)
    );
    let offers = String::from_utf8(list.stdout)?;
    assert!(offers.contains(&format!("set-property name <value> on {method} (")));
    assert!(!offers.contains("set-property visibility"));
    for slot in ["params", "body"] {
        let rejected = action(&[
            "run",
            &format!("{method}/{slot}"),
            "set-property",
            "name",
            "changed",
        ])?;
        assert!(!rejected.status.success());
    }
    let renamed = action(&["run", method, "set-property", "name", "measure"])?;
    assert!(
        renamed.status.success(),
        "{}",
        String::from_utf8_lossy(&renamed.stderr)
    );
    assert_eq!(
        String::from_utf8(renamed.stdout)?.trim(),
        "gauge.rs#impl Observe for Gauge/fn measure"
    );
    assert_eq!(
        std::fs::read_to_string(project.path("gauge.rs"))?,
        source.replace("Gauge { fn observe", "Gauge { fn measure")
    );
    Ok(())
}

fn install_task(project: &Project) -> TestResult {
    use std::fs;
    use std::path::Path;
    for (name, wasm) in [("datetime", "value.wasm"), ("markdown-task", "view.wasm")] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../plugins")
            .join(name);
        let destination = project.path(&format!(".ardent/plugins/{name}"));
        fs::create_dir_all(&destination)?;
        for file in ["plugin.yaml", wasm] {
            fs::copy(source.join(file), destination.join(file))?;
        }
    }
    Ok(())
}

#[test]
fn sync_resolves_dependencies_after_recovering_an_interrupted_upgrade() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    install_task(&project)?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nviews: {markdown-task: {}}\ntag-definitions: {schedule: {tags: [markdown.task]}}\n",
    )?;
    let interrupted_sync = || -> TestResult {
        let marker =
            project.path(".ardent/plugins/.ardent-update-markdown-task/ardent-plugin-update-v1");
        fs::create_dir_all(&marker)?;
        fs::rename(
            project.path(".ardent/plugins/markdown-task"),
            marker.join("previous"),
        )?;
        project.sync()?.assert_success();
        assert!(!marker.exists());
        Ok(())
    };
    assert!(!project.path(".ardent/cache").exists());
    interrupted_sync()?;
    let before = project.structure("README.md")?;
    interrupted_sync()?;
    assert_eq!(project.structure("README.md")?, before);
    Ok(())
}

#[test]
fn value_namespaces_are_available_before_validating_project_bases() -> TestResult {
    let project = Project::new()?;
    install_task(&project)?;
    for enabled in [
        "value_plugins: {datetime: {}}",
        "views: {markdown-task: {}}",
    ] {
        let config = format!(
            "schema: 1
{enabled}
tag-definitions:
  due: {{base: datetime.date-property}}
  date: {{base: datetime.DateTime}}
tag-extensions:
  datetime.date-property: {{show-when-empty: false}}
"
        );
        project.write(".ardent/config.yaml", &config)?;
        project.sync()?.assert_success();
        project.write(
            ".ardent/config.yaml",
            &config.replace("base: datetime.DateTime", "base: datetime.Unknown"),
        )?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1));
        assert!(
            result.stderr().contains("datetime.Unknown"),
            "{}",
            result.stderr()
        );
    }
    Ok(())
}

#[test]
fn an_unreadable_view_defers_reference_default_repairs() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;

    let project = Project::new()?;
    let settings = ".ardent/config.yaml";
    let header = "schema: 1\nformats: {markdown: {}}\n";
    project.write(settings, header)?;
    project.sync()?.assert_success();
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    let properties = "bad: {type: reference, default: '@[missing.md]'}\n      peer: {type: reference, default: '@[README.md]'}";
    let config =
        format!("{header}tag-definitions:\n  review:\n    properties:\n      {properties}\n");
    project.write(settings, &config)?;
    let path = ".ardent/views/README.md/@tags.yaml";
    let view = format!(
        "schema: 1
entries:
  - anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}
    fields: {{}}
    properties:
      {properties}
",
        readme.outline.nodes[0].fingerprint
    );
    project.write(path, &view)?;
    let broken = ".ardent/views/broken.md/@tags.yaml";
    project.write(broken, "invalid: [")?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    assert!(result.stderr().contains("broken.md"), "{}", result.stderr());
    assert_eq!(fs::read_to_string(project.path(settings))?, config);
    assert_eq!(fs::read_to_string(project.path(path))?, view);
    fs::remove_file(project.path(broken))?;
    let result = project.sync()?;
    assert_eq!(
        result.stderr().matches("bad.default").count(),
        2,
        "{}",
        result.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(settings))?, config);
    assert_eq!(fs::read_to_string(project.path(path))?, view);
    Ok(())
}

#[test]
fn invalid_target_tags_defer_project_and_local_reference_repairs() -> TestResult {
    use ardent_core::structure::Structure;
    use std::error::Error;
    use std::fs;

    let project = Project::new()?;
    let settings = ".ardent/config.yaml";
    let header = "schema: 1\nformats: {markdown: {}}\n";
    project.write(settings, header)?;
    project.write("other.md", "# Other\n")?;
    project.sync()?.assert_success();
    let entry = |file: &str, fields: &str| -> Result<String, Box<dyn Error>> {
        let structure = Structure::from_yaml(&project.structure(file)?)?;
        Ok(format!(
            "schema: 1\nentries:\n- anchor: {{path: {file}, fingerprint: '{}', status: confirmed}}\n  fields: {fields}\n",
            structure.outline.nodes[0].fingerprint
        ))
    };
    let declaration = "peer: {type: reference, target-tag: review, default: '@[README.md]'}";
    let config =
        format!("{header}tag-definitions:\n  review:\n    properties:\n      {declaration}\n");
    let other = ".ardent/views/other.md/@tags.yaml";
    let local = format!(
        "{}  properties:\n    {declaration}\n",
        entry("other.md", "{}")?
    );
    project.write(settings, &config)?;
    project.write(other, &local)?;
    let target = ".ardent/views/README.md/@tags.yaml";
    project.write(target, &entry("README.md", "{tags: [bogus]}")?)?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    assert_eq!(
        result.stderr().matches("peer.default").count(),
        2,
        "{}",
        result.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(settings))?, config);
    assert_eq!(fs::read_to_string(project.path(other))?, local);
    project.write(target, &entry("README.md", "{tags: [review]}")?)?;
    project.sync()?.assert_success();
    for file in [settings, other] {
        assert!(fs::read_to_string(project.path(file))?.contains("refs:"));
    }
    Ok(())
}

#[test]
fn orphaned_entries_still_validate_their_own_defaults() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    install_task(&project)?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nvalue_plugins: {datetime: {}}\n",
    )?;
    let path = ".ardent/views/gone.md/@tags.yaml";
    for declaration in [
        "{type: datetime.DateTime, default: '2027-02-29'}",
        "{type: integer, default: false}",
        "{type: integer, allowed-values: [1, 2], default: 3}",
    ] {
        let view = format!(
            "schema: 1
entries:
- anchor: {{path: gone.md, fingerprint: '1234567890abcdef', status: orphan}}
  fields: {{}}
  properties:
    special: {declaration}
"
        );
        project.write(path, &view)?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{declaration}");
        assert!(result.stderr().contains("special"), "{}", result.stderr());
        assert_eq!(fs::read_to_string(project.path(path))?, view);
    }
    Ok(())
}

#[test]
fn invalid_defaults_leave_the_owning_file_unchanged() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;
    let project = Project::new()?;
    install_task(&project)?;
    let settings = ".ardent/config.yaml";
    let header = "schema: 1\nformats: {markdown: {}}\nvalue_plugins: {datetime: {}}\n";
    let invalid = [
        ("datetime.DateTime", "2027-02-29"),
        ("reference", "@[missing.md]"),
    ];
    let check = |path: &str, text: &str| -> TestResult {
        project.write(path, text)?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        assert!(
            result.stderr().contains("bad.default"),
            "{}",
            result.stderr()
        );
        assert_eq!(fs::read_to_string(project.path(path))?, text);
        Ok(())
    };
    for (kind, value) in invalid {
        let config = format!(
            "{header}tag-definitions:
  review:
    properties:
      bad: {{type: {kind}, default: '{value}'}}
      peer: {{type: reference, default: '@[README.md]'}}
"
        );
        check(settings, &config)?;
    }

    project.write(settings, header)?;
    project.sync()?.assert_success();
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    let path = ".ardent/views/README.md/@tags.yaml";
    for (kind, value) in invalid {
        let view = format!(
            "schema: 1
entries:
- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}
  fields: {{}}
  properties:
    bad: {{type: {kind}, default: '{value}'}}
    peer: {{type: reference, default: '@[README.md]'}}
",
            readme.outline.nodes[0].fingerprint
        );
        check(path, &view)?;
    }
    Ok(())
}

#[test]
fn sync_checks_dates_and_preserves_owned_empty_and_explicit_values() -> TestResult {
    use ardent_core::structure::Structure;
    use ardent_core::view::{FieldValue, ViewFile};
    use ardent_core::yaml;
    use std::fs;
    let project = Project::new()?;
    install_task(&project)?;
    let config = "schema: 1
formats: {markdown: {}}
value_plugins: {datetime: {}}
tag-definitions:
  review:
    properties:
      due: {type: datetime.DateTime, default: '2028-02-29'}
      rank: {type: integer, default: 5}
      inherited: integer
      active: boolean
      count: integer
      note: string
      labels: 'list<string>'
    fields: {review.inherited: 4}
";
    let settings = ".ardent/config.yaml";
    project.write(settings, config)?;
    project.sync()?.assert_success();
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    let path = ".ardent/views/README.md/@tags.yaml";
    project.write(
        path,
        &format!(
            "schema: 1
entries:
- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}
  owned-empty: [review.inherited]
  fields:
    tags: [review]
    review.active: false
    review.count: 0
    review.note: ''
    review.labels: []
    review.due: '2026-12-01'
",
            readme.outline.nodes[0].fingerprint
        ),
    )?;
    project.sync()?.assert_success();
    fs::remove_dir_all(project.path(".ardent/cache"))?;
    project.sync()?.assert_success();
    let saved = fs::read_to_string(project.path(path))?;
    let entry = &ViewFile::from_yaml(&saved)?.entries[0];
    assert!(!entry.fields.contains_key("review.rank"));
    assert!(!entry.owned_empty.contains("review.rank"));
    assert!(entry.owned_empty.contains("review.inherited"));
    assert!(!entry.fields.contains_key("review.inherited"));
    assert_eq!(entry.fields["review.active"], FieldValue::Flag(false));
    assert_eq!(entry.fields["review.count"], FieldValue::Integer(0));
    assert_eq!(entry.fields["review.note"], FieldValue::Text(String::new()));
    assert_eq!(entry.fields["review.labels"], FieldValue::Texts(vec![]));
    assert_eq!(
        entry.fields["review.due"],
        FieldValue::Text("2026-12-01".into())
    );
    for invalid in ["", "2027-02-29"] {
        let mut view = ViewFile::from_yaml(&saved)?;
        view.entries[0]
            .fields
            .insert("review.due".into(), FieldValue::Text(invalid.into()));
        let text = yaml::to_string(&view)?;
        project.write(path, &text)?;
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1));
        assert!(
            result.stderr().contains("review.due"),
            "{}",
            result.stderr()
        );
        assert_eq!(fs::read_to_string(project.path(path))?, text);
    }
    project.write(path, &saved)?;
    project.write(settings, &config.replace("2028-02-29", "2027-02-29"))?;
    let rejected = project.sync()?;
    assert_eq!(rejected.code(), Some(1));
    assert!(
        rejected.stderr().contains("review.due"),
        "{}",
        rejected.stderr()
    );
    assert_eq!(fs::read_to_string(project.path(path))?, saved);
    Ok(())
}

#[test]
fn a_broken_value_component_keeps_unrelated_source_actions_available() -> TestResult {
    let project = Project::new()?;
    install_task(&project)?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nvalue_plugins: {datetime: {}}\n",
    )?;
    project.write("notes.md", "# Heading\n")?;
    project.write(".ardent/plugins/datetime/value.wasm", "invalid")?;
    let sync = project.sync()?;
    assert_eq!(sync.code(), Some(1));
    assert!(sync.stderr().contains("datetime"), "{}", sync.stderr());
    let listed = super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .args(["action", "list", "notes.md#Heading"])
        .current_dir(project.root())
        .output()?;
    assert!(
        listed.status.success(),
        "{}",
        String::from_utf8_lossy(&listed.stderr)
    );
    assert!(String::from_utf8(listed.stdout)?.contains("create-node markdown.paragraph"));
    Ok(())
}

#[test]
fn sync_reports_unknown_types_before_a_tag_is_assigned() -> TestResult {
    let project = Project::new()?;
    install_task(&project)?;
    project.write(".ardent/config.yaml", "schema: 1\nvalue_plugins: {datetime: {}}\ntag-definitions:\n  issue:\n    properties:\n      due: {type: datetime.Datetime}\n")?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    assert!(
        result
            .stderr()
            .contains("issue.due: unknown value type datetime.Datetime"),
        "{}",
        result.stderr()
    );
    Ok(())
}

#[test]
fn sync_reports_full_chains_for_broken_components() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    install_task(&project)?;
    let path = ".ardent/plugins/rust/plugin.yaml";
    let manifest = fs::read_to_string(project.path(path))?;
    project.write(
        path,
        &format!("{manifest}\ndependencies: {{markdown-task: view}}\n"),
    )?;
    project.write(".ardent/config.yaml", "schema: 1\nformats: {rust: {}}\n")?;
    project.write(".ardent/plugins/datetime/value.wasm", "invalid")?;
    project.write(".ardent/plugins/markdown/format.wasm", "invalid")?;
    let result = project.sync()?;
    assert_eq!(result.code(), Some(1));
    for name in ["markdown", "datetime"] {
        assert!(
            result
                .stderr()
                .contains(&format!("rust -> markdown-task -> {name}:")),
            "{}",
            result.stderr()
        );
    }
    Ok(())
}

#[test]
fn sync_and_actions_rebuild_the_stored_backlink_index() -> TestResult {
    use ardent_core::{structure, yaml};
    use std::fs;
    let project = Project::new()?;
    let name = "views/docs/spec.md/comments.yaml";
    let view = format!(".ardent/{name}");
    project.write(&view, "schema: 1\nentries:\n  - anchor: {path: 'docs/spec.md#Example', fingerprint: '0000000000000000', status: confirmed}\n    fields: {text: 'See @[docs/spec.md#Example]'}\n")?;
    project.sync()?.assert_success();
    let path = project.path(".ardent/cache/backlinks.yaml");
    let original = fs::read_to_string(&path)?;
    let index: serde_json::Value = yaml::read(&original, 1)?;
    let bytes = fs::read(project.path(&view))?;
    assert_eq!(index["view_files"][name]["size"], bytes.len());
    assert_eq!(
        index["view_files"][name]["hash"],
        structure::content_hash(&bytes)
    );
    let links = &index["targets"]["docs/spec.md#Example"];
    assert_eq!(links[0]["file"], "docs/spec.md");
    assert_eq!(links[0]["view"], "comments");
    assert_eq!(links[0]["link"], "anchor");
    assert_eq!(links[1]["link"], "ref");
    assert_eq!(links[1]["entry"], links[0]["entry"]);
    for args in [
        &["sync"][..],
        &["action", "list", "docs/spec.md#Example"],
        &[
            "action",
            "preview",
            "docs/spec.md#Example",
            "set-property",
            "name",
            "Updated",
        ],
    ] {
        fs::remove_file(&path)?;
        let output = super::common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args(args)
            .current_dir(project.root())
            .output()?;
        super::Run(output).assert_success();
        assert_eq!(fs::read_to_string(&path)?, original);
        assert_eq!(fs::read(project.path(&view))?, bytes);
    }
    Ok(())
}

#[test]
fn shared_scanner_namespace_checks_each_file_formula() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    project.install_probe()?;
    let probe = ".ardent/plugins/probe/plugin.yaml";
    let markdown = ".ardent/plugins/markdown/plugin.yaml";
    let original = fs::read_to_string(project.path(markdown))?;
    let label = "  file:\n    computed:\n      system.node.label: {formula: 'node.name'}\n";
    project.write(
        probe,
        &(fs::read_to_string(project.path(probe))? + "\nnamespace: markdown\ntags:\n" + label),
    )?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}, probe: {}}\n",
    )?;
    let valid = original.replacen("tags:\n", &format!("tags:\n{label}"), 1);
    project.write(markdown, &valid)?;
    project.sync()?.assert_success();
    project.write(markdown, &valid.replace("'node.name'", "'node.name + 1'"))?;
    for _ in 0..2 {
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        assert!(
            result
                .stderr()
                .contains("#markdown.file: system.node.label:"),
            "{}",
            result.stderr()
        );
    }
    project.write(markdown, &valid)?;
    project.sync()?.assert_success();
    Ok(())
}

#[test]
fn shared_scanner_namespace_keeps_each_file_roots_rules() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    project.install_probe()?;
    let probe = ".ardent/plugins/probe/plugin.yaml";
    project.write(
        probe,
        &(fs::read_to_string(project.path(probe))? + "\nnamespace: markdown\n"),
    )?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}, probe: {}}\n",
    )?;
    project.write("a.probe", "first")?;
    let manifest = ".ardent/plugins/markdown/plugin.yaml";
    let original = fs::read_to_string(project.path(manifest))?;
    project.write(manifest, &original.replacen("tags:\n", "tags:\n  file:\n    invariants:\n      - {name: must, formula: 'false', message: Markdown only}\n",1))?;
    for _ in 0..2 {
        let result = project.sync()?;
        result.assert_success();
        assert!(
            result
                .stderr()
                .contains("README.md: #markdown.file.must: Markdown only"),
            "{}",
            result.stderr()
        );
        assert!(!result.stderr().contains("a.probe: #markdown.file.must"));
    }
    let root = r#"tags:
  file:
    tags: [utils.check-counter]
    invariants:
      - {name: counted, formula: "node.properties['item-count']", message: Check count}
"#;
    project.write(manifest, &original.replacen("tags:\n", root, 1))?;
    for _ in 0..2 {
        let result = project.sync()?;
        result.assert_success();
        for path in ["README.md", "docs/spec.md"] {
            let warning =
                format!("{path}: #markdown.file.counted: Check count (expected Boolean, got int)");
            assert_eq!(
                result.stderr().matches(&warning).count(),
                1,
                "{}",
                result.stderr()
            );
        }
        assert!(!result.stderr().contains("a.probe: #markdown.file.counted"));
    }
    project.write(
        manifest,
        &original.replacen("tags:\n", &root.replace("']", "'] >= 0"), 1),
    )?;
    let repaired = project.sync()?;
    repaired.assert_success();
    assert!(!repaired.stderr().contains("#markdown.file.counted"));
    Ok(())
}

#[test]
fn required_calculations_supply_invariants_on_first_sync_and_replay() -> TestResult {
    let project = Project::new()?;
    project.write("README.md", "# Low\n")?;
    let config = r#"schema: 1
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
"#;
    project.write(".ardent/config.yaml", config)?;
    let warning = "README.md#Low: #markdown.heading.score: Too low";
    for _ in 0..2 {
        let result = project.sync()?;
        result.assert_success();
        assert_eq!(
            result.stderr().matches(warning).count(),
            1,
            "{}",
            result.stderr()
        );
    }
    project.write(".ardent/config.yaml", &config.replace("'1'", "'2'"))?;
    let repaired = project.sync()?;
    repaired.assert_success();
    assert!(!repaired.stderr().contains(warning));
    Ok(())
}

#[test]
fn repeated_child_maps_fit_the_budget_with_markdown_declarations() -> TestResult {
    let project = Project::new()?;
    project.write("README.md", "# Parent\n## Child\n")?;
    let sum = ["children.map(c,c.in_section?1:2)[0]"; 24].join("+");
    project.write(
        ".ardent/config.yaml",
        &format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      total: {{type: integer, formula: "{sum}"}}
tag-extensions:
  markdown.file: {{tags: [review]}}
"#
        ),
    )?;
    let result = project.sync()?;
    result.assert_success();
    assert!(result.stderr().is_empty(), "{}", result.stderr());
    Ok(())
}

#[test]
fn large_catalog_checks_sums_at_both_ends_with_full_declarations() -> TestResult {
    use std::fmt::Write;

    let project = Project::new()?;
    project.write("README.md", "# One\n")?;
    let mut config = String::from(
        "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  source:\n    properties:\n",
    );
    for i in 0..1200 {
        writeln!(config, "      item{i:04}: integer")?;
    }
    for start in [0, 1170] {
        let sum = (start..start + 30)
            .map(|i| format!("node.properties['source.item{i:04}']"))
            .collect::<Vec<_>>()
            .join(" + ");
        writeln!(
            config,
            "      total{start}: {{type: integer, formula: \"{sum}\"}}"
        )?;
    }
    project.write(".ardent/config.yaml", &config)?;
    project.sync()?.assert_success();
    Ok(())
}

#[test]
fn unreadable_views_fail_only_when_read() -> TestResult {
    let project = Project::new()?;
    install_task(&project)?;
    project.write("docs/spec.md", "")?;
    project.write(".ardent/config.yaml", r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-definitions:
  review:
    properties:
      skipped: {type: integer, formula: 'true ? 7 : size(node.views["markdown-task"])'}
      guarded: {type: integer, formula: 'node.name == "One" ? 7 : size(node.views["markdown-task"])'}
      direct: {type: integer, formula: 'size(node.views["markdown-task"])'}
      member: {type: boolean, formula: '"markdown-task" in node.views'}
      count: {type: integer, formula: 'size(node.views)'}
      iterate: {type: boolean, formula: 'node.views.all(v, true)'}
tag-extensions:
  markdown.heading: {tags: [review]}
"#)?;
    project.write("README.md", "# One\n")?;
    project.write(
        ".ardent/views/README.md/markdown-task.yaml",
        "schema: [broken",
    )?;
    let failed = project.sync()?;
    assert_eq!(failed.code(), Some(1));
    let warnings = failed.stderr();
    for name in [
        "review.direct",
        "review.member",
        "review.count",
        "review.iterate",
    ] {
        assert!(
            warnings
                .lines()
                .any(|line| line.contains(name) && line.contains("stored view fields unavailable")),
            "{warnings}"
        );
    }
    assert!(
        !warnings.contains("review.skipped") && !warnings.contains("review.guarded"),
        "{warnings}"
    );
    Ok(())
}

#[test]
fn a_missing_deadline_passes_the_guard_but_an_unreadable_view_fails_both_lookups() -> TestResult {
    let project = Project::new()?;
    install_task(&project)?;
    project.write(".ardent/config.yaml", r#"schema: 1
formats: {markdown: {}}
views: {markdown-task: {}}
tag-extensions:
  markdown.checkbox: {requires: [markdown.task.deadline]}
  markdown.file:
    invariants:
      - {name: short, formula: 'descendants.all(d, !has(d.properties.deadline))', message: Short lookup}
      - {name: qualified, formula: 'descendants.all(d, !("markdown.task.deadline" in d.properties))', message: Full lookup}
"#)?;
    project.write("README.md", "- [ ] Pending\n")?;
    let absent = project.sync()?;
    absent.assert_success();
    assert!(
        absent
            .stderr()
            .contains("markdown.task.deadline: required value is missing"),
        "{}",
        absent.stderr()
    );
    assert!(!absent.stderr().contains("lookup"), "{}", absent.stderr());
    project.write(
        ".ardent/views/README.md/markdown-task.yaml",
        "schema: [broken",
    )?;
    let failed = project.sync()?;
    assert_eq!(failed.code(), Some(1));
    assert!(
        !failed.stderr().contains("required value is missing"),
        "{}",
        failed.stderr()
    );
    assert!(
        failed
            .stderr()
            .contains("markdown.task.deadline: stored view fields unavailable"),
        "{}",
        failed.stderr()
    );
    for name in ["Short lookup", "Full lookup"] {
        let warnings = failed.stderr();
        assert!(
            warnings.lines().any(|line| line.contains(name)
                && line.contains("markdown.task.deadline")
                && line.contains("unavailable")),
            "{warnings}"
        );
    }
    Ok(())
}

#[test]
fn broken_tag_view_preserves_other_files_requirement_and_invariant_warnings() -> TestResult {
    use ardent_core::structure::Structure;

    let project = Project::new()?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {score: integer}
    requires: [review.score]
tag-extensions:
  markdown.heading:
    tags: [review]
    invariants:
      - {name: named, formula: 'node.name != "Bad"', message: Rename me}
"#,
    )?;
    project.write("README.md", "# Bad\n")?;
    project.write("docs/spec.md", "# Other\n")?;
    project.write("peer.md", "A target\n")?;
    let warning = "README.md#Bad: #markdown.heading.named: Rename me";
    let missing = "README.md#Bad: review.score";
    let view = ".ardent/views/docs/spec.md/@tags.yaml";
    project.sync()?.assert_success();
    let record = project.path(".ardent/cache/verified/views/project.yaml");
    let original = std::fs::read(&record)?;
    let structure = Structure::from_yaml(&project.structure("docs/spec.md")?)?;
    let fingerprint = &structure.outline.nodes[1].fingerprint;
    let entry = format!(
        "- anchor: {{path: 'docs/spec.md#Other', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{tags: [review]}}\n"
    );
    let check_broken = |entries: &str, error: &str| -> TestResult {
        let saved = format!("schema: 1\nentries:\n{entries}");
        project.write(view, &saved)?;
        let result = project.sync()?;
        assert_eq!(std::fs::read_to_string(project.path(view))?, saved);
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        assert!(result.stderr().contains(error), "{}", result.stderr());
        assert!(result.stderr().contains(warning), "{}", result.stderr());
        assert!(result.stderr().contains(missing), "{}", result.stderr());
        assert!(
            !result
                .stderr()
                .lines()
                .any(|line| line.contains("docs/spec.md#") && line.contains("review.score")),
            "{}",
            result.stderr()
        );
        assert_eq!(std::fs::read(&record)?, original);
        Ok(())
    };
    check_broken("[\n", "@tags.yaml")?;
    check_broken(&entry.repeat(2), "Multiple @tags.yaml entries")?;
    check_broken(&entry.replace("[review]", "[nonexistent]"), "nonexistent")?;

    // A valid reference default must survive the second pass after sync assigns an ID.
    let readme = Structure::from_yaml(&project.structure("README.md")?)?;
    project.write(
        ".ardent/views/README.md/@tags.yaml",
        &format!(
            "schema: 1\nentries:\n- anchor: {{path: README.md, fingerprint: '{}', status: confirmed}}\n  fields: {{}}\n  properties: {{peer: {{type: reference, default: '@[peer.md]'}}}}\n",
            readme.outline.nodes[0].fingerprint
        ),
    )?;
    check_broken(
        &entry.replace(
            "  fields: {tags: [review]}",
            r#"  properties:
    start: integer
    due: {type: integer, formula: 'node.name'}
  requires: ['self.due']
  fields: {'self.start': 4}"#,
        ),
        "expected Integer, got String",
    )?;
    project.write(view, "schema: 1\nentries: []\n")?;
    project.write("docs/spec.md", "No heading\n")?;
    let repaired = project.sync()?;
    repaired.assert_success();
    assert!(repaired.stderr().contains(warning));
    assert!(repaired.stderr().contains(missing));
    project.write("README.md", "# Fixed\n")?;
    let clean = project.sync()?;
    clean.assert_success();
    assert!(!clean.stderr().contains(warning));
    assert!(!clean.stderr().contains(missing));
    Ok(())
}

#[test]
fn rules_read_the_computed_priority_on_each_receiver() -> TestResult {
    let project = Project::new()?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, formula: "this.value * 2"}
    fields: {review.priority: 5}
    requires: [review.priority]
    invariants:
      - {name: priority, formula: 'entity.properties.priority == EXPECTED', message: Wrong priority}
"#;
    let tags = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml");
    let (header, _) = tags.split_once("    fields:").ok_or("missing entry")?;
    project.write("notes.md", include_str!("../../../../examples/notes.md"))?;
    project.write(
        ".ardent/views/notes.md/@tags.yaml",
        &format!("{header}    fields: {{tags: [review], review.priority: 4}}\n"),
    )?;
    for (expected, node_fails) in [("10", true), ("8", false)] {
        project.write(".ardent/config.yaml", &config.replace("EXPECTED", expected))?;
        let result = project.sync()?;
        result.assert_success();
        let warnings = result.stderr();
        assert_eq!(warnings.matches("Wrong priority").count(), 1, "{warnings}");
        assert_eq!(
            warnings.contains("notes.md#list.1/item.2"),
            node_fails,
            "{warnings}"
        );
        assert!(
            !warnings.contains("required value is missing"),
            "{warnings}"
        );
    }
    Ok(())
}

#[test]
fn a_trapped_formula_does_not_spend_the_next_files_budget() -> TestResult {
    let project = Project::new()?;
    let items = (1..=20).collect::<Vec<_>>();
    project.write(
        ".ardent/config.yaml",
        &format!(
            r#"schema: 1
formats: {{markdown: {{}}}}
tag-definitions:
  review:
    properties:
      score:
        type: boolean
        formula: 'node.name != "Slow" ? true : {items:?}.all(i,{items:?}.all(j,{items:?}.all(k,i+j+k>0)))'
tag-extensions:
  markdown.heading:
    tags: [review]
    invariants:
      - {{name: score, formula: 'entity.properties.score', message: Expected true}}
"#
        ),
    )?;
    project.write("README.md", "# Slow\n")?;
    let headings = (0..20)
        .map(|i| format!("# Heading {i}\n"))
        .collect::<String>();
    project.write("docs/spec.md", &headings)?;
    let initial = project.sync()?;
    initial.assert_success();
    assert!(
        initial
            .stderr()
            .contains("README.md#Slow: review.score: CEL execution limit exceeded"),
        "{}",
        initial.stderr()
    );
    assert!(
        !initial.stderr().contains("docs/spec.md"),
        "{}",
        initial.stderr()
    );

    project.write("README.md", "# Fast\n")?;
    let incremental = project.sync()?;
    incremental.assert_success();
    std::fs::remove_file(project.path(".ardent/cache/verified/views/project.yaml"))?;
    let full = project.sync()?;
    full.assert_success();
    assert_eq!(incremental.stderr(), full.stderr());
    assert!(full.stderr().is_empty(), "{}", full.stderr());
    Ok(())
}

#[test]
fn file_diagnostics_match_a_fresh_process_after_edits_moves_and_repairs() -> TestResult {
    use std::fs;
    use std::io::{self, Write};
    let project = Project::new()?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      score: {type: integer, formula: '1'}
      due: string
    requires: [review.score, review.due]
tag-extensions:
  markdown.heading:
    tags: [review]
    invariants:
      - {name: score, formula: 'node.properties.score >= 2', message: Too low}
"#;
    let record = project.path(".ardent/cache/verified/views/project.yaml");
    let compare = || -> io::Result<String> {
        let incremental = project.sync()?;
        incremental.assert_success();
        let first = fs::read(&record)?;
        fs::remove_file(&record)?;
        let full = project.sync()?;
        assert_eq!(incremental.code(), full.code());
        assert_eq!(incremental.stderr(), full.stderr());
        assert_eq!(first, fs::read(&record)?);
        Ok(full.stderr())
    };
    project.write(".ardent/config.yaml", config)?;
    project.write("a.md", "# First\n")?;
    project.write("b.md", "# Second\n")?;
    project.write("clean.md", "")?;
    let before = compare()?;
    assert!(before.contains("a.md#First: review.due"), "{before}");
    assert_eq!(
        before
            .matches("b.md#Second: #markdown.heading.score")
            .count(),
        1
    );
    let intact = fs::read_to_string(&record)?;
    assert!(intact.contains("clean.md"));
    let (header, _) = intact.split_once("warnings:").expect("cached warnings");
    for broken in [
        header,
        "schema: 1\nsignature: old\n",
        "invalid: [",
        "schema: 2\nsignature: stale\n",
    ] {
        fs::write(&record, broken)?;
        assert_eq!(compare()?, before);
    }
    let prior = fs::read(&record)?;
    // A custom section changes the provider revision while keeping its manifest valid.
    fs::OpenOptions::new()
        .append(true)
        .open(project.path(".ardent/plugins/markdown/format.wasm"))?
        .write_all(&[0, 1, 0])?;
    assert_eq!(compare()?, before);
    assert_ne!(fs::read(&record)?, prior);
    project.write("a.md", "fixed\n")?;
    let edited = compare()?;
    assert!(!edited.contains("a.md#First"));
    assert_eq!(
        edited
            .matches("b.md#Second: #markdown.heading.score")
            .count(),
        1
    );
    fs::rename(project.path("b.md"), project.path("c.md"))?;
    let moved = compare()?;
    assert!(moved.contains("c.md#Second"));
    assert!(!moved.contains("b.md#Second"));
    fs::remove_file(project.path("c.md"))?;
    assert!(!compare()?.contains("c.md#Second"));
    project.write(".ardent/config.yaml", &config.replace("'1'", "'2'"))?;
    assert!(!compare()?.contains("Too low"));
    Ok(())
}

#[test]
fn changing_only_the_assignment_or_local_value_rechecks_the_receiver() -> TestResult {
    use std::fs;
    let project = Project::new()?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, formula: 'this.value * 2'}
    fields: {review.priority: 5}
    invariants:
      - {name: high, formula: 'entity.properties.priority >= 10', message: Too low}
"#;
    let record = project.path(".ardent/cache/verified/views/project.yaml");
    let path = ".ardent/views/notes.md/@tags.yaml";
    let (header, _) = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml")
        .split_once("    fields:")
        .ok_or("missing fields")?;
    project.write(".ardent/config.yaml", config)?;
    project.write("notes.md", include_str!("../../../../examples/notes.md"))?;
    for (fields, expected) in [
        ("tags: [review], review.priority: 4", 1),
        ("tags: [review], review.priority: 6", 0),
        ("tags: [review], review.priority: 3", 1),
        ("tags: []", 0),
    ] {
        project.write(path, &format!("{header}    fields: {{{fields}}}\n"))?;
        let result = project.sync()?;
        result.assert_success();
        assert_eq!(
            result.stderr().matches("Too low").count(),
            expected,
            "{}",
            result.stderr()
        );
        let authored = || {
            ["notes.md", ".ardent/config.yaml", path].map(|name| fs::read(project.path(name)).ok())
        };
        let original = authored();
        fs::remove_file(&record)?;
        let full = project.sync()?;
        assert_eq!(full.code(), result.code());
        assert_eq!(full.stderr(), result.stderr());
        assert_eq!(authored(), original);
    }
    Ok(())
}

#[test]
fn sync_reports_all_invalid_rule_and_property_declarations_together() -> TestResult {
    let project = Project::new()?;
    project.write("notes.md", "# Topic\n")?;
    project.write(
        ".ardent/config.yaml",
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {score: {type: integer, formula: "node.name"}}
    invariants:
      - {name: first, formula: "1", message: One}
      - {name: second, formula: "2", message: Two}
    preconditions:
      delete-node:
        - {name: pass, formula: "3", message: Rule}
tag-extensions:
  markdown.heading: {tags: [review]}
"#,
    )?;
    for _ in 0..2 {
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        for key in [
            "#review.first",
            "#review.second",
            "#review.@delete-node.pass",
            "review.score",
        ] {
            assert_eq!(
                result.stderr().matches(key).count(),
                1,
                "{}",
                result.stderr()
            );
        }
    }
    Ok(())
}

#[test]
fn sync_rechecks_optional_formulas_until_repaired() -> TestResult {
    use ardent_core::structure::Structure;
    use std::fs;
    let project = Project::new()?;
    let file = ".ardent/config.yaml";
    let bad = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  issue:\n    properties:\n      count: {type: integer, formula: 'node.name'}\n";
    project.write(file, bad)?;
    project.write("README.md", "# First\n# Second\n")?;
    for _ in 0..2 {
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        for part in ["issue.count", "Integer", "String", "node.name"] {
            assert!(result.stderr().contains(part), "{}", result.stderr());
        }
        assert_eq!(fs::read_to_string(project.path(file))?, bad);
    }
    project.write(file, &bad.replace("node.name", "node.name.size()"))?;
    project.sync()?.assert_success();
    let structure = Structure::from_yaml(&project.structure("README.md")?)?;
    let view = ".ardent/views/README.md/@tags.yaml";
    let mut text = "schema: 1\nentries:\n".to_string();
    for (index, formula) in [(1, "node.name.size()"), (2, "node.name")] {
        let node = &structure.outline.nodes[index];
        text.push_str(&format!(
            "- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}
  properties: {{count: {{type: integer, formula: '{formula}'}}}}
  fields: {{}}
",
            node.path, node.fingerprint
        ));
    }
    project.write(view, &text)?;
    project.write(file, bad)?;
    let mixed = project.sync()?;
    assert_eq!(mixed.code(), Some(1), "{}", mixed.stderr());
    for part in ["issue.count", "README.md#Second", "self.count"] {
        assert!(mixed.stderr().contains(part), "{}", mixed.stderr());
    }
    assert_eq!(fs::read_to_string(project.path(view))?, text);
    assert_eq!(fs::read_to_string(project.path(file))?, bad);
    project.write(file, &bad.replace("node.name", "node.name.size()"))?;
    for _ in 0..2 {
        let result = project.sync()?;
        assert_eq!(result.code(), Some(1), "{}", result.stderr());
        assert!(
            result.stderr().contains("README.md#Second") && result.stderr().contains("self.count"),
            "{}",
            result.stderr()
        );
        assert_eq!(fs::read_to_string(project.path(view))?, text);
    }
    project.write(view, &text.replace("'node.name'", "'1 / 0'"))?;
    let failed = project.sync()?;
    let warnings = failed.stderr();
    assert!(
        warnings.contains("self.count:") && !warnings.contains("self:"),
        "{warnings}"
    );
    project.write(view, &text.replace("'node.name'", "'node.name.size()'"))?;
    project.sync()?.assert_success();
    project.sync()?.assert_success();
    Ok(())
}

#[test]
fn sync_rechecks_plugin_declarations_without_rules_or_receivers() -> TestResult {
    use std::fs;

    let project = Project::new()?;
    install_task(&project)?;
    project.write(
        ".ardent/config.yaml",
        "schema: 1\nformats: {markdown: {}}\nviews: {markdown-task: {}}\n",
    )?;
    project.write("README.md", "plain text\n")?;
    project.sync()?.assert_success();
    for (plugin, key, original, broken) in [
        (
            "markdown",
            "markdown.heading.level",
            "markdown.headingLevel(node)",
            "node.name + 1",
        ),
        (
            "markdown-task",
            "markdown.task.deadline",
            r#""inline": true"#,
            r#""inline": true
        "formula": "node.name + 1""#,
        ),
    ] {
        let path = format!(".ardent/plugins/{plugin}/plugin.yaml");
        let text = fs::read_to_string(project.path(&path))?;
        let invalid = text.replace(original, broken);
        project.write(&path, &invalid)?;
        for _ in 0..2 {
            let result = project.sync()?;
            assert_eq!(result.code(), Some(1), "{}", result.stderr());
            assert!(
                result.stderr().contains(key) && result.stderr().contains("node.name + 1"),
                "{}",
                result.stderr()
            );
            assert_eq!(fs::read_to_string(project.path(&path))?, invalid);
        }
        project.write(&path, &text)?;
        project.sync()?.assert_success();
    }
    Ok(())
}
