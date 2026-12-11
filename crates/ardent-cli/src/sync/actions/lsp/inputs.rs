//! Server inputs include source and workspace metadata that project policy excludes from edits.
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use ardent_core::structure;
use ardent_format::patterns;
use ignore::gitignore::Gitignore;

use crate::{sync::source, tracked};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Revision {
    digest: String,
    pub(super) incomplete: bool,
}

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
    ) -> io::Result<(BTreeMap<String, String>, bool)> {
        let mut revisions = BTreeMap::new();
        let mut incomplete = false;
        let paths = tracked::project_files_with_skips(
            self.root,
            Gitignore::empty(),
            None,
            active,
            |path, directory| {
                incomplete |= directory || self.patterns.matched(path, false).is_ignore();
            },
        )?;
        incomplete |= !paths.errors.is_empty();
        for path in paths.paths {
            if !writable.contains_key(&path) && self.patterns.matched(&path, false).is_ignore() {
                let file = source::open_regular(&self.root.join(&path))?;
                revisions.insert(path, source::content_revision(&file, active)?);
            }
        }
        Ok((revisions, incomplete))
    }

    pub(super) fn revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Revision> {
        let (mut revisions, incomplete) = self.outside(writable, active)?;
        revisions.extend(
            writable
                .iter()
                .filter(|(path, _)| self.patterns.matched(path, false).is_ignore())
                .map(|(path, hash)| (path.clone(), hash.clone())),
        );
        Ok(Revision {
            digest: digest(&revisions)?,
            incomplete,
        })
    }
}

pub(super) fn digest(revisions: &BTreeMap<String, String>) -> io::Result<String> {
    Ok(structure::content_hash(&serde_json::to_vec(revisions)?))
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fs, io};

    use super::Inputs;

    #[test]
    fn only_skipped_server_inputs_or_uninspected_directories_prevent_first_preview_reuse()
    -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        fs::write(root.join(".gitignore"), "*.log\nignored.rs\ngenerated/\n")?;
        fs::write(root.join("build.log"), "done")?;
        let inputs = Inputs::new(root, &["*.rs".into()])?;
        let revision = || inputs.revision(&BTreeMap::new(), &|| true);
        assert!(!revision()?.incomplete);
        fs::write(root.join("ignored.rs"), "")?;
        assert!(revision()?.incomplete);
        fs::remove_file(root.join("ignored.rs"))?;
        fs::create_dir(root.join("generated"))?;
        assert!(revision()?.incomplete);
        #[cfg(unix)]
        {
            fs::remove_dir(root.join("generated"))?;
            std::os::unix::fs::symlink("elsewhere", root.join("linked"))?;
            assert!(revision()?.incomplete);
        }
        Ok(())
    }
}
