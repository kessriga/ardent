use super::{Fact, PathSyntax, QueryKind, Selection, Span, error, io, range, same, span};
use ardent_core::outline;
use ardent_format::semantic_move::{ImportTarget, Plan, Repair, RepairKind};
use std::ops::Range;

pub(super) struct Import {
    pub site: Span,
    pub owner: Span,
    pub length: usize,
    pub name: Range<usize>,
}

pub(super) fn check_syntax(plan: &Plan, keyword: Option<&str>) -> io::Result<()> {
    if plan.changes.iter().any(|change| {
        matches!(
            change.kind,
            RepairKind::DependencyImport(_) | RepairKind::RemoveImport(_)
        )
    }) && keyword != Some(plan.syntax.import_keyword.as_str())
    {
        return Err(error(
            "Move import keyword differs from the installed command",
        ));
    }
    Ok(())
}

fn import_name(text: &str, target: &ImportTarget, syntax: &PathSyntax) -> io::Result<Range<usize>> {
    let invalid = || error("Expected one dependency import");
    let line = text.strip_suffix('\n').ok_or_else(invalid)?;
    let directive = line.strip_suffix(';').unwrap_or(line);
    let name = target.start as usize..target.end as usize;
    let token = directive
        .get(name.clone())
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let (keyword, rest) = directive.split_once(' ').ok_or_else(invalid)?;
    let (path, alias) = rest
        .split_once(' ')
        .map_or((rest, None), |(path, alias)| (path, Some(alias)));
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || c == '_');
    if keyword != syntax.import_keyword
        || !word(keyword)
        || super::path_name(syntax, path) != Some(token)
        || alias.is_some_and(|tail| tail != syntax.anonymous_alias || !tail.split(' ').all(word))
        || name.end != keyword.len() + 1 + path.len()
    {
        return Err(invalid());
    }
    Ok(name)
}

pub(super) fn check_removal(
    source: &str,
    change: &Repair,
    target: &ImportTarget,
    syntax: &PathSyntax,
    selected: &Span,
    facts: &[Fact],
) -> io::Result<Span> {
    let invalid = || error("Cannot verify removal of a dependency import");
    let site = &change.site;
    let extent = range(site);
    let text = source.get(extent.clone()).ok_or_else(invalid)?;
    let prefix = source[..extent.start].trim_end();
    if site.file != selected.file
        || !change.text.is_empty()
        || !super::repairs::contains(selected, &change.evidence)
        || !(site.end <= selected.start || site.start >= selected.end)
        || !(prefix.is_empty() || prefix.ends_with([';', '{', '}']))
        || !text.ends_with(';')
    {
        return Err(invalid());
    }
    let name = import_name(&format!("{text}\n"), target, syntax)?;
    if name.end + 1 != text.len() {
        return Err(invalid());
    }
    let imported = span(
        &site.file,
        extent.start + name.start..extent.start + name.end,
    );
    let answer = |kind| {
        facts
            .iter()
            .find(|f| f.question.kind == kind && same(&f.question.site, &change.evidence))
            .ok_or_else(invalid)
    };
    let [owner] = answer(QueryKind::Definition)?.locations.as_slice() else {
        return Err(invalid());
    };
    let references = &answer(QueryKind::DependencyReferences)?.locations;
    if super::repairs::contains(selected, owner)
        || !references.iter().any(|loc| same(loc, &imported))
        || !references.iter().any(|loc| same(loc, owner))
        || references.iter().any(|loc| {
            !same(loc, owner) && !same(loc, &imported) && !super::repairs::contains(selected, loc)
        })
    {
        return Err(invalid());
    }
    Ok(imported)
}

impl Import {
    pub(super) fn check(
        change: &Repair,
        target: &ImportTarget,
        syntax: &PathSyntax,
        selected: &Span,
        facts: &[Fact],
        select: &impl Fn(&str) -> io::Result<Selection>,
    ) -> io::Result<Self> {
        let invalid = || error("Dependency import does not match the resolved member");
        let site = &change.site;
        if site.file != selected.file
            || site.start != site.end
            || site.start <= selected.start
            || site.start >= change.evidence.start
            || change.evidence.end > selected.end
        {
            return Err(invalid());
        }
        let binding = facts
            .iter()
            .find(|f| {
                f.question.kind == QueryKind::Declaration
                    && same(&f.question.site, &change.evidence)
            })
            .ok_or_else(invalid)?;
        let [member] = binding.locations.as_slice() else {
            return Err(invalid());
        };
        if super::repairs::contains(selected, member) {
            return Err(invalid());
        }
        let mut source = select(&member.file)?;
        let nodes = &source.outline.nodes;
        let declaration = nodes
            .iter()
            .rev()
            .find(|node| {
                node.range.start <= member.start as usize && member.end as usize <= node.range.end
            })
            .ok_or_else(invalid)?;
        let parent = outline::parent_path(&declaration.path).ok_or_else(invalid)?;
        let index = nodes
            .iter()
            .position(|node| node.path == parent)
            .ok_or_else(invalid)?;
        let owner = source
            .plugin
            .property_edits(&source.bytes, index)
            .map_err(io::Error::other)?
            .into_iter()
            .find(|e| e.key() == "system.root.name")
            .ok_or_else(invalid)?;
        let owner = span(&member.file, owner.range);
        let name = import_name(&change.text, target, syntax)?;
        if source.bytes.get(range(&owner)) != change.text.as_bytes().get(name.clone()) {
            return Err(invalid());
        }
        Ok(Self {
            site: site.clone(),
            owner,
            length: change.text.len(),
            name,
        })
    }
}

pub(super) fn verify_target(owner: &Span, locations: &[Span]) -> io::Result<()> {
    if !matches!(locations, [location] if same(location, owner)) {
        return Err(error("Dependency import resolves to another declaration"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_a_different_owner_even_at_the_same_offset() -> io::Result<()> {
        let owner = span("engine.rs", 10..14);
        verify_target(&owner, std::slice::from_ref(&owner))?;
        assert!(verify_target(&owner, &[span("other.rs", 10..14)]).is_err());
        assert!(verify_target(&owner, &[span("engine.rs", 40..44)]).is_err());
        Ok(())
    }

    #[test]
    fn a_repair_cannot_reclassify_an_unrelated_return_as_an_import() {
        let plan = Plan {
            syntax: PathSyntax {
                separator: "::".into(),
                escape: "r#".into(),
                import_keyword: "return".into(),
                anonymous_alias: "as _".into(),
            },
            changes: vec![Repair {
                kind: RepairKind::RemoveImport(ImportTarget { start: 7, end: 11 }),
                site: span("a.rs", 0..12),
                text: String::new(),
                reason: "unused".into(),
                evidence: span("a.rs", 20..24),
            }],
            warnings: vec![],
        };
        assert!(check_syntax(&plan, Some("use")).is_err());
        assert!(check_syntax(&plan, None).is_err());
    }

    #[test]
    fn only_a_single_import_target_can_be_queried() -> io::Result<()> {
        let rust = PathSyntax {
            separator: "::".into(),
            escape: "r#".into(),
            import_keyword: "use".into(),
            anonymous_alias: "as _".into(),
        };
        let other = PathSyntax {
            separator: ".".into(),
            escape: String::new(),
            import_keyword: "using".into(),
            anonymous_alias: String::new(),
        };
        let target = ImportTarget { start: 19, end: 23 };
        let text = "use crate::engine::Draw as _;\n";
        assert_eq!(&text[import_name(text, &target, &rust)?], "Draw");
        let using = "using engine.Draw;\n";
        let site = ImportTarget { start: 13, end: 17 };
        assert_eq!(&using[import_name(using, &site, &other)?], "Draw");
        assert!(import_name(using, &site, &rust).is_err());
        assert!(import_name("using engine.Draw as _;\n", &site, &other).is_err());
        assert!(import_name(using, &ImportTarget { start: 14, end: 17 }, &other).is_err());
        for bad in [
            "use crate::engine::Draw as Other;\n",
            "use crate::engine::Draw; use b::Extra;\n",
            "mod crate::engine::Draw;\n",
        ] {
            assert!(import_name(bad, &target, &rust).is_err());
        }
        Ok(())
    }
}
