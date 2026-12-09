mod tag_labels;
mod yaml_example;

use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::config::Config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::structure::{self, Stamp, Structure};
use ardent_format::{FormatPlugin, InstalledPackages};
use ardent_tui::Document;

use super::{DocumentPlugins, load, open_document};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const HEADING: &str = "notes.md#Installation steps";
const FILE: &str = "notes.md";
const SOURCE: &str = "\
# Installation steps
- [x] Download
- [x] Unpack
- [ ] Apply
- Plain item

## Verify
- [x] Build
- [ ] Test

# Empty

# Other
- [x] Outside
";

fn readme_rules() -> Result<Config, Box<dyn Error>> {
    let yaml = include_str!("../../../../README.md")
        .split("```yaml\n")
        .skip(1)
        .filter_map(|block| block.split_once("\n```").map(|(yaml, _)| yaml))
        .find(|yaml| yaml.lines().any(|line| line == "computed:"))
        .ok_or("README is missing the computed rules example")?;
    let config = if yaml.lines().any(|line| line.starts_with("schema:")) {
        yaml.to_owned()
    } else {
        format!("schema: 1\n{yaml}")
    };
    Ok(Config::browse_settings(&config)?)
}

fn install(dir: &Path, name: &str, component: &str) -> TestResult {
    let package = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../plugins")
        .join(name);
    let installed = dir.join("plugins").join(name);
    fs::create_dir_all(&installed)?;
    for file in ["plugin.yaml", component] {
        fs::copy(package.join(file), installed.join(file))?;
    }
    Ok(())
}

fn scan(root: &Path, path: &str, plugin: &mut FormatPlugin, text: &str) -> TestResult {
    let source = text.as_bytes();
    fs::write(root.join(path), source)?;
    let stamp = Stamp {
        size: source.len() as u64,
        mtime: fs::metadata(root.join(path))?.modified()?,
        hash: structure::content_hash(source),
        format: plugin.name.clone(),
        format_version: plugin.version.clone(),
        format_hash: plugin.format_hash.clone(),
    };
    let outline = plugin.outline(path, source)?;
    let structure = Structure::new(stamp, outline);
    layout::write_atomic(
        &root.join(ARDENT_DIR),
        layout::structure_path(path),
        structure.to_yaml()?.as_bytes(),
    )?;
    Ok(())
}

fn named_headings(document: &Document) -> Vec<usize> {
    document
        .names
        .keys()
        .copied()
        .filter(|&index| document.outline.nodes[index].kind == "heading")
        .collect()
}

fn check_heading(document: &Document, label: &str, checked: usize, total: usize, deadlines: usize) {
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    let index = document
        .outline
        .nodes
        .iter()
        .position(|n| n.kind == "heading" && n.label == label)
        .expect("heading in test source");
    assert_eq!(
        document.names[&index],
        format!("{label} [{checked}/{total}]")
    );
    let properties = &document.properties[&index];
    for (name, value) in [
        ("root.name", label),
        ("@computed.name", document.names[&index].as_str()),
    ] {
        assert!(
            properties
                .iter()
                .any(|p| p.name == name && p.value == value),
            "{name}"
        );
    }
    for (name, value) in [
        ("checked_count", checked),
        ("task_count", total),
        ("unfinished_with_deadline", deadlines),
    ] {
        let position = properties
            .iter()
            .position(|p| p.name == name)
            .expect("documented computed property");
        assert_eq!(properties[position].value, value.to_string());
        let (_, definition) = document
            .property_definition(index, position)
            .expect("declaration");
        assert_eq!(definition.value_type, "Dyn");
        assert!(properties[position].inline);
        assert_eq!(
            document.edits[&(index, position)].kind,
            ardent_core::properties::EditKind::Formula
        );
    }
}

#[test]
fn reopening_a_definition_reads_the_latest_save_without_a_watcher_update() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, SOURCE)?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);

    for formula in ["21", "4", "6"] {
        fs::write(
            dir.join("config.yaml"),
            format!(
                "schema: 1\ncomputed:\n  markdown:\n    '{HEADING}':\n      properties: {{count: '{formula}'}}\n      name: '$label [$count]'\n"
            ),
        )?;
        let reopened = open_document(root, FILE, &mut plugins, |_| {})?;
        assert_eq!(
            reopened.names[&1],
            format!("Installation steps [{formula}]")
        );
        let count = reopened
            .edits
            .values()
            .find(|row| row.field == "count")
            .ok_or("missing count definition")?;
        assert_eq!(count.original, formula);
    }
    Ok(())
}

#[test]
fn documented_heading_progress_follows_source_and_stored_edits() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, SOURCE)?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    plugins
        .computed
        .configure(readme_rules()?.computed.unwrap_or_default(), None);
    let open = |plugins: &mut DocumentPlugins| load(root, FILE, plugins, |_| {});

    let document = open(&mut plugins)?;
    check_heading(&document, "Installation steps", 2, 3, 0);
    assert_eq!(named_headings(&document), [1]);

    let configured = readme_rules()?.computed.ok_or("missing README rules")?;
    let mut more = configured.clone();
    let nodes = more
        .get_mut("markdown")
        .ok_or("missing Markdown definitions")?;
    let rule = nodes
        .get(HEADING)
        .ok_or("missing heading definition")?
        .clone();
    nodes.insert(format!("{HEADING}/Verify"), rule.clone());
    nodes.insert("notes.md#Empty".into(), rule);
    plugins.computed.configure(more, None);
    let selected = open(&mut plugins)?;
    check_heading(&selected, "Installation steps", 2, 3, 0);
    check_heading(&selected, "Verify", 1, 2, 0);
    check_heading(&selected, "Empty", 0, 0, 0);
    plugins.computed.configure(configured, None);
    let pending = document
        .outline
        .nodes
        .iter()
        .find(|node| {
            node.kind == "item" && document.bytes[node.range.clone()].starts_with(b"- [ ] Apply")
        })
        .ok_or("missing unchecked item")?;
    let anchor = format!(
        "{{path: '{}', fingerprint: '{}', status: confirmed}}",
        pending.path, pending.fingerprint
    );

    install(&dir, "markdown-task", "view.wasm")?;
    let probe = dir.join("plugins/test-view");
    fs::create_dir(&probe)?;
    fs::write(
        probe.join("plugin.yaml"),
        "schema: 1\nname: test-view\nversion: 0.1.0\nkind: view\ncomponent: view.wasm\n",
    )?;
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ardent-format/tests/components/test-view.wasm"),
        probe.join("view.wasm"),
    )?;
    let packages = InstalledPackages::discover(&dir)?;
    plugins.views.push(
        packages
            .load_view("markdown-task")?
            .ok_or("missing deadline view")?,
    );
    plugins.views.push(
        packages
            .load_view("test-view")?
            .ok_or("missing test view")?,
    );
    let enabled = open(&mut plugins)?;
    for (index, node) in enabled.outline.nodes.iter().enumerate() {
        if node.type_tag == "markdown.heading" {
            assert_eq!(
                enabled.node_edit_action(index),
                Some("@set-property system.root.name")
            );
        } else if node.type_tag == "markdown.checkbox" || node.type_tag == "markdown.item" {
            assert_eq!(enabled.node_edit_action(index), Some(""));
        }
        let has_task = enabled
            .tags
            .get(&index)
            .is_some_and(|tags| tags.iter().any(|id| id == "markdown.task"));
        assert!(!has_task);
        assert_eq!(
            enabled.edits.values().any(|target| target.node == node.path
                && target.field == "deadline"
                && target.entry.is_empty()),
            node.type_tag == "markdown.checkbox"
        );
    }
    assert!(
        document
            .tag_definitions
            .inspect_tag("markdown.task")
            .is_none()
    );
    assert!(!dir.join("views/notes.md/markdown-task.yaml").exists());
    let entries = format!(
        "  - id: 4k2m9qx7tb\n    anchor: {anchor}\n    fields: {{deadline: '2026-12-01'}}\n"
    );
    let duplicate = entries.replace("4k2m9qx7tb", "m3tz8e5kdp");
    let other = document
        .outline
        .nodes
        .iter()
        .find(|n| n.kind == "item" && document.bytes[n.range.clone()].starts_with(b"- [ ] Test"))
        .ok_or("missing second unchecked item")?;
    let orphan = format!(
        "  - id: 7n8c5rw6pk\n    anchor: {{path: '{}', fingerprint: '{}', status: orphan}}\n    fields: {{deadline: tomorrow}}\n",
        other.path, other.fingerprint
    );
    let stored = format!("schema: 1\nentries:\n{entries}{duplicate}{orphan}");
    layout::write_atomic(&dir, "views/notes.md/markdown-task.yaml", stored.as_bytes())?;
    let with_deadline = open(&mut plugins)?;
    assert_eq!(with_deadline.bytes, document.bytes);
    check_heading(&with_deadline, "Installation steps", 2, 3, 1);
    assert_eq!(named_headings(&with_deadline), [1]);
    let (&(item, row), edit) = with_deadline
        .edits
        .iter()
        .find(|(_, target)| target.field == "deadline" && target.entry == "4k2m9qx7tb")
        .ok_or("missing deadline editor")?;
    assert_eq!(with_deadline.outline.nodes[item].path, pending.path);
    assert_eq!(
        with_deadline.properties[&item][row].name,
        "4k2m9qx7tb.markdown-task.deadline"
    );
    assert_eq!(
        with_deadline.properties[&item][row + 1].name,
        "m3tz8e5kdp.markdown-task.deadline"
    );
    assert_eq!(edit.entry, "4k2m9qx7tb");

    let probe_file = "views/notes.md/test-view.yaml";
    layout::write_atomic(&dir, probe_file, b"schema: [broken")?;
    check_heading(&open(&mut plugins)?, "Installation steps", 2, 3, 1);

    let mut rules = readme_rules()?.computed.ok_or("missing README rules")?;
    let heading_rule = rules
        .get_mut("markdown")
        .and_then(|kinds| kinds.get_mut(HEADING))
        .ok_or("missing heading rule")?;
    heading_rule.properties.insert(
        "all_views".into(),
        "size(node.views) + descendants.size()".into(),
    );
    heading_rule
        .properties
        .insert("lookup".into(), "node.label in node.views".into());
    plugins.computed.configure(rules, None);
    let broken = open(&mut plugins)?;
    assert!(
        broken
            .diagnostics
            .iter()
            .any(|e| e.contains("all_views:") && e.contains("test-view"))
    );
    assert!(
        broken
            .diagnostics
            .iter()
            .any(|e| e.contains("lookup:") && e.contains("test-view"))
    );
    assert_eq!(broken.names[&1], "Installation steps [2/3]");
    // Only the child entry fails validation; the heading's own view map is still complete.
    let bad_entry = format!(
        "schema: 1\nentries:\n  - anchor: {anchor}\n    fields: {{expect-label: missing}}\n"
    );
    layout::write_atomic(&dir, probe_file, bad_entry.as_bytes())?;
    let scoped = open(&mut plugins)?;
    assert!(scoped.diagnostics.is_empty(), "{:?}", scoped.diagnostics);
    assert!(scoped.properties[&1].iter().any(|p| p.name == "all_views"));
    layout::write_atomic(&dir, probe_file, b"schema: 1\nentries: []\n")?;
    plugins
        .computed
        .configure(readme_rules()?.computed.unwrap_or_default(), None);

    layout::write_atomic(
        &dir,
        "views/notes.md/markdown-task.yaml",
        b"schema: [broken",
    )?;
    let incomplete = open(&mut plugins)?;
    let heading = &incomplete.properties[&1];
    assert!(
        heading
            .iter()
            .any(|p| p.name == "checked_count" && p.value == "2")
    );
    assert!(
        heading
            .iter()
            .any(|p| p.name == "unfinished_with_deadline" && p.value == "<error>")
    );
    assert!(
        incomplete
            .diagnostics
            .iter()
            .any(|s| s.contains("unfinished_with_deadline") && s.contains("unavailable"))
    );
    layout::write_atomic(&dir, "views/notes.md/markdown-task.yaml", stored.as_bytes())?;

    let updated = SOURCE.replace("- [ ] Apply", "- [x] Apply");
    scan(root, FILE, &mut plugins.formats[0], &updated)?;
    let checked = open(&mut plugins)?;
    check_heading(&checked, "Installation steps", 3, 3, 0);
    assert_eq!(
        checked.outline.nodes[1].path,
        document.outline.nodes[1].path
    );
    assert!(
        checked.bytes[checked.outline.nodes[1].range.clone()]
            .starts_with(b"# Installation steps\n")
    );
    let mut rules = readme_rules()?.computed.ok_or("missing README rules")?;
    rules
        .get_mut("markdown")
        .and_then(|kinds| kinds.get_mut(HEADING))
        .ok_or("missing heading rule")?
        .properties
        .insert("checked_count".into(), "9".into());
    plugins.computed.configure(rules, None);
    assert_eq!(open(&mut plugins)?.names[&1], "Installation steps [9/3]");
    plugins.computed.configure(Default::default(), None);
    let removed = open(&mut plugins)?;
    assert!(named_headings(&removed).is_empty());
    assert!(
        removed
            .properties
            .values()
            .flatten()
            .all(|p| p.name != "checked_count")
    );
    assert_eq!(fs::read_to_string(root.join(FILE))?, updated);
    Ok(())
}

#[test]
fn stored_fields_keep_an_empty_body_visible_without_a_display_row() -> TestResult {
    use crate::sync::{self, Run};

    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    install(&dir, "markdown-task", "view.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {rust: {}}\nviews: {markdown-task: {}}\n",
    )?;
    fs::write(root.join("lib.rs"), "fn ping() {}")?;
    let views = dir.join("views/lib.rs");
    fs::create_dir_all(&views)?;
    let deadline = views.join("markdown-task.yaml");
    fs::write(
        &deadline,
        "schema: 1
entries:
- anchor: {path: 'lib.rs#fn ping/body', fingerprint: '0000000000000000', status: confirmed}
  fields: {deadline: Friday}
",
    )?;
    for visible in [true, true, false] {
        if !visible {
            fs::remove_file(&deadline)?;
        }
        let report = sync::run_at(&sync::Project::new(root), Run::Browse { verify: None })
            .map_err(|error| error.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let mut plugins = DocumentPlugins::new(report.browse_formats);
        plugins.views = report.views;
        plugins.authored_view_nodes = report.authored_view_nodes;
        let document = load(root, "lib.rs", &mut plugins, |_| {})?;
        let body = document
            .outline
            .nodes
            .iter()
            .position(|node| node.label == "body")
            .ok_or("missing body")?;
        assert_eq!(!document.hidden_empty_nodes.contains(&body), visible);
        assert!(
            document.properties[&body]
                .iter()
                .all(|row| row.name != "deadline")
        );
    }
    Ok(())
}

#[test]
fn rust_parts_keep_their_paths_and_computed_inputs_when_hidden() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    let path = "sample.rs";
    let source = "fn unit(  ) -> () {  }
fn annotated(/*keep*/) { /*keep*/ }
";
    install(&dir, "rust", "format.wasm")?;
    let mut rust = FormatPlugin::load(&dir, "rust")?.ok_or("missing Rust format")?;
    scan(root, path, &mut rust, source)?;
    let mut plugins = DocumentPlugins::new(vec![rust]);
    let config = Config::from_yaml(
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {color: "#0000ff"}
computed:
  rust:
    'sample.rs#fn unit':
      properties: {parts: 'descendants.size()'}
"##,
    )?;
    plugins.tag_definitions = config.tag_definitions;
    plugins
        .computed
        .configure(config.computed.unwrap_or_default(), None);

    let document = load(root, path, &mut plugins, |_| {})?;
    let index = |suffix: &str| {
        document
            .outline
            .nodes
            .iter()
            .position(|node| node.path == format!("{path}#{suffix}"))
            .expect("part in the model")
    };
    let unit = index("fn unit");
    assert!(
        document.properties[&unit]
            .iter()
            .any(|row| row.name == "parts" && row.value == "4")
    );
    let hidden = &document.hidden_empty_nodes;
    for part in ["generic-params", "params", "where", "body"] {
        assert!(
            hidden.contains(&index(&format!("fn unit/{part}"))),
            "{part}"
        );
    }
    for written in ["fn annotated/params", "fn annotated/body"] {
        assert!(!hidden.contains(&index(written)), "{written}");
    }

    let mut yaml = String::from("schema: 1\nentries:\n");
    for (part, fields) in [
        ("where", "{system.root.show-when-empty: true}"),
        (
            "generic-params",
            "{system.root.show-when-empty: false, tags: []}",
        ),
        ("params", "{system.root.description: reviewed}"),
        ("body", "{tags: [review]}"),
    ] {
        let node = &document.outline.nodes[index(&format!("fn unit/{part}"))];
        yaml.push_str(&format!(
            "- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {fields}\n",
            node.path, node.fingerprint
        ));
    }
    layout::write_atomic(
        &dir,
        Path::new("views/sample.rs/@tags.yaml"),
        yaml.as_bytes(),
    )?;
    let reopened = load(root, path, &mut plugins, |_| {})?;
    assert!(
        reopened.diagnostics.is_empty(),
        "{:?}",
        reopened.diagnostics
    );
    assert_eq!(document.outline, reopened.outline);
    for part in ["where", "params", "body"] {
        assert!(
            !reopened
                .hidden_empty_nodes
                .contains(&index(&format!("fn unit/{part}"))),
            "{part}"
        );
    }
    assert!(
        reopened
            .hidden_empty_nodes
            .contains(&index("fn unit/generic-params"))
    );
    Ok(())
}

#[test]
fn parent_tag_defaults_fill_matching_child_properties_before_instance_overrides() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    let path = "lib.rs";
    let source = "fn first() {}\nfn second() {}\n";
    install(&dir, "rust", "format.wasm")?;
    let mut rust = FormatPlugin::load(&dir, "rust")?.ok_or("missing Rust format")?;
    scan(root, path, &mut rust, source)?;
    let mut plugins = DocumentPlugins::new(vec![rust]);
    plugins.tag_definitions = Config::from_yaml(
        r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {color: "#4477aa", properties: {priority: {value-type: integer, inline: true}}}
  extra: {color: "#777777", children: [params]}
tag-extensions:
  rust.fn:
    child-defaults:
      params: {system.root.description: inputs, system.root.show-when-empty: true, review.priority: 0}
"##,
    )?
    .tag_definitions;
    let original = load(root, path, &mut plugins, |_| {})?;
    let check = |doc: &Document, name: &str, shown: bool, description: &str| {
        let index = doc
            .outline
            .nodes
            .iter()
            .position(|node| node.path == name)
            .expect("child");
        assert_eq!(!doc.hidden_empty_nodes.contains(&index), shown, "{name}");
        let rows = &doc.properties[&index];
        assert!(
            rows.iter()
                .any(|row| row.name == "description" && row.value == description),
            "{name}: {rows:?}"
        );
        index
    };
    let first = "lib.rs#fn first/params";
    let second = "lib.rs#fn second/params";
    let one = check(&original, first, true, "inputs");
    let two = check(&original, second, true, "inputs");
    assert!(
        original.properties[&two]
            .iter()
            .all(|p| p.name != "priority")
    );

    let mut yaml = String::from("schema: 1\nentries:\n");
    for (index, fields) in [
        (0, "{tags: [extra]}"),
        (one, "{system.root.show-when-empty: false}"),
        (two, "{tags: [review], system.root.description: ''}"),
    ] {
        let node = &original.outline.nodes[index];
        yaml.push_str(&format!(
            "- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {fields}\n",
            node.path, node.fingerprint
        ));
    }
    let tag_file = "views/lib.rs/@tags.yaml";
    layout::write_atomic(&dir, tag_file, yaml.as_bytes())?;
    let updated = load(root, path, &mut plugins, |_| {})?;
    assert!(updated.diagnostics.is_empty(), "{:?}", updated.diagnostics);
    let one = check(&updated, first, false, "inputs");
    assert!(
        updated.properties[&one]
            .iter()
            .any(|row| row.name == "show-when-empty" && row.value == "false")
    );
    let two = check(&updated, second, true, "");
    assert!(
        updated.properties[&two]
            .iter()
            .any(|row| row.name == "priority" && row.value == "0" && row.inline)
    );
    check(&updated, "lib.rs#params", true, "");
    assert_eq!(fs::read_to_string(root.join(path))?, source);
    assert_eq!(fs::read_to_string(dir.join(tag_file))?, yaml);
    Ok(())
}
