//! Only uses inside the moved function can change enclosing declarations.
use super::{
    FormatPlugin, Request, SourceReplacement, Span, WorkspaceSnapshot, error, io, range, repairs,
    same,
};
use ardent_format::move_parameters::{Extent, Parameter, Substitution};
use ardent_rust_move::{Candidates, Site};
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Parameters {
    pub owner: Option<Span>,
    pub edits: Vec<SourceReplacement>,
    uses: BTreeMap<(u32, u32), Binding>,
}

struct Binding {
    from: Span,
    to: Span,
    length: usize,
}

fn location(s: &Site) -> Span {
    Span {
        file: s.file.clone(),
        start: s.start,
        end: s.end,
    }
}
fn extent(s: &Site) -> Extent {
    Extent {
        start: s.start,
        end: s.end,
    }
}

impl Parameters {
    pub fn checked(
        plugin: &FormatPlugin,
        snapshot: &WorkspaceSnapshot,
        request: &Request,
        mut candidates: Candidates,
    ) -> io::Result<Self> {
        let target = candidates
            .destinations
            .pop()
            .flatten()
            .ok_or_else(|| error("Incompatible inherent implementation"))?;
        let source = candidates.source;
        let mut result = Self {
            owner: Some(location(&target.self_type)),
            ..Self::default()
        };
        if !repairs::contains(&request.destination, &location(&target.self_type))
            || source.parameters.len() != target.parameters.len()
        {
            return Err(error("Invalid enclosing Rust implementation"));
        }
        let original = snapshot.source(&request.selected.file)?;
        let destination = snapshot.source(&request.destination.file)?;
        let mut pairs = Vec::new();
        let mut expected = BTreeMap::new();
        for usage in source.self_uses {
            result.uses.insert(
                (usage.start, usage.end),
                Binding {
                    from: location(&source.self_type),
                    to: location(&target.self_type),
                    length: range(&location(&usage)).len(),
                },
            );
        }
        for (old, new) in source.parameters.iter().zip(&target.parameters) {
            let from = location(&old.declaration);
            let to = location(&new.declaration);
            if from.file != request.selected.file
                || !repairs::contains(&request.destination, &to)
                || original.get(range(&from)) != Some(old.name.as_bytes())
                || destination.get(range(&to)) != Some(new.name.as_bytes())
            {
                return Err(error("Invalid Rust parameter declaration"));
            }
            if old.name != new.name && !old.uses.is_empty() {
                pairs.push(Parameter {
                    original: extent(&old.declaration),
                    destination: extent(&new.declaration),
                });
            }
            for usage in &old.uses {
                let key = (usage.start, usage.end);
                if !repairs::contains(&request.selected, &location(usage))
                    || result
                        .uses
                        .insert(
                            key,
                            Binding {
                                from: from.clone(),
                                to: to.clone(),
                                length: new.name.len(),
                            },
                        )
                        .is_some()
                {
                    return Err(error("Invalid Rust parameter use"));
                }
                if old.name != new.name {
                    let bytes = range(&location(usage));
                    if original.get(bytes.clone()) != Some(old.name.as_bytes()) {
                        return Err(error("Invalid Rust parameter spelling"));
                    }
                    expected.insert(key, (from.start, from.end, to.start, to.end));
                    result.edits.push(SourceReplacement {
                        file: usage.file.clone(),
                        range: bytes,
                        old: old.name.clone(),
                        new: new.name.clone(),
                    });
                }
            }
        }
        if !pairs.is_empty() {
            let selected = Extent {
                start: request.selected.start,
                end: request.selected.end,
            };
            let resolved = expected
                .keys()
                .map(|&(start, end)| Extent { start, end })
                .collect::<Vec<_>>();
            let proposed = plugin
                .move_parameters(&original, selected, &pairs, &resolved)
                .map_err(io::Error::other)?;
            verify(expected, proposed)?;
        }
        Ok(result)
    }

    pub fn definition<'a>(&'a self, usage: &Span, original: &'a Span) -> &'a Span {
        if let Some(Binding { from, to, .. }) = self.uses.get(&(usage.start, usage.end))
            && same(from, original)
        {
            return to;
        }
        original
    }

    pub fn length(&self, site: &Span) -> usize {
        self.uses
            .get(&(site.start, site.end))
            .map_or_else(|| range(site).len(), |binding| binding.length)
    }
}

type Declarations = (u32, u32, u32, u32);
fn verify(
    mut expected: BTreeMap<(u32, u32), Declarations>,
    proposed: Vec<Substitution>,
) -> io::Result<()> {
    for change in proposed {
        let Parameter {
            original,
            destination,
        } = change.binding;
        if expected.remove(&(change.usage.start, change.usage.end))
            != Some((
                original.start,
                original.end,
                destination.start,
                destination.end,
            ))
        {
            return Err(error("Unverified enclosing parameter substitution"));
        }
    }
    if !expected.is_empty() {
        return Err(error("Missing enclosing parameter substitution"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_exact_verified_uses_can_change() {
        let expected = || BTreeMap::from([((15, 16), (5, 6, 40, 44))]);
        let proposal = |start, end| Substitution {
            usage: Extent { start, end },
            binding: Parameter {
                original: Extent { start: 5, end: 6 },
                destination: Extent { start: 40, end: 44 },
            },
        };
        assert!(verify(expected(), vec![proposal(15, 16)]).is_ok());
        assert!(verify(expected(), vec![]).is_err());
        assert!(verify(expected(), vec![proposal(15, 16), proposal(15, 16)]).is_err());
        assert!(verify(expected(), vec![proposal(15, 17)]).is_err());
        let mut forged = proposal(15, 16);
        forged.binding.destination.start = 41;
        assert!(verify(expected(), vec![forged]).is_err());
    }
}
