use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::config::Config;
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::outline::Outline;
use ardent_core::structure::{self, Stamp, Structure};
use ardent_format::{FormatPlugin, InstalledPackages};
use ardent_tui::Document;

use super::{DocumentPlugins, load};

type TestResult = Result<(), Box<dyn Error>>;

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

fn scan(root: &Path, plugin: &mut FormatPlugin, text: &str) -> TestResult {
    let source = text.as_bytes();
    fs::write(root.join(FILE), source)?;
    let stamp = Stamp {
        size: source.len() as u64,
        mtime: fs::metadata(root.join(FILE))?.modified()?,
        hash: structure::content_hash(source),
        format: plugin.name.clone(),
        format_version: plugin.version.clone(),
        format_hash: plugin.format_hash.clone(),
    };
    let outline = Outline::build(FILE, source, &plugin.scan(FILE, source)?);
    let structure = Structure::new(stamp, outline);
    layout::write_atomic(
        &root.join(ARDENT_DIR),
        layout::structure_path(FILE),
        structure.to_yaml()?.as_bytes(),
    )?;
    Ok(())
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
        ("checked_count", checked),
        ("task_count", total),
        ("unfinished_with_deadline", deadlines),
    ] {
        let position = properties
            .iter()
            .position(|p| p.name == name)
            .expect("documented computed property");
        assert_eq!(properties[position].value, value.to_string());
        assert!(properties[position].inline);
        assert!(!document.edits.contains_key(&(index, position)));
    }
}

#[test]
fn documented_heading_progress_follows_source_and_stored_edits() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    scan(root, &mut markdown, SOURCE)?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    plugins
        .computed
        .configure(readme_rules()?.computed.unwrap_or_default(), None);
    let open = |plugins: &mut DocumentPlugins| load(root, FILE, plugins, |_| {});

    let document = open(&mut plugins)?;
    check_heading(&document, "Installation steps", 3, 5, 0);
    check_heading(&document, "Verify", 1, 2, 0);
    check_heading(&document, "Empty", 0, 0, 0);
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
    let packages = InstalledPackages::discover(&dir)?;
    plugins.views.push(
        packages
            .load_view("markdown-task")?
            .ok_or("missing deadline view")?,
    );
    let stored = format!(
        "schema: 1\nentries:\n  - id: 4k2m9qx7tb\n    anchor: {anchor}\n    fields: {{deadline: '2026-12-01'}}\n"
    );
    layout::write_atomic(&dir, "views/notes.md/markdown-task.yaml", stored.as_bytes())?;
    let with_deadline = open(&mut plugins)?;
    assert_eq!(with_deadline.bytes, document.bytes);
    check_heading(&with_deadline, "Installation steps", 3, 5, 1);
    let (&(item, row), edit) = with_deadline
        .edits
        .first_key_value()
        .ok_or("missing deadline editor")?;
    assert_eq!(with_deadline.outline.nodes[item].path, pending.path);
    assert_eq!(with_deadline.properties[&item][row].name, "deadline");
    assert_eq!(edit.entry, "4k2m9qx7tb");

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
            .any(|p| p.name == "checked_count" && p.value == "3")
    );
    assert!(!heading.iter().any(|p| p.name == "unfinished_with_deadline"));
    assert!(
        incomplete
            .diagnostics
            .iter()
            .any(|s| s.contains("unfinished_with_deadline") && s.contains("unavailable"))
    );
    layout::write_atomic(&dir, "views/notes.md/markdown-task.yaml", stored.as_bytes())?;

    let updated = SOURCE.replace("- [ ] Apply", "- [x] Apply");
    scan(root, &mut plugins.formats[0], &updated)?;
    let checked = open(&mut plugins)?;
    check_heading(&checked, "Installation steps", 4, 5, 0);
    assert_eq!(
        checked.outline.nodes[1].path,
        document.outline.nodes[1].path
    );
    assert!(
        checked.bytes[checked.outline.nodes[1].range.clone()]
            .starts_with(b"# Installation steps\n")
    );
    assert_eq!(fs::read_to_string(root.join(FILE))?, updated);
    Ok(())
}
