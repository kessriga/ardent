//! Snapshot tests: the outline of each Markdown file in `tests/markdown/`, as the `nodes` of its structure file.

mod common;

use std::error::Error;
use std::fs;
use std::path::Path;

use ardent_core::{actions::Initialization, tags::ValueType, yaml};

fn outline_yaml(name: &str) -> Result<String, Box<dyn Error>> {
    let source = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/markdown")
            .join(name),
    )?;
    Ok(yaml::to_string(
        &common::plugin("markdown")?.outline(name, &source)?,
    )?)
}

#[test]
fn guide_with_front_matter_nested_headings_lists_and_code() -> Result<(), Box<dyn Error>> {
    insta::assert_snapshot!(outline_yaml("guide.md")?);
    Ok(())
}

#[test]
fn setext_headings() -> Result<(), Box<dyn Error>> {
    insta::assert_snapshot!(outline_yaml("setext.md")?);
    Ok(())
}

#[test]
fn quotes_tables_and_blocks_that_are_not_nodes() -> Result<(), Box<dyn Error>> {
    insta::assert_snapshot!(outline_yaml("blocks.md")?);
    Ok(())
}

#[test]
fn packaged_syntax_spans() -> Result<(), Box<dyn Error>> {
    use ardent_core::highlight::Category::{Code, Heading};
    let source = "# Try `this` now\n\nBody `let`.\n\nNext\n----\n\n```rs\nfn next() {}\n```\n\n    code\n    again\n";
    let expected = [
        ("# Try ", Heading),
        ("`this`", Code),
        (" now\n", Heading),
        ("`let`", Code),
        ("Next\n----\n", Heading),
        ("```rs\nfn next() {}\n```\n", Code),
        ("    code\n    again\n", Code),
    ];
    let spans = common::plugin("markdown")?.highlight(source.as_bytes())?;
    let actual: Vec<_> = spans
        .into_iter()
        .map(|span| (&source[span.range], span.category))
        .collect();
    assert_eq!(actual, expected);
    Ok(())
}

#[test]
fn quoted_fences_end_before_the_next_blocks_indentation() -> Result<(), Box<dyn Error>> {
    use ardent_core::highlight::Category::{Code, Heading};
    let mut plugin = common::plugin("markdown")?;
    for (source, expected) in [
        (
            "> ~~~\n> ~~~\n    code\n\n# Next\n",
            vec![
                ("~~~\n", Code),
                ("~~~\n    code\n\n", Code),
                ("# Next\n", Heading),
            ],
        ),
        (
            "> ~~~\r\n> ~~~  \r\n   prose\r\n",
            vec![("~~~\r\n", Code), ("~~~  \r\n", Code)],
        ),
        ("> ~~~\n    code\n", vec![("~~~\n    code\n", Code)]),
        (
            "> ~~~\n> body without newline",
            vec![("~~~\n", Code), ("body without newline", Code)],
        ),
        ("> ~~~\n> ~~~\n   ", vec![("~~~\n", Code), ("~~~\n", Code)]),
    ] {
        let spans = plugin.highlight(source.as_bytes())?;
        let actual: Vec<_> = spans
            .into_iter()
            .map(|s| (&source[s.range], s.category))
            .collect();
        assert_eq!(actual, expected, "{source:?}");
    }
    Ok(())
}

#[test]
fn packaged_checkbox_creation_and_property_edit_round_trip() -> Result<(), Box<dyn Error>> {
    let mut plugin = common::plugin("markdown")?;
    let mut source = b"## Notes\r\n\r\n> 1) Keep\r\n".to_vec();
    let outline = plugin.outline("tasks.md", &source)?;
    let list = outline
        .nodes
        .iter()
        .position(|node| node.kind == "list")
        .ok_or("missing list")?;
    let grant = plugin.tag_definitions()?;
    assert!(
        grant["markdown.list"]
            .actions
            .iter()
            .any(|action| action.child_type() == "markdown.checkbox")
    );
    let signature = plugin
        .create_signatures(&source, list)?
        .into_iter()
        .find(|choice| choice.child_type == "markdown.checkbox")
        .ok_or("missing checkbox signature")?;
    assert_eq!(signature.properties.len(), 1);
    assert_eq!(signature.properties[0].declaration, "system.node.content");
    let argument = &signature.properties[0];
    assert!(argument.required());
    assert_eq!(argument.value_type, ValueType::String);
    assert_eq!(
        argument.description.as_deref(),
        Some("The text of the list item.")
    );
    assert_eq!(
        argument.constraint.as_deref(),
        Some("Nonempty text on one line.")
    );

    let request = signature.named_request("list", "revision", &["--content=Send notes".into()])?;
    let Initialization::Complete(inputs) = signature.resolve_values(&request.initialization)?
    else {
        return Err("missing checkbox input".into());
    };
    let (offset, bytes) = plugin.prepare_creation(&source, list, &inputs)?;
    source.splice(offset..offset, bytes);
    assert_eq!(
        source,
        b"## Notes\r\n\r\n> 1) Keep\r\n> 2) [ ] Send notes\r\n"
    );
    let outline = plugin.outline("tasks.md", &source)?;
    let index = outline
        .nodes
        .iter()
        .position(|node| node.type_tag == "markdown.checkbox")
        .ok_or("missing created checkbox")?;
    let values = plugin.source_values(&source, outline.nodes.len())?;
    assert_eq!(values.declarations[&(index, 1)], "system.node.content");
    assert_eq!(values.properties[&index][1].value, "Send notes");
    let path = &outline.nodes[index].path;
    assert_eq!(path, &format!("{}/item.2", outline.nodes[list].path));
    let registry = plugin
        .editable_properties(&source, &outline)?
        .ok_or("missing editable properties")?;
    assert_eq!(registry[&index], ["markdown.checkbox.checked"]);
    assert_eq!(registry[&1], ["system.root.name"]);
    assert!(plugin.prepare_property(&source, 1, "level", "3").is_err());
    let edits = plugin.property_edits(&source, index)?;
    let edit = edits.first().ok_or("missing checkbox state edit")?;
    assert_eq!(edit.key(), "markdown.checkbox.checked");
    let (range, bytes) = plugin.prepare_property(&source, index, "checked", "true")?;
    assert_eq!(range, edit.range);
    source.splice(range, bytes);
    assert_eq!(
        source,
        b"## Notes\r\n\r\n> 1) Keep\r\n> 2) [x] Send notes\r\n"
    );
    assert_eq!(
        &plugin.outline("tasks.md", &source)?.nodes[index].path,
        path
    );
    let (range, bytes) = plugin.prepare_property(&source, index, "checked", "false")?;
    source.splice(range, bytes);
    assert_eq!(
        source,
        b"## Notes\r\n\r\n> 1) Keep\r\n> 2) [ ] Send notes\r\n"
    );
    Ok(())
}
