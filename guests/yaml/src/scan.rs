use std::borrow::Cow;
use std::collections::HashMap;

use ardent_format_guest::{self as guest, scanner};
use granit_parser::{Scanner, StrInput, TokenType};
use scanner::{ByteRange, Position, ScanError};
use tree_sitter::{Node, Tree};

pub(super) struct Row {
    pub node: scanner::Node,
    pub name: Option<String>,
    pub content: Option<String>,
}

pub(super) fn rows(source: &[u8]) -> Result<Vec<Row>, ScanError> {
    let tree = guest::parse_tree(&tree_sitter_yaml::LANGUAGE.into(), source)?;
    let text =
        std::str::from_utf8(source).map_err(|error| ScanError::Failure(error.to_string()))?;
    let mut scalars = scalar_values(&tree, text)?;
    let root = tree.root_node();
    let mut cursor = root.walk();
    let mut documents = root
        .named_children(&mut cursor)
        .filter(|node| node.kind() == "document");
    let Some(first) = documents.next() else {
        return Ok(Vec::new());
    };
    let mut pending = Vec::new();
    if let Some(second) = documents.next() {
        pending.extend(
            [first, second]
                .into_iter()
                .chain(documents)
                .map(|node| (None, Element::Document(node))),
        );
        pending.reverse();
    } else {
        children(payload(first), None, &mut pending);
    }

    let mut rows = Vec::new();
    while let Some((parent, element)) = pending.pop() {
        let index =
            u32::try_from(rows.len()).map_err(|error| ScanError::Failure(error.to_string()))?;
        let (kind, syntax, key, value) = match element {
            Element::Document(node) => ("document", node, None, payload(node)),
            Element::Item(node) => ("item", node, None, payload(node)),
            Element::Entry(pair) if pair.kind() == "flow_node" => {
                ("entry", pair, payload(pair), None)
            }
            Element::Entry(pair) => (
                "entry",
                pair,
                pair.child_by_field_name("key").and_then(payload),
                pair.child_by_field_name("value").and_then(payload),
            ),
        };
        let name = key
            .filter(is_scalar)
            .and_then(|node| scalars.remove(&node.start_byte()))
            .map(Cow::into_owned);
        let content = value
            .filter(is_scalar)
            .and_then(|node| scalars.remove(&node.start_byte()))
            .map(Cow::into_owned);
        let key_label = name.as_deref().map(key_label);
        let label = key_label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| kind.into());
        let label_ranges = key
            .filter(|_| name.is_some())
            .map(span)
            .into_iter()
            .collect();
        rows.push(Row {
            node: scanner::Node {
                parent,
                kind: kind.into(),
                label,
                span: span(syntax),
                label_ranges,
            },
            name,
            content,
        });
        children(value, Some(index), &mut pending);
    }
    Ok(rows)
}

// Node paths and outline rows use a single-line label. CEL receives the exact decoded key.
fn key_label(name: &str) -> String {
    let mut label = String::new();
    for word in name.split_ascii_whitespace() {
        if !label.is_empty() {
            label.push(' ');
        }
        for ch in word.chars() {
            if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
                label.extend(ch.escape_default());
            } else {
                label.push(ch);
            }
        }
    }
    label
}

enum Element<'tree> {
    Document(Node<'tree>),
    Entry(Node<'tree>),
    Item(Node<'tree>),
}

fn children<'tree>(
    value: Option<Node<'tree>>,
    parent: Option<u32>,
    pending: &mut Vec<(Option<u32>, Element<'tree>)>,
) {
    let Some(node) = value else { return };
    let make: fn(Node<'tree>) -> Element<'tree> = match node.kind() {
        "block_mapping" | "flow_mapping" => Element::Entry,
        "block_sequence" | "flow_sequence" => Element::Item,
        // An unbraced pair in a flow sequence is a mapping with a single entry.
        "flow_pair" => {
            pending.push((parent, Element::Entry(node)));
            return;
        }
        _ => return,
    };
    let start = pending.len();
    pending.extend(
        node.named_children(&mut node.walk())
            .filter(|child| !child.is_extra())
            .map(|child| (parent, make(child))),
    );
    pending[start..].reverse();
}

fn payload(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(
        node.kind(),
        "document" | "block_sequence_item" | "block_node" | "flow_node"
    ) {
        node = node.named_children(&mut node.walk()).find(|child| {
            !child.is_extra()
                && !matches!(
                    child.kind(),
                    "anchor" | "tag" | "yaml_directive" | "tag_directive" | "reserved_directive"
                )
        })?;
    }
    Some(node)
}

fn is_scalar(node: &Node<'_>) -> bool {
    matches!(
        node.kind(),
        "plain_scalar" | "double_quote_scalar" | "single_quote_scalar" | "block_scalar"
    )
}

fn span(node: Node<'_>) -> ByteRange {
    ByteRange {
        start: node.start_byte() as u32,
        end: node.end_byte() as u32,
    }
}

// The lexer decodes escapes, indentation, folding and chomping in their original document context.
fn scalar_values<'a>(
    tree: &Tree,
    source: &'a str,
) -> Result<HashMap<usize, Cow<'a, str>>, ScanError> {
    // A block scalar's syntax starts at its header; the lexer reports its span from its first content line.
    let mut starts = Vec::new();
    guest::highlighting::visit(tree, |node| {
        if is_scalar(&node) {
            starts.push(node.start_byte());
            false
        } else {
            true
        }
    });
    let mut starts = starts.into_iter();
    let mut values = HashMap::with_capacity(starts.len());
    let mismatch = || ScanError::Failure("YAML scalar tokens differ from the syntax tree".into());
    for token in Scanner::new(StrInput::new(source)) {
        let (_, token) = token
            .map_err(|error| {
                ScanError::Syntax(Position {
                    line: error.marker().line() as u32,
                    column: error.marker().col() as u32 + 1,
                })
            })?
            .into_parts();
        if let TokenType::Scalar(_, value) = token {
            values.insert(starts.next().ok_or_else(mismatch)?, value);
        }
    }
    if starts.next().is_some() {
        return Err(mismatch());
    }
    Ok(values)
}
