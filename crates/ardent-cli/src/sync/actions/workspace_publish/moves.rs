//! Publish reviewed, disjoint sibling renames after all text replacements.
mod capture;
pub(super) use capture::{Capture, remove_empty_stage, storage};

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use ardent_core::actions::ReviewedMove;
use ardent_core::layout;
use serde::{Deserialize, Serialize};

use super::{
    Directory, FileIdentity, PreparedWorkspaceEdit, Progress, PublicationFailure, PublicationInputs,
};
use crate::staging::Stage;
use crate::sync::{source, source_insertion};

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Identity {
    parent: FileIdentity,
    pub(super) entry: FileIdentity,
}

fn suffix<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    path.strip_prefix(prefix)
        .filter(|tail| tail.is_empty() || tail.starts_with('/'))
}

pub(super) fn published_path(path: &str, moves: &[ReviewedMove]) -> String {
    moves
        .iter()
        .find_map(|m| suffix(path, &m.from).map(|tail| format!("{}{tail}", m.to)))
        .unwrap_or_else(|| path.to_owned())
}

struct Endpoints<'a> {
    movement: &'a ReviewedMove,
    parent: Directory,
}

impl<'a> Endpoints<'a> {
    fn open(root: &'a Path, movement: &'a ReviewedMove) -> io::Result<Self> {
        let from = Path::new(&movement.from);
        let to = Path::new(&movement.to);
        let parent = from
            .parent()
            .filter(|p| Some(*p) == to.parent())
            .ok_or_else(|| io::Error::other("resource moves must stay in the same directory"))?;
        if from == to
            || [from, to].iter().any(|p| {
                p.starts_with(layout::ARDENT_DIR)
                    || p.file_name().is_none()
                    || !p.components().all(|c| matches!(c, Component::Normal(_)))
            })
        {
            return Err(io::Error::other("invalid workspace move endpoint"));
        }
        Ok(Self {
            movement,
            parent: Directory::open(root, parent)?,
        })
    }

    fn identity(&self, path: &str) -> io::Result<Option<Identity>> {
        let p = Path::new(path);
        let name = p
            .file_name()
            .ok_or_else(|| io::Error::other("missing move basename"))?;
        let entry = match self.parent.open_entry(name) {
            Ok(file) => FileIdentity::read(&file)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let other = if path == self.movement.from {
            &self.movement.to
        } else {
            &self.movement.from
        };
        let other_name = Path::new(other)
            .file_name()
            .ok_or_else(|| io::Error::other("missing move basename"))?;
        if self
            .parent
            .open_entry(other_name)
            .and_then(|f| FileIdentity::read(&f))
            .is_ok_and(|id| id == entry)
        {
            // A case-insensitive lookup can resolve both spellings to the same entry. Preserve the actual spelling.
            let mut found = false;
            let mut found_other = false;
            for sibling in fs::read_dir(self.parent.pinned_path()?)? {
                let exact = sibling?.file_name();
                found |= exact == name;
                found_other |= exact == other_name;
            }
            if !found && found_other {
                return Ok(None);
            }
            if !found || found_other {
                return Err(io::Error::other("ambiguous move endpoint spelling"));
            }
        }
        Ok(Some(Identity {
            parent: self.parent.file_id()?,
            entry,
        }))
    }

    fn pending(&self) -> io::Result<Identity> {
        if self.identity(&self.movement.to)?.is_some() {
            return Err(io::Error::other(format!(
                "move destination {:?} is occupied",
                self.movement.to
            )));
        }
        self.identity(&self.movement.from)?.ok_or_else(|| {
            io::Error::other(format!("missing move source {:?}", self.movement.from))
        })
    }

    fn published(&self, identity: &Identity) -> io::Result<()> {
        if self.identity(&self.movement.from)?.is_some()
            || self.identity(&self.movement.to)?.as_ref() != Some(identity)
        {
            return Err(io::Error::other(format!(
                "cannot verify the recorded move {:?} → {:?}; preserving both paths",
                self.movement.from, self.movement.to
            )));
        }
        Ok(())
    }
}

fn inventory(
    root: &Path,
    path: &str,
    logical_path: &str,
    files: &BTreeMap<String, String>,
    active: &dyn Fn() -> bool,
) -> io::Result<BTreeSet<String>> {
    let mut directories = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut pending = vec![path.to_owned()];
    while let Some(entry) = pending.pop() {
        super::super::workspace::check_active(active)?;
        let logical = format!("{logical_path}{}", &entry[path.len()..]);
        let relative = Path::new(&entry);
        let parent = relative
            .parent()
            .ok_or_else(|| io::Error::other("missing move parent"))?;
        let name = relative
            .file_name()
            .ok_or_else(|| io::Error::other("missing move name"))?;
        let pin = Directory::open(root, parent)?;
        if fs::symlink_metadata(pin.pinned_path()?.join(name))?.is_dir() {
            directories.insert(logical);
            let dir = Directory::open(root, relative)?;
            dir.require_same_mount(&pin)?;
            for item in fs::read_dir(dir.pinned_path()?)? {
                let name = item?
                    .file_name()
                    .into_string()
                    .map_err(|_| io::Error::other("non-UTF-8 path in moved directory"))?;
                pending.push(format!("{entry}/{name}"));
            }
        } else {
            let hash = files.get(&logical).ok_or_else(|| {
                io::Error::other(format!("{entry} is outside the reviewed move inventory"))
            })?;
            let file = source_insertion::open_project_file(root, relative)?;
            if source::content_revision(&file, active)? != *hash {
                return Err(io::Error::other(format!(
                    "source {entry:?} changed after review"
                )));
            }
            visited.insert(logical);
        }
    }
    if let Some(missing) = files
        .keys()
        .find(|f| suffix(f, logical_path).is_some() && !visited.contains(*f))
    {
        return Err(io::Error::other(format!(
            "missing reviewed move entry {missing:?}"
        )));
    }
    Ok(directories)
}

pub(in crate::sync::actions) fn review_moves(
    root: &Path,
    moves: &[ReviewedMove],
    files: &BTreeMap<String, String>,
    active: &dyn Fn() -> bool,
) -> io::Result<(BTreeSet<String>, BTreeMap<String, Identity>)> {
    let mut directories = BTreeSet::new();
    let mut identities = BTreeMap::new();
    for movement in moves {
        let endpoints = Endpoints::open(root, movement)?;
        let identity = endpoints.pending()?;
        directories.extend(inventory(
            root,
            &movement.from,
            &movement.from,
            files,
            active,
        )?);
        if endpoints.pending()? != identity {
            return Err(io::Error::other("move source changed during review"));
        }
        identities.insert(movement.from.clone(), identity);
    }
    Ok((directories, identities))
}

fn verify_inventory(
    root: &Path,
    edit: &PreparedWorkspaceEdit,
    inputs: &PublicationInputs,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let mut directories = BTreeSet::new();
    for (index, movement) in edit.moves.iter().enumerate() {
        let path = if index < inputs.moved {
            &movement.to
        } else {
            &movement.from
        };
        directories.extend(inventory(root, path, path, &inputs.expected.files, active)?);
    }
    let expected = edit
        .move_directories
        .iter()
        .map(|d| published_path(d, &edit.moves[..inputs.moved]))
        .collect();
    if directories != expected {
        return Err(io::Error::other(
            "directory inventory changed after move review",
        ));
    }
    Ok(())
}

pub(super) struct State {
    recorded: Vec<Identity>,
    pub(super) exchanges: BTreeMap<String, FileIdentity>,
    pub(super) moved: usize,
}

impl State {
    pub(super) fn inspect(
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        progress: &Progress,
    ) -> Result<Self, (Option<usize>, io::Error)> {
        if progress.capture.is_some() || progress.move_identities.len() > edit.moves.len() {
            return Err((None, io::Error::other("invalid workspace move checkpoint")));
        }
        let mut state = Self {
            recorded: progress.move_identities.clone(),
            moved: progress.move_identities.len(),
            exchanges: progress.exchanged_move_sources.clone(),
        };
        // An exchange can reach disk before its completion checkpoint updates the source object's identity.
        if let Some(exchange) = &progress.exchanging
            && let Some((path, _)) = edit.files.iter().nth(progress.completed)
            && let Some(original) = edit.move_sources.get(path)
            && let Some((index, movement)) =
                edit.moves.iter().enumerate().find(|(_, m)| &m.from == path)
        {
            let actual = Endpoints::open(root, movement)
                .and_then(|endpoints| endpoints.pending())
                .map_err(|error| (Some(index), error))?;
            if actual.parent == original.parent
                && actual.entry == exchange.candidate
                && exchange.original == original.entry
            {
                state.exchanges.insert(path.clone(), exchange.candidate);
            }
        }
        state
            .verify_endpoints(root, edit)
            .map_err(|(index, error)| (Some(index), error))?;
        Ok(state)
    }

    fn expected(
        &self,
        edit: &PreparedWorkspaceEdit,
        movement: &ReviewedMove,
    ) -> io::Result<Identity> {
        let mut identity = edit
            .move_sources
            .get(&movement.from)
            .cloned()
            .ok_or_else(|| io::Error::other("missing reviewed move identity"))?;
        if let Some(after) = self.exchanges.get(&movement.from) {
            identity.entry = *after;
        }
        Ok(identity)
    }

    fn verify_endpoints(
        &self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
    ) -> Result<(), (usize, io::Error)> {
        for (index, movement) in edit.moves.iter().enumerate() {
            self.verify_endpoint(root, edit, index, movement)
                .map_err(|error| (index, error))?;
        }
        Ok(())
    }

    fn verify_endpoint(
        &self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        index: usize,
        movement: &ReviewedMove,
    ) -> io::Result<()> {
        let endpoints = Endpoints::open(root, movement)?;
        if let Some(completed) = self.recorded.get(index) {
            endpoints.published(completed)?;
        } else if endpoints.pending()? != self.expected(edit, movement)? {
            return Err(io::Error::other(format!(
                "move source {:?} or its parent was replaced",
                movement.from
            )));
        }
        Ok(())
    }

    pub(super) fn verify(
        &self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        inputs: &PublicationInputs,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        if self.moved < edit.moves.len() {
            let storage = capture::storage(root)?;
            for movement in &edit.moves[self.moved..] {
                Endpoints::open(root, movement)?
                    .parent
                    .require_same_mount(&storage)?;
            }
        }
        self.verify_endpoints(root, edit)
            .map_err(|(_, error)| error)?;
        verify_inventory(root, edit, inputs, active)
    }

    pub(super) fn finish(
        mut self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        inputs: &mut PublicationInputs,
        active: &dyn Fn() -> bool,
        mut checkpoint: impl FnMut(&Progress) -> io::Result<()>,
        mut verify: impl FnMut(&PublicationInputs) -> io::Result<()>,
    ) -> io::Result<()> {
        for index in self.moved..edit.moves.len() {
            let movement = &edit.moves[index];
            let failed = |error: io::Error| move_failure(edit, index, "failed", error);
            super::super::workspace::check_active(active).map_err(failed)?;
            verify(inputs).map_err(failed)?;
            self.verify(root, edit, inputs, active).map_err(failed)?;
            let endpoints = Endpoints::open(root, movement).map_err(failed)?;
            let mut progress = Progress {
                transfer: None,
                completed: edit.files.len() + index,
                exchanging: None,
                move_identities: self.recorded.clone(),
                exchanged_move_sources: self.exchanges.clone(),
                capture: None,
            };
            let capture = Capture::new(root, &endpoints).map_err(failed)?;
            if capture.identity != self.expected(edit, movement).map_err(failed)? {
                capture.cleanup(root);
                return Err(failed(io::Error::other("move source was replaced")));
            }
            progress.capture = Some(capture.clone());
            let uncertain = |error| move_failure(edit, index, "unconfirmed", error);
            checkpoint(&progress).map_err(uncertain)?;
            capture
                .publish(root, edit, inputs, active, &mut progress, &mut checkpoint)
                .map_err(uncertain)?;
            self.recorded.push(capture.identity.clone());
            inputs.apply_move(movement);
            self.moved += 1;
            self.verify(root, edit, inputs, active).map_err(uncertain)?;
            progress.move_identities.push(capture.identity.clone());
            progress.completed += 1;
            progress.capture = None;
            checkpoint(&progress).map_err(uncertain)?;
            capture.cleanup(root);
            inputs.recheck_scope = true;
        }
        Ok(())
    }
}

fn move_failure(
    edit: &PreparedWorkspaceEdit,
    index: usize,
    current: &'static str,
    error: io::Error,
) -> io::Error {
    let report = super::describe(
        edit,
        |i| match i.cmp(&index) {
            std::cmp::Ordering::Less => "applied",
            std::cmp::Ordering::Equal => current,
            std::cmp::Ordering::Greater => "skipped",
        },
        |_| "applied",
    );
    io::Error::new(
        error.kind(),
        PublicationFailure {
            report: format!("{error}\n{report}"),
            may_have_written: current == "unconfirmed" || !edit.files.is_empty() || index != 0,
        },
    )
}
