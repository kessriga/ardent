use std::error::Error;

use ardent_core::outline::{Outline, ScannedNode};
use guest::scanner::Guest as _;

use super::*;

type TestResult = Result<(), Box<dyn Error>>;

fn outline(source: &str) -> Result<Outline, ScanError> {
    let flat = Component::scan(source.as_bytes().to_vec())?;
    let mut forest = Vec::new();
    let mut children: Vec<Vec<ScannedNode>> = (0..flat.len()).map(|_| Vec::new()).collect();
    for (index, row) in flat.into_iter().enumerate().rev() {
        let group = &mut children[index];
        group.reverse();
        let node = ScannedNode {
            kind: row.kind,
            label: row.label,
            range: row.span.start as usize..row.span.end as usize,
            label_ranges: row
                .label_ranges
                .iter()
                .map(|r| r.start as usize..r.end as usize)
                .collect(),
            declared_name: false,
            children: std::mem::take(group),
        };
        if let Some(parent) = row.parent {
            children[parent as usize].push(node);
        } else {
            forest.push(node);
        }
    }
    forest.reverse();
    Ok(Outline::build("yaml", "a.yaml", source.as_bytes(), &forest))
}

fn paths(source: &str) -> Result<Vec<String>, ScanError> {
    Ok(outline(source)?.nodes.into_iter().map(|n| n.path).collect())
}

#[test]
fn reports_yaml_patterns() {
    let meta = Component::describe();
    assert_eq!(meta.name, "yaml");
    assert_eq!(meta.files, ["*.yaml", "*.yml"]);
}

#[test]
fn block_and_flow_collections_share_paths_and_keep_their_source() -> TestResult {
    let flow = "services: [{name: api, ports: [80, 443]}, {name: worker}]";
    let block = "services:\n  - name: api\n    ports:\n      - 80\n      - 443\n  - name: worker\n";
    let expected = [
        "a.yaml",
        "a.yaml#services",
        "a.yaml#services/item.1",
        "a.yaml#services/item.1/name",
        "a.yaml#services/item.1/ports",
        "a.yaml#services/item.1/ports/item.1",
        "a.yaml#services/item.1/ports/item.2",
        "a.yaml#services/item.2",
        "a.yaml#services/item.2/name",
    ];
    for source in [block, flow] {
        let nodes = outline(source)?.nodes;
        assert_eq!(
            nodes.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert_eq!(source[nodes[3].range.clone()].trim_end(), "name: api");
        assert_eq!(
            source[nodes[6].range.clone()].trim_end(),
            if source == flow { "443" } else { "- 443" }
        );
    }
    Ok(())
}

#[test]
fn repeated_scalars_and_nested_sequences_start_fresh_at_each_parent() -> TestResult {
    assert_eq!(
        paths("[red, red, [blue]]")?,
        [
            "a.yaml",
            "a.yaml#item.1",
            "a.yaml#item.2",
            "a.yaml#item.3",
            "a.yaml#item.3/item.1",
        ]
    );
    Ok(())
}

#[test]
fn complex_keys_and_compact_pairs_remain_in_their_mapping() -> TestResult {
    assert_eq!(
        paths("[a: b, {[x, y]: z, bare}]")?,
        [
            "a.yaml",
            "a.yaml#item.1",
            "a.yaml#item.1/a",
            "a.yaml#item.2",
            "a.yaml#item.2/entry.1",
            "a.yaml#item.2/bare",
        ]
    );
    Ok(())
}

#[test]
fn decoded_scalar_content_retains_empty_strings_and_multiline_values() -> TestResult {
    let source = "\"n\\u0061me\": 'a''pi'\nempty: \"\"\nports: []\nlong: |-\n  π\n  café\n";
    let rows = scan::rows(source.as_bytes())?;
    assert_eq!(
        rows.iter()
            .map(|r| (r.node.label.as_str(), r.content.as_deref()))
            .collect::<Vec<_>>(),
        [
            ("name", Some("a'pi")),
            ("empty", Some("")),
            ("ports", None),
            ("long", Some("π\ncafé")),
        ]
    );
    assert_eq!(rows[0].name.as_deref(), Some("name"));
    Ok(())
}

#[test]
fn distinct_scalar_keys_keep_their_names_and_paths_on_reorder() -> TestResult {
    let fields = [
        (r#""a\nb""#, "a\nb", r#""a\nb""#),
        (r"'a\nb'", r"a\nb", r#""a\\nb""#),
        ("'a  b'", "a  b", "a  b"),
        ("'a b'", "a b", "a b"),
        ("' a '", " a ", " a "),
        (r#""a\0b""#, "a\0b", r#""a\u{0}b""#),
        (r"'a\u{0}b'", r"a\u{0}b", r#""a\\u{0}b""#),
        ("''", "", r#""""#),
        (r#"'""'"#, r#""""#, r#""\"\"""#),
    ];
    for reversed in [false, true] {
        let mut ordered = fields;
        if reversed {
            ordered.reverse();
        }
        let source: String = ordered
            .iter()
            .map(|(key, _, _)| format!("{key}: value\n"))
            .collect();
        let rows = scan::rows(source.as_bytes())?;
        let nodes = outline(&source)?.nodes;
        assert_eq!(rows.len(), fields.len());
        for ((row, node), (_, name, label)) in rows.iter().zip(&nodes[1..]).zip(ordered) {
            assert_eq!(row.name.as_deref(), Some(name));
            assert_eq!(row.node.label, label);
            assert_eq!(
                node.path,
                format!("a.yaml#{}", ardent_core::outline::named_segment(label))
            );
        }
    }
    Ok(())
}

#[test]
fn block_scalar_spans_follow_chomping_and_stay_inside_their_parents() -> TestResult {
    for eol in ["\n", "\r\n"] {
        for style in ["|", ">"] {
            for (chomp, breaks, tail) in [
                ("-", "", String::new()),
                ("", "\n", eol.to_owned()),
                ("+", "\n\n", format!("{eol}  {eol}")),
            ] {
                let scalar = format!("{style}{chomp} # spelling{eol}      été");
                let source = format!("services:{eol}  - text: {scalar}{eol}  {eol}next: 1{eol}");
                let rows = scan::rows(source.as_bytes())?;
                assert_eq!(
                    rows[2].content.as_deref(),
                    Some(format!("été{breaks}").as_str())
                );
                for (row, prefix) in rows[..3].iter().zip([
                    format!("services:{eol}  - text: "),
                    "- text: ".into(),
                    "text: ".into(),
                ]) {
                    let range = &row.node.span;
                    assert_eq!(
                        &source[range.start as usize..range.end as usize],
                        format!("{prefix}{scalar}{tail}")
                    );
                }
                let next = &rows[3].node.span;
                assert_eq!(&source[next.start as usize..next.end as usize], "next: 1");
                assert!(rows[0].node.span.end <= next.start);

                let source = format!("steps:{eol}  - {scalar}{eol}  {eol}  - next{eol}");
                let rows = scan::rows(source.as_bytes())?;
                let item = &rows[1].node.span;
                assert_eq!(
                    &source[item.start as usize..item.end as usize],
                    format!("- {scalar}{tail}")
                );
                assert!(item.end <= rows[2].node.span.start);
            }
        }
    }
    Ok(())
}

#[test]
fn a_scalar_preserves_indented_blank_content_and_stops_at_eof() -> TestResult {
    let source = "description: |-\n  first\n     \n  \nnext: ok";
    let rows = scan::rows(source.as_bytes())?;
    assert_eq!(rows[0].content.as_deref(), Some("first\n   "));
    assert_eq!(
        &source[..rows[0].node.span.end as usize],
        "description: |-\n  first\n     "
    );
    let unterminated = "description: |\r\n  last";
    assert_eq!(
        scan::rows(unterminated.as_bytes())?[0].node.span.end as usize,
        unterminated.len()
    );
    Ok(())
}

#[test]
fn a_kept_empty_block_excludes_the_siblings_indentation() -> TestResult {
    let source = "items:\n  - |+\n\n  - end\n";
    let rows = scan::rows(source.as_bytes())?;
    assert_eq!(rows[1].content.as_deref(), Some("\n"));
    let item = &rows[1].node.span;
    assert_eq!(&source[item.start as usize..item.end as usize], "- |+\n\n");
    Ok(())
}

#[test]
fn aliases_own_their_source_and_never_duplicate_targets() -> TestResult {
    let source = "defaults: &base {timeout: 10}\napi: *base\nloop: &loop [*loop]\n";
    let nodes = outline(source)?.nodes;
    assert_eq!(
        nodes.iter().map(|n| n.path.as_str()).collect::<Vec<_>>(),
        [
            "a.yaml",
            "a.yaml#defaults",
            "a.yaml#defaults/timeout",
            "a.yaml#api",
            "a.yaml#loop",
            "a.yaml#loop/item.1",
        ]
    );
    assert_eq!(&source[nodes[3].range.clone()], "api: *base");
    assert_eq!(&source[nodes[5].range.clone()], "*loop");
    Ok(())
}

#[test]
fn only_multiple_documents_get_document_nodes() -> TestResult {
    assert_eq!(paths("")?, ["a.yaml"]);
    assert_eq!(paths("---\nname: api\n")?, paths("name: api")?);
    assert_eq!(
        paths("---\n---\nname: api\n---\nname: worker\n")?,
        [
            "a.yaml",
            "a.yaml#document.1",
            "a.yaml#document.2",
            "a.yaml#document.2/name",
            "a.yaml#document.3",
            "a.yaml#document.3/name",
        ]
    );
    Ok(())
}

#[test]
fn malformed_input_has_a_source_position() {
    assert!(matches!(
        Component::scan(b"a: [one, two".to_vec()),
        Err(ScanError::Syntax(_))
    ));
}
