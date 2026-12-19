use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Qualified names keep independently declared members distinct even when owners contain dots.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct MemberId {
    pub owner: String,
    pub name: String,
}

impl MemberId {
    pub fn new(owner: &str, name: &str) -> Self {
        Self {
            owner: owner.into(),
            name: name.into(),
        }
    }
}

impl fmt::Display for MemberId {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "{}.{}", self.owner, self.name)
    }
}

/// The first direct prototype through which an owner was reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visit<'a> {
    pub owner: &'a str,
    pub via: &'a str,
}

impl<'a> Visit<'a> {
    /// One visit can contribute the same member through several declaration sections.
    pub fn record(self, contributors: &mut Vec<Self>) {
        if contributors
            .last()
            .is_none_or(|last| last.owner != self.owner)
        {
            contributors.push(self);
        }
    }
}

#[derive(Debug, Error)]
pub enum WalkError<E> {
    #[error("cyclic prototype hierarchy involving {0}")]
    Cycle(String),
    #[error(transparent)]
    Lookup(E),
}

/// Traverse the base followed by ordered tags, visiting each ancestor before its descendants.
/// The caller selects the contributing edges. Return `Ok(None)` to skip a known inactive entity.
/// An unknown or unavailable prototype should return a lookup error instead.
pub fn walk<'a, E>(
    roots: impl DoubleEndedIterator<Item = &'a str>,
    mut parents: impl FnMut(&'a str) -> Result<Option<Vec<&'a str>>, E>,
) -> Result<Vec<Visit<'a>>, WalkError<E>> {
    let mut pending: Vec<_> = roots.rev().map(|id| (id, id, false)).collect();
    let mut seen = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut ordered = Vec::new();
    while let Some((owner, via, returning)) = pending.pop() {
        if returning {
            active.remove(owner);
            ordered.push(Visit { owner, via });
        } else if active.contains(owner) {
            return Err(WalkError::Cycle(owner.into()));
        } else if seen.insert(owner)
            && let Some(edges) = parents(owner).map_err(WalkError::Lookup)?
        {
            active.insert(owner);
            pending.push((owner, via, true));
            pending.extend(edges.into_iter().rev().map(|id| (id, via, false)));
        }
    }
    Ok(ordered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_route_survives_a_later_direct_owner() {
        let path = walk(["base", "urgent", "review", "issue"].into_iter(), |key| {
            Ok::<_, String>(Some(match key {
                "urgent" | "review" => vec!["issue"],
                "base" | "issue" => vec!["root"],
                _ => vec![],
            }))
        })
        .expect("acyclic");
        let routes: Vec<_> = path.iter().map(|v| (v.owner, v.via)).collect();
        assert_eq!(
            routes,
            [
                ("root", "base"),
                ("base", "base"),
                ("issue", "urgent"),
                ("urgent", "urgent"),
                ("review", "review")
            ]
        );
        assert_ne!(
            MemberId::new("issue", "priority"),
            MemberId::new("review", "priority")
        );
    }

    #[test]
    fn inactive_and_missing_prototypes_are_distinct() {
        assert!(
            walk(["optional"].into_iter(), |_| Ok::<_, String>(None))
                .expect("inactive")
                .is_empty()
        );
        assert!(matches!(
            walk(["missing"].into_iter(), Err),
            Err(WalkError::Lookup("missing"))
        ));
    }

    #[test]
    fn a_cycle_fails_the_whole_walk() {
        let result = walk(["a"].into_iter(), |id| {
            Ok::<_, String>(Some(if id == "a" { vec!["b"] } else { vec!["a"] }))
        });
        assert!(matches!(result, Err(WalkError::Cycle(owner)) if owner=="a"));
    }
}
