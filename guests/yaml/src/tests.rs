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
fn escaped_controls_stay_in_the_intrinsic_name_and_have_printable_paths() -> TestResult {
    let source = r#""a\nb": first
"a  b": second
"a\0b": third
'a\u{0}b': fourth
"#;
    let rows = scan::rows(source.as_bytes())?;
    let names: Vec<_> = rows.iter().filter_map(|row| row.name.as_deref()).collect();
    assert_eq!(names, ["a\nb", "a  b", "a\0b", r"a\u{0}b"]);
    let paths = paths(source)?;
    assert_eq!(
        paths,
        [
            "a.yaml",
            "a.yaml#a b.1",
            "a.yaml#a b.2",
            r"a.yaml#a\\u{0}b.1",
            r"a.yaml#a\\u{0}b.2"
        ]
    );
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
