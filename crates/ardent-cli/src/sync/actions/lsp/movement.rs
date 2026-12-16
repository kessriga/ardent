//! Only the host translates byte ranges, owns document versions and talks to the server.
use super::super::{
    Project, Selection,
    move_worker::Review,
    workspace::{self, SourceReplacement, WorkspaceScope, WorkspaceSnapshot},
};
use super::{
    Documents, Inputs, Query as SessionQuery, Server, check_capabilities, error,
    ranges::ReplyRanges, replies::TextEdit,
};
use ardent_core::{
    outline::{self, Node},
    structure,
};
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
mod parameters;
use ardent_rust_move::{Candidates, Site};
use parameters::Parameters;
mod repairs;

pub(in crate::sync::actions) struct Semantic {
    pub(in crate::sync::actions) command: LanguageCommand,
    identifier: Span,
    pub(in crate::sync::actions) inherent: bool,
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

fn key(site: &Span) -> (&str, u32, u32) {
    (&site.file, site.start, site.end)
}

fn same(a: &Span, b: &Span) -> bool {
    key(a) == key(b)
}

fn semantic_digest(facts: &[Fact], worker: Option<String>) -> io::Result<String> {
    let mut answers = facts
        .iter()
        .map(|fact| {
            let mut locations: Vec<_> = fact.locations.iter().map(key).collect();
            locations.sort_unstable();
            (
                fact.question.kind as u8,
                key(&fact.question.site),
                locations,
            )
        })
        .collect::<Vec<_>>();
    answers.sort_unstable();
    Ok(structure::content_hash(&serde_json::to_vec(&(
        answers, worker,
    ))?))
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
        let parent = outline::parent_path(&node.path)?;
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
            inherent: command.move_engine.is_some()
                && owner.type_tag == format!("{}.inherent-impl", plugin.namespace),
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
            selected: span(&outline::source_file(&node.path), node.range.clone()),
            destination: span(&outline::source_file(&parent.path), parent.range.clone()),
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
        let mut allowed = self.check_destinations(&files, requests)?;
        if self.inherent && allowed.contains(&true) {
            let revision = Inputs::new(&self.server.root, &self.server.input_files)?
                .revision(snapshot.files(), active)?;
            self.with_documents(&revision, active, |docs, active| {
                let valid = requests
                    .iter()
                    .zip(&allowed)
                    .filter_map(|(r, ok)| ok.then_some(r));
                let candidates = self.candidates(docs, snapshot, valid, active)?;
                for (entry, dest) in allowed
                    .iter_mut()
                    .filter(|ok| **ok)
                    .zip(candidates.destinations)
                {
                    *entry = dest.is_some();
                }
                Ok(())
            })?;
        }
        Ok(allowed)
    }

    fn candidates<'a>(
        &self,
        docs: &mut Documents,
        snapshot: &WorkspaceSnapshot,
        requests: impl Iterator<Item = &'a Request>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Candidates> {
        let sites = requests
            .map(|r| Site {
                file: r.destination.file.clone(),
                start: r.insertion,
                end: r.insertion.saturating_add(1),
            })
            .collect();
        docs.worker
            .candidates(snapshot, &self.identifier, sites, active)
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
        self.with_documents(&revision, active, |docs, active| {
            let parameters = if self.inherent {
                let proof = self.candidates(docs, snapshot, std::iter::once(&movement), active)?;
                Parameters::checked(&self.plugin, snapshot, &movement, proof)?
            } else {
                Parameters::default()
            };
            let facts = self.collect_facts(docs, snapshot, queries, active)?;
            let plan = self
                .plugin
                .move_repairs(&files, &movement, &facts)
                .map_err(io::Error::other)?;
            imports::check_syntax(&plan, self.command.import_keyword.as_deref())?;
            let map = repairs::apply(
                &files,
                &movement,
                &facts,
                (plan, parameters),
                &mut scope,
                select,
                active,
            )?;
            let projected = repairs::project(snapshot, &scope, &node.path, active)?;
            let worker = self
                .command
                .move_engine
                .map(|engine| {
                    docs.worker.verify(
                        engine,
                        Review {
                            before: snapshot,
                            after: &projected,
                            identifier: &self.identifier,
                            destination_owner: map.parameters.owner.as_ref(),
                            visibility: &map.visibility,
                            removed_imports: &map.removed_imports,
                        },
                        |site| map.translate(site),
                        active,
                    )
                })
                .transpose()?;
            self.verify_projected(docs, &projected, &map, &facts, active)?;
            scope.semantic_digest = Some(semantic_digest(&facts, worker)?);
            Ok(scope)
        })
    }

    fn with_documents<T>(
        &self,
        revision: &super::Revision,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents, &dyn Fn() -> bool) -> io::Result<T>,
    ) -> io::Result<T> {
        self.server.connected_at(
            SessionQuery::Verify,
            Some(revision),
            active,
            |docs, active| {
                check_capabilities(&self.command.prototype, &docs.session.capabilities)?;
                let result = call(docs, active);
                let closed = docs.close_other_documents("", active);
                let answer = result?;
                closed?;
                Ok(answer)
            },
        )
    }

    fn collect_facts(
        &self,
        docs: &mut Documents,
        snapshot: &WorkspaceSnapshot,
        queries: Vec<Query>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<Fact>> {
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
        Ok(facts)
    }

    fn verify_projected(
        &self,
        docs: &mut Documents,
        projected: &WorkspaceSnapshot,
        map: &repairs::Translation,
        facts: &[Fact],
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.overlay(docs, projected, active)?;
        for (site, owner) in &map.imports {
            let query = Query {
                kind: QueryKind::Definition,
                site: site.clone(),
            };
            let actual = self.ask(docs, projected, &query, active)?;
            imports::verify_target(owner, &actual)?;
        }
        let removed: BTreeSet<_> = map.removed_imports.iter().map(key).collect();
        for fact in facts {
            let question = Query {
                kind: fact.question.kind,
                site: map.translate(&fact.question.site)?,
            };
            let actual = self.ask(docs, projected, &question, active)?;
            let expected = fact
                .locations
                .iter()
                .filter(|loc| !removed.contains(&key(loc)))
                .map(|loc| {
                    workspace::check_active(active)?;
                    map.translate(map.parameters.definition(&fact.question.site, loc))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let actual: BTreeSet<_> = actual.iter().map(key).collect();
            if actual.len() != expected.len() || actual != expected.iter().map(key).collect() {
                return Err(error(format!(
                    "Move changes a binding at {} byte {}",
                    fact.question.site.file, fact.question.site.start
                )));
            }
        }
        Ok(())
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
        let (method, references) = match question.kind {
            QueryKind::Declaration
                if super::advertised(&docs.session.capabilities["declarationProvider"]) =>
            {
                ("textDocument/declaration", false)
            }
            QueryKind::Definition | QueryKind::Declaration => ("textDocument/definition", false),
            QueryKind::References | QueryKind::DependencyReferences => {
                params["context"] = json!({"includeDeclaration":true});
                ("textDocument/references", true)
            }
        };
        let reply = docs.session.request(method, params, active)?;
        let ranges = ReplyRanges::new(&self.server.root, docs.session.encoding)?;
        let locations = reply
            .as_array()
            .map_or_else(|| std::slice::from_ref(&reply), Vec::as_slice);
        if locations.is_empty() || locations.len() > 16384 || !references && locations.len() != 1 {
            return Err(error(format!(
                "Missing or ambiguous binding in {} at byte {}",
                site.file, site.start
            )));
        }
        let edits = locations.iter().map(|location| {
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
            Ok(TextEdit {
                uri,
                range,
                new_text: "",
            })
        });
        let mut seen = BTreeSet::new();
        let mut result = Vec::with_capacity(locations.len());
        for checked in ranges.resolve(edits, |file| snapshot.source(file), active)? {
            if checked.range.is_empty() {
                return Err(error("Empty semantic location"));
            }
            if !seen.insert((checked.file.clone(), checked.range.start, checked.range.end)) {
                return Err(error("Duplicate semantic location in Move response"));
            }
            result.push(span(&checked.file, checked.range));
        }
        if references && !result.iter().any(|l| same(l, site)) {
            return Err(error("Reference set omits the selected declaration"));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_binds_semantic_answers_independently_of_reply_order() -> io::Result<()> {
        let mut facts = [Fact {
            question: Query {
                kind: QueryKind::References,
                site: span("lib.rs", 3..8),
            },
            locations: vec![span("lib.rs", 3..8), span("caller.rs", 1..6)],
        }];
        let digest = semantic_digest(&facts, None)?;
        facts[0].locations.reverse();
        assert_eq!(digest, semantic_digest(&facts, None)?);
        assert_ne!(digest, semantic_digest(&facts, Some("worker".into()))?);
        facts[0].locations.push(span("caller.rs", 12..17));
        assert_ne!(digest, semantic_digest(&facts, None)?);
        facts[0].locations.pop();
        facts[0].locations[0] = span("caller.rs", 20..25);
        assert_ne!(digest, semantic_digest(&facts, None)?);
        Ok(())
    }
}
