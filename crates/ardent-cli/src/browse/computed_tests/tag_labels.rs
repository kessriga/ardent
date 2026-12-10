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
        format!("  - id: {id}\n    anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [{tag}, noise, a, b]}}\n", node.path, node.fingerprint)
    }).collect();
    layout::write_atomic(
        &dir,
        "views/services.yaml/@tags.yaml",
        format!("schema: 1\nentries:\n{entries}").as_bytes(),
    )?;

    let config = "schema: 1
formats: {yaml: {}}
tag-definitions:
  base:
    properties: {x: string, out: string, before: string, after: string}
  a:
    tags: [base]
    fields: {base.x: first, base.before: 'earlier field $x'}
    computed:
      base.out: {formula: node.properties.x}
      base.after: {template: 'earlier expression $x'}
  b:
    tags: [base]
    properties: {x: string}
    fields: {b.x: second, base.out: final, base.after: 'later field $x'}
    computed:
      base.before: {template: 'later expression $x'}
  noise:
    properties: {index: integer, key-name: string, key-value: string, item-label: string}
    fields:
      noise.index: 99
      noise.key-name: absent
      noise.key-value: wrong
      noise.item-label: wrong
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
    let property = |doc: &ardent_tui::Document, key: &str| {
        let (&(_, row), _) = doc
            .declarations
            .range((first, 0)..=(first, usize::MAX))
            .find(|(_, id)| doc.view_declarations.get(*id).unwrap_or(id).as_str() == key)
            .expect("declared property");
        doc.properties[&first][row].clone()
    };
    assert_eq!(property(&good, "base.out").value, "first");
    assert_eq!(property(&good, "base.after").value, "later field second");
    assert_eq!(
        property(&good, "base.before").value,
        "later expression second"
    );
    let index = property(&good, "utils.li.index");
    assert_ne!(index.name, "index");
    assert_eq!(index.value, "1");
    assert_eq!(property(&good, "noise.index").value, "99");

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
    assert!(
        property(&missing, "utils.labeled.key-value")
            .value
            .contains("no matching item")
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
    let typed = config
        .replace("key-name: missing", "key-name: name")
        .replace(
            "  alternate:",
            r#"    properties:
      score: {value-type: {integer: {min: 1, max: 5}}}
      flag: boolean
      shade: color
      size: {value-type: string, allowed-values: [small]}
      tags-output: list<string>
      downstream: string
    computed:
      service.score: {formula: "9"}
      service.shade: {formula: "'#33aaee'"}
      service.flag: {formula: "'perhaps'"}
      service.size: {template: large}
      service.tags-output: {formula: "'[1]'"}
      service.downstream: {template: '$score'}
  alternate:"#,
        );
    fs::write(dir.join("config.yaml"), typed)?;
    let invalid = open_document(root, file, &mut plugins, |_| {})?;
    for key in [
        "service.score",
        "service.flag",
        "service.size",
        "service.tags-output",
        "service.downstream",
    ] {
        let row = property(&invalid, key);
        assert!(row.value.starts_with("<error:"), "{key}: {}", row.value);
    }
    assert_eq!(property(&invalid, "service.shade").value, "#33aaee");
    assert_eq!(invalid.names[&first], "item.1: api");
    Ok(())
}

#[test]
fn conditional_templates_evaluate_only_the_selected_branch_and_require_a_boolean() -> TestResult {
    let root = tempfile::tempdir()?;
    let root = root.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "yaml", "format.wasm")?;
    let mut yaml = FormatPlugin::load(&dir, "yaml")?.ok_or("missing YAML")?;
    let file = "sample.yaml";
    scan(root, file, &mut yaml, "example: ready\n")?;
    fs::write(
        dir.join("config.yaml"),
        r#"schema: 1
formats: {yaml: {}}
tag-definitions:
  badge:
    properties: {caption: string, detail: string, flag: string, hidden: string, invalid: string}
    computed:
      badge.caption: {conditional-template: {when: 'node.properties.flag == "yes"', template: '$detail'}}
      badge.detail: {template: 'Ready $name'}
      badge.flag: {formula: '"yes"'}
      badge.hidden: {conditional-template: {when: 'false', template: '$hidden $missing'}}
      badge.invalid: {conditional-template: {when: '"true"', template: 'unexpected'}}
      system.node.label: {template: '$caption'}
tag-extensions:
  yaml.entry: {tags: [badge]}
"#,
    )?;
    let document = open_document(root, file, &mut DocumentPlugins::new(vec![yaml]), |_| {})?;
    let index = document
        .outline
        .nodes
        .iter()
        .position(|node| node.name() == "example")
        .ok_or("entry")?;
    assert_eq!(document.names[&index], "Ready example");
    assert!(
        document.properties[&index]
            .iter()
            .any(|row| row.name == "hidden" && row.value.is_empty())
    );
    assert_eq!(document.diagnostics.len(), 1, "{:?}", document.diagnostics);
    assert!(
        document.diagnostics[0].contains("badge.invalid"),
        "{:?}",
        document.diagnostics
    );
    assert!(
        document.properties[&index]
            .iter()
            .any(|row| row.name == "invalid" && row.value.starts_with("<error:"))
    );
    Ok(())
}
