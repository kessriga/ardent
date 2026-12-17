//! Resolve one Rust declaration against reviewed, in-memory project files.
//! Only the worker process constructs an engine. The client compares locations
//! using the same byte translation that it applies to the LSP evidence.
mod analysis;
mod project;
pub use analysis::owners::{Candidates, Owner, Parameter};
pub use analysis::traits::{Caller, CallerAction, Implementation, TraitEvidence, TraitMove};
mod verification;

use analysis::owners::Part;
use ardent_rust_project::DiscoveryError;
use project::{Build, Project};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Site {
    pub file: String,
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub files: BTreeMap<String, String>,
    pub identifier: Site,
    pub previous: Option<Access>,
    /// Declaration names for all visibility edits authorized by the host.
    #[serde(default)]
    pub visibility: Vec<Site>,
    /// Files changed by the verified edits, in both snapshots.
    #[serde(default)]
    pub changed: Vec<String>,
    /// Other calls and paths in modules whose trait imports change.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub related_uses: BTreeSet<Site>,
}

/// Visibility roots in the original crate, keyed by field name for structs.
/// An empty path denotes access from anywhere in the crate.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    item: Vec<String>,
    fields: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Dependency {
    pub usage: Site,
    pub target: Site,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<Owner>,
    coverage: Coverage,
    pub root: String,
    pub access: Access,
    #[serde(flatten)]
    production: Bindings,
    tests: Bindings,
}

impl Evidence {
    fn bindings(&mut self, build: Build) -> &mut Bindings {
        match build {
            Build::Normal => &mut self.production,
            Build::Test => &mut self.tests,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Bindings {
    callers: BTreeSet<Site>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    trait_arguments: BTreeSet<(Site, Build, Vec<Vec<Part>>)>,
    dependencies: BTreeSet<Dependency>,
    affected: BTreeSet<Dependency>,
    globs: BTreeSet<Dependency>,
    diagnostics: Diagnostics,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Diagnostics {
    used_imports: BTreeSet<Site>,
    shadowed: BTreeSet<Site>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    errors: BTreeSet<(Site, Build, String)>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Coverage {
    Complete,
    Incomplete(String),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Conflict {
    Incomplete(String),
    Discovery(DiscoveryError),
    Project(String),
    Resolution(String),
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete(reason) => write!(f, "Incomplete Rust coverage: {reason}"),
            Self::Discovery(error) => error.fmt(f),
            Self::Project(message) | Self::Resolution(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Conflict {}

#[derive(Default)]
pub struct Engine(Option<Project>);

impl Engine {
    fn load(&mut self, files: BTreeMap<String, String>) -> Result<&Project, Conflict> {
        if self.0.as_ref().is_none_or(|p| !p.matches(&files)) {
            self.0 = Some(Project::load(&files)?);
        }
        let project = self
            .0
            .as_mut()
            .ok_or_else(|| Conflict::Project("Missing Rust project".into()))?;
        project.update(files);
        Ok(project)
    }

    /// Return the verified inherent destinations, or `None` for a module item.
    pub fn candidates(
        &mut self,
        snapshot: Snapshot,
        locations: &[Site],
    ) -> Result<Option<Candidates>, Conflict> {
        let project = self.load(snapshot.files)?;
        hir::attach_db(&project.db, || {
            analysis::owners::candidates(project, &snapshot.identifier, locations)
        })
        .map_err(Conflict::Resolution)
    }

    /// Resolve a trait member and its implementation set in the supplied project.
    pub fn trait_moves(
        &mut self,
        snapshot: Snapshot,
        locations: &[Site],
    ) -> Result<TraitEvidence, Conflict> {
        let project = self.load(snapshot.files)?;
        hir::attach_db(&project.db, || {
            analysis::traits::inspect(
                project,
                &snapshot.identifier,
                locations,
                &snapshot.visibility,
                &snapshot.related_uses,
            )
        })
        .map_err(Conflict::Resolution)
    }

    pub fn analyze(&mut self, snapshot: Snapshot) -> Result<Evidence, Conflict> {
        let project = self.load(snapshot.files)?;
        hir::attach_db(&project.db, || {
            analysis::collect(
                project,
                snapshot.identifier,
                snapshot.previous.as_ref(),
                snapshot.visibility,
                &snapshot.changed,
            )
        })
        .map_err(Conflict::Resolution)
    }
}

#[cfg(test)]
mod tests;
