mod common;

use std::error::Error;

use ardent_core::outline;
use ardent_format::FormatPlugin;

fn swap(plugin: &mut FormatPlugin, parent: &str, source: &str) -> Result<String, Box<dyn Error>> {
    let before = plugin.outline("example", source.as_bytes())?;
    let indices: Vec<_> = before
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| (outline::parent_path(&n.path) == Some(parent)).then_some(i))
        .collect();
    let ranges = plugin
        .sibling_payloads(source.as_bytes(), &indices, 0, 1)?
        .ok_or("missing placement export")?;
    let [first, second] = ranges.ranges.as_slice() else {
        return Err("expected two sibling payloads".into());
    };
    let edited = format!(
        "{}{}{}{}{}",
        &source[..first.start],
        &source[second.clone()],
        &source[first.end..second.start],
        &source[first.clone()],
        &source[second.end..]
    );
    let after = plugin.outline("example", edited.as_bytes())?;
    assert_eq!(before.nodes.len(), after.nodes.len());
    Ok(edited)
}

#[test]
fn rust_component_describes_tuple_fields_and_preserves_a_trailing_comma()
-> Result<(), Box<dyn Error>> {
    let mut plugin = common::plugin("rust")?;
    assert_eq!(
        swap(
            &mut plugin,
            "example#struct P",
            "struct P(#[cfg(foo)] pub u8, bool,);"
        )?,
        "struct P(bool, #[cfg(foo)] pub u8,);"
    );
    Ok(())
}

#[test]
fn markdown_component_moves_mixed_blocks_with_their_children() -> Result<(), Box<dyn Error>> {
    let mut plugin = common::plugin("markdown")?;
    assert_eq!(
        swap(
            &mut plugin,
            "example#A",
            "# A\n\n> quote\n\n- [x] item\n  - nested\n"
        )?,
        "# A\n\n- [x] item\n  - nested\n\n> quote\n"
    );
    Ok(())
}

#[test]
fn discovery_certifies_interchangeable_groups_and_falls_back_for_constraints()
-> Result<(), Box<dyn Error>> {
    for (format, source, kind, expected) in [
        (
            "markdown",
            "- [ ] one\n- [x] two\n- [ ] three\n",
            "item",
            true,
        ),
        (
            "markdown",
            "# Today\n\n- [ ] a\n- [x] b\n\n# Tomorrow\n",
            "item",
            true,
        ),
        ("markdown", "- a\r\n \t\r\n- b\r\n", "item", true),
        ("markdown", "- a\n  continued\n- b\n", "item", false),
        ("markdown", "- a\n  - nested\n- b\n", "item", false),
        ("rust", "struct S { a:u8, b:u16, c:u32 }", "field", true),
        ("rust", "fn f<'a,T>(){}", "generic", false),
    ] {
        let mut plugin = common::plugin(format)?;
        let nodes = plugin.outline("example", source.as_bytes())?.nodes;
        let siblings = nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (n.kind == kind).then_some(i))
            .collect::<Vec<_>>();
        assert_eq!(
            plugin.independent_siblings(source.as_bytes(), &siblings)?,
            Some(expected),
            "{source}"
        );
    }
    Ok(())
}
