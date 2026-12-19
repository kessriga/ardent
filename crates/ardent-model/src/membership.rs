use indexmap::IndexMap;
use std::collections::BTreeSet;
use std::hash::Hash;

use crate::{MemberId, Value, Visit};

/// Defaults retain first declaration order and the latest supplier of each property.
pub struct Child<'a, K: ?Sized = MemberId, V = Value> {
    pub contributors: Vec<Visit<'a>>,
    pub defaults: IndexMap<&'a K, (&'a str, &'a V)>,
}

impl<K: ?Sized, V> Default for Child<'_, K, V> {
    fn default() -> Self {
        Self {
            contributors: Vec::new(),
            defaults: IndexMap::new(),
        }
    }
}

impl<'a, K: ?Sized + Eq + Hash, V> Child<'a, K, V> {
    pub fn contribute(
        &mut self,
        route: Visit<'a>,
        fields: impl IntoIterator<Item = (&'a K, &'a V)>,
    ) {
        route.record(&mut self.contributors);
        self.defaults.extend(
            fields
                .into_iter()
                .map(|(key, value)| (key, (route.owner, value))),
        );
    }
}

/// A declaration can have multiple grantors. Only the receiver supplies a local restriction.
#[derive(Default)]
pub struct Choice<'a> {
    pub grantors: Vec<Visit<'a>>,
    pub enabled: Option<bool>,
}

impl<'a> Choice<'a> {
    pub fn grant(&mut self, route: Visit<'a>, local: Option<bool>) {
        route.record(&mut self.grantors);
        self.enabled = self.enabled.or(local);
    }
}

/// Resolve preconditions against the action's own prototypes, independently of who granted it.
pub enum RuleScope<'a> {
    Invariants,
    Preconditions(BTreeSet<&'a str>),
}

impl RuleScope<'_> {
    pub fn includes(&self, action: Option<&str>) -> bool {
        match (self, action) {
            (Self::Invariants, None) => true,
            (Self::Preconditions(actions), Some(id)) => actions.contains(id),
            _ => false,
        }
    }
}
