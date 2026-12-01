//! Discover and submit source edits against a freshly verified project snapshot.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::actions::{CreateSignature, Created, SourceActions};
use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::outline::Outline;
use ardent_core::structure::{self, Stamp};
use ardent_format::FormatPlugin;

use super::{Report, Run, source, source_insertion, views};

pub(crate) struct Project(pub(crate) PathBuf);

struct Selection {
    lock: File,
    file: String,
    bytes: Vec<u8>,
    outline: Outline,
    index: Option<usize>,
    plugin: FormatPlugin,
    signatures: Vec<CreateSignature>,
}

fn source_file(node_path: &str) -> String {
    let mut file = String::new();
    let mut chars = node_path.chars();
    while let Some(c) = chars.next() {
        match c {
            '#' => break,
            '\\' => file.extend(chars.next()),
            other => file.push(other),
        }
    }
    file
}

fn refresh(root: &Path, file: &str, lock: File) -> io::Result<Report> {
    super::run_with_lock(root, Run::Browse { verify: Some(file) }, Some(lock))
        .map_err(|error| io::Error::other(error.to_string()))
}

fn tracked(report: &Report, file: &str) -> io::Result<()> {
    match report.files.iter().find(|(path, _)| path == file) {
        Some((_, None)) => Ok(()),
        Some((_, Some(error))) => Err(io::Error::other(error.clone())),
        None => Err(io::Error::other(format!("{file}: source is not tracked"))),
    }
}

impl Project {
    fn select(&self, parent: &str, revision: Option<&str>) -> io::Result<Selection> {
        let dir = self.0.join(ARDENT_DIR);
        let lock = match revision {
            Some(_) => {
                let (_, file) =
                    super::open_project_lock(&dir).map_err(|e| io::Error::other(e.to_string()))?;
                file.try_lock().map_err(|e| match e {
                    std::fs::TryLockError::WouldBlock => io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "Project is busy. Retry Create child after sync.",
                    ),
                    std::fs::TryLockError::Error(e) => e,
                })?;
                file
            }
            None => super::lock(&dir).map_err(|error| io::Error::other(error.to_string()))?,
        };
        let file = source_file(parent);
        let mut report = refresh(&self.0, &file, lock.try_clone()?)?;
        tracked(&report, &file)?;
        let cached = source::open_regular(&dir.join(layout::structure_path(&file)))?;
        let stamp =
            Stamp::from_structure_yaml(&io::read_to_string(cached)?).map_err(io::Error::other)?;
        let bytes = source::read_relative(&self.0, Path::new(&file))?;
        let hash = structure::content_hash(&bytes);
        if hash != stamp.hash || revision.is_some_and(|r| r != hash) {
            return Err(io::Error::other(
                "Source changed. Reopen Create child on the current revision.",
            ));
        }
        let mut plugin = report
            .browse_formats
            .into_iter()
            .find(|plugin| super::built_by(&stamp, plugin))
            .ok_or_else(|| io::Error::other("the selected format plugin is unavailable"))?;
        let outline = plugin.outline(&file, &bytes).map_err(io::Error::other)?;
        let index = outline.nodes.iter().position(|node| node.path == parent);
        let mut signatures = Vec::new();
        if let Some(index) = index {
            report
                .tag_definitions
                .extend_format_metadata(plugin.tag_definitions().map_err(io::Error::other)?);
            let node = &outline.nodes[index];
            let tags = views::assigned_tags(
                &dir,
                &file,
                node,
                &report.tag_definitions,
                &report.conflicting_tag_nodes,
            )?;
            // A failed sync can leave an assignment at its previous anchor.
            let verified_tags = if report.errors.is_empty() && report.outlines_complete {
                tags.as_slice()
            } else {
                &[]
            };
            let grants = report
                .tag_definitions
                .create_grants(&node.type_tag, verified_tags)
                .map_err(io::Error::other)?;
            if !grants.is_empty() {
                signatures = plugin
                    .create_signatures(&bytes, index)
                    .map_err(io::Error::other)?;
                signatures.retain(|signature| grants.contains(signature.child_type.as_str()));
            }
        }
        Ok(Selection {
            lock,
            file,
            bytes,
            outline,
            index,
            plugin,
            signatures,
        })
    }

    pub(crate) fn discover(
        &self,
        parent: &str,
        revision: Option<&str>,
    ) -> io::Result<Vec<CreateSignature>> {
        Ok(self.select(parent, revision)?.signatures)
    }

    pub(crate) fn execute(
        &self,
        parent: &str,
        revision: Option<&str>,
        child_type: &str,
        args: &[String],
    ) -> io::Result<Created> {
        let mut selection = self.select(parent, revision)?;
        let index = selection
            .index
            .filter(|_| {
                selection
                    .signatures
                    .iter()
                    .any(|s| s.child_type == child_type)
            })
            .ok_or_else(|| {
                io::Error::other(format!("create {child_type} is not permitted on {parent}"))
            })?;
        let insertion = selection
            .plugin
            .prepare_create(&selection.bytes, index, child_type, args)
            .map_err(io::Error::other)?;
        let node_path = source_insertion::commit(
            &self.0,
            &selection.file,
            &selection.bytes,
            &selection.outline.nodes[index],
            child_type,
            insertion,
            &mut selection.plugin,
        )?;
        let refresh_error = refresh(&self.0, &selection.file, selection.lock)
            .and_then(|mut report| {
                tracked(&report, &selection.file)?;
                for (file, error) in report.files {
                    if let Some(error) = error {
                        report.errors.push(format!("{file}: {error}"));
                    }
                }
                if report.errors.is_empty() {
                    Ok(())
                } else {
                    Err(io::Error::other(report.errors.join("\n")))
                }
            })
            .err()
            .map(|error| error.to_string());
        Ok(Created {
            node_path,
            refresh_error,
        })
    }
}

impl SourceActions for Project {
    fn list(&mut self, parent: &str, revision: &str) -> io::Result<Vec<CreateSignature>> {
        self.discover(parent, Some(revision))
    }

    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        child_type: &str,
        arguments: &[String],
    ) -> io::Result<Created> {
        self.execute(parent, Some(revision), child_type, arguments)
    }
}
