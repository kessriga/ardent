//! The outline engine: runs the outline query of a format plugin on a tree-sitter parse tree and returns the nodes it
//! finds, nested by containment and by level (spec `outline`, decision-3, decision-5, decision-6, decision-7).

use std::cell::RefCell;
use std::collections::HashMap;
use std::error::Error;
use std::fmt;
use std::iter;
use std::mem;
use std::ops::Range;

use ardent_core::outline::ScannedNode;
use tree_sitter::{
    Language, LanguageError, Node, Parser, Query, QueryCursor, QueryError, QueryMatch,
    StreamingIterator, Tree,
};

use crate::properties::{Group, Property};

const NODE_CAPTURE: &str = "node";
const LABEL_CAPTURE: &str = "label";
const ANNOTATION_CAPTURE: &str = "annotation";
const KIND_PROPERTY: &str = "kind";
const LEVEL_PROPERTY: &str = "level";

/// A grammar and its compiled outline query.
pub struct QueryEngine {
    placement: RefCell<Option<PlacementIndex>>,
    language: Language,
    parse_tree: fn(&mut Parser, &[u8]) -> Option<Tree>,
    query: CompiledQuery,
    declared_children: Option<DeclaredChildren>,
}

type DeclaredChildren = fn(&str, Node<'_>) -> Vec<(&'static str, usize)>;

/// Syntax before a declaration that belongs to it, including any independently addressable children.
pub struct LeadingSyntax<'tree> {
    pub start: usize,
    pub children: Vec<(&'static str, Node<'tree>)>,
}

type ReadLeadingSyntax = for<'tree> fn(&str, Node<'tree>) -> LeadingSyntax<'tree>;

type LabelRange = fn(Node<'_>, Node<'_>, &[u8]) -> Option<Range<usize>>;

struct CompiledQuery {
    label_range: LabelRange,
    query: Query,
    node_capture: u32,
    label_capture: Option<u32>,
    annotation_capture: Option<u32>,
    leading_syntax: Option<ReadLeadingSyntax>,
    /// The `kind` and `level` properties of each pattern, by pattern index.
    patterns: Vec<PatternProperties>,
}

struct PatternProperties {
    kind: Option<String>,
    level: Option<u32>,
}

/// Why a format plugin cannot be loaded.
#[derive(Debug)]
pub enum PluginError {
    Query(QueryError),
    /// The query has no `@node` capture, so it can find no node.
    MissingNodeCapture,
    /// A pattern sets `level` to a value that is not a positive integer.
    InvalidLevel {
        pattern: usize,
        value: String,
    },
    /// A pattern sets `kind` without a value or to the empty string, which gives no usable node path.
    EmptyKind {
        pattern: usize,
    },
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Query(err) => write!(f, "invalid outline query: {err}"),
            Self::MissingNodeCapture => {
                write!(f, "the outline query has no @{NODE_CAPTURE} capture")
            }
            Self::InvalidLevel { pattern, value } => write!(
                f,
                "pattern {} of the outline query sets level to {value:?}, which is not a positive integer",
                pattern + 1
            ),
            Self::EmptyKind { pattern } => write!(
                f,
                "pattern {} of the outline query sets an empty kind",
                pattern + 1
            ),
        }
    }
}

impl Error for PluginError {}

/// Why a format plugin could not scan a file.
#[derive(Debug)]
pub enum ScanError {
    /// The grammar does not fit the tree-sitter version of Ardent.
    Language(LanguageError),
    /// tree-sitter returned no tree.
    Parse,
    /// The parse tree has an `ERROR` or `MISSING` node. Both numbers count from 1, and `column` counts characters.
    Syntax { line: usize, column: usize },
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Language(err) => write!(f, "cannot load the grammar: {err}"),
            Self::Parse => f.write_str("the parser returned no syntax tree"),
            Self::Syntax { line, column } => {
                write!(f, "syntax error at line {line}, column {column}")
            }
        }
    }
}

impl Error for ScanError {}

/// A written node with the syntax and complete source span used by the outline.
pub struct WrittenSibling<'tree> {
    pub kind: String,
    pub syntax: Node<'tree>,
    pub span: Range<usize>,
}

// Keep only the last source used for placement. Candidate rescans do not evict this index.
struct PlacementIndex {
    source: Vec<u8>,
    tree: Tree,
    entries: Vec<Option<IndexedSibling>>,
}

struct IndexedSibling {
    kind: String,
    span: Range<usize>,
    start: usize,
    id: usize,
}

impl PlacementIndex {
    fn build(engine: &QueryEngine, source: &[u8]) -> Result<Self, ScanError> {
        let tree = engine.parse(source)?;
        let entries = preorder(engine.outline(tree.root_node(), source))
            .map(|node| {
                let syntax = node.syntax.filter(|_| !node.range.is_empty())?;
                Some(IndexedSibling {
                    kind: node.kind,
                    span: node.range,
                    start: syntax.start_byte(),
                    id: syntax.id(),
                })
            })
            .collect();
        Ok(Self {
            source: source.to_vec(),
            tree,
            entries,
        })
    }

    fn sibling(&self, index: u32) -> Option<WrittenSibling<'_>> {
        let entry = self.entries.get(index as usize)?.as_ref()?;
        let leaf = self
            .tree
            .root_node()
            .descendant_for_byte_range(entry.start, entry.start + 1)?;
        let syntax = iter::successors(Some(leaf), |n| n.parent()).find(|n| n.id() == entry.id)?;
        Some(WrittenSibling {
            kind: entry.kind.clone(),
            span: entry.span.clone(),
            syntax,
        })
    }
}

/// A node that a match found, before nesting.
struct Candidate<'tree> {
    syntax: Option<Node<'tree>>,
    declared_name: bool,
    kind: String,
    label: String,
    range: Range<usize>,
    label_ranges: Vec<Range<usize>>,
    level: Option<u32>,
    /// The number of ancestors of the syntax node, which orders two candidates with the same range.
    depth: usize,
    children: Vec<Candidate<'tree>>,
}

impl Candidate<'_> {
    fn supply_child(&mut self, name: &str, offset: usize) {
        if let Some(child) = self.children.iter_mut().find(|child| child.label == name) {
            child.declared_name = true;
            return;
        }
        let position = self
            .children
            .partition_point(|child| child.range.end <= offset);
        self.children.insert(
            position,
            Candidate {
                syntax: None,
                declared_name: true,
                kind: name.into(),
                label: name.into(),
                range: offset..offset,
                label_ranges: Vec::new(),
                level: None,
                depth: self.depth + 1,
                children: Vec::new(),
            },
        );
    }
}

impl QueryEngine {
    pub fn new(language: Language, query_source: &str) -> Result<Self, PluginError> {
        Ok(Self {
            placement: RefCell::default(),
            query: CompiledQuery::new(&language, query_source)?,
            language,
            parse_tree: |parser, source| parser.parse(source, None),
            declared_children: None,
        })
    }

    /// Supply a format's parser when its grammar needs input normalization. Return a tree in original byte coordinates.
    pub fn with_parser(mut self, parse: fn(&mut Parser, &[u8]) -> Option<Tree>) -> Self {
        self.parse_tree = parse;
        *self.placement.get_mut() = None;
        self
    }

    /// Select the source bytes of a label when a capture also contains formatting markers.
    pub fn with_label_range(mut self, read: LabelRange) -> Self {
        self.query.label_range = read;
        *self.placement.get_mut() = None;
        self
    }

    /// Let the format attach leading syntax to a declaration before the outline is nested.
    pub fn with_leading_syntax(mut self, find: ReadLeadingSyntax) -> Self {
        self.query.leading_syntax = Some(find);
        *self.placement.get_mut() = None;
        self
    }

    /// Declare named direct children and the source offsets to use when the author omits them.
    pub fn with_declared_children(mut self, find: DeclaredChildren) -> Self {
        self.declared_children = Some(find);
        *self.placement.get_mut() = None;
        self
    }

    /// Parses `source` and returns the top-level nodes of its outline, each with its descendants, in document order.
    /// Match [`QueryScanError::Syntax`](crate::QueryScanError::Syntax) to display the first syntax error.
    ///
    /// ```
    /// use ardent_format_guest::{QueryEngine, QueryScanError};
    ///
    /// # fn main() -> Result<(), Box<dyn std::error::Error>> {
    /// let engine = QueryEngine::new(tree_sitter_rust::LANGUAGE.into(), "(function_item) @node")?;
    /// assert!(matches!(
    ///     engine.scan(b"fn broken("),
    ///     Err(QueryScanError::Syntax { line: 1, column }) if column > 0
    /// ));
    /// # Ok(())
    /// # }
    /// ```
    pub fn scan(&self, source: &[u8]) -> Result<Vec<ScannedNode>, ScanError> {
        let tree = self.parse(source)?;
        Ok(self
            .outline(tree.root_node(), source)
            .into_iter()
            .map(into_scanned)
            .collect())
    }

    /// Read properties from the same syntax matches in the same preorder used by the scanner.
    pub fn properties(
        &self,
        source: &[u8],
        read: impl Fn(&str, Node<'_>, &[u8]) -> Vec<Property>,
    ) -> Result<Vec<Group>, ScanError> {
        self.collect(source, |index, kind, node, _| {
            let properties = read(kind, node, source);
            (!properties.is_empty()).then_some(Group {
                node: index,
                properties,
            })
        })
    }

    /// Collect data from the same matched nodes and source revision as the scanner.
    pub fn collect<T>(
        &self,
        source: &[u8],
        read: impl Fn(u32, &str, Node<'_>, Option<u32>) -> Option<T>,
    ) -> Result<Vec<T>, ScanError> {
        let tree = self.parse(source)?;
        Ok(preorder(self.outline(tree.root_node(), source))
            .enumerate()
            .filter_map(|(index, node)| read(index as u32, &node.kind, node.syntax?, node.level))
            .collect())
    }

    /// Read the selected source node, including its section span or a declared child's insertion point.
    /// A missing index selects the file root.
    pub fn with_target<T>(
        &self,
        source: &[u8],
        index: Option<u32>,
        read: impl FnOnce(&str, Option<Node<'_>>, Range<usize>) -> T,
    ) -> Result<Option<T>, ScanError> {
        let tree = self.parse(source)?;
        let root = tree.root_node();
        let Some(index) = index else {
            return Ok(Some(read("file", Some(root), 0..source.len())));
        };
        Ok(preorder(self.outline(root, source))
            .nth(index as usize)
            .map(|target| read(&target.kind, target.syntax, target.range)))
    }

    /// Locate an ordered selection in a single parse. Synthetic nodes have no movable payload.
    pub fn with_siblings<T>(
        &self,
        source: &[u8],
        indices: &[u32],
        read: impl FnOnce(Vec<WrittenSibling<'_>>) -> Option<T>,
    ) -> Result<Option<T>, ScanError> {
        if indices.is_empty() || indices.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Ok(None);
        }
        let mut cached = self.placement.borrow_mut();
        if cached.as_ref().is_none_or(|index| index.source != source) {
            *cached = Some(PlacementIndex::build(self, source)?);
        }
        let nodes = cached.as_ref().and_then(|index| {
            indices
                .iter()
                .map(|&i| index.sibling(i))
                .collect::<Option<Vec<_>>>()
        });
        Ok(nodes.and_then(read))
    }

    fn parse(&self, source: &[u8]) -> Result<Tree, ScanError> {
        parse_with(&self.language, source, self.parse_tree)
    }

    /// Locate a written node using the scanner's preorder and its full nested, annotated span.
    pub fn removal(
        &self,
        source: &[u8],
        index: u32,
        extent: impl FnOnce(Node<'_>, Range<usize>) -> Option<Range<usize>>,
    ) -> Result<Option<crate::deletion::Extent>, ScanError> {
        let tree = self.parse(source)?;
        let range = preorder(self.outline(tree.root_node(), source))
            .nth(index as usize)
            .filter(|node| !node.range.is_empty())
            .and_then(|node| extent(node.syntax?, node.range));
        Ok(range.map(|range| crate::deletion::Extent {
            start: range.start as u32,
            end: range.end as u32,
        }))
    }

    fn outline<'tree>(&self, root: Node<'tree>, source: &[u8]) -> Vec<Candidate<'tree>> {
        let candidates = self.query.candidates(root, source);
        nest_by_level(
            nest_by_containment(candidates),
            source.len(),
            self.declared_children,
        )
    }
}

fn preorder(mut pending: Vec<Candidate<'_>>) -> impl Iterator<Item = Candidate<'_>> {
    pending.reverse();
    iter::from_fn(move || {
        let mut node = pending.pop()?;
        pending.extend(node.children.drain(..).rev());
        Some(node)
    })
}

impl CompiledQuery {
    fn new(language: &Language, source: &str) -> Result<Self, PluginError> {
        let query = Query::new(language, source).map_err(PluginError::Query)?;
        let node_capture = query
            .capture_index_for_name(NODE_CAPTURE)
            .ok_or(PluginError::MissingNodeCapture)?;
        let label_capture = query.capture_index_for_name(LABEL_CAPTURE);
        let annotation_capture = query.capture_index_for_name(ANNOTATION_CAPTURE);
        let patterns = (0..query.pattern_count())
            .map(|pattern| PatternProperties::new(&query, pattern))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            query,
            node_capture,
            label_capture,
            annotation_capture,
            leading_syntax: None,
            label_range: |_, capture, _| Some(capture.byte_range()),
            patterns,
        })
    }

    /// One candidate for each syntax node that an `@node` capture matches, from the first pattern that matches it.
    /// Matches arrive in the order they finish, so a later pattern can match the same syntax node first.
    fn candidates<'tree>(&self, root: Node<'tree>, source: &[u8]) -> Vec<Candidate<'tree>> {
        let mut cursor = QueryCursor::new();
        let mut matches = cursor.matches(&self.query, root, source);
        // The pattern index and the candidate index of each syntax node that has a candidate.
        let mut chosen: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut candidates = Vec::new();
        while let Some(found) = matches.next() {
            let Some(node) = found
                .captures()
                .iter()
                .find(|c| c.index == self.node_capture)
            else {
                continue;
            };
            let earlier = chosen.get(&node.node.id()).copied();
            if earlier.is_some_and(|(pattern, _)| pattern <= found.pattern_index) {
                continue;
            }
            let Some(candidate) = self.candidate(found, node.node, source) else {
                continue;
            };
            let index = match earlier {
                Some((_, index)) => {
                    candidates[index] = candidate;
                    index
                }
                None => {
                    candidates.push(candidate);
                    candidates.len() - 1
                }
            };
            chosen.insert(node.node.id(), (found.pattern_index, index));
        }
        candidates
    }

    fn candidate<'tree>(
        &self,
        found: &QueryMatch<'_, '_>,
        node: Node<'tree>,
        source: &[u8],
    ) -> Option<Candidate<'tree>> {
        let properties = self.patterns.get(found.pattern_index)?;
        let mut label_ranges: Vec<_> = found
            .captures()
            .iter()
            .filter(|c| Some(c.index) == self.label_capture)
            .filter_map(|c| (self.label_range)(node, c.node, source))
            .collect();
        label_ranges.sort_by_key(|range| range.start);
        let kind = properties
            .kind
            .clone()
            .unwrap_or_else(|| node.kind().to_string());
        let mut range = found
            .captures()
            .iter()
            .filter(|c| Some(c.index) == self.annotation_capture)
            .map(|c| c.node)
            .map(|annotation| annotation.byte_range())
            .fold(node.byte_range(), |range, annotation| {
                range.start.min(annotation.start)..range.end.max(annotation.end)
            });
        let depth = iter::successors(node.parent(), |node| node.parent()).count();
        let mut children = Vec::new();
        if let Some(read) = self.leading_syntax {
            let leading = read(&kind, node);
            range.start = range.start.min(leading.start);
            for (kind, syntax) in leading.children {
                children.push(Candidate {
                    syntax: Some(syntax),
                    declared_name: false,
                    label: kind.into(),
                    kind: kind.into(),
                    range: syntax.byte_range(),
                    label_ranges: Vec::new(),
                    level: None,
                    depth: depth + 1,
                    children: Vec::new(),
                });
            }
        }
        Some(Candidate {
            syntax: Some(node),
            declared_name: false,
            label: label(source, &label_ranges).unwrap_or_else(|| kind.clone()),
            kind,
            range,
            label_ranges,
            level: properties.level,
            depth,
            children,
        })
    }
}

impl PatternProperties {
    fn new(query: &Query, pattern: usize) -> Result<Self, PluginError> {
        let mut properties = Self {
            kind: None,
            level: None,
        };
        for setting in query.property_settings(pattern) {
            let value = setting.value.as_deref().unwrap_or_default();
            match &*setting.key {
                KIND_PROPERTY if value.is_empty() => {
                    return Err(PluginError::EmptyKind { pattern });
                }
                KIND_PROPERTY => properties.kind = Some(value.to_string()),
                LEVEL_PROPERTY => {
                    let level = value.parse().ok().filter(|level| *level > 0);
                    properties.level = Some(level.ok_or_else(|| PluginError::InvalidLevel {
                        pattern,
                        value: value.to_string(),
                    })?);
                }
                _ => {}
            }
        }
        Ok(properties)
    }
}

/// Parse a source file and report syntax errors in source line and character coordinates.
pub fn parse_tree(language: &Language, source: &[u8]) -> Result<Tree, ScanError> {
    parse_with(language, source, |parser, bytes| parser.parse(bytes, None))
}

fn parse_with(
    language: &Language,
    source: &[u8],
    parse: fn(&mut Parser, &[u8]) -> Option<Tree>,
) -> Result<Tree, ScanError> {
    let mut parser = Parser::new();
    parser.set_language(language).map_err(ScanError::Language)?;
    let tree = parse(&mut parser, source).ok_or(ScanError::Parse)?;
    if tree.root_node().has_error() {
        return Err(syntax_error(tree.root_node(), source));
    }
    Ok(tree)
}

/// The position of the first `ERROR` or `MISSING` node below `root` in document order. A loop, not a recursion, so a
/// deep tree cannot overflow the stack.
fn syntax_error(root: Node<'_>, source: &[u8]) -> ScanError {
    let mut node = root;
    while !node.is_error() && !node.is_missing() {
        let mut cursor = node.walk();
        let Some(child) = node.children(&mut cursor).find(|child| child.has_error()) else {
            break;
        };
        node = child;
    }
    let point = node.start_position();
    let line_start = node.start_byte().saturating_sub(point.column);
    let column = source
        .get(line_start..node.start_byte())
        .map_or(point.column, |text| {
            String::from_utf8_lossy(text).chars().count()
        });
    ScanError::Syntax {
        line: point.row + 1,
        column: column + 1,
    }
}

/// Joins the text of the label captures with one space, collapses each run of ASCII whitespace to one space, and trims
/// the ends. `None` when the result is empty.
fn label(source: &[u8], label_ranges: &[Range<usize>]) -> Option<String> {
    let joined: Vec<u8> = label_ranges
        .iter()
        .filter_map(|range| source.get(range.clone()))
        .collect::<Vec<_>>()
        .join(&b' ');
    let text = String::from_utf8_lossy(&joined);
    let label = text
        .split(|c: char| c.is_ascii_whitespace() || c == '\u{0b}')
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    (!label.is_empty()).then_some(label)
}

/// Makes each candidate a child of the nearest other candidate whose range contains it, and returns the candidates
/// that no other contains. Of two candidates with the same range, the one with the outer syntax node is the parent.
fn nest_by_containment(mut candidates: Vec<Candidate<'_>>) -> Vec<Candidate<'_>> {
    candidates.sort_by(|a, b| {
        a.range
            .start
            .cmp(&b.range.start)
            .then(b.range.end.cmp(&a.range.end))
            .then(a.depth.cmp(&b.depth))
    });
    let mut top_level = Vec::new();
    let mut open: Vec<Candidate> = Vec::new();
    for candidate in candidates {
        while open
            .last()
            .is_some_and(|parent| !contains(&parent.range, &candidate.range))
        {
            close(&mut open, &mut top_level);
        }
        open.push(candidate);
    }
    while !open.is_empty() {
        close(&mut open, &mut top_level);
    }
    top_level
}

fn contains(outer: &Range<usize>, inner: &Range<usize>) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// Moves the last open candidate into the children of the one below it, or into `top_level`.
fn close<'tree>(open: &mut Vec<Candidate<'tree>>, top_level: &mut Vec<Candidate<'tree>>) {
    if let Some(done) = open.pop() {
        match open.last_mut() {
            Some(parent) => parent.children.push(done),
            None => top_level.push(done),
        }
    }
}

/// Applies "Nesting by level" to a list of siblings whose parent ends at `parent_end`, after it applied the rule to the
/// children of each sibling.
fn nest_by_level(
    siblings: Vec<Candidate<'_>>,
    parent_end: usize,
    declared_children: Option<DeclaredChildren>,
) -> Vec<Candidate<'_>> {
    let mut result = Vec::new();
    let mut open: Vec<Candidate> = Vec::new();
    for mut sibling in siblings {
        sibling.children = nest_by_level(
            mem::take(&mut sibling.children),
            sibling.range.end,
            declared_children,
        );
        if let (Some(syntax), Some(find)) = (sibling.syntax, declared_children) {
            for (name, offset) in find(&sibling.kind, syntax) {
                sibling.supply_child(name, offset);
            }
        }
        if let Some(level) = sibling.level {
            while open.last().is_some_and(|run| run.level >= Some(level)) {
                close_run(&mut open, &mut result, sibling.range.start);
            }
            open.push(sibling);
        } else if let Some(run) = open.last_mut() {
            run.children.push(sibling);
        } else {
            result.push(sibling);
        }
    }
    while !open.is_empty() {
        close_run(&mut open, &mut result, parent_end);
    }
    result
}

/// Ends the run of the last open node with a level at `end`, and moves the node into the run below it or into
/// `result`.
fn close_run<'tree>(
    open: &mut Vec<Candidate<'tree>>,
    result: &mut Vec<Candidate<'tree>>,
    end: usize,
) {
    if let Some(run) = open.last_mut() {
        run.range.end = run.range.end.max(end);
    }
    close(open, result);
}

fn into_scanned(candidate: Candidate<'_>) -> ScannedNode {
    ScannedNode {
        declared_name: candidate.declared_name,
        kind: candidate.kind,
        label: candidate.label,
        range: candidate.range,
        label_ranges: candidate.label_ranges,
        children: candidate.children.into_iter().map(into_scanned).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn markdown(query: &str) -> Result<QueryEngine, PluginError> {
        QueryEngine::new(tree_sitter_md::LANGUAGE.into(), query)
    }

    /// Each node as `kind label start..end`, indented by depth.
    fn render(nodes: &[ScannedNode], depth: usize, out: &mut String) {
        for node in nodes {
            let indent = "  ".repeat(depth);
            out.push_str(&format!(
                "{indent}{} {} {}..{}\n",
                node.kind, node.label, node.range.start, node.range.end
            ));
            render(&node.children, depth + 1, out);
        }
    }

    fn rust(query: &str) -> Result<QueryEngine, PluginError> {
        QueryEngine::new(tree_sitter_rust::LANGUAGE.into(), query)
    }

    fn rendered(plugin: &QueryEngine, source: &str) -> Result<String, Box<dyn Error>> {
        let nodes = plugin.scan(source.as_bytes())?;
        let mut out = String::new();
        render(&nodes, 0, &mut out);
        Ok(out)
    }

    fn outline(query: &str, source: &str) -> Result<String, Box<dyn Error>> {
        rendered(&markdown(query)?, source)
    }

    fn rust_outline(query: &str, source: &str) -> Result<String, Box<dyn Error>> {
        rendered(&rust(query)?, source)
    }

    /// The line and column of the syntax error that a scan of `source` reports.
    fn scan_error_position(source: &str) -> Result<Option<(usize, usize)>, Box<dyn Error>> {
        match rust("(function_item) @node")?.scan(source.as_bytes()) {
            Err(ScanError::Syntax { line, column }) => Ok(Some((line, column))),
            Err(err) => Err(err.into()),
            Ok(_) => Ok(None),
        }
    }

    const HEADINGS: &str = r#"
((atx_heading (atx_h2_marker) heading_content: (inline) @label) @node (#set! kind "heading") (#set! level "2"))
((atx_heading (atx_h3_marker) heading_content: (inline) @label) @node (#set! kind "heading") (#set! level "3"))
((section (paragraph) @node) (#set! kind "paragraph"))
"#;

    #[test]
    fn reconfiguring_an_engine_refreshes_placement_for_the_same_source()
    -> Result<(), Box<dyn Error>> {
        let source = b"// doc\nfn a() {} fn b() {}";
        let span =
            |e: &QueryEngine, i| e.with_siblings(source, &[i], |nodes| Some(nodes[0].span.clone()));
        let engine = rust("(function_item) @node")?;
        assert_eq!(span(&engine, 0)?, Some(7..16));
        let engine = engine.with_leading_syntax(|_, node| LeadingSyntax {
            start: if node.start_byte() == 7 {
                0
            } else {
                node.start_byte()
            },
            children: Vec::new(),
        });
        assert_eq!(span(&engine, 0)?, Some(0..16));
        assert_eq!(span(&engine, 1)?, Some(17..26));
        let engine = engine.with_declared_children(|_, n| vec![("empty", n.end_byte())]);
        assert_eq!(span(&engine, 1)?, None);
        let engine = engine.with_parser(|_, _| None);
        assert!(matches!(span(&engine, 0), Err(ScanError::Parse)));
        Ok(())
    }

    #[test]
    fn paragraph_pattern_gives_one_node() -> Result<(), Box<dyn Error>> {
        let query = r#"((paragraph) @node (#set! kind "paragraph"))"#;
        assert_eq!(
            outline(query, "Ardent derives an outline from each source file.\n")?,
            "paragraph paragraph 0..49\n"
        );
        Ok(())
    }

    #[test]
    fn kind_defaults_to_the_syntax_node_type() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            outline("(block_quote) @node", "> quoted\n")?,
            "block_quote block_quote 0..9\n"
        );
        Ok(())
    }

    #[test]
    fn one_node_for_a_syntax_node_that_two_patterns_match() -> Result<(), Box<dyn Error>> {
        let query =
            r#"((paragraph) @node (#set! kind "first")) ((paragraph) @node (#set! kind "second"))"#;
        assert_eq!(outline(query, "Text.\n")?, "first first 0..6\n");
        Ok(())
    }

    #[test]
    fn first_pattern_wins_when_a_later_pattern_finishes_first() -> Result<(), Box<dyn Error>> {
        let query = r#"
((atx_heading (atx_h2_marker) heading_content: (inline) @label) @node (#set! kind "first"))
((atx_heading) @node (#set! kind "second"))
"#;
        assert_eq!(outline(query, "## Title\n")?, "first Title 0..9\n");
        Ok(())
    }

    #[test]
    fn nests_by_containment() -> Result<(), Box<dyn Error>> {
        let query = r#"((list) @node (#set! kind "list")) ((list_item) @node (#set! kind "item"))"#;
        assert_eq!(
            outline(query, "- a\n- b\n  - c\n")?,
            "list list 0..14\n  item item 0..4\n  item item 4..14\n    list list 10..14\n      item item 10..14\n"
        );
        Ok(())
    }

    #[test]
    fn outer_syntax_node_is_the_parent_when_two_nodes_share_a_range() -> Result<(), Box<dyn Error>>
    {
        // The list pattern finishes at the paragraph, after the item pattern has finished at the item.
        let query = r#"((list (list_item (paragraph))) @node (#set! kind "list")) ((list_item) @node (#set! kind "item"))"#;
        assert_eq!(
            outline(query, "- a\n")?,
            "list list 0..4\n  item item 0..4\n"
        );
        Ok(())
    }

    #[test]
    fn nests_by_level() -> Result<(), Box<dyn Error>> {
        let source = "## A\n\nOne.\n\n### B\n\nTwo.\n\n## C\n";
        assert_eq!(
            outline(HEADINGS, source)?,
            "heading A 0..25\n  paragraph paragraph 6..11\n  heading B 12..25\n    paragraph paragraph 19..24\nheading C 25..30\n"
        );
        Ok(())
    }

    #[test]
    fn a_skipped_level_still_nests() -> Result<(), Box<dyn Error>> {
        let query = r#"
((atx_heading (atx_h1_marker) heading_content: (inline) @label) @node (#set! level "1"))
((atx_heading (atx_h2_marker) heading_content: (inline) @label) @node (#set! level "2"))
((atx_heading (atx_h3_marker) heading_content: (inline) @label) @node (#set! level "3"))
"#;
        assert_eq!(
            outline(query, "# A\n### B\n## C\n")?,
            "atx_heading A 0..15\n  atx_heading B 4..10\n  atx_heading C 10..15\n"
        );
        Ok(())
    }

    #[test]
    fn joins_label_captures_and_collapses_whitespace() -> Result<(), Box<dyn Error>> {
        let query = r#"((setext_heading heading_content: (paragraph (inline) @label)) @node (#set! kind "heading"))"#;
        assert_eq!(
            outline(query, "Setext\n  title\n===\n")?,
            "heading Setext title 0..19\n"
        );
        let query = r#"((fenced_code_block (fenced_code_block_delimiter) @label (info_string) @label) @node)"#;
        assert_eq!(
            outline(query, "```sh\nls\n```\n")?,
            "fenced_code_block ``` sh 0..13\n"
        );
        Ok(())
    }

    #[test]
    fn label_without_text_is_the_kind() -> Result<(), Box<dyn Error>> {
        assert_eq!(outline(HEADINGS, "Text.\n")?, "paragraph paragraph 0..6\n");
        Ok(())
    }

    const DOC_COMMENTS: &str = "((line_comment)* @annotation . (function_item) @node)";

    #[test]
    fn annotations_widen_the_range() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            rust_outline(DOC_COMMENTS, "/// Runs.\nfn run() {}\n")?,
            "function_item function_item 0..21\n"
        );
        Ok(())
    }

    #[test]
    fn match_without_annotations_keeps_the_node_range() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            rust_outline(DOC_COMMENTS, "fn a() {}\n\nfn run() {}\n")?,
            "function_item function_item 0..9\nfunction_item function_item 11..22\n"
        );
        Ok(())
    }

    #[test]
    fn half_typed_function_is_a_syntax_error_on_its_line() -> Result<(), Box<dyn Error>> {
        let error = scan_error_position("fn run() {}\nfn helper(\n")?;
        assert_eq!(error.map(|(line, _)| line), Some(2));
        Ok(())
    }

    #[test]
    fn syntax_error_on_the_first_line() -> Result<(), Box<dyn Error>> {
        assert_eq!(scan_error_position("fn run() {} )\n")?, Some((1, 13)));
        Ok(())
    }

    #[test]
    fn syntax_error_column_counts_characters() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            scan_error_position("const S: &str = \"äöü\"; )\n")?,
            Some((1, 24))
        );
        Ok(())
    }

    #[test]
    fn missing_token_is_a_syntax_error() -> Result<(), Box<dyn Error>> {
        assert_eq!(
            scan_error_position("fn f() { let x = 1 }\n")?,
            Some((1, 19))
        );
        Ok(())
    }

    #[test]
    fn file_without_errors_has_no_syntax_error() -> Result<(), Box<dyn Error>> {
        assert_eq!(scan_error_position("fn run() {}\n")?, None);
        Ok(())
    }

    #[test]
    fn rejects_an_invalid_level() {
        for value in ["two", "0", "-1", ""] {
            let query = format!(r#"((paragraph) @node (#set! level "{value}"))"#);
            assert!(
                matches!(
                    markdown(&query),
                    Err(PluginError::InvalidLevel { pattern: 0, .. })
                ),
                "{value:?}"
            );
        }
    }

    #[test]
    fn rejects_an_empty_kind() {
        for query in [
            r#"((paragraph) @node (#set! kind))"#,
            r#"((paragraph) @node (#set! kind ""))"#,
        ] {
            assert!(
                matches!(markdown(query), Err(PluginError::EmptyKind { pattern: 0 })),
                "{query}"
            );
        }
    }

    #[test]
    fn rejects_a_query_without_node_capture() {
        assert!(matches!(
            markdown("(paragraph) @text"),
            Err(PluginError::MissingNodeCapture)
        ));
    }
}
