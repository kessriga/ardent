use std::borrow::Cow;
use std::collections::HashMap;

use ardent_format_guest::{self as guest, scanner};
use granit_parser::{Scanner, Span, StrInput, TokenType};
use scanner::{ByteRange, Position, ScanError};
use tree_sitter::{Node, Tree};

pub(super) struct Row {
    pub node: scanner::Node,
    pub name: Option<String>,
    pub content: Option<String>,
    pub scalar_span: Option<ByteRange>,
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
        let key = key
            .filter(is_scalar)
            .and_then(|node| scalars.remove(&node.start_byte()));
        let scalar = value
            .filter(is_scalar)
            .and_then(|node| scalars.remove(&node.start_byte()));
        let mut extent = span(syntax);
        if let Some(scalar) = &scalar {
            // A document can have its own closing marker after the scalar.
            if value.is_some_and(|node| node.end_byte() == syntax.end_byte()) {
                extent.end = scalar.span.end;
            } else {
                extent.end = extent.end.max(scalar.span.end);
            }
        }
        let label_ranges = key.as_ref().map(|key| key.span).into_iter().collect();
        let name = key.map(|key| key.value.into_owned());
        let scalar_span = scalar.as_ref().map(|value| value.span);
        let content = scalar.map(|scalar| scalar.value.into_owned());
        let label = name.as_deref().map_or_else(|| kind.into(), key_label);
        rows.push(Row {
            node: scanner::Node {
                parent,
                kind: kind.into(),
                label,
                span: extent,
                label_ranges,
            },
            name,
            content,
            scalar_span,
        });
        children(value, Some(index), &mut pending);
    }
    // A block scalar at the end of a collection can extend the collection’s tree-sitter range.
    for index in (0..rows.len()).rev() {
        let child = &rows[index].node;
        if let Some(parent) = child.parent {
            let end = child.span.end;
            let container = &mut rows[parent as usize].node.span;
            container.end = container.end.max(end);
        }
    }
    Ok(rows)
}

// Node paths and outline rows use a single-line label. CEL receives the exact decoded key.
fn key_label(name: &str) -> String {
    let escape = |ch: char| ch.is_control() || matches!(ch, '\\' | '"' | '\u{2028}' | '\u{2029}');
    if !name.is_empty() && !name.chars().any(escape) {
        return name.to_owned();
    }
    let mut label = String::from("\"");
    for ch in name.chars() {
        if escape(ch) {
            label.extend(ch.escape_default());
        } else {
            label.push(ch);
        }
    }
    label.push('"');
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

struct Scalar<'a> {
    value: Cow<'a, str>,
    span: ByteRange,
}

// The lexer decodes escapes, indentation, folding and chomping in their original document context.
fn scalar_values<'a>(
    tree: &Tree,
    source: &'a str,
) -> Result<HashMap<usize, Scalar<'a>>, ScanError> {
    // A block scalar's syntax starts at its header; the lexer reports its span from its first content line.
    let mut starts = Vec::new();
    guest::highlighting::visit(tree, |node| {
        if is_scalar(&node) {
            starts.push((span(node), node.kind() == "block_scalar"));
            false
        } else {
            true
        }
    });
    let mut starts = starts.into_iter();
    let mut values = HashMap::with_capacity(starts.len());
    let mismatch = || ScanError::Failure("YAML scalar tokens differ from the syntax tree".into());
    for token in Scanner::new(StrInput::new(source)) {
        let (token_span, token) = token
            .map_err(|error| {
                ScanError::Syntax(Position {
                    line: error.marker().line() as u32,
                    column: error.marker().col() as u32 + 1,
                })
            })?
            .into_parts();
        if let TokenType::Scalar(_, value) = token {
            let (mut syntax, block) = starts.next().ok_or_else(mismatch)?;
            let start = syntax.start as usize;
            if block {
                let end = token_span.end.byte_offset().ok_or_else(mismatch)?;
                let spelling = source.get(start..end).ok_or_else(mismatch)?;
                syntax.end = (start + block_end(spelling, token_span, &value)) as u32;
            }
            values.insert(
                start,
                Scalar {
                    value,
                    span: syntax,
                },
            );
        }
    }
    if starts.next().is_some() {
        return Err(mismatch());
    }
    Ok(values)
}

// The lexer consumes following indentation while looking for the end of a block. Retain only
// source lines belonging to the value, with their original LF or CRLF bytes.
fn block_end(spelling: &str, token: Span, value: &str) -> usize {
    let (header_end, mut start) = line_end(spelling);
    let body = value.trim_end_matches('\n');
    let trailing_breaks = value.len() - body.len();
    let indent = token.indent.unwrap_or_else(|| token.start.col());
    let mut remaining = trailing_breaks;
    let mut end = header_end;
    while start < spelling.len() {
        let (length, next) = line_end(&spelling[start..]);
        if !body.is_empty() && length > indent {
            end = start + length;
            remaining = trailing_breaks;
        }
        if remaining > 0 && next > length {
            end = start + next;
            remaining -= 1;
        }
        start += next;
    }
    end
}

// Return the byte offsets before and after the first line break.
fn line_end(text: &str) -> (usize, usize) {
    let Some(end) = text.find(['\r', '\n']) else {
        return (text.len(), text.len());
    };
    (
        end,
        end + if text[end..].starts_with("\r\n") {
            2
        } else {
            1
        },
    )
}
