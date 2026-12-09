use std::fs;

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_format::FormatPlugin;

use super::{DocumentPlugins, TestResult, install, open_document, scan};

#[test]
fn inherited_formulas_and_templates_isolate_failed_dependencies() -> TestResult {
    let root = tempfile::tempdir()?;
    let root = root.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML")?;
    let file = "services.yaml";
    let text = "services:\n  - id: svc-1\n    name: api\n  - name: worker\n    id: svc-2\n";
    let outline = yaml.outline(file, text.as_bytes())?;
    let items: Vec<_> = outline
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.name() == "item")
        .collect();
    assert_eq!(items.len(), 2);
    scan(root, file, &mut yaml, text)?;
    let mut plugins = DocumentPlugins::new(vec![yaml]);
    let assignments = [("8m2tw4g6ks", "service"), ("8m2tw4g7ks", "alternate")];
    let entries: String = items.iter().zip(assignments).map(|((_, node), (id, tag))| {
        format!("  - id: {id}\n    anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [{tag}]}}\n", node.path, node.fingerprint)
    }).collect();
    layout::write_atomic(
        &dir,
        "views/services.yaml/@tags.yaml",
        format!("schema: 1\nentries:\n{entries}").as_bytes(),
    )?;

    let config = "schema: 1
formats: {yaml: {}}
tag-definitions:
  service:
    tags: [utils.li, utils.labeled]
    fields:
      utils.labeled.key-name: name
      system.node.label: '${item-label}: ${key-value}'
  alternate:
    tags: [service]
    fields:
      utils.labeled.key-name: id
";
    fs::write(dir.join("config.yaml"), config)?;
    let good = open_document(root, file, &mut plugins, |_| {})?;
    assert!(good.diagnostics.is_empty(), "{:?}", good.diagnostics);
    let first = items[0].0;
    let second = items[1].0;
    assert_eq!(good.names[&first], "item.1: api");
    assert_eq!(good.names[&second], "item.2: svc-2");

    fs::write(
        dir.join("config.yaml"),
        config.replace("key-name: name", "key-name: id"),
    )?;
    let by_id = open_document(root, file, &mut plugins, |_| {})?;
    assert_eq!(by_id.names[&first], "item.1: svc-1");
    assert_eq!(
        by_id.outline.nodes[first].path,
        good.outline.nodes[first].path
    );

    let config = config.replace("key-name: name", "key-name: missing");
    fs::write(dir.join("config.yaml"), &config)?;
    let missing = open_document(root, file, &mut plugins, |_| {})?;
    assert_eq!(missing.names[&first], "item.1");
    assert_eq!(missing.names[&second], "item.2: svc-2");
    assert!(
        missing
            .diagnostics
            .iter()
            .any(|error| error.contains("key-value") && error.contains("no matching item")),
        "{:?}",
        missing.diagnostics
    );
    let cycle = config.replace("key-name: missing", "key-name: name")
        .replace("  alternate:", "    properties: {left: string, right: string}\n    computed:\n      service.left: {formula: node.properties.right}\n      service.right: {template: '$left'}\n  alternate:");
    fs::write(dir.join("config.yaml"), cycle)?;
    let cyclic = open_document(root, file, &mut plugins, |_| {})?;
    assert_eq!(cyclic.names[&first], "item.1: api");
    assert!(
        cyclic
            .diagnostics
            .iter()
            .any(|error| error.contains("service.left") && error.contains("cyclic")),
        "{:?}",
        cyclic.diagnostics
    );
    let dynamic = config.replace("key-name: missing", "key-name: name")
        .replace("  alternate:", "    properties: {a: string, z: string, select: string, read: string}\n    computed:\n      service.a: {formula: 'node.properties[node.properties.select]'}\n      service.z: {formula: 'node.properties[node.properties.read]'}\n  alternate:")
        .replace("      utils.labeled.key-name: name", "      service.select: z\n      service.read: name\n      utils.labeled.key-name: name");
    fs::write(dir.join("config.yaml"), dynamic)?;
    let dynamic = open_document(root, file, &mut plugins, |_| {})?;
    assert!(dynamic.diagnostics.is_empty(), "{:?}", dynamic.diagnostics);
    assert!(
        dynamic.properties[&first]
            .iter()
            .any(|field| field.name == "a" && field.value == "item")
    );
    Ok(())
}
