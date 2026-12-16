use super::{
    Document, Fact, Request, Selection, SourceReplacement, Span, WorkspaceScope, WorkspaceSnapshot,
    error, io, key, range, same, span, workspace,
};
use super::{
    Parameters, PathSyntax,
    imports::{self, Import},
};
use crate::sync::actions::workspace::ProviderEdit;
use ardent_format::semantic_move::{Plan, QueryKind, Repair, RepairKind};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn contains(outer: &Span, inner: &Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

fn verify_visibility(
    selected: &mut Selection,
    repair: &Repair,
    property: &str,
    facts: &[Fact],
    active: &dyn Fn() -> bool,
) -> io::Result<Span> {
    let site = range(&repair.site);
    let mut matched = None;
    for index in 0..selected.outline.nodes.len() {
        workspace::check_active(active)?;
        let node = &selected.outline.nodes[index];
        if node.range.start > site.start || node.range.end < site.end {
            continue;
        }
        let edits = selected
            .plugin
            .property_edits(&selected.bytes, index)
            .map_err(io::Error::other)?;
        if !edits.iter().any(|e| e.key() == property && e.range == site) {
            continue;
        }
        let binding = edits
            .iter()
            .find(|edit| edit.key() == "system.root.name")
            .map(|edit| span(&selected.file, edit.range.clone()))
            .ok_or_else(|| error("Missing visibility owner"))?;
        if !facts.iter().any(|fact| match fact.question.kind {
            QueryKind::Definition | QueryKind::Declaration => {
                same(&fact.question.site, &repair.evidence)
                    && fact.locations.iter().any(|s| same(s, &binding))
            }
            QueryKind::DependencyReferences => false,
            QueryKind::References => {
                same(&fact.question.site, &binding)
                    && fact.locations.iter().any(|s| same(s, &repair.evidence))
            }
        }) {
            return Err(error("Visibility change is unrelated to the resolved use"));
        }
        selected.index = Some(index);
        let path = node.path.clone();
        let change = selected
            .edit_source()
            .prepare_property(&path, property, repair.text.trim(), None)
            .map_err(|e| error(format!("{} — {e}", repair.reason)))?;
        let mut expected = selected.bytes.clone();
        expected.splice(site.clone(), repair.text.bytes());
        if matched.is_some() || expected != change.bytes {
            return Err(error(
                "Visibility edit differs from the authorized property change",
            ));
        }
        matched = Some(binding);
    }
    matched.ok_or_else(|| error(format!("No visibility grant for {}", repair.reason)))
}

pub(super) fn apply(
    files: &[Document],
    request: &Request,
    facts: &[Fact],
    (plan, mut parameters): (Plan, Parameters),
    scope: &mut WorkspaceScope,
    select: impl Fn(&str) -> io::Result<Selection>,
    active: &dyn Fn() -> bool,
) -> io::Result<Translation> {
    let mut approved = Approved {
        edits: std::mem::take(&mut parameters.edits),
        ..Default::default()
    };
    let evidence = Evidence::new(facts, files);
    scope.notes = plan.warnings;
    for change in plan.changes {
        workspace::check_active(active)?;
        if let RepairKind::Visibility(_) = &change.kind {
            scope.notes.push(change.reason.clone());
        }
        approved.authorize(request, &evidence, &plan.syntax, change, &select, active)?;
    }
    workspace::check_active(active)?;
    approved.relocate(request, scope, parameters)
}

type Location<'a> = (&'a str, u32, u32);

struct Evidence<'a> {
    facts: &'a [Fact],
    sources: BTreeMap<&'a str, &'a str>,
    sites: BTreeSet<Location<'a>>,
    paths: BTreeSet<Location<'a>>,
}

impl<'a> Evidence<'a> {
    fn new(facts: &'a [Fact], files: &'a [Document]) -> Self {
        let sources = files
            .iter()
            .map(|d| (d.file.as_str(), d.text.as_str()))
            .collect();
        let mut sites = BTreeSet::new();
        let mut paths = BTreeSet::new();
        for fact in facts {
            let question = key(&fact.question.site);
            sites.insert(question);
            sites.extend(fact.locations.iter().map(key));
            match fact.question.kind {
                QueryKind::Definition | QueryKind::Declaration => {
                    paths.insert(question);
                }
                QueryKind::References => {
                    paths.extend(
                        fact.locations
                            .iter()
                            .map(key)
                            .filter(|site| *site != question),
                    );
                }
                QueryKind::DependencyReferences => {}
            }
        }
        Self {
            facts,
            sources,
            sites,
            paths,
        }
    }
}

#[derive(Default)]
struct Approved {
    edits: Vec<SourceReplacement>,
    visibility: Vec<Span>,
    imports: Vec<Import>,
    removed_imports: Vec<Span>,
}

impl Approved {
    fn authorize(
        &mut self,
        request: &Request,
        evidence: &Evidence<'_>,
        syntax: &PathSyntax,
        change: Repair,
        select: &impl Fn(&str) -> io::Result<Selection>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let facts = evidence.facts;
        if !evidence.sites.contains(&key(&change.evidence)) {
            return Err(error("Unverified move repair"));
        }
        let site = &change.site;
        let source = evidence
            .sources
            .get(site.file.as_str())
            .ok_or_else(|| error("Move repair outside reviewed documents"))?;
        let original = source
            .get(range(site))
            .ok_or_else(|| error("Invalid move repair range"))?;
        match &change.kind {
            RepairKind::Path => verify_path(syntax, &change, original, evidence)?,
            RepairKind::Visibility(property) => {
                let binding =
                    verify_visibility(&mut select(&site.file)?, &change, property, facts, active)?;
                self.visibility.push(binding);
            }
            RepairKind::RemoveImport(target) => {
                self.removed_imports.push(imports::check_removal(
                    source,
                    &change,
                    target,
                    syntax,
                    &request.selected,
                    facts,
                )?);
            }
            RepairKind::DependencyImport(target) => {
                self.imports.push(Import::check(
                    &change,
                    target,
                    syntax,
                    &request.selected,
                    facts,
                    select,
                )?);
            }
        }
        self.edits.push(SourceReplacement {
            file: site.file.clone(),
            range: range(site),
            old: original.to_owned(),
            new: change.text,
        });
        Ok(())
    }

    fn relocate(
        self,
        request: &Request,
        scope: &mut WorkspaceScope,
        parameters: Parameters,
    ) -> io::Result<Translation> {
        let Self {
            mut edits,
            visibility,
            imports,
            removed_imports,
        } = self;
        let [removal, insertion] = scope.replacements.as_mut_slice() else {
            return Err(error("Expected one removal and one insertion"));
        };
        let old = &removal.old;
        let prefix = insertion
            .new
            .find(old)
            .ok_or_else(|| error("Missing relocation payload"))?;
        edits.sort_by_key(|e| (e.file.clone(), e.range.start, e.range.end));
        let payload = repaired_payload(request, old, &edits)?;
        insertion
            .new
            .replace_range(prefix..prefix + old.len(), &payload);
        let selected = request.selected.clone();
        let at = request.insertion as usize;
        let mut result = at + prefix;
        let mut outside = vec![removal.clone(), insertion.clone()];
        for edit in &edits {
            if !contains(&selected, &span(&edit.file, edit.range.clone())) {
                outside.push(edit.clone())
            }
        }
        for edit in &outside {
            if edit.file == request.destination.file && edit.range.start < at {
                result = result
                    .checked_sub(edit.range.len())
                    .ok_or_else(|| error("Invalid projected insertion"))?
                    + edit.new.len();
            }
        }
        let inside = Offsets::new(edits.iter().filter(|edit| {
            edit.file == selected.file && edit.range.start >= selected.start as usize
        }))?;
        let external = Offsets::new(&outside)?;
        scope.replacements = outside;
        let mut map = Translation {
            parameters,
            selected,
            destination: request.destination.file.clone(),
            result,
            inside,
            outside: external,
            imports: Vec::new(),
            visibility,
            removed_imports,
        };
        map.record_imports(imports)?;
        Ok(map)
    }
}

fn verify_path(
    syntax: &PathSyntax,
    change: &Repair,
    original: &str,
    evidence: &Evidence<'_>,
) -> io::Result<()> {
    let site = &change.site;
    if !contains(site, &change.evidence)
        || site.end != change.evidence.end
        || !evidence.paths.contains(&key(&change.evidence))
        || super::path_name(syntax, original).is_none()
        || super::path_name(syntax, &change.text)
            != Some(
                original
                    .get((change.evidence.start - site.start) as usize..)
                    .ok_or_else(|| error("Invalid path binding"))?,
            )
    {
        return Err(error("Move repair exceeds the resolved path"));
    }

    Ok(())
}

fn repaired_payload(
    request: &Request,
    old: &str,
    edits: &[SourceReplacement],
) -> io::Result<String> {
    let mut payload = old.to_owned();
    let mut limit = request.selected.end as usize;
    for edit in edits.iter().rev() {
        if contains(&request.selected, &span(&edit.file, edit.range.clone())) {
            if edit.range.end > limit {
                return Err(error("Overlapping declaration repairs"));
            }
            let start = request.selected.start as usize;
            payload.replace_range(edit.range.start - start..edit.range.end - start, &edit.new);
            limit = edit.range.start;
        }
    }
    Ok(payload)
}

pub(super) fn project(
    snapshot: &WorkspaceSnapshot,
    scope: &WorkspaceScope,
    result_path: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<WorkspaceSnapshot> {
    workspace::check_active(active)?;
    let mut projected = snapshot.clone();
    let checked = snapshot.validate(
        ProviderEdit {
            result_path: result_path.into(),
            replacements: scope.replacements.clone(),
            moves: vec![],
        },
        scope,
        active,
    )?;
    for (path, file) in checked.files {
        workspace::check_active(active)?;
        projected.project(&path, file.after)?
    }
    Ok(projected)
}

/// Cumulative byte changes at each edit end, including equal-offset insertions.
struct Offsets(BTreeMap<String, BTreeMap<usize, isize>>);

impl Offsets {
    fn new<'a>(edits: impl IntoIterator<Item = &'a SourceReplacement>) -> io::Result<Self> {
        let mut files = BTreeMap::<String, BTreeMap<usize, isize>>::new();
        for edit in edits {
            let changes = files.entry(edit.file.clone()).or_default();
            let delta = changes.entry(edit.range.end).or_default();
            *delta = delta
                .checked_add(edit.new.len() as isize - edit.range.len() as isize)
                .ok_or_else(|| error("Invalid projected edit size"))?;
        }
        for changes in files.values_mut() {
            let mut total = 0isize;
            for delta in changes.values_mut() {
                total = total
                    .checked_add(*delta)
                    .ok_or_else(|| error("Invalid projected offset"))?;
                *delta = total;
            }
        }
        Ok(Self(files))
    }

    fn end(&self, site: &Span) -> io::Result<usize> {
        let end = site.end as usize;
        let delta = self
            .0
            .get(&site.file)
            .and_then(|changes| changes.range(..=end).next_back())
            .map_or(0, |(_, delta)| *delta);
        end.checked_add_signed(delta)
            .ok_or_else(|| error("Invalid projected use"))
    }
}

pub(super) struct Translation {
    pub parameters: Parameters,
    selected: Span,
    destination: String,
    result: usize,
    inside: Offsets,
    outside: Offsets,
    pub(super) imports: Vec<(Span, Span)>,
    pub(super) visibility: Vec<Span>,
    pub(super) removed_imports: Vec<Span>,
}

impl Translation {
    fn record_imports(&mut self, imports: Vec<Import>) -> io::Result<()> {
        // Equal-offset insertions retain provider order. Translation points just past all of them.
        let mut lengths = BTreeMap::new();
        for import in imports.into_iter().rev() {
            let end = self.translate(&import.site)?.end as usize;
            let length = lengths.entry(import.site.start).or_insert(0);
            *length += import.length;
            let start = end
                .checked_sub(*length)
                .ok_or_else(|| error("Invalid import offset"))?;
            let site = span(
                &self.destination,
                start + import.name.start..start + import.name.end,
            );
            self.imports.push((site, self.translate(&import.owner)?));
        }
        Ok(())
    }

    pub(super) fn translate(&self, site: &Span) -> io::Result<Span> {
        let moved = contains(&self.selected, site);
        let offsets = if moved { &self.inside } else { &self.outside };
        let mut end = offsets.end(site)?;
        let file = if moved {
            end = end
                .checked_sub(self.selected.start as usize)
                .ok_or_else(|| error("Lost declaration binding"))?
                + self.result;
            &self.destination
        } else {
            &site.file
        };
        let start = end
            .checked_sub(if moved {
                self.parameters.length(site)
            } else {
                range(site).len()
            })
            .ok_or_else(|| error("Invalid projected location"))?;
        Ok(span(file, start..end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_accumulate_only_completed_edits_in_the_same_file() -> io::Result<()> {
        let edit = |range, new: &str| SourceReplacement {
            file: "lib.rs".into(),
            range,
            old: String::new(),
            new: new.into(),
        };
        let changes = [
            edit(12..17, ""),
            edit(3..3, "aa"),
            edit(3..3, "b"),
            edit(7..9, "c"),
        ];
        let offsets = Offsets::new(&changes)?;
        for (end, expected) in [(2, 2), (3, 6), (8, 11), (9, 11), (17, 14), (30, 27)] {
            assert_eq!(offsets.end(&span("lib.rs", 0..end))?, expected);
            assert_eq!(offsets.end(&span("other.rs", 0..end))?, end);
        }
        Ok(())
    }

    #[test]
    fn swaps_parameter_names_on_original_ranges_only() -> io::Result<()> {
        let request = Request {
            selected: span("lib.rs", 10..19),
            destination: span("b.rs", 0..0),
            insertion: 0,
        };
        let edit = |range, old: &str, new: &str| SourceReplacement {
            file: "lib.rs".into(),
            range,
            old: old.into(),
            new: new.into(),
        };
        let mut edits = [edit(11..12, "T", "Item"), edit(14..18, "Item", "T")];
        assert_eq!(
            repaired_payload(&request, "(T, Item)", &edits)?,
            "(Item, T)"
        );
        edits[0].range.end = 15;
        assert!(repaired_payload(&request, "(T, Item)", &edits).is_err());
        Ok(())
    }

    #[test]
    fn cancelled_repairs_stop_before_validating_the_next_change() {
        let request = Request {
            selected: span("lib.rs", 0..5),
            destination: span("b.rs", 0..0),
            insertion: 0,
        };
        let plan = Plan {
            syntax: PathSyntax {
                separator: "::".into(),
                escape: String::new(),
                import_keyword: "use".into(),
                anonymous_alias: String::new(),
            },
            warnings: vec![],
            changes: vec![Repair {
                kind: RepairKind::Path,
                site: request.selected.clone(),
                text: "moved".into(),
                reason: String::new(),
                evidence: request.selected.clone(),
            }],
        };
        let result = apply(
            &[],
            &request,
            &[],
            (plan, Parameters::default()),
            &mut WorkspaceScope::default(),
            |_| Err(error("unexpected selection")),
            &|| false,
        );
        assert!(result.is_err_and(|e| e.kind() == io::ErrorKind::Interrupted));
    }
}
