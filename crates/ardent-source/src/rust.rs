//! Present a written Rust body without its braces or the indentation supplied by the surrounding item.

use std::ops::Range;

use ardent_core::outline::Node;
use ardent_core::tags::{TagDefinitions, TagSource};
use rustc_lexer::{FrontmatterAllowed, TokenKind};

/// Match the provider, since projects can assign a namespace to a different format plugin.
pub fn body_text(node: &Node, bytes: &[u8], definitions: &TagDefinitions) -> Option<BodyText> {
    let (_, kind) = node.type_tag.split_once('.')?;
    if kind != "body"
        || node.range.len() < 2
        || definitions.tag_source(&node.type_tag) != Some(TagSource::Format("rust"))
    {
        return None;
    }
    BodyText::from_source(bytes, node.range.start + 1..node.range.end - 1)
}

#[derive(Debug)]
pub struct BodyText {
    interior: Range<usize>,
    raw: String,
    text: String,
    lines: Vec<MappedLine>,
    content: Range<usize>,
    indent: String,
    closing_indent: String,
    newline: &'static str,
}

#[derive(Debug)]
struct MappedLine {
    display: usize,
    source: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BodyEdit {
    Editor,
    Agent,
}

impl BodyText {
    /// The interior must be the exact source range between the two block delimiters.
    fn from_source(source: &[u8], interior: Range<usize>) -> Option<Self> {
        let open = interior.start.checked_sub(1)?;
        if source.get(open) != Some(&b'{') || source.get(interior.end) != Some(&b'}') {
            return None;
        }
        let raw = std::str::from_utf8(source.get(interior.clone())?).ok()?;
        let content = content_range(raw);
        let closing_line = raw.rsplit_once('\n').map(|(_, line)| line);
        let closing_indent = match closing_line {
            Some(line) if whitespace(line) == line => line,
            _ => std::str::from_utf8(line_indent(&source[..open])).ok()?,
        };
        let newline = preferred_newline(source, interior.clone());
        let visible = &raw[content.clone()];
        let tokens = Tokens::new(visible);
        let prefix_has_newline = raw[..content.start].contains('\n');
        let mut common: Option<&str> = None;
        for (start, line, _) in physical_lines(visible) {
            if (start == 0 && !prefix_has_newline) || tokens.contains_line_start(start) {
                continue;
            }
            let prefix = whitespace(line);
            if prefix.len() < line.len() {
                common = Some(common.map_or(prefix, |old| shared_indent(old, prefix)));
            }
        }
        let indent = common.map(str::to_owned).unwrap_or_else(|| {
            format!(
                "{closing_indent}{}",
                indent_step(source, open, closing_indent)
            )
        });

        let mut text = String::new();
        let mut lines = Vec::new();
        for (start, line, ending) in physical_lines(visible) {
            let at_margin =
                (start != 0 || prefix_has_newline) && !tokens.contains_line_start(start);
            let shown = if at_margin && whitespace(line).len() != line.len() {
                line.strip_prefix(&indent).unwrap_or(line)
            } else {
                line
            };
            lines.push(MappedLine {
                display: text.len(),
                source: interior.start + content.start + start + line.len() - shown.len(),
            });
            text.push_str(shown);
            text.push_str(ending);
        }
        Some(Self {
            interior,
            raw: raw.into(),
            text,
            lines,
            content,
            indent,
            closing_indent: closing_indent.into(),
            newline,
        })
    }

    pub fn interior(&self) -> Range<usize> {
        self.interior.clone()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The absolute source byte for a display byte, including the end cursor position.
    pub fn source_offset(&self, byte: usize) -> Option<usize> {
        if byte > self.text.len() {
            return None;
        }
        let after = self.lines.partition_point(|line| line.display <= byte);
        let line = self.lines.get(after.checked_sub(1)?)?;
        Some(line.source + (byte - line.display))
    }

    /// The line ending to insert when the reader starts a new line in this body.
    pub fn preferred_newline(&self) -> &'static str {
        self.newline
    }

    pub fn to_source(&self, edited: &str) -> String {
        self.replacement(edited, BodyEdit::Editor)
    }

    /// Keep explicitly supplied interiors byte-for-byte, and indent bare code like the surrounding item.
    pub fn format_agent_code(&self, code: &mut String) {
        let spacing = [' ', '\t', '\r', '\n'];
        if code.is_empty() || (code.starts_with(spacing) && code.ends_with(spacing)) {
            return;
        }
        let value = code
            .strip_suffix("\r\n")
            .or_else(|| code.strip_suffix('\n'))
            .unwrap_or(code);
        *code = self.replacement(value, BodyEdit::Agent);
    }

    fn replacement(&self, edited: &str, origin: BodyEdit) -> String {
        if origin == BodyEdit::Editor && edited == self.text {
            return self.raw.clone();
        }
        let tokens = Tokens::new(edited);
        let frame_body = origin == BodyEdit::Agent || !self.raw.contains('\n');
        if origin == BodyEdit::Editor
            && frame_body
            && !edited.contains('\n')
            && !tokens.ends_in_line_comment
        {
            if self.raw.trim_matches([' ', '\t']).is_empty() && !edited.is_empty() {
                return format!(" {edited} ");
            }
            return format!(
                "{}{edited}{}",
                &self.raw[..self.content.start],
                &self.raw[self.content.end..]
            );
        }

        let mut result = String::new();
        let prefix = &self.raw[..self.content.start];
        let suffix = &self.raw[self.content.end..];
        if edited.is_empty() && prefix.contains('\n') && suffix.contains('\n') {
            result.push_str(prefix);
            result.push_str(&self.closing_indent);
            return result;
        }
        if frame_body {
            result.push_str(self.newline);
        } else {
            result.push_str(prefix);
        }
        let first_at_margin = frame_body || prefix.contains('\n');
        for (index, (offset, line, ending)) in physical_lines(edited).enumerate() {
            if (first_at_margin || index > 0)
                && !tokens.contains_line_start(offset)
                && whitespace(line).len() != line.len()
            {
                result.push_str(&self.indent);
            }
            result.push_str(line);
            let next_line = offset + line.len() + ending.len();
            if origin == BodyEdit::Agent
                && !ending.is_empty()
                && !tokens.contains_line_start(next_line)
            {
                result.push_str(self.newline);
            } else {
                result.push_str(ending);
            }
        }
        if frame_body
            || layout_only(&self.raw)
            || (!suffix.contains('\n') && tokens.ends_in_line_comment)
        {
            result.push_str(self.newline);
            result.push_str(&self.closing_indent);
        } else {
            result.push_str(suffix);
        }
        result
    }
}

fn layout_only(text: &str) -> bool {
    text.trim_matches([' ', '\t', '\r', '\n']).is_empty()
}

fn whitespace(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

fn shared_indent<'a>(left: &'a str, right: &str) -> &'a str {
    let count = left
        .bytes()
        .zip(right.bytes())
        .take_while(|(l, r)| l == r)
        .count();
    &left[..count]
}

fn line_indent(before: &[u8]) -> &[u8] {
    let line = before.rsplit(|&b| b == b'\n').next().unwrap_or_default();
    &line[..line
        .iter()
        .take_while(|&&b| matches!(b, b' ' | b'\t'))
        .count()]
}

// Empty and inline bodies supply no indentation of their own. Infer one level from nearby code.
fn indent_step<'a>(source: &'a [u8], open: usize, parent: &'a str) -> &'a str {
    let before = source[..open].rsplit(|&b| b == b'\n').skip(1).take(32);
    let after = source[open..].split(|&b| b == b'\n').skip(1).take(32);
    let nearby = before.chain(after).filter_map(|line| {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        let prefix = line_indent(line);
        if prefix.len() == line.len() {
            return None;
        }
        let prefix = std::str::from_utf8(prefix).ok()?;
        let difference = parent
            .strip_prefix(prefix)
            .or_else(|| prefix.strip_prefix(parent))?;
        (!difference.is_empty()).then_some(difference)
    });
    nearby.min_by_key(|step| step.len()).unwrap_or_else(|| {
        if parent.contains('\t') {
            "\t"
        } else if (1..4).contains(&parent.len()) {
            parent
        } else {
            "    "
        }
    })
}

fn preferred_newline(source: &[u8], interior: Range<usize>) -> &'static str {
    let newline = source[interior.start..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|n| interior.start + n)
        .or_else(|| source[..interior.start].iter().rposition(|&b| b == b'\n'));
    if newline.is_some_and(|n| n > 0 && source[n - 1] == b'\r') {
        "\r\n"
    } else {
        "\n"
    }
}

fn content_range(raw: &str) -> Range<usize> {
    let opening = raw
        .find('\n')
        .filter(|&lf| {
            raw[..lf]
                .trim_end_matches('\r')
                .trim_matches([' ', '\t'])
                .is_empty()
        })
        .map_or_else(|| whitespace(raw).len(), |lf| lf + 1);
    if layout_only(raw) {
        return opening..opening;
    }
    let closing = raw
        .rfind('\n')
        .filter(|&lf| raw[lf + 1..].trim_matches([' ', '\t']).is_empty())
        .map_or_else(
            || raw.trim_end_matches([' ', '\t']).len(),
            |lf| lf - usize::from(raw[..lf].ends_with('\r')),
        );
    opening..closing.max(opening)
}

fn physical_lines(text: &str) -> impl Iterator<Item = (usize, &str, &'static str)> {
    let mut offset = 0;
    let mut remaining = Some(text);
    std::iter::from_fn(move || {
        let rest = remaining.take()?;
        let start = offset;
        if let Some((before, after)) = rest.split_once('\n') {
            remaining = Some(after);
            offset += before.len() + 1;
            let (line, ending) = before
                .strip_suffix('\r')
                .map_or((before, "\n"), |line| (line, "\r\n"));
            Some((start, line, ending))
        } else {
            Some((start, rest, ""))
        }
    })
}

struct Tokens {
    multiline: Vec<Range<usize>>,
    ends_in_line_comment: bool,
}

impl Tokens {
    fn new(text: &str) -> Self {
        let mut offset = 0;
        let mut multiline = Vec::new();
        let mut ends_in_line_comment = false;
        for token in rustc_lexer::tokenize(text, FrontmatterAllowed::No) {
            let end = offset + token.len as usize;
            if matches!(
                token.kind,
                TokenKind::Literal { .. } | TokenKind::BlockComment { .. }
            ) && text.as_bytes()[offset..end].contains(&b'\n')
            {
                multiline.push(offset..end);
            }
            ends_in_line_comment = matches!(token.kind, TokenKind::LineComment { .. });
            offset = end;
        }
        Self {
            multiline,
            ends_in_line_comment,
        }
    }

    fn contains_line_start(&self, offset: usize) -> bool {
        self.multiline
            .get(self.multiline.partition_point(|range| range.end <= offset))
            .is_some_and(|range| range.start < offset)
    }
}

#[cfg(test)]
mod tests;
