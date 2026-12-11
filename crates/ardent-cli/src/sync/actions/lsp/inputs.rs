//! Server inputs include source and workspace metadata that project policy excludes from edits.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::structure;
use ardent_format::patterns;
use ignore::gitignore::Gitignore;

use crate::{sync::source, tracked};

pub(super) struct Inputs<'a> {
    root: &'a Path,
    patterns: Gitignore,
}

impl<'a> Inputs<'a> {
    pub(super) fn new(root: &'a Path, files: &[String]) -> io::Result<Self> {
        Ok(Self {
            root,
            patterns: patterns::compile(root, files).map_err(io::Error::other)?,
        })
    }

    /// Keep a revision for closed and excluded inputs. Only the selected document needs an LSP overlay.
    pub(super) fn outside(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<BTreeMap<String, String>> {
        let mut revisions = BTreeMap::new();
        let paths = tracked::project_files(self.root, Gitignore::empty(), None, active)?;
        for path in paths.paths {
            if !writable.contains_key(&path) && self.patterns.matched(&path, false).is_ignore() {
                let file = source::open_regular(&self.root.join(&path))?;
                revisions.insert(path, source::content_revision(&file, active)?);
            }
        }
        Ok(revisions)
    }

    pub(super) fn revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        let mut revisions = self.outside(writable, active)?;
        revisions.extend(
            writable
                .iter()
                .filter(|(path, _)| self.patterns.matched(path, false).is_ignore())
                .map(|(path, hash)| (path.clone(), hash.clone())),
        );
        digest(&revisions)
    }
}

pub(super) fn digest(revisions: &BTreeMap<String, String>) -> io::Result<String> {
    Ok(structure::content_hash(&serde_json::to_vec(revisions)?))
}
