use super::*;

fn create(source: &str, parent: Option<u32>, kind: &str, text: &str) -> Result<String, String> {
    let mut bytes = source.as_bytes().to_vec();
    let add = Component::prepare(
        bytes.clone(),
        parent,
        format!("markdown.{kind}"),
        vec![text.into()],
    )?;
    bytes.splice(add.offset as usize..add.offset as usize, add.bytes);
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[test]
fn every_granted_pair_creates_a_direct_child_and_preserves_neighbors() -> Result<(), String> {
    for (owner, source, parent) in [
        ("file", "Intro\n\n# Section\n", None),
        ("file", "", None),
        (
            "heading",
            "## Parent\n\nBody\n\n### Child\n\nText\n\n## Next\n",
            Some(0),
        ),
        ("quote", "> Original\n", Some(0)),
        ("item", "- First\n- Second\n", Some(1)),
        ("checkbox", "- [x] First\n- Second\n", Some(1)),
        ("list", "> 1) First\r\n> 2) Second\r\n", Some(1)),
    ] {
        let choices = Component::signatures(source.as_bytes().to_vec(), parent)?;
        assert_eq!(choices.len(), children(owner).len());
        for child in children(owner) {
            let text = if *child == "front_matter" {
                "title: Sample"
            } else {
                "Sample"
            };
            create(source, parent, child, text)
                .map_err(|error| format!("{owner} -> {child} in {source:?}: {error}"))?;
        }
    }
    Ok(())
}

#[test]
fn placements_inside_compact_containers() -> Result<(), String> {
    for (source, parent, owner) in [
        ("> # Heading\n> following\n", 0, "quote"),
        ("- # Heading\n  following\n- tail\n", 1, "item"),
        ("> # A\n> # B\n", 1, "heading"),
        ("- # A\n  # B\n- tail\n", 2, "heading"),
        ("> - First\n> - Last\n>\n> After\n", 1, "list"),
        ("- First\n- Last\n\nAfter\n", 0, "list"),
        ("-\n", 0, "list"),
        ("> # A\n# Outer\n", 1, "heading"),
    ] {
        for child in children(owner) {
            create(source, Some(parent), child, "New")
                .map_err(|error| format!("{owner} -> {child} in {source:?}: {error}"))?;
        }
    }
    Ok(())
}

#[test]
fn nested_prefixes_depth_and_task_state() -> Result<(), String> {
    let source = "> 1) First\r\n> 2) Second\r\n";
    let added = create(source, Some(1), "checkbox", "Third")?;
    assert_eq!(added, format!("{source}> 3) [ ] Third\r\n"));
    let added = create("> - First\n> - Second\n", Some(2), "table", "Column")?;
    assert!(added.contains(">   | Column |\n>   | --- |\n"));
    let added = create("Title\n-----\n", Some(0), "heading", "Child")?;
    assert!(added.contains("### Child\n"));
    let deepest = b"###### Last\n".to_vec();
    assert!(
        !Component::signatures(deepest, Some(0))?
            .iter()
            .any(|s| s.child_type == "markdown.heading")
    );
    let existing = "---\ntitle: First\n---\n";
    assert!(
        !Component::signatures(existing.as_bytes().to_vec(), None)?
            .iter()
            .any(|s| s.child_type == "markdown.front_matter")
    );
    assert!(create(existing, None, "front_matter", "title: Second").is_err());
    assert!(create("Intro\n", None, "paragraph", "# Oops").is_err());
    Ok(())
}

#[test]
fn multiline_inputs_keep_their_indentation_inside_containers() -> Result<(), String> {
    let source = "> Quoted\r\n";
    let added = create(source, Some(0), "code", "if ok {\n    return;\n}")?;
    assert!(added.contains("> if ok {\r\n>     return;\r\n> }\r\n"));
    let added = create(
        "# Old\n",
        None,
        "front_matter",
        "title: Notes\nauthor: Alex",
    )?;
    assert!(added.starts_with("---\ntitle: Notes\nauthor: Alex\n---\n"));
    assert!(create("", None, "front_matter", "title: Foo\n---\n<!-- Extra -->").is_err());
    Ok(())
}

#[test]
fn an_open_terminal_block_keeps_its_contents_and_offers_only_safe_insertions() -> Result<(), String>
{
    for terminal in ["~~~\nexisting code\n", "<!-- open comment\n"] {
        for lead in ["", "---\ntitle: Notes\n---\n\n"] {
            let source = format!("{lead}{terminal}");
            let offers = Component::signatures(source.as_bytes().to_vec(), None)?;
            assert!(offers.iter().any(|s| s.child_type == "markdown.paragraph"));
            assert!(!offers.iter().any(|s| s.child_type == "markdown.heading"));
            let written = create(&source, None, "paragraph", "New")?;
            assert!(
                written.starts_with(lead)
                    && written.ends_with(terminal)
                    && written.contains("New\n")
            );
            assert!(create(&source, None, "heading", "New").is_err());
        }
        let source = format!("# Existing\n{terminal}");
        let written = create(&source, None, "heading", "New")?;
        assert_eq!(written, format!("# New\n\n{source}"));
        assert!(create(&source, Some(0), "paragraph", "New")?.ends_with(terminal));
    }
    Ok(())
}

#[test]
fn binding_owners_report_the_created_values() -> Result<(), String> {
    use ardent_format_guest::{creation_drafts, tags};
    for (source, parent, child, text, owner_tag, declaration) in [
        (
            "# Old\n",
            None,
            "heading",
            "Title",
            "heading",
            "system.root.name",
        ),
        (
            "",
            None,
            "paragraph",
            "Just text",
            "paragraph",
            "system.node.content",
        ),
        (
            "",
            None,
            "list",
            "First item",
            "item",
            "system.node.content",
        ),
        (
            "- Previous\n",
            Some(0),
            "checkbox",
            "Do this",
            "checkbox",
            "system.node.content",
        ),
        (
            "",
            None,
            "quote",
            "Inside quotation",
            "quote",
            "system.node.content",
        ),
        (
            "> Intro\r\n",
            Some(0),
            "code",
            "if true {\n    1\n}\n",
            "code",
            "markdown.code.code",
        ),
        ("", None, "table", "Size", "table", "markdown.table.header"),
        (
            "",
            None,
            "front_matter",
            "title: Notes\n",
            "front_matter",
            "system.node.content",
        ),
    ] {
        let ty = format!("markdown.{child}");
        let (input, _) = argument(&ty).ok_or("unknown input")?;
        let structure = <Component as creation_drafts::Guest>::describe(
            source.as_bytes().into(),
            parent,
            ty,
            vec![input.into()],
        )?;
        assert_eq!(structure.properties[0].declaration, declaration);
        let owner = if child == "list" { "first-item" } else { "." };
        assert_eq!(structure.properties[0].owner, owner);
        assert!(
            structure
                .nodes
                .iter()
                .any(|n| n.owner == owner && n.node_type == format!("markdown.{owner_tag}"))
        );
        let bytes = create(source, parent, child, text)?.into_bytes();
        let groups = <Component as tags::Guest>::values(bytes)?;
        assert!(
            groups
                .iter()
                .filter(|g| g.tag == owner_tag)
                .flat_map(|g| &g.fields)
                .any(|f| {
                    let key = if matches!(f.owner.as_str(), "system.root" | "system.node") {
                        format!("{}.{}", f.owner, f.name)
                    } else {
                        format!("markdown.{}.{}", f.owner, f.name)
                    };
                    key == declaration && matches!(&f.data,tags::Value::Text(s) if s==text)
                }),
            "{child} {text:?}: {groups:?}"
        );
    }
    Ok(())
}
