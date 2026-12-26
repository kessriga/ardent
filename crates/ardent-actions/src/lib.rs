//! Check a project heading edit with supplied inputs. The host verifies the provider's source
//! range, holds the locks and stages the files. A review can outlive those locks. It cannot
//! authorize publication. A failed final check leaves the staged files unpublished.
//!
//! ```compile_fail
//! use ardent_actions::{Draft, ValidatedChange};
//! fn publish(draft: Draft) -> ValidatedChange<()> { draft }
//! ```
//! ```compile_fail
//! use ardent_actions::{Proposal, ValidatedChange};
//! fn publish(review: Proposal<()>) -> ValidatedChange<()> { review }
//! ```
//! ```compile_fail
//! let change = ardent_actions::ValidatedChange { source: String::new(), publication: () };
//! ```
//! ```compile_fail
//! fn twice(change: ardent_actions::ValidatedChange<()>) {
//!     let _ = change.consume("staged");
//!     let _ = change.consume("staged");
//! }
//! ```

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use ardent_core::commands::CommandId;
use ardent_core::outline;
use ardent_core::structure;
use ardent_core::tags::ValueType;
use ardent_core::view::FieldValue;
use ardent_eval::predicates::{ActionContext, Invocation};
use ardent_eval::{Environment, ResolvedFile, predicates};

pub const NAME: &str = "system.root.name";

/// The host can distinguish stale review evidence from a current denial.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Cannot establish owner {0}")]
    MissingOwner(String),
    #[error("{command} cannot change {owner}: {cause}")]
    InvalidOwner {
        command: CommandId,
        owner: String,
        cause: String,
    },
    #[error("{0} no longer permits set-property {NAME}")]
    Denied(String),
    #[error("Staged files differ from the proposed rename")]
    StaleReplacement,
    #[error("The precondition now reads different inputs. Review the action again.")]
    StaleInputs,
    #[error("A rename owner changed. Review {0} again.")]
    StaleOwner(String),
    #[error(transparent)]
    Evaluation(#[from] io::Error),
    #[error(transparent)]
    Review(#[from] serde_json::Error),
}

impl From<Error> for io::Error {
    fn from(error: Error) -> Self {
        match error {
            Error::Evaluation(cause) => cause,
            other => Self::other(other),
        }
    }
}

/// The dispatch path supplies the command identity. Approval has no bearing on it.
pub enum Origin {
    Property,
    Command(CommandId),
}

/// The name is a string argument to set-property. Each replacement records both revisions.
pub struct Draft {
    pub origin: Origin,
    pub target: String,
    pub name: String,
    pub provider: String,
    pub paths: BTreeMap<String, String>,
    pub source: String,
    pub replacements: BTreeMap<PathBuf, (String, String)>,
    /// Approval covers the projected views, original file revisions, contributing plugins and configuration repair.
    pub reconciliation: String,
    pub destinations: BTreeSet<String>,
    pub owners: BTreeSet<String>,
    pub declarations: BTreeSet<String>,
}

/// Current values supplied by the host, including original owners of incoming references.
pub struct Inputs<'a, E: Environment> {
    pub provider: &'a str,
    pub receiver: &'a ResolvedFile,
    pub context: &'a mut ActionContext,
    pub other_files: &'a BTreeMap<String, ResolvedFile>,
    pub catalog: &'a E,
}

/// A review binds the verified effects and original identities. Values used only by a
/// precondition may change as long as the final check still permits the same edit.
pub struct Review {
    draft: Draft,
    identities: BTreeMap<String, String>,
    digest: String,
    reads: BTreeSet<Arc<str>>,
}

impl Draft {
    pub fn prepare(mut self, mut inputs: Inputs<'_, impl Environment>) -> Result<Review, Error> {
        self.owners.insert(self.target.clone());
        for node in &inputs.receiver.outline.nodes {
            if outline::remap_path(&self.paths, &node.path).is_some() {
                self.owners.insert(node.path.clone());
            }
        }
        let identities = self.identities(&inputs)?;
        let reads = self.check(&mut inputs)?;
        let command = match &self.origin {
            Origin::Property => None,
            Origin::Command(id) => Some(id.as_str()),
        };
        let bytes = serde_json::to_vec(&(
            command,
            &self.target,
            NAME,
            &self.name,
            &self.provider,
            &self.paths,
            &self.source,
            &self.replacements,
            &self.reconciliation,
            &self.destinations,
            &identities,
            &self.declarations,
        ))?;
        Ok(Review {
            draft: self,
            identities,
            digest: structure::content_hash(&bytes),
            reads,
        })
    }

    fn identities(
        &self,
        inputs: &Inputs<'_, impl Environment>,
    ) -> Result<BTreeMap<String, String>, Error> {
        let mut identities = BTreeMap::new();
        let documents = std::iter::once(inputs.receiver).chain(inputs.other_files.values());
        for (current, index) in owner_slots(documents, &self.owners)? {
            let owner = &current.outline.nodes[index].path;
            if let Origin::Command(command) = &self.origin
                && let Some(error) = diagnostic_at(current, owner, index)
            {
                return Err(Error::InvalidOwner {
                    command: command.clone(),
                    owner: owner.clone(),
                    cause: error,
                });
            }
            identities.insert(
                owner.clone(),
                current.outline.nodes[index].fingerprint.clone(),
            );
        }
        Ok(identities)
    }

    fn check(
        &self,
        inputs: &mut Inputs<'_, impl Environment>,
    ) -> Result<BTreeSet<Arc<str>>, Error> {
        let doc = inputs.receiver;
        let index = doc
            .receiver_index(&self.target)
            .map_err(|_| Error::MissingOwner(self.target.clone()))?;
        let node = &doc.outline.nodes[index];
        let assigned = doc.tags.get(&index).map_or(&[][..], Vec::as_slice);
        if inputs.provider != self.provider
            || !doc
                .tag_definitions
                .grants_property(&node.type_tag, assigned, NAME)
                .map_err(io::Error::other)?
        {
            return Err(Error::Denied(self.target.clone()));
        }
        if let Origin::Command(command) = &self.origin
            && !self.declarations.is_empty()
        {
            let failures = predicates::tag_failures(&doc.tag_definitions, inputs.catalog)?;
            for ((owner, key), cause) in failures {
                if self.declarations.contains(&owner) {
                    return Err(Error::InvalidOwner {
                        command: command.clone(),
                        owner: format!("#{owner} ({key})"),
                        cause,
                    });
                }
            }
        }
        self.preconditions(inputs)
    }

    fn preconditions(
        &self,
        inputs: &mut Inputs<'_, impl Environment>,
    ) -> Result<BTreeSet<Arc<str>>, Error> {
        let value = FieldValue::Text(self.name.clone());
        predicates::check(
            inputs.receiver,
            inputs.context,
            &self.target,
            Invocation::set_property(NAME, ValueType::String, &value),
        )
        .map_err(Error::Evaluation)
    }
}

// A single heading can displace thousands of descendants. Walk each outline once.
fn owner_slots<'a>(
    documents: impl Iterator<Item = &'a ResolvedFile>,
    paths: &BTreeSet<String>,
) -> Result<Vec<(&'a ResolvedFile, usize)>, Error> {
    let mut slots = HashMap::with_capacity(paths.len());
    for doc in documents {
        for (index, node) in doc.outline.nodes.iter().enumerate() {
            if paths.contains(&node.path) {
                slots.insert(node.path.as_str(), (doc, index));
            }
        }
    }
    paths
        .iter()
        .map(|path| {
            slots
                .get(path.as_str())
                .copied()
                .ok_or_else(|| Error::MissingOwner(path.clone()))
        })
        .collect()
}

fn diagnostic_at(doc: &ResolvedFile, path: &str, index: usize) -> Option<String> {
    for (&slot, id) in doc.declarations.range((index, 0)..=(index, usize::MAX)) {
        if let Some(error) = doc
            .requirement_errors
            .get(&slot)
            .or_else(|| doc.at(slot)?.effective.as_ref().err())
        {
            return Some(format!("{}: {error}", doc.key(slot).unwrap_or(id)));
        }
    }
    doc.invariant_failures
        .range((path.to_owned(), String::new())..)
        .next()
        .filter(|((owner, _), _)| owner == path)
        .map(|(_, cause)| {
            cause
                .strip_prefix(&format!("{path}: "))
                .unwrap_or(cause)
                .to_owned()
        })
}

impl Review {
    /// Include newly supplied children that had no owner before the rename.
    pub fn diagnostics(
        &self,
        projected: &BTreeMap<String, ResolvedFile>,
    ) -> Result<Vec<(String, String)>, Error> {
        let paths = self
            .draft
            .owners
            .iter()
            .map(|owner| {
                outline::remap_path(&self.draft.paths, owner).unwrap_or_else(|| owner.clone())
            })
            .chain(self.draft.destinations.iter().cloned())
            .collect();
        Ok(owner_slots(projected.values(), &paths)?
            .into_iter()
            .filter_map(|(doc, index)| {
                let path = &doc.outline.nodes[index].path;
                diagnostic_at(doc, path, index).map(|cause| (path.clone(), cause))
            })
            .collect())
    }

    pub fn digest(&self) -> &str {
        &self.digest
    }
    pub fn request(&self) -> &Draft {
        &self.draft
    }
    pub fn reads(&self) -> impl Iterator<Item = &str> {
        self.reads.iter().map(AsRef::as_ref)
    }

    /// Attach the host's immutable plan before staging any replacements.
    pub fn bind<P: Publication>(self, publication: P) -> Result<Proposal<P>, Error> {
        let writes = publication.replacements();
        if publication.reconciliation() != self.draft.reconciliation
            || writes.len() != self.draft.replacements.len()
            || self.draft.replacements.iter().any(|(path, (_, after))| {
                writes
                    .get(path)
                    .is_none_or(|text| structure::content_hash(text.as_bytes()) != *after)
            })
        {
            return Err(Error::StaleReplacement);
        }
        Ok(Proposal {
            review: self,
            publication,
        })
    }
}

/// A host supplies the exact authored replacements and retains its prepared storage operations.
pub trait Publication {
    fn replacements(&self) -> &BTreeMap<PathBuf, String>;
    /// The approval returned by the engine that prepared the remaining view updates.
    fn reconciliation(&self) -> &str;
}

pub struct Proposal<P> {
    review: Review,
    publication: P,
}

impl<P> Proposal<P> {
    pub fn review(&self) -> &Review {
        &self.review
    }

    pub fn publication(&self) -> &P {
        &self.publication
    }

    /// Under both locks, evaluate fresh inputs and verify the resulting reads before authorizing publication.
    pub fn validate(
        self,
        mut inputs: Inputs<'_, impl Environment>,
        verify: impl FnOnce(&P, &BTreeSet<Arc<str>>) -> io::Result<()>,
    ) -> Result<ValidatedChange<P>, Error> {
        let Review {
            draft, identities, ..
        } = self.review;
        if draft.identities(&inputs)? != identities {
            return Err(Error::StaleOwner(draft.target));
        }
        let reads = draft.check(&mut inputs)?;
        verify(&self.publication, &reads)?;
        // Verification can outlast a time window or change which branch the rule takes.
        if inputs.receiver.tag_definitions.has_preconditions()
            && !draft.preconditions(&mut inputs)?.is_subset(&reads)
        {
            return Err(Error::StaleInputs);
        }
        Ok(ValidatedChange {
            source: draft.source,
            publication: self.publication,
        })
    }
}

/// A single authorization for the verified source exchange and its accompanying replacements.
pub struct ValidatedChange<P> {
    source: String,
    publication: P,
}

impl<P> ValidatedChange<P> {
    /// Release the plan only to the matching staged source.
    pub fn consume(self, staged: &str) -> Result<P, Error> {
        if staged != self.source {
            return Err(Error::StaleReplacement);
        }
        Ok(self.publication)
    }
}

#[cfg(test)]
mod tests {
    use super::{Draft, Error, Origin, Publication, Review, ValidatedChange};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    #[test]
    fn identical_replacements_cannot_bind_a_different_view_plan() {
        struct Plan(BTreeMap<PathBuf, String>);
        impl Publication for Plan {
            fn replacements(&self) -> &BTreeMap<PathBuf, String> {
                &self.0
            }
            fn reconciliation(&self) -> &str {
                "other order"
            }
        }
        let review = Review {
            draft: Draft {
                origin: Origin::Property,
                target: "notes.md#Plan".into(),
                name: "Design".into(),
                provider: "markdown".into(),
                paths: BTreeMap::new(),
                source: "source".into(),
                replacements: BTreeMap::new(),
                reconciliation: "reviewed order".into(),
                destinations: Default::default(),
                owners: Default::default(),
                declarations: Default::default(),
            },
            identities: BTreeMap::new(),
            digest: "review".into(),
            reads: Default::default(),
        };
        assert!(matches!(
            review.bind(Plan(BTreeMap::new())),
            Err(Error::StaleReplacement)
        ));
    }

    #[test]
    fn only_a_matching_exchange_releases_the_prepared_plan() {
        let change = || ValidatedChange {
            source: "expected".into(),
            publication: vec![1, 2],
        };
        assert!(matches!(
            change().consume("other"),
            Err(Error::StaleReplacement)
        ));
        assert_eq!(
            change().consume("expected").expect("matching bytes"),
            [1, 2]
        );
    }
}
