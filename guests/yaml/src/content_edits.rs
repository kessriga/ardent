use std::ops::Range;

use ardent_format_guest::{
    content_edits, editable_properties, primary_property_edits, property_actions,
};

use super::{Component, scan};

const CONTENT: &str = "system.node.content";
const TYPES: [&str; 2] = ["entry", "item"];

impl primary_property_edits::Guest for Component {
    fn declarations() -> Vec<primary_property_edits::Declaration> {
        TYPES
            .map(|kind| primary_property_edits::Declaration {
                tag: kind.into(),
                property: CONTENT.into(),
            })
            .into()
    }
}

impl property_actions::Guest for Component {
    fn grants() -> Vec<property_actions::Grant> {
        TYPES
            .map(|kind| property_actions::Grant {
                owner: kind.into(),
                property: CONTENT.into(),
            })
            .into()
    }

    fn creation_constraint(_: String, _: String) -> Option<String> {
        None
    }

    fn edits(source: Vec<u8>, owner: u32) -> Result<Vec<property_actions::PropertyEdit>, String> {
        Ok(source_scalars(&source)?
            .into_iter()
            .find(|scalar| scalar.node == owner)
            .map(|scalar| property_actions::PropertyEdit {
                target_type: format!("yaml.{}", scalar.kind),
                property: CONTENT.into(),
                start: scalar.range.start as u32,
                end: scalar.range.end as u32,
                constraint: "One YAML scalar value".into(),
            })
            .into_iter()
            .collect())
    }

    fn prepare(
        source: Vec<u8>,
        owner: u32,
        property: String,
        value: String,
    ) -> Result<property_actions::Replacement, String> {
        if property != CONTENT {
            return Err("unknown YAML source property".into());
        }
        let scalar = source_scalars(&source)?
            .into_iter()
            .find(|scalar| scalar.node == owner)
            .ok_or("the selected YAML node has no written scalar value")?;
        let text = std::str::from_utf8(&source).map_err(|e| e.to_string())?;
        let spelling = &text[scalar.range.clone()];
        let bytes = if scalar.value == value {
            spelling.as_bytes().to_vec()
        } else {
            scalar.render(text, &value)?
        };
        Ok(property_actions::Replacement {
            start: scalar.range.start as u32,
            end: scalar.range.end as u32,
            bytes,
        })
    }
}

impl content_edits::Guest for Component {
    fn discover(source: Vec<u8>) -> Result<Vec<content_edits::ContentEdit>, String> {
        Ok(source_scalars(&source)?
            .into_iter()
            .map(|scalar| content_edits::ContentEdit {
                node: scalar.node,
                start: scalar.range.start as u32,
                end: scalar.range.end as u32,
                multiline: scalar.block || scalar.value.contains('\n'),
                initial: scalar.value,
            })
            .collect())
    }
}

impl editable_properties::Guest for Component {
    fn discover(source: Vec<u8>) -> Result<Vec<editable_properties::Group>, String> {
        Ok(source_scalars(&source)?
            .into_iter()
            .map(|scalar| editable_properties::Group {
                node: scalar.node,
                properties: vec![CONTENT.into()],
            })
            .collect())
    }
}

struct Scalar {
    node: u32,
    kind: String,
    value: String,
    range: Range<usize>,
    owner_start: usize,
    block: bool,
}

fn source_scalars(source: &[u8]) -> Result<Vec<Scalar>, String> {
    let rows = scan::rows(source).map_err(|e| e.to_string())?;
    Ok(rows
        .into_iter()
        .enumerate()
        .filter_map(|(node, row)| {
            if !TYPES.contains(&row.node.kind.as_str()) {
                return None;
            }
            let span = row.scalar_span?;
            let mut range = span.start as usize..span.end as usize;
            let block = matches!(source.get(range.start), Some(b'|' | b'>'));
            if block {
                // Leave the final separator in place even if the new value changes its chomping indicator.
                let raw = &source[range.clone()];
                range.end -= if raw.ends_with(b"\r\n") {
                    2
                } else {
                    usize::from(raw.ends_with(b"\n") || raw.ends_with(b"\r"))
                };
            }
            Some(Scalar {
                node: node as u32,
                kind: row.node.kind,
                value: row.content?,
                range,
                owner_start: row.node.span.start as usize,
                block,
            })
        })
        .collect())
}

impl Scalar {
    fn render(&self, source: &str, value: &str) -> Result<Vec<u8>, String> {
        let spelling = &source[self.range.clone()];
        let replacement = match spelling.as_bytes().first() {
            Some(b'|' | b'>') => self.block_spelling(source, value),
            Some(b'"') => quoted(value)?,
            Some(b'\'') => self.single_quoted(source, value),
            _ => value.to_owned(),
        };
        if self.round_trips(source, &replacement, value) {
            return Ok(replacement.into_bytes());
        }
        // Quoting a plain value can be necessary in context (e.g. a comma in a flow sequence).
        if !self.block && !spelling.starts_with('"') {
            let replacement = quoted(value)?;
            if self.round_trips(source, &replacement, value) {
                return Ok(replacement.into_bytes());
            }
        }
        Err("this value cannot be represented as a YAML scalar at this location".into())
    }

    fn round_trips(&self, source: &str, spelling: &str, requested: &str) -> bool {
        let mut candidate = source.to_owned();
        candidate.replace_range(self.range.clone(), spelling);
        source_scalars(candidate.as_bytes()).is_ok_and(|scalars| {
            scalars.into_iter().any(|new| {
                new.node == self.node
                    && new.kind == self.kind
                    && new.value == requested
                    && new.range.start == self.range.start
                    && {
                        let end = self.range.start + spelling.len();
                        new.range.end == end
                            || (end == candidate.len()
                                && matches!(
                                    candidate.get(new.range.end..end),
                                    Some("\n" | "\r" | "\r\n")
                                ))
                    }
            })
        })
    }

    fn line_break(&self, source: &str) -> &'static str {
        let after = &source[self.range.start..];
        let line = |text: &str| {
            text.find(['\r', '\n']).map(|i| {
                if text[i..].starts_with("\r\n") {
                    "\r\n"
                } else if text[i..].starts_with('\r') {
                    "\r"
                } else {
                    "\n"
                }
            })
        };
        line(after).or_else(|| line(source)).unwrap_or("\n")
    }

    fn single_quoted(&self, source: &str, value: &str) -> String {
        let indent = source[..self.owner_start]
            .rsplit(['\r', '\n'])
            .next()
            .map_or(0, str::len)
            + 2;
        let padding = " ".repeat(indent);
        let eol = self.line_break(source);
        let mut result = String::from("'");
        let mut after_newline = false;
        for ch in value.chars() {
            if ch == '\n' {
                if !after_newline {
                    result.push_str(eol);
                }
                result.push_str(eol);
                after_newline = true;
            } else {
                if after_newline {
                    result.push_str(&padding);
                }
                after_newline = false;
                if ch == '\'' {
                    result.push('\'');
                }
                result.push(ch);
            }
        }
        if after_newline {
            result.push_str(&padding);
        }
        result.push('\'');
        result
    }

    fn block_spelling(&self, source: &str, value: &str) -> String {
        let raw = &source[self.range.clone()];
        let header = raw.split(['\r', '\n']).next().unwrap_or(raw);
        let options_end = header.find([' ', '\t', '#']).unwrap_or(header.len());
        let options = &header[1..options_end];
        let tail = value.len() - value.trim_end_matches('\n').len();
        let separator = &source[self.range.end..];
        let eol = self.line_break(source);
        let body = value.trim_end_matches('\n');
        let owner_column = source[..self.owner_start]
            .rsplit(['\r', '\n'])
            .next()
            .map_or(0, str::len);
        let explicit_indent = options
            .chars()
            .find_map(|c| c.to_digit(10))
            .map(|v| v as usize);
        let mut indent = explicit_indent.map_or_else(
            || {
                raw.split(['\r', '\n'])
                    .skip(1)
                    .filter(|line| !line.trim().is_empty())
                    .map(|line| line.len() - line.trim_start_matches(' ').len())
                    .min()
                    .unwrap_or(owner_column + 2)
            },
            |n| owner_column + n,
        );
        let mut result = String::from(&header[..1]);
        if explicit_indent.is_none() && body.trim_start_matches('\n').starts_with([' ', '\t']) {
            // Without an indicator the first line's leading spaces would become indentation.
            indent = owner_column + 2;
            result.push('2');
        }
        let old_chomp = options.chars().find(|c| matches!(c, '+' | '-'));
        let chomp = match tail {
            0 => Some('-'),
            1 if old_chomp == Some('+') || body.is_empty() => Some('+'),
            1 => None,
            _ => Some('+'),
        };
        if old_chomp == chomp {
            result.push_str(options);
        } else {
            result.extend(options.chars().filter(|c| c.is_ascii_digit()));
            result.extend(chomp);
        }
        result.push_str(&header[options_end..]);
        if value.is_empty() {
            return result;
        }

        let padding = " ".repeat(indent);
        result.push_str(eol);
        let mut previous_text: Option<&str> = None;
        if !body.is_empty() {
            for (index, line) in body.split('\n').enumerate() {
                if index > 0 {
                    result.push_str(eol);
                    if header.starts_with('>')
                        && !line.is_empty()
                        && !line.starts_with([' ', '\t'])
                        && previous_text.is_some_and(|last| !last.starts_with([' ', '\t']))
                    {
                        result.push_str(eol);
                    }
                }
                result.push_str(&padding);
                result.push_str(line);
                if !line.is_empty() {
                    previous_text = Some(line);
                }
            }
        }
        for _ in 0..tail.saturating_sub(1) {
            result.push_str(eol);
        }
        if separator.is_empty() && tail > 0 && (tail > 1 || body.is_empty()) {
            result.push_str(eol);
        }
        result
    }
}

fn quoted(value: &str) -> Result<String, String> {
    let json = serde_json::to_string(value).map_err(|e| e.to_string())?;
    if !json.chars().any(char::is_control) {
        return Ok(json);
    }
    // JSON admits literal DEL and C1 controls. YAML accepts their escaped spellings.
    let mut escaped = String::with_capacity(json.len());
    for ch in json.chars() {
        if ch.is_control() {
            escaped.push_str(&format!("\\u{:04x}", ch as u32));
        } else {
            escaped.push(ch);
        }
    }
    Ok(escaped)
}

#[cfg(test)]
mod tests;
