use super::{
    Destination, Document, Documents, Fact, Parameters, QueryKind, Request, Semantic, Site,
    SourceReplacement, Span, WorkspaceScope, WorkspaceSnapshot, error,
    imports::{self, Import},
    parameters::location,
    range, repairs, semantic_digest, workspace,
};
use crate::sync::actions::{Selection, move_worker, relocation::Relocation};
use ardent_core::{
    outline::{self, Node, Outline},
    structure,
    tags::ActionVerb,
};
use ardent_format::related_moves::{
    CallerRequest, Extent, Kind, Pair, QueryGroup, Repair, RepairRequest,
};
use ardent_rust_move::{
    Caller, CallerAction, Candidates, Conflict, Implementation, TraitEvidence, TraitMove,
};
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    io,
};

fn caller_request(caller: &Caller) -> io::Result<CallerRequest> {
    let change = match caller.action {
        CallerAction::Qualifier => Kind::Qualifier,
        CallerAction::AddImport | CallerAction::ReplaceImport(_) => Kind::CallerImport,
        CallerAction::RemoveImport(_) => Kind::RemoveImport,
    };
    let evidence = caller.original_import().unwrap_or(&caller.usage);
    if caller.original_import().is_some()
        && !repairs::contains(&location(&caller.site), &location(evidence))
    {
        return Err(error("Invalid Rust import evidence"));
    }
    Ok(CallerRequest {
        usage: extent(evidence),
        target: caller.path.clone(),
        change,
    })
}

fn check_import(keyword: Option<&str>, directive: &str, path: &str) -> io::Result<()> {
    if keyword != Some("use") || directive != format!("use {path} as _;\n") {
        return Err(error("Rust Move requires a verified trait import"));
    }
    Ok(())
}

fn check_definitions<'a>(
    expected: impl Iterator<Item = &'a Site>,
    proposed: impl Iterator<Item = &'a Span>,
) -> io::Result<()> {
    let mut missing = expected.collect::<BTreeSet<_>>();
    for item in proposed {
        let Some(id) = missing
            .iter()
            .copied()
            .find(|id| repairs::contains(item, &location(id)))
        else {
            return Err(error("Unexpected or duplicate Rust definition"));
        };
        missing.remove(id);
    }
    if !missing.is_empty() {
        return Err(error("Missing Rust definition"));
    }
    Ok(())
}

pub(super) fn destination(r: &Request) -> Site {
    Site {
        file: r.destination.file.clone(),
        start: r.insertion,
        end: r.insertion.saturating_add(1),
    }
}

fn extent(site: &Site) -> Extent {
    Extent {
        start: site.start,
        end: site.end,
    }
}

fn block(outline: &Outline, imp: &Implementation) -> io::Result<usize> {
    let namespace = outline
        .format_namespace()
        .ok_or_else(|| error("Missing file namespace"))?;
    outline
        .nodes
        .iter()
        .position(|n| {
            n.type_tag.strip_prefix(namespace) == Some(".trait-impl")
                && n.range.contains(&(imp.block.start as usize))
        })
        .ok_or_else(|| {
            error(format!(
                "Cannot find trait implementation in {}",
                imp.block.file
            ))
        })
}

pub(super) struct TraitReview<'a> {
    pub node: &'a Node,
    pub relocation: &'a Relocation,
    pub snapshot: &'a WorkspaceSnapshot,
    pub files: &'a [Document],
    pub active: &'a dyn Fn() -> bool,
}

pub(super) struct TraitBatch<'a> {
    review: TraitReview<'a>,
    before: TraitEvidence,
    facts: Vec<Fact>,
    outlines: BTreeMap<String, Outline>,
    selections: BTreeMap<String, Selection>,
}

pub(super) struct TraitTransfers {
    scope: WorkspaceScope,
    movements: Vec<(Request, Parameters)>,
    identifiers: Vec<Span>,
}

impl<'a> TraitBatch<'a> {
    pub(super) fn new(review: TraitReview<'a>, before: TraitEvidence) -> Self {
        Self {
            review,
            before,
            facts: Vec::new(),
            outlines: BTreeMap::new(),
            selections: BTreeMap::new(),
        }
    }
}

struct Definition<'a> {
    from: &'a Implementation,
    id: &'a Site,
    to: &'a Implementation,
}

impl TraitReview<'_> {
    fn default_path(
        &self,
        imp: &Implementation,
        outlines: &mut BTreeMap<String, Outline>,
    ) -> io::Result<String> {
        let file = imp.block.file.as_str();
        let outline = match outlines.entry(file.to_owned()) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(
                self.relocation
                    .destination(self.snapshot, file, self.active)?
                    .outline,
            ),
        };
        Ok(outline.nodes[block(outline, imp)?].path.clone())
    }

    fn transfer_definitions(
        &self,
        semantic: &Semantic,
        files: (&str, &str),
        selections: &mut BTreeMap<String, Selection>,
        definitions: &[Definition<'_>],
        scope: &mut WorkspaceScope,
    ) -> io::Result<Vec<(Request, Parameters)>> {
        for file in [files.0, files.1] {
            if let Entry::Vacant(slot) = selections.entry(file.to_owned()) {
                slot.insert(
                    self.relocation
                        .destination(self.snapshot, file, self.active)?,
                );
            }
        }
        let source = &selections[files.0];
        let dest = &selections[files.1];
        let pairs = definitions
            .iter()
            .map(|d| Pair {
                name: extent(d.id),
                block: extent(&d.to.block),
            })
            .collect::<Vec<_>>();
        let proposals = semantic
            .plugin
            .related_moves(&source.bytes, &dest.bytes, &pairs)
            .map_err(io::Error::other)?
            .filter(|items| items.len() == definitions.len())
            .ok_or_else(|| error("Unverified related trait move"))?;
        let mut movements = Vec::with_capacity(definitions.len());
        for (Definition { from, id, to }, proposed) in definitions.iter().zip(proposals) {
            workspace::check_active(self.active)?;
            let index = block(&dest.outline, to)?;
            let parent = &dest.outline.nodes[index];
            let origin = &source.outline.nodes[block(&source.outline, from)?].path;
            let node = semantic.authorize_definition(source, origin, id, proposed.item)?;
            let related = self.relocation.transfer(&source.bytes, node, dest, index)?;
            let request = Semantic::request(node, &related);
            if proposed.insertion != request.insertion {
                return Err(error("Unexpected implementation destination"));
            }
            let params = Parameters::checked(
                &semantic.plugin,
                self.snapshot,
                &request,
                Candidates {
                    source: from.owner.clone(),
                    destinations: vec![Some(to.owner.clone())],
                },
            )?;
            scope
                .transfer
                .related
                .push((node.path.clone(), parent.path.clone()));
            scope
                .notes
                .push(format!("Move definition: {} → {}", node.path, parent.path));
            scope.replacements.extend(related.scope(node).replacements);
            movements.push((request, params));
        }
        Ok(movements)
    }

    fn add_dependency_repairs(
        &self,
        semantic: &Semantic,
        requests: &[RepairRequest],
        approved: &mut repairs::Approved,
        scope: &mut WorkspaceScope,
    ) -> io::Result<()> {
        workspace::check_active(self.active)?;
        let plans = semantic
            .plugin
            .related_repairs(self.files, requests)
            .map_err(io::Error::other)?;
        for (request, plan) in requests.iter().zip(plans) {
            imports::check_syntax(&plan, semantic.command.import_keyword.as_deref())?;
            if plan
                .changes
                .iter()
                .any(|change| !repairs::contains(&request.movement.selected, &change.evidence))
            {
                return Err(error("Trait repair lacks evidence in its moving subtree"));
            }
            approved.add_plan(
                &request.movement,
                &repairs::Evidence::new(&request.answers, self.files),
                plan,
                scope,
                |file| {
                    self.relocation
                        .destination(self.snapshot, file, self.active)
                },
                self.active,
            )?;
        }
        Ok(())
    }

    fn edits(
        &self,
        semantic: &Semantic,
        plan: &TraitMove,
        verified: &BTreeSet<Site>,
    ) -> io::Result<(Vec<SourceReplacement>, Vec<Import>)> {
        let mut edits = Vec::new();
        let mut bindings = Vec::new();
        let owner = location(&plan.target.self_type);
        let mut files = BTreeMap::new();
        for caller in &plan.callers {
            workspace::check_active(self.active)?;
            if caller.site.file != caller.usage.file || !verified.contains(&caller.usage) {
                return Err(error("Missing resolved Rust trait caller"));
            }
            files
                .entry(&caller.site.file)
                .or_insert_with(Vec::new)
                .push(caller);
        }
        for (file, callers) in files {
            workspace::check_active(self.active)?;
            let source = self.snapshot.source(file)?;
            let requests = callers
                .iter()
                .copied()
                .map(caller_request)
                .collect::<io::Result<Vec<_>>>()?;
            let repairs = semantic
                .plugin
                .related_callers(&source, &requests)
                .map_err(io::Error::other)?
                .filter(|repairs| repairs.len() == callers.len())
                .ok_or_else(|| error("Unverified Rust trait callers"))?;
            for (caller, repair) in callers.into_iter().zip(repairs) {
                workspace::check_active(self.active)?;
                let (edit, binding) = semantic.caller_edit(&source, caller, &owner, repair)?;
                edits.push(edit);
                bindings.extend(binding);
            }
        }
        Ok((edits, bindings))
    }
}

impl Semantic {
    fn authorize_definition<'a>(
        &self,
        source: &'a Selection,
        origin: &str,
        id: &Site,
        item: Extent,
    ) -> io::Result<&'a Node> {
        let i = source
            .outline
            .nodes
            .iter()
            .position(|n| {
                outline::parent_path(&n.path) == Some(origin)
                    && n.range.contains(&(id.start as usize))
                    && n.range.start <= item.start as usize
                    && n.range.end == item.end as usize
                    && item.start <= id.start
                    && item.end >= id.end
            })
            .ok_or_else(|| error(format!("Missing definition in {origin}")))?;
        let node = &source.outline.nodes[i];
        let action = &self.command.id;
        let granted = source
            .tags
            .lookup(&source.file, source.tag_outline())
            .action_declarations(node, &source.bytes, &source.definitions)?
            .iter()
            .any(|g| {
                g.verb == ActionVerb::Workspace
                    && g.target == *action
                    && source.definitions.action_call(g.verb, &g.target).is_some()
            });
        if !granted
            || !source.movable_at(i)?
            || source
                .disabled_actions
                .get(&node.path)
                .is_some_and(|s| s.contains(action))
        {
            return Err(error(format!("Move denied on {}", node.path)));
        }
        Ok(node)
    }

    fn caller_edit(
        &self,
        source: &[u8],
        caller: &Caller,
        owner: &Span,
        proposal: Repair,
    ) -> io::Result<(SourceReplacement, Option<Import>)> {
        let site = &caller.site;
        let path = &caller.path;
        if proposal.site.start != site.start
            || proposal.site.end != site.end
            || path.contains([';', '\n', '\r'])
        {
            return Err(error("Invalid Rust trait repair range"));
        }
        let end = match caller.action {
            CallerAction::AddImport | CallerAction::ReplaceImport(_) => {
                check_import(self.command.import_keyword.as_deref(), &proposal.text, path)?;
                Some("use ".len() + path.len())
            }
            CallerAction::RemoveImport(_)
                if self.command.import_keyword.as_deref() == Some("use")
                    && proposal.text.is_empty()
                    && site.start < site.end =>
            {
                None
            }
            CallerAction::Qualifier if proposal.text == *path => Some(path.len()),
            _ => return Err(error("Invalid Rust trait caller repair")),
        };
        let name = path
            .rsplit("::")
            .next()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| error("Missing trait name"))?;
        let range = range(&location(site));
        let old = std::str::from_utf8(
            source
                .get(range.clone())
                .ok_or_else(|| error("Invalid trait repair range"))?,
        )
        .map_err(io::Error::other)?
        .to_owned();
        let binding = end.map(|end| Import {
            site: super::span(&site.file, range.end..range.end),
            owner: owner.clone(),
            length: proposal.text.len(),
            name: end - name.len()..end,
        });
        let edit = SourceReplacement {
            file: site.file.clone(),
            range,
            old,
            new: proposal.text,
        };
        Ok((edit, binding))
    }

    pub(super) fn trait_movements(
        &self,
        batch: &mut TraitBatch<'_>,
        movement: Request,
        plan: &TraitMove,
        mut scope: WorkspaceScope,
    ) -> io::Result<TraitTransfers> {
        if !repairs::contains(&movement.destination, &location(&plan.target.self_type)) {
            return Err(error("Invalid trait destination"));
        }
        let TraitBatch {
            review,
            before,
            outlines,
            selections,
            ..
        } = batch;
        let parameters = Parameters::checked(
            &self.plugin,
            review.snapshot,
            &movement,
            Candidates {
                source: before.declaration.clone(),
                destinations: vec![Some(plan.target.clone())],
            },
        )?;
        let mut movements = vec![(movement, parameters)];
        let mut identifiers = vec![self.identifier.clone()];
        if plan.public {
            scope.notes.push(
                "Public trait changes can break callers and implementations outside the project."
                    .into(),
            )
        }
        let mut groups = BTreeMap::new();
        for (source, to) in &plan.pairs {
            workspace::check_active(review.active)?;
            if let Some(from) = source
                && let Some(id) = &from.member
            {
                groups
                    .entry((from.block.file.as_str(), to.block.file.as_str()))
                    .or_insert_with(Vec::new)
                    .push(Definition { from, id, to });
                continue;
            }
            let parent = review.default_path(to, outlines)?;
            if let Some(from) = source {
                let path = review.default_path(from, outlines)?;
                scope
                    .notes
                    .push(format!("Inherit default: {path} → {parent}"));
            } else {
                scope.notes.push(format!("Gain default: {parent}"));
            }
        }
        for (files, definitions) in groups {
            identifiers.extend(definitions.iter().map(|d| location(d.id)));
            movements.extend(review.transfer_definitions(
                self,
                files,
                selections,
                &definitions,
                &mut scope,
            )?);
        }
        check_definitions(
            before
                .implementations
                .iter()
                .filter_map(|i| i.member.as_ref()),
            movements
                .iter()
                .skip(1)
                .map(|(request, _)| &request.selected),
        )?;
        Ok(TraitTransfers {
            scope,
            movements,
            identifiers,
        })
    }

    fn offer_queries(
        &self,
        files: &[Document],
        ready: &[(usize, TraitMove, TraitTransfers)],
    ) -> io::Result<Option<std::vec::IntoIter<QueryGroup>>> {
        if ready.len() < 2 {
            return Ok(None);
        }
        let requests = ready
            .iter()
            .flat_map(|(_, _, t)| t.movements.iter().map(|(r, _)| r.clone()))
            .collect::<Vec<_>>();
        let Ok(groups) = self.plugin.related_queries(files, &requests) else {
            // Isolate a rejected request by retrying each destination independently.
            return Ok(None);
        };
        if groups.len() != requests.len() {
            return Err(error("Missing or unexpected trait Move query group"));
        }
        Ok(Some(groups.into_iter()))
    }

    pub(super) fn trait_offers(
        &self,
        docs: &mut Documents,
        review: TraitReview<'_>,
        parents: &[Destination<'_>],
        requests: Vec<Request>,
        allowed: Vec<bool>,
    ) -> io::Result<Vec<Option<Vec<String>>>> {
        let active = review.active;
        let node = review.node;
        let snapshot = review.snapshot;
        let relocation = review.relocation;
        let destinations = requests
            .iter()
            .zip(&allowed)
            .filter(|(_, ok)| **ok)
            .map(|(request, _)| destination(request))
            .collect();
        let mut before = docs.worker.trait_moves(
            snapshot,
            &self.identifier,
            destinations,
            &[],
            BTreeSet::new(),
            active,
        )?;
        let plans = std::mem::take(&mut before.candidates);
        let mut batch = TraitBatch::new(review, before);
        let mut results = vec![None; parents.len()];
        let mut candidates = requests
            .into_iter()
            .enumerate()
            .filter(|(index, _)| allowed[*index])
            .zip(plans)
            .filter_map(|((i, request), plan)| Some((i, request, plan.ok()?)))
            .peekable();
        // Bound the number of unverified edits kept while the guest parses the snapshot once.
        while candidates.peek().is_some() {
            let mut ready = Vec::new();
            for (index, movement, plan) in candidates.by_ref().take(16) {
                workspace::check_active(active)?;
                let scope = parents[index].scope(node);
                if let Ok(transfers) = self.trait_movements(&mut batch, movement, &plan, scope) {
                    ready.push((index, plan, transfers));
                }
            }
            let mut groups = self.offer_queries(batch.review.files, &ready)?;
            for (index, plan, transfers) in ready {
                workspace::check_active(active)?;
                let dest = &parents[index];
                let answers = groups
                    .as_mut()
                    .map(|g| g.take(transfers.movements.len()).collect());
                let checked = (|| -> io::Result<_> {
                    let scope = self.resolve_trait(docs, &mut batch, transfers, &plan, answers)?;
                    relocation.projected(
                        snapshot,
                        node,
                        &dest.path,
                        &scope,
                        &mut batch.outlines,
                        active,
                    )?;
                    Ok(scope.notes)
                })();
                // The next projection may touch a different set of files.
                docs.close_other_documents("", active)?;
                results[index] = checked.ok();
            }
        }
        Ok(results)
    }

    pub(super) fn resolve_trait(
        &self,
        docs: &mut Documents,
        batch: &mut TraitBatch<'_>,
        transfers: TraitTransfers,
        plan: &TraitMove,
        groups: Option<Vec<QueryGroup>>,
    ) -> io::Result<WorkspaceScope> {
        let TraitBatch {
            review,
            before,
            facts,
            ..
        } = batch;
        let TraitTransfers {
            mut scope,
            mut movements,
            identifiers,
        } = transfers;
        let active = review.active;
        let groups = match groups {
            Some(groups) => groups,
            None => {
                let requests = movements.iter().map(|(r, _)| r.clone()).collect::<Vec<_>>();
                self.plugin
                    .related_queries(review.files, &requests)
                    .map_err(io::Error::other)?
            }
        };
        if groups.len() != movements.len() {
            return Err(error("Missing or unexpected trait Move query group"));
        }
        let mut queries = Vec::new();
        let mut repairs_needed = Vec::new();
        for (((request, params), id), group) in movements.iter().zip(&identifiers).zip(groups) {
            workspace::check_active(active)?;
            Self::validate_queries(&request.selected, id, &group.questions)?;
            let start = queries.len();
            queries.extend(
                group
                    .questions
                    .into_iter()
                    .filter(|q| !params.repeated_bound(&q.site)),
            );
            if group.needs_repairs {
                repairs_needed.push((request.clone(), start..queries.len()));
            }
            if queries.len() > 4096 {
                return Err(error("Too many trait Move queries"));
            }
        }
        if facts.len() != queries.len()
            || facts
                .iter()
                .zip(&queries)
                .any(|(f, q)| f.question.kind != q.kind || !super::same(&f.question.site, &q.site))
        {
            *facts = self.collect_facts(docs, review.snapshot, queries, active)?;
        }
        check_references(facts, &before.uses)?;
        let (mut edits, bindings) = review.edits(self, plan, &before.uses)?;
        for (_, params) in &mut movements {
            edits.append(&mut params.edits);
        }
        let mut approved = repairs::Approved::related(edits, bindings);
        if !repairs_needed.is_empty() {
            let requests = repairs_needed
                .into_iter()
                .map(|(movement, range)| RepairRequest {
                    movement,
                    answers: facts[range].to_vec(),
                })
                .collect::<Vec<_>>();
            review.add_dependency_repairs(self, &requests, &mut approved, &mut scope)?;
        }
        let map = approved.relocate(movements, &mut scope)?;
        let projected = repairs::project(review.snapshot, &scope, &review.node.path, active)?;
        let expanded;
        let before = if map.visibility.is_empty() && plan.related_uses.is_empty() {
            &*before
        } else {
            expanded = docs.worker.trait_moves(
                review.snapshot,
                &self.identifier,
                vec![],
                &map.visibility,
                plan.related_uses.clone(),
                active,
            )?;
            &expanded
        };
        let visibility = map
            .visibility
            .iter()
            .map(|name| map.translate(name))
            .collect::<io::Result<Vec<_>>>()?;
        let translate = |s: &Site| map.translate(&location(s)).map(|r| move_worker::site(&r));
        let after = docs.worker.trait_moves(
            &projected,
            &map.translate(&self.identifier)?,
            vec![],
            &visibility,
            plan.related_uses
                .iter()
                .map(translate)
                .collect::<io::Result<_>>()?,
            active,
        )?;
        let digest = structure::content_hash(&serde_json::to_vec(&(before, plan, &after))?);
        before
            .verify(
                after,
                plan,
                map.removed_imports.iter().map(move_worker::site),
                |s| translate(&s).map_err(|e| Conflict::Resolution(e.to_string())),
            )
            .map_err(io::Error::other)?;
        self.verify_projected(docs, &projected, &map, facts, active)?;
        scope.notes.push(
            "Move does not compile the project. Run the build and tests after applying it.".into(),
        );
        scope.semantic_digest = Some(semantic_digest(facts, Some(digest))?);
        Ok(scope)
    }
}

fn check_references(facts: &[Fact], uses: &BTreeSet<Site>) -> io::Result<()> {
    let references = facts
        .iter()
        .filter(|f| f.question.kind == QueryKind::References)
        .flat_map(|f| f.locations.iter().map(move_worker::site))
        .collect::<BTreeSet<_>>();
    if let Some(usage) = uses.difference(&references).next() {
        return Err(error(format!(
            "Language server missed Rust use in {} at byte {}",
            usage.file, usage.start
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::span;
    use super::*;

    #[test]
    fn caller_imports_require_the_installed_command_and_the_paired_trait() {
        let directive = "use crate::Control as _;\n";
        assert!(check_import(Some("use"), directive, "crate::Control").is_ok());
        assert!(check_import(None, directive, "crate::Control").is_err());
        assert!(check_import(Some("use"), directive, "crate::Other").is_err());
    }

    #[test]
    fn require_exactly_one_move_per_written_definition() {
        let first = span("a.rs", 10..50);
        let second = span("b.rs", 10..50);
        let other = span("c.rs", 10..50);
        let ids = [
            move_worker::site(&span("a.rs", 13..18)),
            move_worker::site(&span("b.rs", 13..18)),
        ];
        let check = |items: &[&Span]| check_definitions(ids.iter(), items.iter().copied());
        assert!(check(&[&second, &first]).is_ok());
        assert!(check(&[&first]).is_err());
        assert!(check(&[&first, &first]).is_err());
        assert!(check(&[&first, &other]).is_err());
    }
}
