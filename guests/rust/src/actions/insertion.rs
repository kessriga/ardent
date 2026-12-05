use ardent_format_guest::actions::Insertion;
use tree_sitter::Node;

pub(super) fn at(offset: usize, bytes: impl Into<Vec<u8>>) -> Result<Insertion, String> {
    Ok(Insertion {
        offset: u32::try_from(offset).map_err(|_| "source exceeds offset limit")?,
        bytes: bytes.into(),
    })
}

fn is_indent(b: &u8) -> bool {
    matches!(*b, b' ' | b'\t')
}

fn line_prefix(source: &[u8], offset: usize) -> &[u8] {
    source[..offset]
        .rsplit(|b| *b == b'\n')
        .next()
        .unwrap_or_default()
}

pub(super) fn newline(source: &[u8], offset: usize) -> &'static str {
    match source[..offset]
        .iter()
        .rposition(|b| *b == b'\n')
        .or_else(|| source.iter().position(|b| *b == b'\n'))
    {
        Some(i) if i > 0 && source[i - 1] == b'\r' => "\r\n",
        _ => "\n",
    }
}

pub(super) fn append_block(
    body: Node<'_>,
    source: &[u8],
    declaration: &str,
) -> Result<Insertion, String> {
    let mut cursor = body.walk();
    let mut member_indent = None;
    for member in body.named_children(&mut cursor) {
        let prefix = line_prefix(source, member.start_byte());
        if member_indent.is_none() && !prefix.is_empty() && prefix.iter().all(is_indent) {
            member_indent = Some(prefix);
        }
    }
    let close = body
        .end_byte()
        .checked_sub(1)
        .ok_or("missing closing brace")?;
    if source.get(close) != Some(&b'}') {
        return Err("missing closing brace".into());
    }
    let closing_prefix = line_prefix(source, close);
    let closing_on_own_line = closing_prefix.iter().all(is_indent);
    let base_indent = if closing_on_own_line {
        closing_prefix
    } else {
        let start = body.parent().ok_or("missing enclosing item")?.start_byte();
        line_prefix(source, start)
            .split(|b| !is_indent(b))
            .next()
            .unwrap_or_default()
    };
    let newline = newline(source, close).as_bytes();
    let offset = if closing_on_own_line {
        close - closing_prefix.len()
    } else {
        close
    };
    let mut bytes = Vec::new();
    if !closing_on_own_line {
        bytes.extend_from_slice(newline);
    }
    if let Some(indent) = member_indent {
        bytes.extend_from_slice(indent);
    } else {
        bytes.extend_from_slice(base_indent);
        bytes.extend_from_slice(if base_indent.contains(&b'\t') {
            b"\t"
        } else {
            b"    "
        });
    }
    bytes.extend_from_slice(declaration.as_bytes());
    bytes.extend_from_slice(newline);
    if !closing_on_own_line {
        bytes.extend_from_slice(base_indent);
    }
    at(offset, bytes)
}

pub(super) fn prefix_line(source: &[u8], offset: usize, text: &str) -> Result<Insertion, String> {
    let indent: Vec<_> = line_prefix(source, offset)
        .iter()
        .take_while(|b| is_indent(b))
        .copied()
        .collect();
    let mut bytes = text.as_bytes().to_vec();
    bytes.extend_from_slice(newline(source, offset).as_bytes());
    bytes.extend_from_slice(&indent);
    at(offset, bytes)
}

/// An append must put a separator before a trailing line comment, which can consume a comma at the closing delimiter.
fn append_list(list: Node<'_>, source: &[u8], text: &str) -> Result<Insertion, String> {
    let children: Vec<_> = list
        .children(&mut list.walk())
        .filter(|n| !n.is_extra())
        .collect();
    let end = if list.kind() == "where_clause" {
        children.len()
    } else {
        children.len().saturating_sub(1)
    };
    let last = children
        .get(..end)
        .and_then(|nodes| nodes.last())
        .ok_or("missing list delimiter")?;
    if last.next_sibling().is_some_and(|node| node.is_extra())
        && let Some(member) = children[..end].iter().rev().find(|n| n.is_named())
        && let Some(close) = list.child(list.child_count().saturating_sub(1))
        && matches!(close.kind(), "}" | ")" | ">")
    {
        // Insert after the comment to keep it on the original member, including an initial method receiver.
        let offset = close.start_byte();
        let closing_indent = line_prefix(source, offset);
        let separator = if last.kind() == "," { "" } else { ", " };
        if closing_indent.iter().all(is_indent) {
            let start = crate::annotations::leading("field", *member).start;
            let extra = line_prefix(source, start)
                .strip_prefix(closing_indent)
                .filter(|bytes| bytes.iter().all(is_indent))
                .unwrap_or(b"    ");
            let indent = std::str::from_utf8(extra).map_err(|e| e.to_string())?;
            return prefix_line(source, offset, &format!("{indent}{separator}{text},"));
        }
        return at(offset, format!("{separator}{text},"));
    }
    let separator = match last.kind() {
        "(" | "{" | "<" => "",
        "," | "where" => " ",
        _ => ", ",
    };
    let suffix = if last.kind() == "," { "," } else { "" };
    let offset = last.end_byte();
    let trailing = if list.kind() == "where_clause" && source.get(offset) == Some(&b'{') {
        " "
    } else {
        ""
    };
    at(offset, format!("{separator}{text}{suffix}{trailing}"))
}

pub(super) fn prepend_list(list: Node<'_>, text: &str) -> Result<Insertion, String> {
    let first = list.child(0).ok_or("missing list delimiter")?;
    let comma = if list.named_child_count() > 0 {
        ", "
    } else {
        ""
    };
    at(first.end_byte(), format!("{text}{comma}"))
}

pub(super) fn in_list(
    container: Node<'_>,
    source: &[u8],
    child: &str,
    text: &str,
) -> Result<Insertion, String> {
    if child == "receiver" {
        return prepend_list(container, text);
    }
    if child == "parameter"
        && let Some(variadic) = container
            .named_children(&mut container.walk())
            .find(|n| n.kind() == "variadic_parameter")
    {
        return at(
            crate::annotations::leading("parameter", variadic).start,
            format!("{text}, "),
        );
    }
    append_list(container, source, text)
}

pub(super) fn end_of_file(source: &[u8], text: &str) -> Result<Insertion, String> {
    let end = source.len();
    let nl = newline(source, end);
    let before = if !source.is_empty() && !source.ends_with(b"\n") {
        nl
    } else {
        ""
    };
    at(end, format!("{before}{text}{nl}"))
}

pub(super) fn in_function_body(
    body: Node<'_>,
    source: &[u8],
    text: &str,
) -> Result<Insertion, String> {
    // Keep any tail expression last and leave existing outer annotations attached to their items.
    let first = body.named_children(&mut body.walk()).find(|n| {
        n.kind() != "inner_attribute_item"
            && (!matches!(n.kind(), "line_comment" | "block_comment")
                || n.child_by_field_name("outer").is_some())
    });
    if let Some(first) = first {
        prefix_line(source, first.start_byte(), text)
    } else {
        append_block(body, source, text)
    }
}
