use super::{DocumentPlugins, TestResult, install, open_document, scan};
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::outline::parent_path;
use ardent_core::properties::EditTarget;
use ardent_core::tags::{PropertyType, ValueType};
use ardent_core::view::{AnchorIndex, Status, ViewFile};
use ardent_format::FormatPlugin;
use ardent_tui::Document;
use std::fs;

const FILE: &str = "yaml/services.yaml";
const SOURCE: &str = include_str!("../../../../../examples/yaml/services.yaml");
const CONFIG: &str = include_str!("../../../../../examples/.ardent/config.yaml");
const TAGS: &str =
    include_str!("../../../../../examples/.ardent/views/yaml/services.yaml/@tags.yaml");
const TAG_FILE: &str = "views/yaml/services.yaml/@tags.yaml";

fn index(document: &Document, path: &str) -> usize {
    document
        .outline
        .nodes
        .iter()
        .position(|n| n.path == path)
        .expect(path)
}

fn displayed(document: &Document, index: usize) -> &str {
    document
        .names
        .get(&index)
        .unwrap_or(&document.outline.nodes[index].label)
}

fn label_edit(doc: &Document, node: usize) -> &EditTarget {
    let (position, _) = doc
        .declarations
        .iter()
        .find(|((i, _), key)| *i == node && key.as_str() == "system.node.label")
        .expect("label declaration");
    doc.edits.get(position).expect("label inspector edit")
}

fn check_position(document: &Document, node: usize, expected: i64) {
    assert_eq!(
        document
            .tag_definitions
            .declared_property_definition("utils.li.index")
            .expect("index declaration")
            .value_type,
        PropertyType::from(ValueType::Integer)
    );
    let (&(_, position), _) = document
        .declarations
        .iter()
        .find(|((owner, _), key)| *owner == node && key.as_str() == "utils.li.index")
        .expect("index property");
    let key = (node, position);
    assert!(!document.edits.contains_key(&key));
    assert_eq!(document.expressions[&key].source(), "listPosition(node)");
    assert_eq!(
        document.properties[&node][position].value,
        expected.to_string()
    );
}

#[test]
fn reopening_the_tagged_service_reads_the_named_child_and_preserves_the_assignment() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    fs::create_dir(root.join("yaml"))?;
    fs::write(dir.join("config.yaml"), CONFIG)?;
    layout::write_atomic(&dir, TAG_FILE, TAGS.as_bytes())?;
    let view = ViewFile::from_yaml(TAGS)?;
    let anchor = &view.entries[0].anchor.link;
    assert_eq!(anchor.status, Status::Confirmed);
    assert_eq!(anchor.path, "yaml/services.yaml#services/item.1");

    for open in 0..2 {
        let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML package")?;
        if open == 0 {
            scan(root, FILE, &mut yaml, SOURCE)?;
        }
        let document = open_document(root, FILE, &mut DocumentPlugins::new(vec![yaml]), |_| {})?;
        assert!(
            document.diagnostics.is_empty(),
            "{:?}",
            document.diagnostics
        );
        let first = index(&document, &anchor.path);
        let second = index(&document, "yaml/services.yaml#services/item.2");
        assert_eq!(
            document.outline.nodes[first].fingerprint,
            anchor.fingerprint
        );
        assert!(document.tags[&first].iter().any(|tag| tag == "service"));
        assert!(
            document
                .tags
                .get(&second)
                .into_iter()
                .flatten()
                .all(|tag| tag != "service")
        );
        assert_eq!(displayed(&document, first), "item.1: api");
        assert_eq!(displayed(&document, second), "item.2");
        check_position(&document, first, 1);
        check_position(&document, second, 2);

        let children: Vec<_> = document
            .outline
            .nodes
            .iter()
            .filter(|n| parent_path(&n.path) == Some(&anchor.path))
            .map(|n| n.label.as_str())
            .collect();
        assert_eq!(children, ["port", "name"]);
        let name = index(&document, "yaml/services.yaml#services/item.1/name");
        assert_eq!(
            &document.bytes[document.outline.nodes[name].range.clone()],
            b"name: api"
        );
    }
    assert_eq!(fs::read_to_string(dir.join(TAG_FILE))?, TAGS);

    let inserted = SOURCE.replace("services:\n", "services:\n  - name: proxy\n");
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML package")?;
    scan(root, FILE, &mut yaml, &inserted)?;
    let doc = open_document(root, FILE, &mut DocumentPlugins::new(vec![yaml]), |_| {})?;
    assert_eq!(displayed(&doc, index(&doc, &anchor.path)), "item.1: proxy");
    assert_eq!(
        displayed(&doc, index(&doc, "yaml/services.yaml#services/item.2")),
        "item.2"
    );
    Ok(())
}

#[test]
fn clearing_or_removing_the_service_label_preserves_a_singleton_target() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    fs::create_dir(root.join("yaml"))?;
    fs::write(dir.join("config.yaml"), CONFIG)?;
    let source = SOURCE
        .rsplit_once("  - port:")
        .ok_or("missing example worker")?
        .0;
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML package")?;
    scan(root, FILE, &mut yaml, source)?;
    let mut plugins = DocumentPlugins::new(vec![yaml]);
    let original = ViewFile::from_yaml(TAGS)?.entries.remove(0).anchor.link;
    let mut reference = original.clone();
    layout::write_atomic(&dir, TAG_FILE, TAGS.as_bytes())?;
    let project = crate::sync::Project::new(root);
    for (expected, edit) in [
        (
            "item.1: api",
            Some(("${item-label}: ${key-value}", "edited $name")),
        ),
        ("edited item", Some(("edited $name", ""))),
        ("item", None),
        ("item.1", None),
    ] {
        if expected == "item.1" {
            layout::write_atomic(
                &dir,
                TAG_FILE,
                TAGS.replace("tags: [service]", "tags: []").as_bytes(),
            )?;
        }
        let doc = open_document(root, FILE, &mut plugins, |_| {})?;
        assert!(doc.diagnostics.is_empty(), "{:?}", doc.diagnostics);
        let node = index(&doc, &original.path);
        assert_eq!(displayed(&doc, node), expected);
        if let Some((raw, next)) = edit {
            let target = label_edit(&doc, node);
            assert_eq!(target.original, raw);
            crate::sync::views::save_edit(&project, target, next, &|| true)?;
        }
        let anchors = AnchorIndex::new([(FILE, &doc.outline)]);
        assert_eq!(anchors.resolve(&mut reference), Some(FILE));
        assert_eq!(reference, original);
        let range = anchors
            .node_range(&reference.path)
            .ok_or("missing reference target")?;
        assert_eq!(&doc.bytes[range], b"- port: 8080\n    name: api\n");
    }
    Ok(())
}

#[test]
fn label_override_rechecks_the_inherited_expression_before_saving() -> TestResult {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    fs::create_dir(root.join("yaml"))?;
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML package")?;
    scan(root, FILE, &mut yaml, SOURCE)?;
    let mut plugins = DocumentPlugins::new(vec![yaml]);
    let project = crate::sync::Project::new(root);
    let config = |expression: &str| {
        format!(
            "schema: 1
formats: {{yaml: {{}}}}
tag-definitions:
  service:
    computed:
      system.node.label: {expression}
"
        )
    };
    let path = "yaml/services.yaml#services/item.1";
    for (before, after, displayed_before, draft) in [
        (
            "{template: 'old $name'}",
            "{template: 'new $name'}",
            "old item",
            "old $name",
        ),
        ("{formula: node.kind}", "{formula: node.name}", "item", ""),
    ] {
        fs::write(dir.join("config.yaml"), config(before))?;
        layout::write_atomic(&dir, TAG_FILE, TAGS.as_bytes())?;
        let doc = open_document(root, FILE, &mut plugins, |_| {})?;
        let node = index(&doc, path);
        assert_eq!(displayed(&doc, node), displayed_before);
        let target = label_edit(&doc, node);
        assert_eq!(target.original, draft);
        fs::write(dir.join("config.yaml"), config(after))?;
        let err = crate::sync::views::save_edit(&project, target, "override $name", &|| true)
            .expect_err("changed label expression must reject the old editor");
        assert!(err.to_string().contains("This property changed"), "{err}");
        assert_eq!(fs::read_to_string(dir.join(TAG_FILE))?, TAGS);

        let doc = open_document(root, FILE, &mut plugins, |_| {})?;
        crate::sync::views::save_edit(
            &project,
            label_edit(&doc, index(&doc, path)),
            "override $name",
            &|| true,
        )?;
        let doc = open_document(root, FILE, &mut plugins, |_| {})?;
        assert_eq!(displayed(&doc, index(&doc, path)), "override item");
    }
    Ok(())
}

#[test]
fn insertion_and_document_markers_change_the_documented_paths() -> TestResult {
    let project = tempfile::tempdir()?;
    let dir = project.path().join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML package")?;
    let inserted = SOURCE.replace("services:\n", "services:\n  - name: proxy\n");
    let single = format!("---\n{SOURCE}");
    let multiple = format!("{single}---\nservices: []\n");
    for (source, api_path, service_paths) in [
        (SOURCE, "services/item.1/name", vec!["services"]),
        (&inserted, "services/item.2/name", vec!["services"]),
        (&single, "services/item.1/name", vec!["services"]),
        (
            &multiple,
            "document.1/services/item.1/name",
            vec!["document.1/services", "document.2/services"],
        ),
        (&single, "services/item.1/name", vec!["services"]),
    ] {
        let outline = yaml.outline(FILE, source.as_bytes())?;
        let api = outline
            .nodes
            .iter()
            .find(|n| &source[n.range.clone()] == "name: api")
            .ok_or("missing API source preview")?;
        assert_eq!(api.path, format!("{FILE}#{api_path}"));
        let paths: Vec<_> = outline
            .nodes
            .iter()
            .filter(|n| n.label == "services")
            .map(|n| n.path.as_str())
            .collect();
        assert_eq!(
            paths,
            service_paths
                .iter()
                .map(|s| format!("{FILE}#{s}"))
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}

#[test]
fn a_markdown_singleton_keeps_its_name_and_ordinary_label_in_templates() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown package")?;
    scan(root, "notes.md", &mut markdown, "- one\n")?;
    let mut plugins = DocumentPlugins::new(vec![markdown]);
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    let singleton = "notes.md#list.1/item.1";
    let default = open_document(root, "notes.md", &mut plugins, |_| {})?;
    let item = index(&default, singleton);
    assert_eq!(default.outline.nodes[item].label, "item");
    assert_eq!(displayed(&default, item), "item.1");
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\ntag-extensions:\n  markdown.item:\n    fields: {system.node.label: '$label | custom'}\n",
    )?;
    let configured = open_document(root, "notes.md", &mut plugins, |_| {})?;
    assert_eq!(
        displayed(&configured, index(&configured, singleton)),
        "item | custom"
    );
    Ok(())
}

#[test]
fn checked_and_plain_markdown_items_share_positions_after_source_edits() -> TestResult {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1\nformats: {markdown: {}}\n",
    )?;
    let plain = "- Plain\n";
    for (first, marker, checkbox_position) in [(false, " ", 2), (false, "x", 2), (true, "x", 1)] {
        let checkbox = format!("- [{marker}] Task\n  - Nested\n");
        let source = if first {
            format!("{checkbox}{plain}")
        } else {
            format!("{plain}{checkbox}")
        };
        let mut markdown =
            FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown package")?;
        scan(root, "notes.md", &mut markdown, &source)?;
        let doc = open_document(
            root,
            "notes.md",
            &mut DocumentPlugins::new(vec![markdown]),
            |_| {},
        )?;
        let checkbox_path = format!("notes.md#list.1/item.{checkbox_position}");
        let checked = index(&doc, &checkbox_path);
        assert_eq!(
            displayed(&doc, checked),
            format!("item.{checkbox_position}")
        );
        assert!(
            doc.bytes[doc.outline.nodes[checked].range.clone()]
                .starts_with(checkbox.trim_end().as_bytes())
        );
        let checked_property = doc.properties[&checked]
            .iter()
            .find(|r| r.name == "checked")
            .ok_or("missing checkbox state")?;
        assert_eq!(checked_property.value, (marker == "x").to_string());
        check_position(&doc, checked, checkbox_position);
        let plain_position = 3 - checkbox_position;
        let other = index(&doc, &format!("notes.md#list.1/item.{plain_position}"));
        assert_eq!(displayed(&doc, other), format!("item.{plain_position}"));
        check_position(&doc, other, plain_position);
        assert!(!doc.properties[&other].iter().any(|r| r.name == "checked"));
        let child = index(&doc, &format!("{checkbox_path}/list.1/item.1"));
        assert_eq!(displayed(&doc, child), "item.1");
        check_position(&doc, child, 1);
    }
    Ok(())
}

#[test]
fn editing_yaml_content_uses_the_selected_scalar_and_preserves_the_service_assignment() -> TestResult
{
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    fs::create_dir(root.join("yaml"))?;
    fs::write(dir.join("config.yaml"), CONFIG)?;
    layout::write_atomic(&dir, TAG_FILE, TAGS.as_bytes())?;
    fs::write(root.join(FILE), SOURCE)?;
    let project = crate::sync::Project::new(root);
    let mut plugins = DocumentPlugins::with_positions(project.positions.clone());
    let open = |plugins: &mut DocumentPlugins| -> TestResult<Document> {
        let report = crate::sync::run_at(&project, crate::sync::Run::Browse { verify: None })
            .map_err(|error| error.to_string())?;
        plugins.formats = report.browse_formats;
        Ok(open_document(root, FILE, plugins, |_| {})?)
    };
    let content = |doc: &Document, path: &str| {
        doc.edits
            .values()
            .find(|target| target.node == path && target.row_name == "system.node.content")
            .cloned()
    };
    let item = "yaml/services.yaml#services/item.1";
    let port = format!("{item}/port");
    let name = format!("{item}/name");
    let doc = open(&mut plugins)?;
    for path in ["yaml/services.yaml#services", item] {
        assert_eq!(doc.node_edit_action(index(&doc, path)), Some(""), "{path}");
    }
    for path in [&port, &name] {
        assert_eq!(
            doc.node_edit_action(index(&doc, path)),
            Some("@set-property system.node.content"),
            "{path}"
        );
    }
    assert!(content(&doc, "yaml/services.yaml#services").is_none());
    assert!(content(&doc, item).is_none());
    let port_edit = content(&doc, &port).ok_or("missing port edit")?;
    let old_name_edit = content(&doc, &name).ok_or("missing name edit")?;
    assert_eq!(port_edit.original, "8080");
    crate::sync::views::save_edit(&project, &port_edit, "9090", &|| true)?;
    assert!(crate::sync::views::save_edit(&project, &old_name_edit, "stale", &|| true).is_err());
    let doc = open(&mut plugins)?;
    let name_edit = content(&doc, &name).ok_or("missing refreshed name edit")?;
    crate::sync::views::save_edit(&project, &name_edit, "web", &|| true)?;
    let doc = open(&mut plugins)?;
    assert_eq!(displayed(&doc, index(&doc, item)), "item.1: web");
    assert_eq!(
        content(&doc, &port).ok_or("missing updated port")?.original,
        "9090"
    );
    assert_eq!(
        fs::read_to_string(root.join(FILE))?,
        SOURCE.replace("8080", "9090").replace("api", "web")
    );
    let mut toggle = content(&doc, &port).ok_or("missing port edit")?;
    toggle.field = "set-property system.node.content".into();
    toggle.original = "true".into();
    project.set_action_enabled(&toggle, &doc.action_revision, "false", &|| true)?;
    let doc = open(&mut plugins)?;
    assert_eq!(doc.node_edit_action(index(&doc, &port)), Some(""));
    assert!(content(&doc, &port).is_none());
    assert_eq!(
        doc.node_edit_action(index(&doc, &name)),
        Some("@set-property system.node.content")
    );
    Ok(())
}
