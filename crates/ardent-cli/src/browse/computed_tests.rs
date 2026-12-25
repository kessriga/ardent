mod check_counter;
mod datetime;
mod predicates;
mod tag_labels;
mod yaml_example;

use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::config::Config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::structure::{self, Stamp, Structure};
use ardent_core::tags::ValueType;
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

#[test]
fn format_functions_read_the_selected_descendants_after_source_edits() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1
formats: {markdown: {}}
tag-definitions:
  summary:
    properties: {depth: integer, file-depth: integer}
    computed:
      summary.file-depth: {formula: markdown.headingLevel(node)}
      summary.depth:
        formula: descendants.filter(n, n.kind == 'heading').map(n, markdown.headingLevel(n))[1] + 10
tag-extensions:
  markdown.file: {tags: [summary]}
",
    )?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    let mut plugins = DocumentPlugins::new(vec![markdown.clone()]);
    for (source, depth) in [
        ("# First\n\nSecond\n------\n", 2),
        ("# First\n\n#### Second\n", 4),
    ] {
        scan(root, FILE, &mut markdown, source)?;
        let document = open_document(root, FILE, &mut plugins, |_| {})?;
        assert!(
            matches!(document.diagnostics.as_slice(), [error]
            if error.contains("summary.file-depth") && error.contains("markdown.headingLevel is unavailable on this node")),
            "{:?}",
            document.diagnostics
        );
        let heading = document
            .outline
            .nodes
            .iter()
            .position(|node| node.name() == "Second")
            .ok_or("missing Second")?;
        for (index, key, expected) in [
            (0, "summary.depth", depth + 10),
            (heading, "markdown.heading.level", depth),
        ] {
            let (&(_, row), _) = document
                .declarations
                .range((index, 0)..=(index, usize::MAX))
                .find(|(_, id)| id.as_str() == key)
                .ok_or("missing property")?;
            assert_eq!(document.properties[&index][row].value, expected.to_string());
            assert!(!document.edits.contains_key(&(index, row)));
        }
    }
    Ok(())
}

#[test]
fn range_formulas_use_the_selected_nodes_and_preserve_endpoint_types() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  summary:
    properties: {span: range, length: integer, text: string, missing: range, present: boolean}
    computed:
      summary.span: {formula: "sourceRange(children[1])"}
      summary.length: {formula: "node.properties.span.end - node.properties.span.start"}
      summary.text: {formula: "'12..27'"}
      summary.missing: {formula: "null"}
      summary.present: {formula: "has(node.properties.missing)"}
tag-extensions:
  markdown.file: {tags: [summary]}
"#,
    )?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    let mut plugins = DocumentPlugins::new(vec![markdown.clone()]);
    for source in ["# First\n\n# π", "# Previous\n\n# Longer heading"] {
        let start = source.rfind('#').ok_or("missing heading marker")?;
        scan(root, FILE, &mut markdown, source)?;
        let document = open_document(root, FILE, &mut plugins, |_| {})?;
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        for (key, expected) in [
            ("system.node.source-range", format!("0..{}", source.len())),
            ("summary.span", format!("{start}..{}", source.len())),
            ("summary.length", (source.len() - start).to_string()),
            ("summary.text", "12..27".into()),
            ("summary.missing", String::new()),
            ("summary.present", "false".into()),
        ] {
            let (&(_, row), _) = document
                .declarations
                .range((0, 0)..=(0, usize::MAX))
                .find(|(_, id)| id.as_str() == key)
                .ok_or_else(|| format!("missing {key}"))?;
            assert_eq!(document.properties[&0][row].value, expected, "{key}");
        }
    }
    Ok(())
}

#[test]
fn rust_ranges_distinguish_omitted_slots_from_written_syntax() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  signature:
    properties: {constraint: range}
    computed:
      signature.constraint: {formula: "sourceRange(children.filter(c, c.name == 'where').only())"}
tag-extensions:
  rust.fn: {tags: [signature]}
"#,
    )?;
    let path = "lib.rs";
    let mut rust = FormatPlugin::load(&dir, "rust")?.ok_or("missing Rust format")?;
    let mut plugins = DocumentPlugins::new(vec![rust.clone()]);
    for (source, where_span) in [
        ("", ""),
        ("fn f() {}", ""),
        ("fn f<T>() where T: Copy {}", "10..23"),
    ] {
        scan(root, path, &mut rust, source)?;
        let document = open_document(root, path, &mut plugins, |_| {})?;
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        let property = |path: &str, key: &str| {
            let node = document.outline.nodes.iter().position(|n| n.path == path)?;
            let (&(_, row), _) = document
                .declarations
                .range((node, 0)..=(node, usize::MAX))
                .find(|(_, id)| id.as_str() == key)?;
            Some(document.properties.get(&node)?.get(row)?.value.as_str())
        };
        let file_span = format!("0..{}", source.len());
        assert_eq!(
            property(path, "system.node.source-range"),
            Some(file_span.as_str())
        );
        if !source.is_empty() {
            assert_eq!(
                property("lib.rs#fn f/where", "system.node.source-range"),
                Some(where_span)
            );
            assert_eq!(
                property("lib.rs#fn f", "signature.constraint"),
                Some(where_span)
            );
            let start = source.find('{').ok_or("missing body")?;
            let body_span = format!("{start}..{}", source.len());
            assert_eq!(
                property("lib.rs#fn f/body", "system.node.source-range"),
                Some(body_span.as_str())
            );
        }
    }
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

const PROGRESS: &str = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  progress:
    properties:
      checked-count: integer
      task-count: integer
      unfinished-with-deadline: integer
    computed:
      progress.checked-count: {formula: 'descendants.filter(n, n.in_section && has(n.properties.checked) && n.properties.checked == "true").size()'}
      progress.task-count: {formula: 'descendants.filter(n, n.in_section && has(n.properties.checked)).size()'}
      progress.unfinished-with-deadline:
        formula: >-
          descendants.filter(n, n.in_section && has(n.properties.checked) && n.properties.checked == "false" &&
            "markdown-task" in n.views && n.views["markdown-task"].exists(e, has(e.deadline))).size()
      system.node.label: {template: '$label [${checked-count}/${task-count}]'}
"#;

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
        .expect("heading");
    assert_eq!(
        document.names[&index],
        format!("{label} [{checked}/{total}]")
    );
    for (name, value) in [
        ("checked-count", checked),
        ("task-count", total),
        ("unfinished-with-deadline", deadlines),
    ] {
        let row = document.properties[&index]
            .iter()
            .position(|p| p.name == name)
            .expect("computed property");
        assert_eq!(document.properties[&index][row].value, value.to_string());
        assert_eq!(
            document
                .property_definition(index, row)
                .expect("declared property")
                .1
                .kind(),
            Some(ValueType::Integer)
        );
        assert!(!document.edits.contains_key(&(index, row)));
    }
}

#[test]
fn assigned_tag_formulas_follow_source_and_stored_edits() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, SOURCE)?;
    fs::write(dir.join("config.yaml"), PROGRESS)?;
    let outline = markdown.outline(FILE, SOURCE.as_bytes())?;
    let heading = outline
        .nodes
        .iter()
        .find(|node| node.path == HEADING)
        .ok_or("heading")?;
    let assignment = format!(
        "schema: 1\nentries:\n  - anchor: {{path: '{HEADING}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [progress]}}\n",
        heading.fingerprint
    );
    layout::write_atomic(&dir, "views/notes.md/@tags.yaml", assignment.as_bytes())?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    let open = |plugins: &mut DocumentPlugins| open_document(root, FILE, plugins, |_| {});
    let document = open(&mut plugins)?;
    check_heading(&document, "Installation steps", 2, 3, 0);
    assert_eq!(named_headings(&document), [1]);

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

    install(&dir, "datetime", "value.wasm")?;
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
    plugins
        .computed
        .values
        .insert(packages.load_value("datetime")?.ok_or("missing datetime")?);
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

    let local = assignment.replace(
        "    fields: {tags: [progress]}",
        r#"    id: 8m2tw4g6kp
    created: 2026-11-30T00:00:00Z
    properties:
      score: {type: integer, formula: 'descendants.exists(n, "markdown-task" in n.views) ? this.value * 2 : 0'}
    fields: {"self.score": 4}"#,
    );
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    layout::write_atomic(&dir, "views/notes.md/@tags.yaml", local.as_bytes())?;
    let local_doc = open(&mut plugins)?;
    let (&pos, _) = local_doc
        .declarations
        .iter()
        .find(|(_, key)| key.as_str() == "self:8m2tw4g6kp.score")
        .ok_or("missing node-local formula")?;
    assert_eq!(
        local_doc.properties[&pos.0][pos.1].value, "8",
        "{:?}",
        local_doc.diagnostics
    );
    assert_eq!(local_doc.local_values[&pos], ValueType::Integer.parse("4"));
    fs::write(dir.join("config.yaml"), PROGRESS)?;
    layout::write_atomic(&dir, "views/notes.md/@tags.yaml", assignment.as_bytes())?;

    let probe_file = "views/notes.md/test-view.yaml";
    layout::write_atomic(&dir, probe_file, b"schema: [broken")?;
    check_heading(&open(&mut plugins)?, "Installation steps", 2, 3, 1);

    let extended = PROGRESS.replace(
        "    computed:",
        "      all-views: integer\n      lookup: boolean\n    computed:\n      progress.all-views: {formula: 'size(node.views) + descendants.size()'}\n      progress.lookup: {formula: 'node.label in node.views'}",
    );
    fs::write(dir.join("config.yaml"), extended)?;
    let broken = open(&mut plugins)?;
    assert!(
        broken
            .diagnostics
            .iter()
            .any(|e| e.contains("all-views:") && e.contains("test-view"))
    );
    assert!(
        broken.properties[&1]
            .iter()
            .any(|p| p.name == "lookup" && p.value == "false"),
        "{:?}",
        broken.diagnostics
    );
    assert_eq!(broken.names[&1], "Installation steps [2/3]");
    // Only the child entry fails validation; the heading's own view map is still complete.
    let bad_entry = format!(
        "schema: 1\nentries:\n  - anchor: {anchor}\n    fields: {{expect-label: missing}}\n"
    );
    layout::write_atomic(&dir, probe_file, bad_entry.as_bytes())?;
    let scoped = open(&mut plugins)?;
    assert!(scoped.diagnostics.is_empty(), "{:?}", scoped.diagnostics);
    assert!(scoped.properties[&1].iter().any(|p| p.name == "all-views"));
    layout::write_atomic(&dir, probe_file, b"schema: 1\nentries: []\n")?;
    fs::write(dir.join("config.yaml"), PROGRESS)?;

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
            .any(|p| p.name == "checked-count" && p.value == "2")
    );
    assert!(
        heading
            .iter()
            .any(|p| p.name == "unfinished-with-deadline" && p.value.starts_with("<error:"))
    );
    assert!(
        incomplete
            .diagnostics
            .iter()
            .any(|s| s.contains("unfinished-with-deadline") && s.contains("unavailable"))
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
    let edited = PROGRESS.replace("descendants.filter(n, n.in_section && has(n.properties.checked) && n.properties.checked == \"true\").size()", "9");
    fs::write(dir.join("config.yaml"), edited)?;
    assert_eq!(open(&mut plugins)?.names[&1], "Installation steps [9/3]");
    layout::write_atomic(
        &dir,
        "views/notes.md/@tags.yaml",
        b"schema: 1\nentries: []\n",
    )?;
    assert!(named_headings(&open(&mut plugins)?).is_empty());
    assert_eq!(fs::read_to_string(root.join(FILE))?, updated);
    Ok(())
}

#[test]
fn paragraph_tag_formulas_and_templates_read_source_content() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut format = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut format, "Hello\n")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  echo:
    properties: {same: boolean}
    computed:
      echo.same: {formula: 'node.properties.text == node.properties.content'}
      system.node.label: {template: '$text | $content | $same'}
tag-extensions:
  markdown.paragraph: {tags: [echo]}
"#;
    let explicit = config.replace(
        "properties: {same: boolean}",
        "properties: {same: boolean, text: string}\n    fields: {echo.text: own}",
    );
    let absent = config
        .replace(
            "properties: {same: boolean}",
            "properties: {same: boolean, text: string}",
        )
        .replace(
            "node.properties.text == node.properties.content",
            "!has(node.properties.text) && !(\"echo.text\" in node.properties)",
        )
        .replace("$text | ", "");
    let null = absent.replace("text: string", "text: {type: string, formula: 'null'}");
    let mut plugins = DocumentPlugins::new(vec![format]);
    for (settings, name, text_count) in [
        (config, "Hello | Hello | true", 0),
        (explicit.as_str(), "own | Hello | false", 1),
        (absent.as_str(), "Hello | true", 1),
        (null.as_str(), "Hello | true", 1),
    ] {
        fs::write(dir.join("config.yaml"), settings)?;
        let document = open_document(root, FILE, &mut plugins, |_| {})?;
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        assert_eq!(document.names[&1], name);
        assert_eq!(
            document.properties[&1]
                .iter()
                .filter(|row| row.name == "text")
                .count(),
            text_count,
        );
    }
    Ok(())
}

#[test]
fn stored_fields_keep_an_empty_body_visible_without_a_display_row() -> TestResult {
    use crate::sync::{self, Run};

    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    install(&dir, "markdown", "format.wasm")?;
    install(&dir, "datetime", "value.wasm")?;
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
  part-count:
    properties: {parts: integer}
    computed: {part-count.parts: {formula: 'descendants.size()'}}
tag-extensions:
  rust.fn: {tags: [part-count]}
"##,
    )?;
    plugins.tag_definitions = config.tag_definitions;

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
fn formulas_include_named_child_defaults_between_prototypes_and_local_values() -> TestResult {
    use ardent_core::view::FieldValue;
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "rust", "format.wasm")?;
    let mut rust = FormatPlugin::load(&dir, "rust")?.ok_or("missing Rust format")?;
    scan(root, "lib.rs", &mut rust, "fn first() {}\n")?;
    let mut plugins = DocumentPlugins::new(vec![rust]);
    plugins.tag_definitions = Config::from_yaml(
        r#"schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, formula: "this.value == null ? replace(this) : this.value"}
      numbers: {type: list<integer>, formula: "union(this)"}
      positives: {type: list<integer>, formula: "union(this).filter(v, v > 0)"}
      category: tag
      route: {type: tag, formula: "replace(this) == null ? null : replace(this)"}
    fields: {review.priority: 5, review.numbers: [5], review.positives: [5], review.category: review, review.route: review}
tag-extensions:
  rust.fn:
    child-defaults:
      params: {review.priority: 3, review.numbers: [3], review.positives: [3], review.category: "", review.route: ""}
  rust.params:
    tags: [review]
"#,
    )?
    .tag_definitions;
    let path = "lib.rs#fn first/params";
    for (priority, items) in [(3, vec![5, 3]), (8, vec![5, 3, 8])] {
        let doc = super::load_candidate(root, "lib.rs", &mut plugins, |_| {}, None)?.file;
        let node = doc
            .outline
            .nodes
            .iter()
            .position(|node| node.path == path)
            .ok_or("params")?;
        assert_eq!(
            doc.property(node, "review.priority")?
                .ok_or("priority")?
                .required()?,
            &FieldValue::Integer(priority)
        );
        for key in ["review.category", "review.route"] {
            assert_eq!(
                doc.property(node, key)?.ok_or("selection")?.effective,
                Ok(None),
                "{key}"
            );
        }
        for key in ["review.numbers", "review.positives"] {
            let slot = doc.property_slot(node, key)?.ok_or("list")?;
            assert_eq!(
                doc.text(slot),
                Some(serde_json::to_string(&items)?),
                "{key}: {:?}",
                doc.diagnostics
            );
        }
        if priority == 3 {
            let fingerprint = &doc.outline.nodes[node].fingerprint;
            let yaml = format!(
                "schema: 1\nentries:\n- anchor: {{path: '{path}', fingerprint: '{fingerprint}', status: confirmed}}\n  fields: {{review.priority: 8, review.numbers: [8], review.positives: [8]}}\n"
            );
            layout::write_atomic(&dir, "views/lib.rs/@tags.yaml", yaml.as_bytes())?;
        }
    }
    Ok(())
}

#[test]
fn parent_tag_defaults_fill_matching_child_properties_before_instance_overrides() -> TestResult {
    use ardent_core::tags::Source;
    use ardent_core::view::FieldValue;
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
  review: {color: "#4477aa", properties: {priority: {type: integer, inline: true}}}
  extra: {color: "#777777", children: [params]}
tag-extensions:
  rust.fn:
    child-defaults:
      params: {system.root.description: inputs, system.root.show-when-empty: true, review.priority: 0}
"##,
    )?
    .tag_definitions;
    let prepared = super::load_candidate(root, path, &mut plugins, |_| {}, None)?;
    let visibility = "system.root.show-when-empty";
    let first = "lib.rs#fn first/params";
    let index = prepared
        .file
        .outline
        .nodes
        .iter()
        .position(|node| node.path == first)
        .ok_or("params")?;
    let inherited = prepared
        .file
        .property_slot(index, visibility)?
        .ok_or("visibility")?;
    assert_eq!(
        prepared.file.origin(inherited).ok_or("origin")?.sources,
        [Source::ChildDefault("rust.fn")]
    );
    let original = prepared.render(Some(root), path, &mut plugins);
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
    let second = "lib.rs#fn second/params";
    let one = check(&original, first, true, "inputs");
    let two = check(&original, second, true, "inputs");
    assert!(!original.local_values.contains_key(&inherited));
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
    let local = updated
        .declarations
        .iter()
        .find_map(|(&pos, key)| (pos.0 == one && key == visibility).then_some(pos))
        .ok_or("stored visibility")?;
    assert_eq!(
        updated.local_values.get(&local),
        Some(&Some(FieldValue::Flag(false)))
    );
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

#[test]
fn formulas_use_raw_contributions_after_reopening_and_changing_an_ancestor() -> TestResult {
    use crate::sync::{self, Project, Run, views};
    use ardent_core::view::ViewFile;
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      priority: {type: integer, formula: "this.value * 2"}
      labels: {type: list<string>, formula: "union(this)"}
      numbers: {type: list<integer>, formula: "union(this).filter(n, n > 0)"}
      count: {type: integer, formula: "node.properties.labels.size()"}
      fallback: {type: integer, formula: "replace(this) + 1"}
      hidden: {type: integer, default: 42, formula: "null"}
      visible: {type: boolean, formula: "has(node.properties.hidden)"}
      copied: {type: integer, formula: "node.properties.priority"}
      next: {type: integer, formula: "node.properties.copied + 1"}
      inverted: {type: boolean, formula: "!node.properties.visible"}
      old: {type: integer, inherit-value: false}
    fields: {review.priority: 5, review.labels: [a, b], review.numbers: [-1, 2], review.fallback: 3, review.old: 5}
    invariants:
      - {name: doubled, formula: 'entity.properties.priority in [8, 10]', message: Expected doubled priority}
"#;
    let original = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml");
    let (header, _) = original.split_once("    fields:").ok_or("missing entry")?;
    let view = format!(
        "{header}    fields:\n      tags: [review]\n      review.priority: 4\n      review.labels: [b, c]\n      review.numbers: [2, 4]\n      review.hidden: 0\n"
    );
    let path = dir.join("views/notes.md/@tags.yaml");
    fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    fs::write(&path, &view)?;
    for (ancestor, labels) in [
        ("[a, b]", r#"["a","b","c"]"#),
        ("[a, d]", r#"["a","d","b","c"]"#),
    ] {
        let config = config.replace("[a, b]", ancestor);
        fs::write(dir.join("config.yaml"), &config)?;
        let mut markdown =
            FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
        scan(
            root,
            FILE,
            &mut markdown,
            include_str!("../../../../examples/notes.md"),
        )?;
        let mut plugins = DocumentPlugins::new(vec![markdown]);
        let doc = open_document(root, FILE, &mut plugins, |_| {})?;
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        assert_eq!(
            doc.tag_results["review"]["review.priority"].required(),
            Ok(&ardent_core::view::FieldValue::Integer(10))
        );
        for (name, expected) in [
            ("priority", "8"),
            ("labels", labels),
            ("count", if ancestor == "[a, b]" { "3" } else { "4" }),
            ("numbers", "[2,4]"),
            ("fallback", "4"),
            ("hidden", ""),
            ("visible", "false"),
            ("copied", "8"),
            ("next", "9"),
            ("inverted", "true"),
            ("old", ""),
        ] {
            let key = format!("review.{name}");
            let (&pos, _) = doc
                .declarations
                .iter()
                .find(|(_, id)| **id == key)
                .ok_or_else(|| format!("missing {key}"))?;
            assert_eq!(doc.properties[&pos.0][pos.1].value, expected, "{key}");
            assert!(!doc.empty_strings.contains(&pos));
            if name == "labels" {
                assert_eq!(
                    doc.local_values[&pos],
                    ValueType::StringList.list_parse(r#"["b","c"]"#)
                );
            }
        }
        assert_eq!(fs::read_to_string(&path)?, view);
        assert_eq!(fs::read_to_string(dir.join("config.yaml"))?, config);
        if ancestor == "[a, d]" {
            let (pos, _) = doc
                .declarations
                .iter()
                .find(|(_, id)| id.as_str() == "review.labels")
                .ok_or("missing labels")?;
            let edit = doc.edits.get(pos).ok_or("no local editor")?;
            let project = Project::new(root);
            views::save_edit(&project, edit, r#"["c","e"]"#, &|| true)?;
            fs::remove_file(dir.join(layout::structure_path(FILE)))?;
            let report = sync::run_at(&project, Run::Browse { verify: None })
                .map_err(|error| error.to_string())?;
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            let saved = ViewFile::from_yaml(&fs::read_to_string(&path)?)?;
            let fields = &saved.entries[0].fields;
            assert_eq!(
                fields.get("review.labels").cloned(),
                ValueType::StringList.list_parse(r#"["c","e"]"#)
            );
            assert_eq!(
                fields.get("review.priority").cloned(),
                ValueType::Integer.parse("4")
            );
            assert_eq!(
                fields.get("review.hidden").cloned(),
                ValueType::Integer.parse("0")
            );
            assert!(!fields.contains_key("review.count"));
            let reopened = open_document(root, FILE, &mut plugins, |_| {})?;
            assert_eq!(
                reopened.properties[&pos.0][pos.1].value,
                r#"["a","d","c","e"]"#
            );
        }
    }
    Ok(())
}

#[test]
fn required_absence_and_effective_cycles_leave_independent_results_intact() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let config = r#"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties:
      direct: {type: integer, formula: "node.properties.direct"}
      first: {type: integer, formula: "node.properties.second"}
      second: {type: integer, formula: "node.properties.first"}
      guarded: {type: integer, formula: "node.name == 'One' ? 7 : node.properties.first"}
      conditional: {type: integer, formula: "node.name == 'Two' ? 8 : node.properties.conditional"}
      wrong: {type: integer, formula: "'4'"}
      missing: {type: string, formula: "node.properties.unknown"}
      needed: {type: integer, formula: "node.name == 'absent' ? 1 : null"}
      broken: {type: integer, formula: "10 / 0"}
      working: {type: integer, formula: "replace(this) * 2"}
      empty: {type: string, formula: "''"}
      zero: {type: integer, formula: "0"}
      flag: {type: boolean, formula: "false"}
      items: {type: list<integer>, formula: "[]"}
    fields: {review.working: 3}
    requires: [review.needed, review.broken]
tag-extensions:
  markdown.heading: {tags: [review]}
"#;
    fs::write(dir.join("config.yaml"), config)?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, FILE, &mut markdown, "# One\n\n# Two\n")?;
    let doc = open_document(
        root,
        FILE,
        &mut DocumentPlugins::new(vec![markdown]),
        |_| {},
    )?;
    for key in ["review.needed", "review.broken"] {
        let messages: Vec<_> = doc
            .diagnostics
            .iter()
            .filter(|d| d.contains(&format!("{key}:")))
            .collect();
        assert_eq!(messages.len(), 2, "{messages:?}");
        assert_eq!(
            doc.property_errors
                .keys()
                .filter(|slot| doc.declarations.get(slot).is_some_and(|id| id == key))
                .count(),
            2
        );
        for message in messages {
            assert_eq!(
                message.contains("required value is missing"),
                key == "review.needed",
                "{message}"
            );
        }
    }
    for name in ["direct", "first", "second", "wrong", "missing", "needed"] {
        for heading in ["One", "Two"] {
            let prefix = format!("{FILE}#{heading}: review.{name}:");
            assert_eq!(
                doc.diagnostics
                    .iter()
                    .filter(|d| d.starts_with(&prefix))
                    .count(),
                1,
                "{prefix} {:?}",
                doc.diagnostics
            );
        }
    }
    for (key, node, value) in [("review.guarded", 1, "7"), ("review.conditional", 2, "8")] {
        let mut count = 0;
        for (&(index, row), _) in doc.declarations.iter().filter(|(_, id)| id.as_str() == key) {
            count += 1;
            let actual = &doc.properties[&index][row].value;
            if index == node {
                assert_eq!(actual, value);
            } else if key == "review.guarded" {
                assert_eq!(
                    actual,
                    "<error: cyclic property reference (via review.first)>"
                );
            } else {
                assert_eq!(actual, "<error: cyclic property reference>");
            }
        }
        assert_eq!(count, 2, "{key}");
    }
    for (name, expected) in [
        ("working", "6"),
        ("empty", ""),
        ("flag", "false"),
        ("zero", "0"),
        ("items", "[]"),
    ] {
        let key = format!("review.{name}");
        let mut count = 0;
        for (&pos, _) in doc.declarations.iter().filter(|(_, id)| **id == key) {
            assert_eq!(doc.properties[&pos.0][pos.1].value, expected, "{key}");
            assert_eq!(doc.empty_strings.contains(&pos), name == "empty");
            count += 1;
        }
        assert_eq!(count, 2, "{key} {:?}", doc.diagnostics);
    }
    Ok(())
}

#[test]
fn changing_a_shared_formula_reaches_markdown_and_rust_without_detaching_receivers() -> TestResult {
    use crate::sync::{Project, views};
    use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    let mut formats = Vec::new();
    for (name, file, source) in [
        ("markdown", FILE, "# One\n"),
        ("rust", "lib.rs", "fn one() {}\n"),
    ] {
        install(&dir, name, "format.wasm")?;
        let mut format = FormatPlugin::load(&dir, name)?.ok_or("missing format")?;
        scan(root, file, &mut format, source)?;
        formats.push(format);
    }
    let mut plugins = DocumentPlugins::new(formats);
    let source = r#"schema: 1
formats: {markdown: {}, rust: {}}
tag-definitions:
  review:
    properties:
      priority: integer
      note: {type: string, formula: null}
      labels: {type: list<string>, formula: "union(this)"}
    fields: {review.priority: 1, review.note: "Check with the reviewer", review.labels: [a, b]}
  urgent:
    tags: [review]
    fields: {review.priority: 3, review.labels: [b, c]}
tag-extensions:
  markdown.heading: {tags: [urgent]}
  rust.fn: {tags: [urgent]}
"#;
    let config = dir.join("config.yaml");
    fs::write(&config, source)?;
    let field = DeclarationField::PropertyFormula;
    let key = "review.priority";
    for (expected, restore) in [("3", Some(false)), ("", Some(true)), ("3", None)] {
        for file in [FILE, "lib.rs"] {
            let doc = open_document(root, file, &mut plugins, |_| {})?;
            assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
            for (name, value) in [
                (key, expected),
                ("review.labels", r#"["a","b","c"]"#),
                ("review.note", ""),
            ] {
                let (&pos, _) = doc
                    .declarations
                    .iter()
                    .find(|(_, id)| id.as_str() == name)
                    .ok_or_else(|| format!("{file}: missing {name}"))?;
                assert_eq!(doc.properties[&pos.0][pos.1].value, value, "{file}: {name}");
                assert!(!doc.local_values.contains_key(&pos));
            }
            assert!(!dir.join("views").join(file).join("@tags.yaml").exists());
        }
        let Some(restore) = restore else { break };
        let defs = Config::from_yaml(&fs::read_to_string(&config)?)?.tag_definitions;
        let edit = defs.declaration_edit(key, field).ok_or("missing formula")?;
        let writer = Box::new(EditKind::Declaration {
            field,
            member: edit.member,
            local: edit.local,
        });
        let target = EditTarget {
            kind: if restore {
                EditKind::RestoreValue {
                    formula: None,
                    writer,
                }
            } else {
                EditKind::UnsetValue {
                    declaration: "system.property.formula".into(),
                    writer,
                }
            },
            file: String::new(),
            node: String::new(),
            plugin: String::new(),
            entry: edit.section.into(),
            field: key.into(),
            row_name: field.name().into(),
            original: edit.value,
        };
        views::save_edit(&Project::new(root), &target, "", &|| true)?;
    }
    Ok(())
}
