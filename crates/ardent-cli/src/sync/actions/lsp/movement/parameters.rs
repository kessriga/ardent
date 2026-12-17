//! Only uses inside the moved function can change enclosing declarations.
use super::{
    FormatPlugin, Request, SourceReplacement, Span, WorkspaceSnapshot, error, io, range, repairs,
    same,
};
use ardent_format::move_parameters::{Extent, Parameter, Substitution};
use ardent_rust_move::{Candidates, Parameter as Declaration, Site};
use std::{
    collections::{BTreeMap, BTreeSet},
    str,
};

#[derive(Default)]
pub(super) struct Parameters {
    pub owner: Option<Span>,
    pub edits: Vec<SourceReplacement>,
    repeated_bounds: Vec<Site>,
    uses: BTreeMap<(u32, u32), Binding>,
}

#[derive(Clone)]
struct Binding {
    from: Span,
    to: Span,
    length: usize,
}

pub(super) fn location(s: &Site) -> Span {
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

fn requires_edit(old: &Declaration, new: &Declaration) -> bool {
    !old.uses.is_empty() && !old.matches_use(&new.name)
}

pub(super) fn filter_destinations(
    plugin: &FormatPlugin,
    allowed: &mut [bool],
    candidates: Candidates,
) -> io::Result<()> {
    let supports = plugin
        .supports_move_parameters()
        .map_err(io::Error::other)?;
    let source = &candidates.source.parameters;
    for (entry, dest) in allowed
        .iter_mut()
        .filter(|ok| **ok)
        .zip(candidates.destinations)
    {
        *entry = dest.is_some_and(|target| {
            source.len() == target.parameters.len()
                && (supports
                    || !source
                        .iter()
                        .zip(&target.parameters)
                        .any(|(old, new)| requires_edit(old, new)))
        });
    }
    Ok(())
}

struct Documents<'a> {
    request: &'a Request,
    original: &'a [u8],
    destination: &'a [u8],
}

impl Documents<'_> {
    fn binding(&self, old: &Declaration, new: &Declaration) -> io::Result<Binding> {
        let from = location(&old.declaration);
        let to = location(&new.declaration);
        if from.file != self.request.selected.file
            || !repairs::contains(&self.request.destination, &to)
            || self.original.get(range(&from)) != Some(old.name.as_bytes())
            || self.destination.get(range(&to)) != Some(new.name.as_bytes())
        {
            return Err(error("Invalid Rust parameter declaration"));
        }
        Ok(Binding {
            from,
            to,
            length: new.name.len(),
        })
    }

    fn verify_proposal(
        &self,
        plugin: &FormatPlugin,
        expected: BTreeMap<Extent, Parameter>,
    ) -> io::Result<()> {
        if expected.is_empty() {
            return Ok(());
        }
        let selected = Extent {
            start: self.request.selected.start,
            end: self.request.selected.end,
        };
        let pairs = expected
            .values()
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        let resolved = expected.keys().copied().collect::<Vec<_>>();
        let proposed = plugin
            .move_parameters(self.original, selected, &pairs, &resolved)
            .map_err(io::Error::other)?;
        verify(expected, proposed)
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
            .ok_or_else(|| error("Incompatible Rust declaration"))?;
        let source = candidates.source;
        let owner = location(&target.self_type);
        if !repairs::contains(&request.destination, &owner)
            || source.parameters.len() != target.parameters.len()
        {
            return Err(error("Invalid enclosing Rust declaration"));
        }
        let documents = Documents {
            request,
            original: &snapshot.source(&request.selected.file)?,
            destination: &snapshot.source(&request.destination.file)?,
        };
        let mut result = Self {
            owner: Some(owner.clone()),
            repeated_bounds: source.repeated_bounds,
            ..Self::default()
        };
        for usage in source.self_uses {
            let binding = Binding {
                from: location(&source.self_type),
                to: owner.clone(),
                length: range(&location(&usage)).len(),
            };
            result.bind(&request.selected, &usage, binding)?;
        }
        let mut expected = BTreeMap::new();
        for (old, new) in source.parameters.iter().zip(&target.parameters) {
            result.add_parameter(&documents, old, new, &mut expected)?;
        }
        documents.verify_proposal(plugin, expected)?;
        Ok(result)
    }

    fn bind(&mut self, selected: &Span, usage: &Site, binding: Binding) -> io::Result<()> {
        if !repairs::contains(selected, &location(usage))
            || self
                .uses
                .insert((usage.start, usage.end), binding)
                .is_some()
        {
            return Err(error("Invalid Rust parameter use"));
        }
        Ok(())
    }

    fn add_parameter(
        &mut self,
        documents: &Documents<'_>,
        old: &Declaration,
        new: &Declaration,
        expected: &mut BTreeMap<Extent, Parameter>,
    ) -> io::Result<()> {
        let binding = documents.binding(old, new)?;
        let pair = Parameter {
            original: extent(&old.declaration),
            destination: extent(&new.declaration),
        };
        let rename = requires_edit(old, new);
        for usage in &old.uses {
            let bytes = range(&location(usage));
            let mut reference = binding.clone();
            if !rename {
                reference.length = bytes.len();
            }
            self.bind(&documents.request.selected, usage, reference)?;
            if !rename {
                continue;
            }
            let spelling = documents
                .original
                .get(bytes.clone())
                .and_then(|b| str::from_utf8(b).ok())
                .filter(|s| old.matches_use(s))
                .ok_or_else(|| error("Invalid Rust parameter spelling"))?;
            expected.insert(extent(usage), pair);
            self.edits.push(SourceReplacement {
                file: usage.file.clone(),
                range: bytes,
                old: spelling.to_owned(),
                new: new.name.clone(),
            });
        }
        Ok(())
    }

    pub fn repeated_bound(&self, site: &Span) -> bool {
        self.repeated_bounds
            .binary_search_by_key(&(site.start, site.end), |s| (s.start, s.end))
            .is_ok()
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

fn verify(
    mut expected: BTreeMap<Extent, Parameter>,
    proposed: Vec<Substitution>,
) -> io::Result<()> {
    for change in proposed {
        if expected.remove(&change.usage) != Some(change.binding) {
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
    use std::error::Error;

    #[test]
    fn missing_export_filters_only_required_substitutions() -> Result<(), Box<dyn Error>> {
        use ardent_rust_move::{Engine, Snapshot};
        use std::{fs, path::Path};

        let dir = tempfile::tempdir()?;
        let path = dir.path().join("plugins/probe");
        fs::create_dir_all(&path)?;
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/components/test-move.wasm"),
            path.join("format.wasm"),
        )?;
        fs::write(
            path.join("plugin.yaml"),
            "schema: 1\nkind: format\nname: probe\nversion: 0.1.0\ncomponent: format.wasm\nfiles: ['*.probe']\n",
        )?;
        let plugin = FormatPlugin::load(dir.path(), "probe")?.ok_or("missing move fixture")?;
        let mut engine = Engine::default();
        for (argument, changed_allowed) in [("x:T", false), ("", true)] {
            let src = format!(
                "struct E<T>(T); impl<T> E<T> {{ fn moved({argument}){{}} }} impl<Item> E<Item> {{}} impl<T> E<T> {{}} impl<r#T> E<r#T> {{}}"
            );
            let site = |i: usize, len: u32| Site {
                file: "src/lib.rs".into(),
                start: i as u32,
                end: i as u32 + len,
            };
            let locations = src
                .match_indices("{}")
                .skip(1)
                .map(|(i, _)| site(i + 1, 1))
                .collect::<Vec<_>>();
            let snapshot = Snapshot {
                identifier: site(src.find("moved").expect("method"), 5),
                files: BTreeMap::from([
                    ("src/lib.rs".into(), src),
                    (
                        "Cargo.toml".into(),
                        "[package]\nname='app'\nedition='2024'\n".into(),
                    ),
                ]),
                previous: None,
                visibility: vec![],
                changed: vec![],
                related_uses: Default::default(),
            };
            let candidates = engine
                .candidates(snapshot, &locations)
                .map_err(io::Error::other)?
                .expect("inherent");
            let mut allowed = [true, false, true, true];
            filter_destinations(&plugin, &mut allowed, candidates)?;
            assert_eq!(allowed, [changed_allowed, false, true, true]);
        }
        Ok(())
    }

    #[test]
    fn only_the_exact_verified_uses_can_change() {
        let proposal = |start, end| Substitution {
            usage: Extent { start, end },
            binding: Parameter {
                original: Extent { start: 5, end: 6 },
                destination: Extent { start: 40, end: 44 },
            },
        };
        let expected = || {
            let required = proposal(15, 16);
            BTreeMap::from([(required.usage, required.binding)])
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
