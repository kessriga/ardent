//! Only the host translates byte ranges, owns document versions and talks to the server.
use super::super::{
    Project, Selection, source_file,
    workspace::{self, SourceReplacement, WorkspaceScope, WorkspaceSnapshot},
};
use super::{
    Documents, Inputs, Query as SessionQuery, Server, check_capabilities, error,
    ranges::ReplyRanges, replies::TextEdit,
};
use ardent_core::outline::Node;
use ardent_format::{
    FormatPlugin, LanguageCommand, MAX_SOURCE_BYTES, patterns,
    semantic_move::{Document, Fact, PathSyntax, Query, QueryKind, Request, Span},
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    ops::Range,
};
mod imports;
mod repairs;

pub(in crate::sync::actions) struct Semantic {
    pub(in crate::sync::actions) command: LanguageCommand,
    identifier: Span,
    plugin: FormatPlugin,
    server: Server,
}

fn span(file: &str, range: Range<usize>) -> Span {
    Span {
        file: file.into(),
        start: range.start as u32,
        end: range.end as u32,
    }
}
fn range(site: &Span) -> Range<usize> {
    site.start as usize..site.end as usize
}
// Enforce a single qualified name, including for the provider's proposed spelling.
fn path_name<'a>(syntax: &PathSyntax, path: &'a str) -> Option<&'a str> {
    let separator = syntax.separator.as_str();
    if separator.is_empty()
        || !separator.chars().all(|c| matches!(c, ':' | '.' | '\\'))
        || !syntax
            .escape
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '#' | '$' | '@'))
    {
        return None;
    }
    let mut last = None;
    for segment in path
        .strip_prefix(separator)
        .unwrap_or(path)
        .split(separator)
    {
        let name = segment.strip_prefix(&syntax.escape).unwrap_or(segment);
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '$'))
        {
            return None;
        }
        last = Some(segment);
    }
    last
}

fn same(a: &Span, b: &Span) -> bool {
    a.file == b.file && a.start == b.start && a.end == b.end
}

impl Semantic {
    pub(in crate::sync::actions) fn for_selection(
        project: &Project,
        selection: &Selection,
        local: &str,
    ) -> Option<Self> {
        let plugin = &selection.plugin;
        let command =
            plugin.language_server.as_ref()?.commands.iter().find(|c| {
                c.prototype == "lsp.move" && c.id == format!("{}.{local}", plugin.name)
            })?;
        let node = selection.outline.nodes.get(selection.index?)?;
        let parent = ardent_core::outline::parent_path(&node.path)?;
        let owner = selection.outline.nodes.iter().find(|n| n.path == parent)?;
        let assigned = selection
            .tags
            .lookup(&selection.file, selection.tag_outline())
            .assigned(owner, &selection.bytes, &selection.definitions)
            .ok()?;
        if !command.parent_types.is_empty()
            && !command.parent_types.iter().any(|t| {
                selection
                    .definitions
                    .matches_tag(&owner.type_tag, &assigned, t)
            })
        {
            return None;
        }
        let name = plugin
            .clone()
            .property_edits(&selection.bytes, selection.index?)
            .ok()?
            .into_iter()
            .find(|edit| edit.key() == "system.root.name")?;
        Some(Self {
            identifier: span(&selection.file, name.range),
            command: command.clone(),
            plugin: plugin.clone(),
            server: Server::configured(project, plugin).ok()?,
        })
    }
    pub(in crate::sync::actions) fn supports(&self, active: &dyn Fn() -> bool) -> bool {
        self.server
            .capability(&self.command.prototype, active)
            .is_ok()
    }
    pub(in crate::sync::actions) fn revision(
        &self,
        files: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        Ok(format!(
            "{}:{}",
            self.server.input_revision(files, active)?,
            self.server.package_revision
        ))
    }

    fn documents(
        &self,
        snapshot: &WorkspaceSnapshot,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<Document>> {
        let patterns = patterns::compile(&self.server.root, &self.server.input_files)
            .map_err(io::Error::other)?;
        let mut size = 0usize;
        let mut files = Vec::new();
        for file in snapshot
            .files()
            .keys()
            .filter(|f| patterns.matched(f, false).is_ignore())
        {
            workspace::check_active(active)?;
            let bytes = snapshot.source(file)?;
            size = size.saturating_add(bytes.len());
            if size > MAX_SOURCE_BYTES {
                return Err(error("Move exceeds the format component input limit"));
            }
            files.push(Document {
                file: file.clone(),
                text: String::from_utf8(bytes.into_owned()).map_err(io::Error::other)?,
            });
        }
        Ok(files)
    }

    pub(in crate::sync::actions) fn request(
        node: &Node,
        parent: &Node,
        scope: &WorkspaceScope,
    ) -> io::Result<Request> {
        let [_, insertion] = scope.replacements.as_slice() else {
            return Err(error("Expected one removal and one insertion"));
        };
        Ok(Request {
            selected: span(&source_file(&node.path), node.range.clone()),
            destination: span(&source_file(&parent.path), parent.range.clone()),
            insertion: insertion.range.start as u32,
        })
    }

    fn questions(&self, files: &[Document], movement: &Request) -> io::Result<Vec<Query>> {
        let queries = self
            .plugin
            .move_queries(files, movement)
            .map_err(io::Error::other)?;
        if queries.is_empty()
            || queries.len() > 4096
            || !queries
                .iter()
                .any(|q| q.kind == QueryKind::References && same(&q.site, &self.identifier))
        {
            return Err(error(
                "Move needs a bounded query set including references to the selected declaration",
            ));
        }
        for query in &queries {
            let site = &query.site;
            if site.file != movement.selected.file
                || site.start < movement.selected.start
                || site.end > movement.selected.end
                || site.start >= site.end
            {
                return Err(error("Move query outside the selected subtree"));
            }
        }
        Ok(queries)
    }

    pub(in crate::sync::actions) fn eligible(
        &self,
        snapshot: &WorkspaceSnapshot,
        requests: &[Request],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<bool>> {
        let files = self.documents(snapshot, active)?;
        self.check_destinations(&files, requests)
    }

    fn check_destinations(
        &self,
        files: &[Document],
        requests: &[Request],
    ) -> io::Result<Vec<bool>> {
        let allowed = self
            .plugin
            .move_destinations(files, requests)
            .map_err(io::Error::other)?;
        if allowed.len() != requests.len() {
            return Err(error(
                "Move provider returned the wrong number of destinations",
            ));
        }
        Ok(allowed)
    }

    pub(in crate::sync::actions) fn resolve(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        parent: &Node,
        mut scope: WorkspaceScope,
        active: &dyn Fn() -> bool,
        select: impl Fn(&str) -> io::Result<Selection>,
    ) -> io::Result<WorkspaceScope> {
        let files = self.documents(snapshot, active)?;
        let movement = Self::request(node, parent, &scope)?;
        let queries = self.questions(&files, &movement)?;
        if self.check_destinations(&files, std::slice::from_ref(&movement))? != [true] {
            return Err(error("Move provider marked this destination ineligible"));
        }
        let revision = Inputs::new(&self.server.root, &self.server.input_files)?
            .revision(snapshot.files(), active)?;
        self.server
            .connected_at(SessionQuery::Verify, Some(&revision), active, |docs| {
                check_capabilities(&self.command.prototype, &docs.session.capabilities)?;
                let result = (|| {
                    self.overlay(docs, snapshot, active)?;
                    let mut facts = Vec::new();
                    let mut remaining = 16384usize;
                    for question in queries {
                        let locations = self.ask(docs, snapshot, &question, active)?;
                        remaining = remaining
                            .checked_sub(locations.len())
                            .ok_or_else(|| error("Too many Move locations"))?;
                        facts.push(Fact {
                            question,
                            locations,
                        });
                    }
                    let plan = self
                        .plugin
                        .move_repairs(&files, &movement, &facts)
                        .map_err(io::Error::other)?;
                    imports::check_syntax(&plan, self.command.import_keyword.as_deref())?;
                    let map =
                        repairs::apply(snapshot, &movement, &facts, plan, &mut scope, select)?;
                    let projected = repairs::project(snapshot, &scope, &node.path)?;
                    self.overlay(docs, &projected, active)?;
                    for (site, owner) in &map.imports {
                        let query = Query {
                            kind: QueryKind::Definition,
                            site: site.clone(),
                        };
                        let actual = self.ask(docs, &projected, &query, active)?;
                        imports::verify_target(owner, &actual)?;
                    }
                    for fact in &facts {
                        let question = Query {
                            kind: fact.question.kind,
                            site: map.translate(&fact.question.site)?,
                        };
                        let actual = self.ask(docs, &projected, &question, active)?;
                        let expected = fact
                            .locations
                            .iter()
                            .filter(|loc| {
                                !map.removed_imports.iter().any(|removed| same(removed, loc))
                            })
                            .map(|loc| map.translate(loc))
                            .collect::<io::Result<Vec<_>>>()?;
                        if actual.len() != expected.len()
                            || !expected
                                .iter()
                                .all(|target| actual.iter().any(|location| same(target, location)))
                        {
                            return Err(error(format!(
                                "Move changes a binding at {} byte {}",
                                fact.question.site.file, fact.question.site.start
                            )));
                        }
                    }
                    Ok(scope)
                })();
                let closed = docs.close_other_documents("", active);
                let resolved = result?;
                closed?;
                Ok(resolved)
            })
    }

    fn overlay(
        &self,
        docs: &mut Documents,
        snapshot: &WorkspaceSnapshot,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        for (file, bytes) in snapshot.overlays() {
            let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
            docs.sync_overlay(&self.server.uri(file)?, &self.server.language, text, active)?;
        }
        Ok(())
    }

    fn ask(
        &self,
        docs: &mut Documents,
        snapshot: &WorkspaceSnapshot,
        question: &Query,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<Span>> {
        workspace::check_active(active)?;
        let site = &question.site;
        let bytes = snapshot.source(&site.file)?;
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        if text.get(range(site)).is_none() {
            return Err(error("Invalid semantic query range"));
        }
        let uri = self.server.uri(&site.file)?;
        docs.sync_overlay(&uri, &self.server.language, text, active)?;
        let pos = docs.session.encoding.position(text, site.start as usize)?;
        let mut params = json!({"textDocument":{"uri":uri},"position":pos});
        let method = match question.kind {
            QueryKind::Declaration
                if super::advertised(&docs.session.capabilities["declarationProvider"]) =>
            {
                "textDocument/declaration"
            }
            QueryKind::Definition | QueryKind::Declaration => "textDocument/definition",
            QueryKind::References | QueryKind::DependencyReferences => {
                params["context"] = json!({"includeDeclaration":true});
                "textDocument/references"
            }
        };
        let reply = docs.session.request(method, params, active)?;
        let ranges = ReplyRanges::new(&self.server.root, docs.session.encoding)?;
        let locations = reply
            .as_array()
            .map_or_else(|| std::slice::from_ref(&reply), Vec::as_slice);
        if locations.is_empty()
            || locations.len() > 16384
            || !matches!(
                question.kind,
                QueryKind::References | QueryKind::DependencyReferences
            ) && locations.len() != 1
        {
            return Err(error(format!(
                "Missing or ambiguous binding in {} at byte {}",
                site.file, site.start
            )));
        }
        let mut seen = BTreeSet::new();
        let mut result = Vec::new();
        for location in locations {
            let uri = location
                .get("targetUri")
                .unwrap_or(&location["uri"])
                .as_str()
                .ok_or_else(|| {
                    error(format!(
                        "Unresolved binding in {} at byte {}",
                        site.file, site.start
                    ))
                })?;
            let range = location
                .get("targetSelectionRange")
                .unwrap_or(&location["range"]);
            let checked = ranges.one(
                snapshot,
                TextEdit {
                    uri,
                    range,
                    new_text: "",
                },
                active,
            )?;
            if checked.range.is_empty() {
                return Err(error("Empty semantic location"));
            }
            if !seen.insert((checked.file.clone(), checked.range.start, checked.range.end)) {
                return Err(error("Duplicate semantic location in Move response"));
            }
            result.push(span(&checked.file, checked.range));
        }
        if matches!(
            question.kind,
            QueryKind::References | QueryKind::DependencyReferences
        ) && !result.iter().any(|l| same(l, site))
        {
            return Err(error("Reference set omits the selected declaration"));
        }
        Ok(result)
    }
}
