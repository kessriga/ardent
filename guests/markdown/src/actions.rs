use std::ops::Range;

use ardent_format_guest::{
    actions::{Argument, Grant, Guest, Insertion, Signature},
    scanner,
};
use tree_sitter::Node;

use super::{Component, ENGINE};

mod placement;
#[cfg(test)]
mod tests;

const BLOCKS: &[&str] = &["heading", "paragraph", "list", "code", "quote", "table"];
const CONTAINED: &[&str] = &["heading", "list", "code", "quote", "table"];
const ITEMS: &[&str] = &["item", "checkbox"];
const FILE: &[&str] = &[
    "heading",
    "paragraph",
    "list",
    "code",
    "quote",
    "table",
    "front_matter",
];

fn children(owner: &str) -> &'static [&'static str] {
    match owner {
        "file" => FILE,
        "heading" => BLOCKS,
        "quote" | "item" | "checkbox" => CONTAINED,
        "list" => ITEMS,
        _ => &[],
    }
}

pub(super) fn argument(child: &str) -> Option<(&'static str, &'static str)> {
    Some(match child.strip_prefix("markdown.")? {
        "heading" => ("name", "The title of the heading."),
        "paragraph" => ("content", "The paragraph text."),
        "list" => ("content", "The text of the first list item."),
        "item" | "checkbox" => ("content", "The text of the list item."),
        "code" => ("code", "The contents of the fenced code block."),
        "quote" => ("content", "The text of the quotation."),
        "table" => ("header", "The header of the first column."),
        "front_matter" => ("content", "The contents of the YAML front matter."),
        _ => return None,
    })
}

pub(super) fn constraint(child_type: &str) -> &'static str {
    match child_type {
        "markdown.code" => "Nonempty code. Line breaks and indentation are preserved.",
        "markdown.front_matter" => "Nonempty YAML front matter without delimiter lines.",
        _ => "Nonempty text on one line.",
    }
}

fn valid_argument(child_type: &str, text: &str) -> bool {
    if !matches!(child_type, "markdown.code" | "markdown.front_matter") {
        return single_line(text);
    }
    !text.trim().is_empty()
        && text.split('\n').all(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            !line.chars().any(|c| c.is_control() && c != '\t')
                && (child_type != "markdown.front_matter" || line.trim_end() != "---")
        })
}

pub(super) fn single_line(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.chars().any(char::is_control)
}

impl ardent_format_guest::creation_arguments::Guest for Component {
    fn describe(
        _source: Vec<u8>,
        _parent: Option<u32>,
        child_type: String,
        argument_name: String,
    ) -> Option<ardent_format_guest::creation_arguments::Metadata> {
        use ardent_format_guest::creation_arguments::{Metadata, ValueType};
        let (_, description) = argument(&child_type).filter(|(name, _)| *name == argument_name)?;
        Some(Metadata {
            description: description.into(),
            value_type: ValueType::Text,
            constraint: Some(constraint(&child_type).into()),
        })
    }
}

impl Guest for Component {
    fn grants() -> Vec<Grant> {
        ["file", "heading", "quote", "item", "checkbox", "list"]
            .into_iter()
            .flat_map(|owner| {
                children(owner).iter().map(move |child| Grant {
                    owner: owner.into(),
                    child_type: format!("markdown.{child}"),
                })
            })
            .collect()
    }

    fn signatures(source: Vec<u8>, parent: Option<u32>) -> Result<Vec<Signature>, String> {
        with_parent(
            &source,
            parent,
            |owner, syntax, span| -> Result<Vec<Signature>, String> {
                let terminal = placement::terminal_block(syntax, &span);
                let outline = terminal.map(|_| scan(&source)).transpose()?;
                let target = outline
                    .as_deref()
                    .map(|nodes| Target::new(&source, parent, owner, syntax, span, nodes));
                let mut signatures = Vec::new();
                for &child in children(owner) {
                    if !available(child, owner, syntax) {
                        continue;
                    }
                    if target
                        .as_ref()
                        .is_some_and(|target| target.insertion(child, "Example", terminal).is_err())
                    {
                        continue;
                    }
                    let child_type = format!("markdown.{child}");
                    let Some((name, _)) = argument(&child_type) else {
                        continue;
                    };
                    signatures.push(Signature {
                        child_type,
                        arguments: vec![Argument {
                            name: name.into(),
                            required: true,
                        }],
                    });
                }
                Ok(signatures)
            },
        )?
        .unwrap_or_else(|| Ok(Vec::new()))
    }

    fn prepare(
        source: Vec<u8>,
        parent: Option<u32>,
        child_type: String,
        arguments: Vec<String>,
    ) -> Result<Insertion, String> {
        let child = child_type
            .strip_prefix("markdown.")
            .ok_or("expected a Markdown child type")?;
        let [text] = arguments.as_slice() else {
            return Err("this child takes one argument".into());
        };
        if !valid_argument(&child_type, text) {
            return Err(constraint(&child_type).into());
        }
        let outline = scan(&source)?;
        with_parent(&source, parent, |owner, syntax, span| {
            if !children(owner).contains(&child) || !available(child, owner, syntax) {
                return Err(format!(
                    "cannot create {child_type} under this Markdown node"
                ));
            }
            let terminal = placement::terminal_block(syntax, &span);
            Target::new(&source, parent, owner, syntax, span, &outline)
                .insertion(child, text, terminal)
        })?
        .ok_or("unknown Markdown parent")?
    }
}

struct Target<'a, 'tree> {
    source: &'a [u8],
    index: Option<u32>,
    owner: &'a str,
    syntax: Node<'tree>,
    span: Range<usize>,
    outline: &'a [scanner::Node],
    siblings: Vec<&'a scanner::Node>,
}

impl<'a, 'tree> Target<'a, 'tree> {
    fn new(
        source: &'a [u8],
        index: Option<u32>,
        owner: &'a str,
        syntax: Node<'tree>,
        span: Range<usize>,
        outline: &'a [scanner::Node],
    ) -> Self {
        Self {
            source,
            index,
            owner,
            syntax,
            span,
            outline,
            siblings: outline.iter().filter(|n| n.parent == index).collect(),
        }
    }

    fn insertion(
        &self,
        child: &str,
        text: &str,
        terminal: Option<usize>,
    ) -> Result<Insertion, String> {
        let preferred = placement::preferred(&self.span, &self.siblings, child);
        let at = |offset| {
            let insertion = placement::insert(
                self.source,
                self.owner,
                self.syntax,
                offset,
                &self.siblings,
                child,
                text,
            )?;
            validate(self.source, self.outline, self.index, child, &insertion)?;
            Ok(insertion)
        };
        let first = at(preferred);
        let Some(terminal) = terminal else {
            return first;
        };
        if first.is_ok() || child == "front_matter" {
            return first;
        }
        // A heading before a peer can leave its content untouched. An ordinary block can precede the terminal block.
        let peer = self
            .siblings
            .iter()
            .rev()
            .find(|node| node.kind == "heading")
            .map(|node| node.span.start as usize);
        for offset in [Some(terminal), peer].into_iter().flatten() {
            if offset != preferred
                && let Ok(insertion) = at(offset)
            {
                return Ok(insertion);
            }
        }
        first
    }
}

pub(super) fn scan(source: &[u8]) -> Result<Vec<scanner::Node>, String> {
    ENGINE
        .with(|engine| ardent_format_guest::scan(engine.as_ref(), source))
        .map_err(|error| format!("{error:?}"))
}

fn with_parent<T>(
    source: &[u8],
    parent: Option<u32>,
    read: impl FnOnce(&str, Node<'_>, Range<usize>) -> T,
) -> Result<Option<T>, String> {
    ENGINE.with(|engine| {
        engine
            .as_ref()
            .map_err(ToString::to_string)?
            .with_target(source, parent, |owner, syntax, span| {
                syntax.map(|syntax| read(owner, syntax, span))
            })
            .map(Option::flatten)
            .map_err(|error| error.to_string())
    })
}

fn available(child: &str, owner: &str, syntax: Node<'_>) -> bool {
    match child {
        "heading" if owner == "heading" => level(syntax) < 6,
        "front_matter" => !syntax
            .named_child(0)
            .is_some_and(|n| matches!(n.kind(), "minus_metadata" | "plus_metadata")),
        _ => true,
    }
}

fn level(node: Node<'_>) -> usize {
    let first = node.named_child(0);
    if node.kind() == "atx_heading" {
        // The first named child is the run of opening '#' markers.
        first.map_or(1, |marker| marker.byte_range().len())
    } else if node
        .named_child(1)
        .is_some_and(|marker| marker.kind() == "setext_h2_underline")
    {
        2
    } else {
        1
    }
}

fn validate(
    source: &[u8],
    original: &[scanner::Node],
    parent: Option<u32>,
    child: &str,
    insertion: &Insertion,
) -> Result<(), String> {
    let start = insertion.offset as usize;
    let end = start + insertion.bytes.len();
    let mut candidate = source.to_vec();
    candidate.splice(start..start, insertion.bytes.iter().copied());
    let nodes = scan(&candidate)?;
    let inside =
        |node: &scanner::Node| node.span.start as usize >= start && node.span.end as usize <= end;
    let expected = if child == "checkbox" { "item" } else { child };
    let position = nodes
        .iter()
        .position(|node| node.parent == parent && node.kind == expected && inside(node))
        .ok_or("text does not produce the requested Markdown child")?;
    let count = if child == "list" { 2 } else { 1 };
    if nodes.len() != original.len() + count
        || child == "list"
            && !nodes
                .get(position + 1)
                .is_some_and(|n| n.kind == "item" && n.parent == Some(position as u32) && inside(n))
    {
        return Err("text changes the shape of the Markdown outline".into());
    }
    let shift = |index: usize| {
        if index >= position {
            index + count
        } else {
            index
        }
    };
    let unshift = |byte: u32| {
        let byte = byte as usize;
        byte - byte.saturating_sub(start).min(end - start)
    };
    for (index, old) in original.iter().enumerate() {
        let new = &nodes[shift(index)];
        if old.kind != new.kind
            || old.label != new.label
            || old.parent.map(|p| shift(p as usize) as u32) != new.parent
            || old.span.start as usize != unshift(new.span.start)
            || old.span.end as usize != unshift(new.span.end)
        {
            return Err("insertion would change an existing Markdown node".into());
        }
    }
    if matches!(child, "item" | "checkbox") {
        let checked = with_parent(&candidate, Some(position as u32), |kind, node, _| {
            super::properties::checked(kind, node, &candidate)
        })?
        .flatten();
        if checked != (child == "checkbox").then_some(false) {
            return Err("text does not produce the requested list item type".into());
        }
    }
    Ok(())
}
