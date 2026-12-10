use std::fs;

use ardent_core::layout::ARDENT_DIR;
use ardent_format::FormatPlugin;
use ardent_tui::Document;

use super::{DocumentPlugins, TestResult, install, open_document, scan};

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
        .filter(|(_, node)| node.type_tag == "markdown.list")
        .collect();
    assert_eq!(lists.len(), expected.len());
    for ((index, node), &(checked, total)) in lists.into_iter().zip(expected) {
        for (key, value) in [
            ("utils.check-counter.checkbox-count", total),
            ("utils.check-counter.checked-count", checked),
        ] {
            let (&(_, row), _) = document
                .declarations
                .range((index, 0)..=(index, usize::MAX))
                .find(|(_, id)| document.view_declarations.get(*id).unwrap_or(id).as_str() == key)
                .expect("counter property on the list");
            assert!(!document.edits.contains_key(&(index, row)), "{key}");
            assert_eq!(
                document.properties[&index][row].value,
                value.to_string(),
                "{}",
                node.path
            );
        }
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
        let (&(_, row), _) = document
            .declarations
            .range((index, 0)..=(index, usize::MAX))
            .find(|(_, id)| {
                document.view_declarations.get(*id).unwrap_or(id).as_str() == "review.checked"
            })
            .expect("project tag checked value");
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
    Ok(())
}
