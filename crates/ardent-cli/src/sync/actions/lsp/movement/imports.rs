use super::{Fact, QueryKind, Selection, Span, error, io, range, same, span};
use ardent_core::outline;
use ardent_format::semantic_move::Repair;
use std::ops::Range;

pub(super) struct Import {
    pub site: Span,
    pub owner: Span,
    pub length: usize,
    pub name: Range<usize>,
}

fn import_name(text: &str) -> io::Result<Range<usize>> {
    let invalid = || error("Expected one dependency import");
    let line = text.strip_suffix('\n').ok_or_else(invalid)?;
    let directive = line.strip_suffix(';').unwrap_or(line);
    let (keyword, target) = directive.split_once(' ').ok_or_else(invalid)?;
    let target = target.strip_suffix(" as _").unwrap_or(target);
    if !matches!(keyword, "use" | "import")
        || !target
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '#' | ':' | '.'))
    {
        return Err(invalid());
    }
    let name = target
        .rsplit([':', '.'])
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(invalid)?;
    let end = keyword.len() + 1 + target.len();
    Ok(end - name.len()..end)
}

impl Import {
    pub(super) fn check(
        change: &Repair,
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
        let name = import_name(&change.text)?;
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
    fn only_a_single_import_target_can_be_queried() -> io::Result<()> {
        let text = "use crate::engine::Draw as _;\n";
        assert_eq!(&text[import_name(text)?], "Draw");
        for bad in [
            "use a::Draw as Other;\n",
            "use a::Draw; use b::Extra;\n",
            "mod Extra;\n",
        ] {
            assert!(import_name(bad).is_err());
        }
        Ok(())
    }
}
