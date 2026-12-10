use std::fs;

use ardent_core::layout::ARDENT_DIR;
use ardent_core::tags::PropertyExpression;
use ardent_format::FormatPlugin;
use ardent_tui::Document;

use super::{DocumentPlugins, TestResult, install, open_document, scan};

fn property_row(document: &Document, index: usize, key: &str) -> usize {
    document
        .declarations
        .range((index, 0)..=(index, usize::MAX))
        .find_map(|(&(_, row), id)| {
            (document.view_declarations.get(id).unwrap_or(id) == key).then_some(row)
        })
        .expect("declared property on the list")
}

fn check_lists(document: &Document, expected: &[(usize, usize)]) {
    assert!(
        document.diagnostics.is_empty(),
        "{:?}",
        document.diagnostics
    );
    let lists: Vec<_> = document
        .outline
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.kind == "list")
        .collect();
    assert_eq!(lists.len(), expected.len());
    for ((index, node), &(checked, total)) in lists.into_iter().zip(expected) {
        for (key, value, formula) in [
            (
                "utils.check-counter.item-count",
                total,
                "children.filter(c, 'utils.checkbox.is-checked' in c.properties).size()",
            ),
            (
                "utils.check-counter.checked-count",
                checked,
                "children.filter(c, 'utils.checkbox.is-checked' in c.properties && c.properties['utils.checkbox.is-checked'] == 'true').size()",
            ),
        ] {
            let row = property_row(document, index, key);
            assert_eq!(
                document.expressions.get(&(index, row)),
                Some(&PropertyExpression::Formula(formula.into()))
            );
            assert!(!document.edits.contains_key(&(index, row)), "{key}");
            assert_eq!(
                document.properties[&index][row].value,
                value.to_string(),
                "{}",
                node.path
            );
        }
        assert_eq!(node.type_tag, "markdown.list");
        let row = property_row(document, index, "system.node.label");
        assert_eq!(
            document.expressions.get(&(index, row)),
            Some(&PropertyExpression::ConditionalTemplate {
                when: "node.properties['item-count'] != '0'".into(),
                template: "$label [${checked-count}/${item-count}]".into(),
            })
        );
        let label = (total > 0).then(|| format!("{} [{checked}/{total}]", node.label));
        assert_eq!(document.names.get(&index), label.as_ref(), "{}", node.path);
    }
}

#[test]
fn lists_count_their_direct_checkboxes_after_refresh() -> TestResult {
    let source =
        "# Tasks\n- [x] Done\n- Ordinary\n  - [ ] Nested\n- [ ] Later\n\n# Plain\n- No checkbox\n";
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    install(&dir, "markdown", "format.wasm")?;
    fs::write(
        dir.join("config.yaml"),
        "schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    properties: {checked: boolean}
    fields: {review.checked: true}
tag-extensions:
  markdown.item: {tags: [review]}
  markdown.checkbox: {tags: [review]}
",
    )?;
    let mut markdown = FormatPlugin::load(&dir, "markdown")?.ok_or("missing Markdown format")?;
    let mut plugins = DocumentPlugins::new(vec![markdown.clone()]);
    let file = "notes.md";
    scan(root, file, &mut markdown, source)?;
    let document = open_document(root, file, &mut plugins, |_| {})?;
    for (index, node) in document
        .outline
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| {
            matches!(
                node.type_tag.as_str(),
                "markdown.checkbox" | "markdown.item"
            )
        })
    {
        let row = property_row(&document, index, "review.checked");
        assert_eq!(
            document.properties[&index][row].value, "true",
            "{}",
            node.path
        );
    }
    check_lists(&document, &[(1, 2), (0, 1), (0, 0)]);
    let updated = source.replace("[ ] Later", "[x] Later");
    scan(root, file, &mut markdown, &updated)?;
    let expected = [(2, 2), (0, 1), (0, 0)];
    check_lists(&open_document(root, file, &mut plugins, |_| {})?, &expected);
    let nested_only = updated.replace("- [x] ", "- ");
    scan(root, file, &mut markdown, &nested_only)?;
    let refreshed = open_document(root, file, &mut plugins, |_| {})?;
    check_lists(&refreshed, &[(0, 0), (0, 1), (0, 0)]);
    let list_paths = |doc: &Document| {
        doc.outline
            .nodes
            .iter()
            .filter(|n| n.kind == "list")
            .map(|n| n.path.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(list_paths(&document), list_paths(&refreshed));
    Ok(())
}
