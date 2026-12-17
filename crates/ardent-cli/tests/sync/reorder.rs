use std::{fs, io, process::Output};

use super::super::{Project, TestResult, common};

fn action(project: &Project, args: &[&str]) -> io::Result<Output> {
    common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .arg("action")
        .args(args)
        .current_dir(project.root())
        .output()
}

fn run(project: &Project, node: &str, direction: &str, sibling: &str) -> TestResult {
    let output = action(project, &["run", node, "move-node", direction, sibling])?;
    assert!(
        output.status.success(),
        "{node} {direction} {sibling}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8(output.stdout)?
            .lines()
            .nth(1)
            .is_some_and(|s| s.starts_with("revision "))
    );
    Ok(())
}

#[test]
fn distant_moves_preserve_attached_rust_syntax_and_unoutlined_bytes() -> TestResult {
    let p = Project::new()?;
    let file = "example.rs";
    let header = "mod m {\r\n    ";
    let code = [
        "struct A;",
        "/// Keep with f.\r\n    #[inline]\r\n    fn f() {}",
        "const C: u8 = 0;",
    ];
    let gap = "\r\n    ";
    let footer = "\r\n    use super::*;\r\n}\r\n";
    let fixed = "\r\n    // Keep this import between A and f.\r\n    use super::X;\r\n    ";
    let [a, f, c] = code;
    let source = format!("{header}{a}{fixed}{f}{gap}{c}{footer}");
    p.write(file, &source)?;
    let owner = "example.rs#mod m";
    let mover = format!("{owner}/const C");
    let first = format!("{owner}/struct A");
    let last = format!("{owner}/fn f");
    run(&p, &mover, "before", &first)?;
    assert_eq!(
        fs::read_to_string(p.path(file))?,
        format!("{header}{c}{gap}{a}{fixed}{f}{footer}")
    );
    run(&p, &mover, "after", &last)?;
    assert_eq!(fs::read_to_string(p.path(file))?, source);
    let modified = fs::metadata(p.path(file))?.modified()?;
    run(&p, &mover, "after", &last)?;
    assert_eq!(fs::metadata(p.path(file))?.modified()?, modified);
    Ok(())
}

#[test]
fn reorders_rust_fields_and_variants_at_both_comma_boundaries() -> TestResult {
    let p = Project::new()?;
    for (before, src, dir, sibling, after) in [
        (
            "struct S { a: u8, b: u16 }",
            "struct S/b",
            "before",
            "struct S/a",
            "struct S { b: u16, a: u8 }",
        ),
        (
            "struct S(u8, u16);",
            "struct S/field.1",
            "after",
            "struct S/field.2",
            "struct S(u16, u8);",
        ),
        (
            "enum E { A, B(u8), C }",
            "enum E/C",
            "before",
            "enum E/A",
            "enum E { C, A, B(u8) }",
        ),
        (
            "union U { a: u8, b: u16, }",
            "union U/a",
            "after",
            "union U/b",
            "union U { b: u16, a: u8, }",
        ),
    ] {
        p.write("list.rs", before)?;
        run(
            &p,
            &format!("list.rs#{src}"),
            dir,
            &format!("list.rs#{sibling}"),
        )?;
        assert_eq!(fs::read_to_string(p.path("list.rs"))?, after);
    }
    Ok(())
}

#[test]
fn moves_complete_markdown_sections_and_keeps_mixed_block_boundaries() -> TestResult {
    let p = Project::new()?;
    let chapter = "# Guide\r\n\r\n";
    let section = "## A\r\n\r\nprose\r\n\r\n---\r\n\r\n### Child\r\n\r\ntext";
    let peer = "## B";
    p.write("guide.md", &format!("{chapter}{section}\r\n\r\n{peer}"))?;
    run(&p, "guide.md#Guide/B", "before", "guide.md#Guide/A")?;
    assert_eq!(
        fs::read_to_string(p.path("guide.md"))?,
        format!("{chapter}{peer}\r\n\r\n{section}")
    );
    let code = "```sh\necho 1\n```";
    let table = "| A |\n|---|\n| b |";
    p.write("guide.md", &format!("# G\n\n{code}\n\n{table}\n"))?;
    run(&p, "guide.md#G/table.1", "before", "guide.md#G/code.1")?;
    assert_eq!(
        fs::read_to_string(p.path("guide.md"))?,
        format!("# G\n\n{table}\n\n{code}\n")
    );
    p.write("guide.md", "> - a\n>\n> ---\n>\n> > More\n")?;
    run(
        &p,
        "guide.md#quote.1/list.1",
        "after",
        "guide.md#quote.1/quote.1",
    )?;
    assert_eq!(
        fs::read_to_string(p.path("guide.md"))?,
        "> ---\n>\n> > More\n>\n> - a\n"
    );
    Ok(())
}

#[test]
fn uneven_markdown_bullets_carry_their_indent_both_ways() -> TestResult {
    let p = Project::new()?;
    for (header, prefix, list) in [
        ("", "", "list.md#list.1"),
        ("", "> ", "list.md#quote.1/list.1"),
        ("- outer\r\n", "  ", "list.md#list.1/item.1/list.1"),
    ] {
        let first = format!("{list}/item.1");
        let last = format!("{list}/item.2");
        let source = format!("{header}{prefix} - a\r\n{prefix}- b\r\n");
        p.write("list.md", &source)?;
        run(&p, &last, "before", &first)?;
        assert_eq!(
            fs::read_to_string(p.path("list.md"))?,
            format!("{header}{prefix}- b\r\n{prefix} - a\r\n")
        );
        run(&p, &first, "after", &last)?;
        assert_eq!(fs::read_to_string(p.path("list.md"))?, source);
    }
    let original = "- a\n- b\n - c\n";
    let second = "list.md#list.1/item.2";
    let third = "list.md#list.1/item.3";
    p.write("list.md", original)?;
    run(&p, third, "before", second)?;
    assert_eq!(fs::read_to_string(p.path("list.md"))?, "- a\n - c\n- b\n");
    run(&p, second, "after", third)?;
    assert_eq!(fs::read_to_string(p.path("list.md"))?, original);
    Ok(())
}

#[test]
fn format_separators_preserve_unoutlined_comments_and_punctuation() -> TestResult {
    let p = Project::new()?;
    p.write("a.rs", "struct S { a:u8, // see Vec<u8>\r\n b:u16 }")?;
    run(&p, "a.rs#struct S/b", "before", "a.rs#struct S/a")?;
    assert_eq!(
        fs::read_to_string(p.path("a.rs"))?,
        "struct S { b:u16, a:u8 // see Vec<u8>\r\n }"
    );
    let list = "> - a";
    let code = "> ```\n> x\n> ```";
    let blank = "\n>\n";
    for prose in ["> ,", "> ---"] {
        let source = format!("{list}{blank}{prose}{blank}{code}\n");
        p.write("a.md", &source)?;
        let list_path = "a.md#quote.1/list.1";
        let code_path = "a.md#quote.1/code.1";
        run(&p, list_path, "after", code_path)?;
        assert_eq!(
            fs::read_to_string(p.path("a.md"))?,
            format!("{prose}{blank}{code}{blank}{list}\n")
        );
        p.write("a.md", &source)?;
        run(&p, code_path, "before", list_path)?;
        assert_eq!(
            fs::read_to_string(p.path("a.md"))?,
            format!("{code}{blank}{list}{blank}{prose}\n")
        );
    }
    Ok(())
}

#[test]
fn retrying_sync_after_a_committed_move_keeps_the_new_order() -> TestResult {
    let project = Project::new()?;
    project.write("guide.md", "# A\n# B\n")?;
    project.write("broken.rs", "fn (")?;
    let result = action(
        &project,
        &["run", "guide.md#B", "move-node", "before", "guide.md#A"],
    )?;
    let message = String::from_utf8(result.stderr)?;
    assert!(!result.status.success());
    assert!(
        message.contains("Moved subtree") && message.contains("Run ardent sync"),
        "{message}"
    );
    assert_eq!(fs::read(project.path("guide.md"))?, b"# B\n# A\n");
    project.write("broken.rs", "fn fixed() {}")?;
    project.sync()?.assert_success();
    assert_eq!(fs::read(project.path("guide.md"))?, b"# B\n# A\n");
    Ok(())
}

#[test]
fn rejected_placements_preserve_source_including_intervening_edits() -> TestResult {
    let p = Project::new()?;
    let text = "# Guide\n### Details\n## Install\n# Other\n";
    p.write("guide.md", text)?;
    let node = "guide.md#Guide/Details";
    let sibling = "guide.md#Guide/Install";
    for args in [
        vec!["run", node, "move-node", "after", sibling],
        vec!["run", node, "move-node", "before", "guide.md#Other"],
        vec!["run", node, "move-node", "after", node],
        vec!["run", "guide.md", "move-node", "after", node],
    ] {
        assert!(!action(&p, &args)?.status.success(), "{args:?}");
        assert_eq!(fs::read_to_string(p.path("guide.md"))?, text);
    }
    let listing = action(&p, &["list", "--with-revision", node])?;
    assert!(listing.status.success());
    let lines = String::from_utf8(listing.stdout)?;
    assert!(lines.contains(&format!("move-node into {sibling:?} on {node}")));
    let moves: Vec<_> = lines
        .lines()
        .filter(|line| line.starts_with("move-node ") && !line.starts_with("move-node into "))
        .collect();
    assert_eq!(
        moves,
        [format!(
            "move-node before {sibling:?} on {node} (this node and all its descendants)"
        )]
    );
    let revision = lines
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("revision "))
        .ok_or("missing revision")?;
    let external = text.replace("### Details", "## Details");
    p.write("guide.md", &external)?;
    assert!(
        !action(
            &p,
            &[
                "run",
                "--revision",
                revision,
                node,
                "move-node",
                "after",
                sibling
            ]
        )?
        .status
        .success()
    );
    assert_eq!(fs::read_to_string(p.path("guide.md"))?, external);
    Ok(())
}

#[test]
fn an_incoming_reference_invalidates_a_stale_move_of_identical_checkboxes() -> TestResult {
    let project = Project::new()?;
    let source = "- [ ] Same\n- [ ] Same\n";
    let first = "twins.md#list.1/item.1";
    let second = "twins.md#list.1/item.2";
    let view = ".ardent/views/README.md/cross-references.yaml";
    project.write("twins.md", source)?;
    project.write(view, &format!("schema: 1\nentries:\n- anchor: {{path: 'README.md#Readme', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: 'tracked @[{first}]'}}\n"))?;
    project.sync()?.assert_success();

    let list = action(&project, &["list", "--with-revision", first])?;
    let listing = String::from_utf8(list.stdout)?;
    let revision = listing
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("revision "))
        .ok_or("missing revision")?;
    let before = action(&project, &["preview", first, "move-node", "after", second])?;
    assert!(
        before.status.success(),
        "{}",
        String::from_utf8_lossy(&before.stderr)
    );
    let preview: serde_json::Value = serde_json::from_slice(&before.stdout)?;
    let digest = preview["digest"].as_str().ok_or("missing digest")?;
    run(&project, first, "after", second)?;
    let saved = fs::read_to_string(project.path(view))?;
    assert!(saved.contains(&format!("tracked @[{second}]")));
    assert_eq!(fs::read_to_string(project.path("twins.md"))?, source);

    for (flag, token) in [("--revision", revision), ("--digest", digest)] {
        let stale = action(
            &project,
            &["run", flag, token, first, "move-node", "after", second],
        )?;
        assert!(!stale.status.success(), "{flag} allowed stale execution");
        assert_eq!(fs::read_to_string(project.path(view))?, saved);
    }
    Ok(())
}

fn project_references(first: &str, second: &str) -> String {
    format!(
        "schema: 1\nformats: {{markdown: {{}}, rust: {{}}}}\ntag-definitions:\n  review:\n    color: '#334455'\n    properties:\n      target: {{type: reference, allowed-values: ['@[{first}]', '@[{second}]']}}\n    fields: {{review.target: '@[{first}]'}}\n"
    )
}

fn assert_project_references(project: &Project, first: &str, second: &str) -> TestResult {
    use ardent_core::config::Config;
    use ardent_core::view::FieldValue;

    let config = Config::from_yaml(&fs::read_to_string(project.path(".ardent/config.yaml"))?)?;
    assert_eq!(
        config
            .tag_definitions
            .tag_property_value("review", "review.target"),
        Some(format!("@[{first}]"))
    );
    let declaration = config
        .tag_definitions
        .property_definition("review.target")
        .ok_or("missing review.target")?;
    assert_eq!(
        declaration.choices.into_allowed(),
        Some(vec![
            FieldValue::Text(format!("@[{first}]")),
            FieldValue::Text(format!("@[{second}]"))
        ])
    );
    assert_eq!(config.refs.len(), 2);
    for path in [first, second] {
        assert!(
            config
                .refs
                .iter()
                .any(|r| r.path == path && r.status == ardent_core::view::Status::Confirmed),
            "{:?}",
            config.refs
        );
    }
    Ok(())
}

#[test]
fn a_config_only_swap_of_identical_siblings_moves_references_and_invalidates_the_review()
-> TestResult {
    let project = Project::new()?;
    let source = "- [ ] Same\n- [ ] Same\n";
    let first = "twins.md#list.1/item.1";
    let second = "twins.md#list.1/item.2";
    project.write("twins.md", source)?;
    project.write(".ardent/config.yaml", &project_references(first, second))?;
    project.sync()?.assert_success();

    let list = action(&project, &["list", "--with-revision", first])?;
    let listing = String::from_utf8(list.stdout)?;
    let revision = listing
        .lines()
        .find_map(|line| line.strip_prefix("revision "))
        .ok_or("missing revision")?;
    run(&project, first, "after", second)?;
    assert_eq!(fs::read_to_string(project.path("twins.md"))?, source);
    assert_project_references(&project, second, first)?;
    let stale = action(
        &project,
        &[
            "run",
            "--revision",
            revision,
            first,
            "move-node",
            "after",
            second,
        ],
    )?;
    assert!(!stale.status.success());
    project.sync()?.assert_success();
    assert_project_references(&project, second, first)
}

#[test]
fn a_verified_name_edit_moves_project_references_to_the_renamed_subtree() -> TestResult {
    let project = Project::new()?;
    let old = "sample.rs#fn parse";
    let other = "sample.rs#fn keep";
    let new = "sample.rs#fn renamed";
    project.write(
        "sample.rs",
        "fn parse(input: u8) {}\nfn keep(input: u8) {}\n",
    )?;
    project.write(
        ".ardent/config.yaml",
        &project_references(
            &format!("{old}/params/input"),
            &format!("{other}/params/input"),
        ),
    )?;
    let renamed = action(&project, &["run", old, "set-property", "name", "renamed"])?;
    assert!(
        renamed.status.success(),
        "{}",
        String::from_utf8_lossy(&renamed.stderr)
    );
    project.sync()?.assert_success();
    assert_project_references(
        &project,
        &format!("{new}/params/input"),
        &format!("{other}/params/input"),
    )
}

#[test]
fn moving_a_top_level_bullet_carries_the_nested_list() -> TestResult {
    let project = Project::new()?;
    project.write("tasks.md", "- first\n  - child\n- second\n- third\n")?;
    run(
        &project,
        "tasks.md#list.1/item.1",
        "after",
        "tasks.md#list.1/item.3",
    )?;
    assert_eq!(
        fs::read_to_string(project.path("tasks.md"))?,
        "- second\n- third\n- first\n  - child\n"
    );
    Ok(())
}
