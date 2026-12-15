use super::{
    Fact, Request, Selection, SourceReplacement, Span, WorkspaceScope, WorkspaceSnapshot, error,
    io, range, same, span,
};
use crate::sync::actions::workspace::ProviderEdit;
use ardent_format::semantic_move::{Plan, QueryKind, Repair, RepairKind};

fn contains(outer: &Span, inner: &Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

fn verify_visibility(selected: &mut Selection, repair: &Repair, facts: &[Fact]) -> io::Result<()> {
    let site = range(&repair.site);
    let mut matched = false;
    for index in 0..selected.outline.nodes.len() {
        let node = &selected.outline.nodes[index];
        if node.range.start > site.start || node.range.end < site.end {
            continue;
        }
        let edits = selected
            .plugin
            .property_edits(&selected.bytes, index)
            .map_err(io::Error::other)?;
        if !edits
            .iter()
            .any(|e| e.local_name() == "visibility" && e.range == site)
        {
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
            .prepare_property(&path, "visibility", repair.text.trim(), None)
            .map_err(|e| error(format!("{} — {e}", repair.reason)))?;
        let mut expected = selected.bytes.clone();
        expected.splice(site.clone(), repair.text.bytes());
        if matched || expected != change.bytes {
            return Err(error(
                "Visibility edit differs from the authorized property change",
            ));
        }
        matched = true;
    }
    if !matched {
        return Err(error(format!("No visibility grant for {}", repair.reason)));
    }
    Ok(())
}

pub(super) fn apply(
    snapshot: &WorkspaceSnapshot,
    request: &Request,
    facts: &[Fact],
    plan: Plan,
    scope: &mut WorkspaceScope,
    select: impl Fn(&str) -> io::Result<Selection>,
) -> io::Result<Translation> {
    let mut edits = Vec::new();
    let mut imports = String::new();
    let (removal, insertion) = scope.replacements.split_at_mut(1);
    let old = &removal[0].old;
    let insertion = &mut insertion[0];
    let prefix = insertion
        .new
        .find(old)
        .ok_or_else(|| error("Missing relocation payload"))?;
    scope.notes = plan.warnings;
    for change in plan.changes {
        if !facts.iter().any(|f| {
            same(&f.question.site, &change.evidence)
                || f.locations.iter().any(|s| same(s, &change.evidence))
        }) {
            return Err(error("Unverified move repair"));
        }
        let site = &change.site;
        let bytes = snapshot.source(&site.file)?;
        let original = std::str::from_utf8(&bytes)
            .map_err(io::Error::other)?
            .get(range(site))
            .ok_or_else(|| error("Invalid move repair range"))?;
        match change.kind {
            RepairKind::Path => {
                if !contains(site, &change.evidence)
                    || site.end != change.evidence.end
                    || !facts.iter().any(|f| match f.question.kind {
                        QueryKind::Definition | QueryKind::Declaration => {
                            same(&f.question.site, &change.evidence)
                        }
                        QueryKind::References => {
                            !same(&f.question.site, &change.evidence)
                                && f.locations.iter().any(|loc| same(loc, &change.evidence))
                        }
                    })
                    || !change.text.ends_with(
                        original
                            .get((change.evidence.start - site.start) as usize..)
                            .ok_or_else(|| error("Invalid path binding"))?,
                    )
                    || !change
                        .text
                        .chars()
                        .chain(original.chars())
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '#' | ':' | '.'))
                {
                    return Err(error("Move repair exceeds the resolved path"));
                }
            }
            RepairKind::Visibility => {
                verify_visibility(&mut select(&site.file)?, &change, facts)?;
                scope.notes.push(change.reason.clone());
            }
            RepairKind::DependencyImport => {
                let directive = change
                    .text
                    .strip_suffix('\n')
                    .ok_or_else(|| error("Expected one dependency import"))?;
                let body = directive.strip_suffix(';').unwrap_or(directive);
                if !facts.iter().any(|f| {
                    f.question.kind != QueryKind::References
                        && same(&f.question.site, &change.evidence)
                        && f.locations.len() == 1
                        && !contains(&request.selected, &f.locations[0])
                }) || site.start != request.selected.start
                    || site.file != request.selected.file
                    || site.end != site.start
                    || body.split_whitespace().count() < 2
                    || !body
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '#' | ':' | '.' | ' '))
                {
                    return Err(error("Invalid dependency import"));
                }
                imports.push_str(&change.text);
                continue;
            }
        }
        edits.push(SourceReplacement {
            file: site.file.clone(),
            range: range(site),
            old: original.to_owned(),
            new: change.text,
        });
    }
    edits.sort_by_key(|e| (e.file.clone(), e.range.start, e.range.end));
    let mut payload = old.clone();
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
    insertion
        .new
        .replace_range(prefix..prefix + old.len(), &format!("{imports}{payload}"));
    let selected = request.selected.clone();
    let at = request.insertion as usize;
    let mut result = at + prefix + imports.len();
    let mut outside = vec![removal[0].clone(), insertion.clone()];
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
    scope.replacements = outside.clone();
    Ok(Translation {
        selected,
        destination: request.destination.file.clone(),
        result,
        edits,
        outside,
    })
}

pub(super) fn project(
    snapshot: &WorkspaceSnapshot,
    scope: &WorkspaceScope,
) -> io::Result<WorkspaceSnapshot> {
    let mut projected = snapshot.clone();
    let checked = snapshot.validate(
        ProviderEdit {
            result_path: scope.replacements[0]
                .file
                .replace('\\', "\\\\")
                .replace('#', "\\#"),
            replacements: scope.replacements.clone(),
            moves: vec![],
        },
        scope,
        &|| true,
    )?;
    for (path, file) in checked.files {
        projected.project(&path, file.after)?
    }
    Ok(projected)
}

pub(super) struct Translation {
    selected: Span,
    destination: String,
    result: usize,
    edits: Vec<SourceReplacement>,
    outside: Vec<SourceReplacement>,
}

impl Translation {
    pub(super) fn translate(&self, site: &Span) -> io::Result<Span> {
        let moved = contains(&self.selected, site);
        let edits = if moved { &self.edits } else { &self.outside };
        let mut end = site.end as usize;
        for edit in edits {
            if edit.file != site.file
                || edit.range.end > site.end as usize
                || (moved && edit.range.start < self.selected.start as usize)
            {
                continue;
            }
            end = end
                .checked_add(edit.new.len())
                .and_then(|n| n.checked_sub(edit.range.len()))
                .ok_or_else(|| error("Invalid projected use"))?;
        }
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
            .checked_sub(range(site).len())
            .ok_or_else(|| error("Invalid projected location"))?;
        Ok(span(file, start..end))
    }
}
