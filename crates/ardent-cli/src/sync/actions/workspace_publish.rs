#[cfg(test)]
mod move_tests;
mod moves;
pub(crate) use moves::Identity as MoveIdentity;
pub(super) use moves::review_moves;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fmt, io};

use ardent_core::actions::ReviewedMove;
use ardent_core::{layout, structure};
use serde::{Deserialize, Serialize};

use super::workspace::{PreparedWorkspaceEdit, WorkspaceRevisions, WorkspaceSnapshot};
use crate::staging::Stage;
#[cfg(test)]
use crate::sync::Project;
use crate::sync::source_insertion::{
    Directory, FileIdentity, RecoveryRequired, Replacement, Target,
};
use crate::sync::views::transfer::Transfer;
use crate::sync::{source, source_insertion};

/// Files are published in the sorted order of the authenticated edit.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Progress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) transfer: Option<Transfer>,
    completed: usize,
    exchanging: Option<Exchange>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    move_identities: Vec<moves::Identity>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    exchanged_move_sources: BTreeMap<String, FileIdentity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capture: Option<moves::Capture>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    original: FileIdentity,
    candidate: FileIdentity,
    staged_path: PathBuf,
}

impl Exchange {
    // Capture the entry before checking it so a concurrent replacement cannot be deleted.
    fn retire(root: &Path, path: &Path, expected: FileIdentity, bytes: &[u8]) -> io::Result<()> {
        if !path.starts_with(Path::new(layout::ARDENT_DIR).join(layout::WORKSPACE_MOVES_DIR)) {
            return Ok(());
        }
        let invalid = || io::Error::other("Missing exchange stage");
        let parent = path.parent().ok_or_else(invalid)?;
        let name = path.file_name().ok_or_else(invalid)?;
        let dir = Directory::open(root, parent)?;
        let id = dir.file_id()?;
        let original = dir.open_entry(name)?;
        let storage = moves::storage(root)?;
        let base = storage.pinned_path()?;
        let stage = Stage::new(&base)?;
        let location = root
            .join(layout::ARDENT_DIR)
            .join(layout::WORKSPACE_MOVES_DIR)
            .join(stage.path().strip_prefix(&base).map_err(io::Error::other)?)
            .join(name);
        let captured = Directory::open(stage.path(), Path::new(""))?;
        dir.move_noreplace(name, &captured, name, &original)?;
        let verified = captured.open_entry(name).and_then(|saved| {
            Ok(FileIdentity::read(&saved)? == expected
                && source::read(
                    &saved,
                    saved.metadata()?.len(),
                    ardent_format::MAX_SOURCE_BYTES,
                )? == bytes)
        });
        if !matches!(verified, Ok(true)) {
            let location = if captured
                .open_entry(name)
                .and_then(|saved| captured.move_noreplace(name, &dir, name, &saved))
                .is_ok()
            {
                root.join(path)
            } else {
                stage.keep();
                location
            };
            return Err(io::Error::other(format!(
                "Exchange backup changed. Inspect {}",
                location.display()
            )));
        }
        drop(original);
        drop(captured);
        drop(dir);
        stage.close()?;
        Directory::remove_empty_stage(root, parent, id);
        Ok(())
    }

    fn candidate_path(&self) -> PathBuf {
        if self.staged_path.starts_with(layout::WORKSPACE_MOVES_DIR) {
            Path::new(layout::ARDENT_DIR).join(&self.staged_path)
        } else {
            // Earlier approvals recorded a path relative to the cache.
            Path::new(".ardent/cache/tmp").join(&self.staged_path)
        }
    }
}

impl Progress {
    pub(super) fn legacy() -> Self {
        Self::completed(usize::MAX)
    }

    fn completed(completed: usize) -> Self {
        Self {
            transfer: None,
            completed,
            exchanging: None,
            move_identities: Vec::new(),
            exchanged_move_sources: BTreeMap::new(),
            capture: None,
        }
    }

    fn inspection_failure(
        &self,
        edit: &PreparedWorkspaceEdit,
        error: io::Error,
        move_status: impl Fn(usize) -> &'static str,
        observed_file: impl Fn(&str) -> Option<&'static str>,
    ) -> io::Error {
        let files = edit
            .files
            .keys()
            .enumerate()
            .map(|(index, file)| {
                let status = observed_file(file).unwrap_or_else(|| {
                    if self.completed == usize::MAX
                        || (self.exchanging.is_some() && self.completed == index)
                    {
                        "unconfirmed"
                    } else if index < self.completed {
                        "applied (checkpointed)"
                    } else {
                        "skipped"
                    }
                });
                (file.as_str(), status)
            })
            .collect::<BTreeMap<_, _>>();
        let report = describe(edit, move_status, |file| {
            files.get(file).copied().unwrap_or("unconfirmed")
        });
        io::Error::new(
            error.kind(),
            PublicationFailure {
                report: format!("{error}\n{report}"),
                may_have_written: self.completed != 0
                    || self.exchanging.is_some()
                    || self.capture.is_some()
                    || !self.move_identities.is_empty(),
            },
        )
    }

    fn check_published(
        &self,
        index: usize,
        root: &Path,
        file: &std::fs::File,
        before: &[u8],
    ) -> io::Result<()> {
        if index < self.completed {
            return Ok(());
        }
        let Some(exchange) = self.exchanging.as_ref().filter(|_| index == self.completed) else {
            return Err(io::Error::other(
                "source already contains the proposed bytes before publication",
            ));
        };
        let displaced = Replacement::displaced_path(&exchange.candidate_path());
        let check = || {
            let saved = source_insertion::open_project_file(root, &displaced)?;
            Ok::<_, io::Error>(
                FileIdentity::read(file)? == exchange.candidate
                    && FileIdentity::read(&saved)? == exchange.original
                    && source::read(
                        &saved,
                        saved.metadata()?.len(),
                        ardent_format::MAX_SOURCE_BYTES,
                    )? == before,
            )
        };
        if !check().unwrap_or(false) {
            return Err(io::Error::other(format!(
                "Cannot verify the interrupted exchange. Inspect the displaced file at {} before withdrawing approval.",
                root.join(displaced).display()
            )));
        }
        Ok(())
    }

    fn check_original(&self, index: usize, root: &Path, file: &std::fs::File) -> io::Result<()> {
        if index < self.completed {
            return Err(io::Error::other(
                "cannot republish a restored original without fresh approval",
            ));
        }
        if index == self.completed
            && let Some(exchange) = &self.exchanging
        {
            // The original still at its destination and the candidate still in its stage prove
            // that the exchange never happened, even if a filesystem can recycle an inode.
            let staged = exchange.candidate_path();
            let candidate = source_insertion::open_project_file(root, &staged)
                .and_then(|file| FileIdentity::read(&file));
            if FileIdentity::read(file)? != exchange.original
                || !candidate.is_ok_and(|id| id == exchange.candidate)
            {
                return Err(io::Error::other(
                    "cannot verify that the interrupted exchange left the original untouched",
                ));
            }
        }
        Ok(())
    }
}

pub(crate) struct PublicationInputs {
    expected: WorkspaceRevisions,
    pub(super) started: bool,
    pub(super) recheck_scope: bool,
    pub(super) moved: usize,
}

#[derive(Debug)]
struct ChangedInputs {
    changed_files: BTreeSet<String>,
    settings: Vec<&'static str>,
}

impl fmt::Display for ChangedInputs {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Workspace changed before publication. Preview the action again.")?;
        for path in &self.changed_files {
            write!(formatter, "\nChanged source: {path:?}")?;
        }
        for input in &self.settings {
            write!(formatter, "\nChanged input: {input}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ChangedInputs {}

impl PublicationInputs {
    fn from_applied(edit: &PreparedWorkspaceEdit, applied: &BTreeSet<&str>) -> Self {
        let mut expected = edit.revisions.clone();
        for &file in applied {
            expected.files.insert(
                file.to_owned(),
                structure::content_hash(&edit.files[file].after),
            );
        }
        Self {
            expected,
            started: !applied.is_empty(),
            recheck_scope: false,
            moved: 0,
        }
    }

    fn apply_move(&mut self, movement: &ReviewedMove) {
        self.expected.files = std::mem::take(&mut self.expected.files)
            .into_iter()
            .map(|(path, revision)| {
                (
                    moves::published_path(&path, std::slice::from_ref(movement)),
                    revision,
                )
            })
            .collect();
        self.started = true;
        self.moved += 1;
    }

    pub(super) fn verify_snapshot(&self, snapshot: &WorkspaceSnapshot) -> io::Result<()> {
        verify_revisions(&self.expected, &snapshot.revisions())
    }

    #[cfg(test)]
    fn verify(
        &self,
        project: &Project,
        resolver_revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let snapshot = WorkspaceSnapshot::capture(project, resolver_revision, active)?;
        self.verify_snapshot(&snapshot)
    }
}

pub(super) fn verify_revisions(
    expected: &WorkspaceRevisions,
    current: &WorkspaceRevisions,
) -> io::Result<()> {
    if expected == current {
        return Ok(());
    }
    let changed_files = expected
        .files
        .keys()
        .chain(current.files.keys())
        .filter(|path| expected.files.get(*path) != current.files.get(*path))
        .cloned()
        .collect();
    let settings = [
        ("resolver settings", expected.resolver != current.resolver),
        (
            "project configuration",
            expected.project_settings != current.project_settings,
        ),
        (
            "user configuration",
            expected.user_settings != current.user_settings,
        ),
    ]
    .into_iter()
    .filter_map(|(label, changed)| changed.then_some(label))
    .collect();
    Err(io::Error::other(ChangedInputs {
        changed_files,
        settings,
    }))
}

/// Publish under the caller's project lock after it verifies grants and resolution inputs.
pub(super) fn publish(
    root: &Path,
    edit: &PreparedWorkspaceEdit,
    active: &dyn Fn() -> bool,
    checkpoint: impl FnMut(&Progress) -> io::Result<()>,
    verify_before_write: impl FnMut(&PublicationInputs) -> io::Result<()>,
) -> io::Result<()> {
    let publication = ApprovedPublication::inspect(root, edit, &Progress::default(), active)?;
    publication.finish(active, checkpoint, verify_before_write)
}

struct Applied<'a> {
    files: BTreeSet<&'a str>,
    moves: usize,
}

impl Applied<'_> {
    fn move_status(&self, index: usize) -> &'static str {
        if index < self.moves {
            "applied"
        } else {
            "skipped"
        }
    }

    fn any(&self) -> bool {
        self.moves != 0 || !self.files.is_empty()
    }
}

/// The caller must authenticate the retained approval and hold the project lock through finish.
pub(super) struct ApprovedPublication<'a> {
    root: &'a Path,
    edit: &'a PreparedWorkspaceEdit,
    applied: Applied<'a>,
    conflicts: BTreeMap<&'a str, io::Error>,
    moves: moves::State,
    interrupted: Option<(usize, Exchange)>,
}

impl<'a> ApprovedPublication<'a> {
    pub(super) fn inspect(
        root: &'a Path,
        edit: &'a PreparedWorkspaceEdit,
        progress: &Progress,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        let moves = moves::State::inspect(root, edit, progress).map_err(|(failed, error)| {
            progress.inspection_failure(
                edit,
                error,
                |index| {
                    let Some(failed) = failed else {
                        return "unconfirmed";
                    };
                    if index == failed {
                        if index < progress.move_identities.len() {
                            "unconfirmed"
                        } else {
                            "failed"
                        }
                    } else if index >= progress.move_identities.len() {
                        "skipped"
                    } else if index < failed {
                        "applied"
                    } else {
                        "applied (checkpointed)"
                    }
                },
                |_| None,
            )
        })?;
        let mut applied = Applied {
            files: BTreeSet::new(),
            moves: moves.moved,
        };
        let mut conflicts = BTreeMap::new();
        for (index, (path, change)) in edit.files.iter().enumerate() {
            if !active() {
                let error = io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Workspace publication cancelled",
                );
                return Err(progress.inspection_failure(
                    edit,
                    error,
                    |index| applied.move_status(index),
                    |file| {
                        if file >= path.as_str() {
                            None
                        } else if conflicts.contains_key(file) {
                            Some("failed")
                        } else if applied.files.contains(file) {
                            Some("applied")
                        } else {
                            Some("skipped")
                        }
                    },
                ));
            }
            let actual_path = moves::published_path(path, &edit.moves[..moves.moved]);
            let read = source_insertion::open_project_file(root, Path::new(&actual_path)).and_then(
                |file| {
                    let size = file.metadata()?.len();
                    let bytes = source::read(&file, size, ardent_format::MAX_SOURCE_BYTES)?;
                    if change.before != change.after {
                        if bytes == change.after {
                            progress.check_published(index, root, &file, &change.before)?;
                        } else if bytes == change.before {
                            progress.check_original(index, root, &file)?;
                        }
                    }
                    Ok(bytes)
                },
            );
            match read {
                Ok(bytes) if bytes == change.after => {
                    applied.files.insert(path.as_str());
                }
                Ok(bytes) if bytes == change.before => {}
                Ok(_) => {
                    conflicts.insert(
                        path.as_str(),
                        io::Error::other("source differs from both reviewed versions"),
                    );
                }
                Err(error) => {
                    conflicts.insert(path.as_str(), error);
                }
            }
        }
        Ok(Self {
            root,
            edit,
            applied,
            conflicts,
            moves,
            interrupted: progress
                .exchanging
                .clone()
                .map(|exchange| (progress.completed, exchange)),
        })
    }

    pub(super) fn finish(
        self,
        active: &dyn Fn() -> bool,
        mut checkpoint: impl FnMut(&Progress) -> io::Result<()>,
        mut verify_before_write: impl FnMut(&PublicationInputs) -> io::Result<()>,
    ) -> io::Result<()> {
        let Self {
            root,
            edit,
            mut applied,
            conflicts,
            mut moves,
            interrupted,
        } = self;
        reject_conflicts(edit, &applied, &conflicts)?;
        let mut inputs = PublicationInputs::from_applied(edit, &applied.files);
        for movement in &edit.moves[..moves.moved] {
            inputs.apply_move(movement);
        }
        moves
            .verify(root, edit, &inputs, active)
            .map_err(|error| failure(edit, &applied, None, error))?;
        let resuming = applied.any();
        if resuming {
            if applied.files.len() != edit.files.len() {
                verify_before_write(&inputs)
                    .map_err(|error| failure(edit, &applied, None, error))?;
            }
            sync_applied(root, edit, &applied, active)?;
        }
        if let Some((index, exchange)) = interrupted
            && let Some((path, change)) = edit.files.iter().nth(index)
        {
            let published = applied.files.contains(path.as_str());
            let candidate = exchange.candidate_path();
            let (backup, identity, bytes) = if published {
                (
                    Replacement::displaced_path(&candidate),
                    exchange.original,
                    &change.before,
                )
            } else {
                (candidate, exchange.candidate, &change.after)
            };
            // Only retire the evidence after its completion checkpoint is durable.
            checkpoint(&Progress {
                exchanged_move_sources: moves.exchanges.clone(),
                ..Progress::completed(index + usize::from(published))
            })
            .and_then(|()| Exchange::retire(root, &backup, identity, bytes))
            .map_err(|error| failure(edit, &applied, None, error))?;
        }
        if applied.files.len() == edit.files.len() {
            inputs.recheck_scope = true;
            return moves.finish(
                root,
                edit,
                &mut inputs,
                active,
                checkpoint,
                verify_before_write,
            );
        }
        let metadata = Directory::open(root, Path::new(layout::ARDENT_DIR))?;
        layout::create_dir(&metadata.pinned_path()?, "cache/tmp")?;
        let cache = Directory::open(root, Path::new(".ardent/cache/tmp"))?;
        let staging_parent = cache.pinned_path()?;
        let storage = moves::storage(root)?;
        cache.require_same_mount(&storage)?;
        let mut staged = Vec::with_capacity(edit.files.len() - applied.files.len());
        for (index, (file, change)) in edit.files.iter().enumerate() {
            if applied.files.contains(file.as_str()) {
                continue;
            }
            check_active(edit, &applied, active)?;
            let failed = |error| failure(edit, &applied, Some(file), error);
            let target = Target::open(root, Path::new(file), &change.before).map_err(failed)?;
            if let Some(reviewed) = edit.move_sources.get(file)
                && target.identity().map_err(failed)? != reviewed.entry
            {
                return Err(failed(io::Error::other("move source was replaced")));
            }
            let replacement = target
                .stage_in(&change.after, &staging_parent)
                .map_err(failed)?;
            staged.push((index, file.as_str(), change, target, replacement));
        }
        for (_, file, change, target, _) in &staged {
            target
                .verify(&change.before)
                .map_err(|error| failure(edit, &applied, Some(file), error))?;
        }
        for (pending, (index, file, change, target, replacement)) in staged.into_iter().enumerate()
        {
            check_active(edit, &applied, active)?;
            let failed = |error| failure(edit, &applied, Some(file), error);
            let replacement = replacement.retain_for_exchange(&storage).map_err(failed)?;
            inputs.recheck_scope = resuming || pending == 0;
            verify_before_write(&inputs).map_err(|error| failure(edit, &applied, None, error))?;
            moves
                .verify(root, edit, &inputs, active)
                .map_err(|error| failure(edit, &applied, None, error))?;
            let candidate = replacement.identity;
            let exchange = Exchange {
                original: target.identity().map_err(failed)?,
                candidate: replacement.identity,
                staged_path: Path::new(layout::WORKSPACE_MOVES_DIR).join(
                    replacement
                        .durable_candidate(&storage.pinned_path().map_err(failed)?)
                        .map_err(failed)?,
                ),
            };
            let intent = Progress {
                transfer: None,
                completed: index,
                exchanging: Some(exchange),
                move_identities: Vec::new(),
                exchanged_move_sources: moves.exchanges.clone(),
                capture: None,
            };
            let displaced =
                match replacement
                    .publish_checked_retained(&target, &change.before, || checkpoint(&intent))
                {
                    Ok(displaced) => displaced,
                    Err(error) => {
                        if !error.get_ref().is_some_and(|e| e.is::<RecoveryRequired>()) {
                            checkpoint(&Progress {
                                exchanged_move_sources: moves.exchanges.clone(),
                                ..Progress::completed(index)
                            })
                            .map_err(failed)?;
                        }
                        return Err(failed(error));
                    }
                };
            inputs.started = true;
            applied.files.insert(file);
            if edit.move_sources.contains_key(file) {
                moves.exchanges.insert(file.to_owned(), candidate);
            }
            inputs
                .expected
                .files
                .insert(file.to_owned(), structure::content_hash(&change.after));
            let complete = target
                .sync_parent()
                .and_then(|()| layout::sync_dir(displaced.path()))
                .and_then(|()| {
                    checkpoint(&Progress {
                        exchanged_move_sources: moves.exchanges.clone(),
                        ..Progress::completed(index + 1)
                    })
                });
            if let Err(error) = complete {
                displaced.keep();
                return Err(failure(edit, &applied, None, error));
            }
        }
        inputs.recheck_scope = resuming;
        moves.finish(
            root,
            edit,
            &mut inputs,
            active,
            checkpoint,
            verify_before_write,
        )
    }
}

#[derive(Debug)]
struct PublicationFailure {
    report: String,
    may_have_written: bool,
}

impl fmt::Display for PublicationFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.report)?;
        if self.may_have_written {
            formatter.write_str("\nRun ardent sync to recover the workspace edit.")?;
        }
        Ok(())
    }
}

impl std::error::Error for PublicationFailure {}

pub(crate) fn may_have_written(error: &io::Error) -> bool {
    error
        .get_ref()
        .and_then(|e| e.downcast_ref::<PublicationFailure>())
        .is_some_and(|e| e.may_have_written)
}

fn reject_conflicts(
    edit: &PreparedWorkspaceEdit,
    applied: &Applied<'_>,
    conflicts: &BTreeMap<&str, io::Error>,
) -> io::Result<()> {
    if conflicts.is_empty() {
        return Ok(());
    }
    let reasons = conflicts
        .iter()
        .map(|(file, error)| format!("{file}: {error}"))
        .collect::<Vec<_>>()
        .join("\n");
    let report = describe(
        edit,
        |index| applied.move_status(index),
        |file| {
            if conflicts.contains_key(file) {
                "failed"
            } else if applied.files.contains(file) {
                "applied"
            } else {
                "skipped"
            }
        },
    );
    Err(io::Error::other(PublicationFailure {
        report: format!("{reasons}\n{report}"),
        may_have_written: applied.any(),
    }))
}

fn sync_applied(
    root: &Path,
    edit: &PreparedWorkspaceEdit,
    applied: &Applied<'_>,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    // Recovery may follow a replacement that completed immediately before the directory flush.
    for &file in &applied.files {
        check_active(edit, applied, active)?;
        let actual_path = moves::published_path(file, &edit.moves[..applied.moves]);
        let path = Path::new(&actual_path);
        let flush = || {
            let current = source_insertion::open_project_file(root, path)?;
            let bytes = source::read(
                &current,
                current.metadata()?.len(),
                ardent_format::MAX_SOURCE_BYTES,
            )?;
            if bytes != edit.files[file].after {
                return Err(io::Error::other(ChangedInputs {
                    changed_files: BTreeSet::from([file.to_owned()]),
                    settings: Vec::new(),
                }));
            }
            let parent = path
                .parent()
                .ok_or_else(|| io::Error::other("missing source directory"))?;
            let dir = Directory::open(root, parent)?;
            layout::sync_dir(&dir.pinned_path()?)
        };
        flush().map_err(|error| failure(edit, applied, None, error))?;
    }
    Ok(())
}

fn check_active(
    edit: &PreparedWorkspaceEdit,
    applied: &Applied<'_>,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    if active() {
        Ok(())
    } else {
        Err(failure(
            edit,
            applied,
            None,
            io::Error::new(
                io::ErrorKind::Interrupted,
                "Workspace publication cancelled",
            ),
        ))
    }
}

fn failure(
    edit: &PreparedWorkspaceEdit,
    applied: &Applied<'_>,
    failed: Option<&str>,
    error: io::Error,
) -> io::Error {
    let uncertain = error.get_ref().is_some_and(|e| e.is::<RecoveryRequired>());
    let changed = error
        .get_ref()
        .and_then(|e| e.downcast_ref::<ChangedInputs>());
    let report = describe(
        edit,
        |index| applied.move_status(index),
        |file| {
            if changed.is_some_and(|inputs| inputs.changed_files.contains(file)) {
                "failed"
            } else if applied.files.contains(file) {
                "applied"
            } else if Some(file) == failed {
                if uncertain {
                    "failed (inspect recovery files)"
                } else {
                    "failed"
                }
            } else {
                "skipped"
            }
        },
    );
    io::Error::new(
        error.kind(),
        PublicationFailure {
            report: format!("{error}\n{report}"),
            may_have_written: uncertain || applied.any(),
        },
    )
}

pub(crate) fn applied_summary(edit: &PreparedWorkspaceEdit) -> String {
    describe(edit, |_| "applied", |_| "applied")
}

fn describe(
    edit: &PreparedWorkspaceEdit,
    move_status: impl Fn(usize) -> &'static str,
    status: impl Fn(&str) -> &'static str,
) -> String {
    edit.replacements
        .iter()
        .map(|r| format!("{} {}:{}:{}", status(&r.file), r.file, r.line, r.column))
        .chain(edit.moves.iter().enumerate().map(|(index, movement)| {
            format!(
                "{} move {} → {}",
                move_status(index),
                movement.from,
                movement.to
            )
        }))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use ardent_core::actions::ReviewedReplacement;

    use super::*;
    use crate::sync::actions::workspace::{WorkspaceFile, WorkspaceRevisions};

    fn fixture() -> io::Result<(tempfile::TempDir, PreparedWorkspaceEdit)> {
        let dir = tempfile::tempdir()?;
        fs::create_dir(dir.path().join(".ardent"))?;
        let mut files = BTreeMap::new();
        let mut replacements = Vec::new();
        for file in ["a.rs", "b.rs", "c.rs"] {
            let before = b"old".to_vec();
            let after = b"new".to_vec();
            fs::write(dir.path().join(file), &before)?;
            replacements.push(ReviewedReplacement::from_range(
                file,
                None,
                &before,
                0..3,
                "new",
            )?);
            files.insert(file.to_owned(), WorkspaceFile { before, after });
        }
        Ok((
            dir,
            PreparedWorkspaceEdit {
                transfer: Default::default(),
                semantic_digest: None,
                notes: Vec::new(),
                result_path: "a.rs#new".into(),
                files,
                moves: Vec::new(),
                move_directories: Default::default(),
                move_sources: Default::default(),
                replacements,
                revisions: WorkspaceRevisions {
                    files: BTreeMap::new(),
                    resolver: String::new(),
                    project_settings: String::new(),
                    user_settings: None,
                },
            },
        ))
    }

    #[test]
    fn stale_last_target_rejects_all_writes() -> io::Result<()> {
        let (dir, edit) = fixture()?;
        fs::write(dir.path().join("c.rs"), b"external")?;
        let error =
            publish(dir.path(), &edit, &|| true, |_| Ok(()), |_| Ok(())).expect_err("stale target");
        assert!(!may_have_written(&error));
        assert!(error.to_string().contains("failed c.rs:1:1"));
        assert!(error.to_string().contains("skipped a.rs:1:1"));
        assert_eq!(fs::read(dir.path().join("a.rs"))?, b"old");
        assert_eq!(fs::read(dir.path().join("c.rs"))?, b"external");
        Ok(())
    }

    #[test]
    fn intervening_edit_reports_each_location_and_preserves_external_bytes() -> io::Result<()> {
        let (dir, edit) = fixture()?;
        let first = dir.path().join("a.rs");
        let second = dir.path().join("b.rs");
        let active = || {
            if fs::read(&first).is_ok_and(|bytes| bytes == b"new") {
                fs::write(&second, b"external").expect("write fixture");
            }
            true
        };
        let error = publish(dir.path(), &edit, &active, |_| Ok(()), |_| Ok(()))
            .expect_err("partial publication");
        assert!(
            error
                .to_string()
                .contains("applied a.rs:1:1\nfailed b.rs:1:1\nskipped c.rs:1:1")
        );
        assert_eq!(fs::read(&first)?, b"new");
        assert_eq!(fs::read(&second)?, b"external");
        assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        Ok(())
    }

    pub(super) fn project_fixture()
    -> io::Result<(tempfile::TempDir, PreparedWorkspaceEdit, Project)> {
        let (dir, mut edit) = fixture()?;
        fs::write(dir.path().join(".ardent/config.yaml"), "schema: 1\n")?;
        let project = Project::new(dir.path());
        edit.revisions = WorkspaceSnapshot::capture(&project, "resolver", &|| true)?.revisions();
        Ok((dir, edit, project))
    }

    #[test]
    fn recovers_twice_at_every_file_boundary_without_replacing_completed_files() -> io::Result<()> {
        for boundary in 0..=3 {
            let (dir, edit, project) = project_fixture()?;
            let mut count = 0;
            let mut progress = Progress::default();
            let result = publish(
                dir.path(),
                &edit,
                &|| true,
                |p| {
                    progress = p.clone();
                    Ok(())
                },
                |inputs| {
                    inputs.verify(&project, "resolver", &|| true)?;
                    if count == boundary {
                        return Err(io::Error::other("interrupted at a file boundary"));
                    }
                    count += 1;
                    Ok(())
                },
            );
            assert_eq!(result.is_ok(), boundary == edit.files.len());
            assert_eq!(count, boundary);
            for (index, path) in edit.files.keys().enumerate() {
                let expected = if index < boundary { b"new" } else { b"old" };
                assert_eq!(fs::read(dir.path().join(path))?, expected);
            }
            for completed in [boundary, edit.files.len()] {
                let mut unchanged = Vec::new();
                for path in edit.files.keys().take(completed) {
                    let file = fs::File::open(dir.path().join(path))?;
                    unchanged.push((path, file));
                }
                ApprovedPublication::inspect(dir.path(), &edit, &progress, &|| true)?.finish(
                    &|| true,
                    |p| {
                        progress = p.clone();
                        Ok(())
                    },
                    |inputs| inputs.verify(&project, "resolver", &|| true),
                )?;
                for (path, file) in unchanged {
                    let current = fs::File::open(dir.path().join(path))?;
                    assert!(FileIdentity::read(&file)? == FileIdentity::read(&current)?);
                }
                for path in edit.files.keys() {
                    assert_eq!(fs::read(dir.path().join(path))?, b"new");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_crash_before_exchange_resumes_only_while_the_original_and_candidate_are_in_place()
    -> io::Result<()> {
        let (dir, edit) = fixture()?;
        let root = dir.path();
        let cache = layout::create_dir(&root.join(layout::ARDENT_DIR), "cache/tmp")?;
        let target = Target::open(root, Path::new("a.rs"), b"old")?;
        let staged = target.stage_in(b"new", &cache)?;
        let progress = Progress {
            transfer: None,
            move_identities: Vec::new(),
            exchanged_move_sources: BTreeMap::new(),
            capture: None,
            completed: 0,
            exchanging: Some(Exchange {
                original: target.identity()?,
                candidate: staged.identity,
                staged_path: staged.durable_candidate(&cache)?,
            }),
        };
        ApprovedPublication::inspect(root, &edit, &progress, &|| true)?.finish(
            &|| true,
            |_| Ok(()),
            |_| Ok(()),
        )?;
        assert_eq!(fs::read(root.join("a.rs"))?, b"new");
        Ok(())
    }

    #[test]
    fn lost_cache_after_exchange_preserves_recovery_evidence() -> io::Result<()> {
        let (dir, edit) = fixture()?;
        let root = dir.path();
        let mut intent = None;
        let error = publish(
            root,
            &edit,
            &|| true,
            |progress| {
                if progress.exchanging.is_none() {
                    return Err(io::Error::other("lost first completion checkpoint"));
                }
                intent = Some(progress.clone());
                Ok(())
            },
            |_| Ok(()),
        )
        .expect_err("interrupted exchange");
        assert!(may_have_written(&error));
        assert_eq!(fs::read(root.join("a.rs"))?, b"new");
        assert_eq!(fs::read(root.join("b.rs"))?, b"old");
        fs::remove_dir_all(root.join(".ardent/cache"))?;
        let progress = intent.expect("exchange intent");
        ApprovedPublication::inspect(root, &edit, &progress, &|| true)?.finish(
            &|| true,
            |_| Ok(()),
            |_| Ok(()),
        )?;
        for file in edit.files.keys() {
            assert_eq!(fs::read(root.join(file))?, b"new");
        }
        Ok(())
    }

    #[test]
    fn a_crash_after_exchange_preserves_an_undo_even_before_the_completed_checkpoint()
    -> io::Result<()> {
        for undo_by_rename in [false, true] {
            let (dir, edit) = fixture()?;
            let root = dir.path();
            let mut intent = None;
            let error = publish(
                root,
                &edit,
                &|| true,
                |progress| {
                    if progress.exchanging.is_some() {
                        intent = Some(progress.clone());
                        Ok(())
                    } else {
                        Err(io::Error::other(
                            "simulated failure to persist completed position",
                        ))
                    }
                },
                |_| Ok(()),
            )
            .expect_err("first file published");
            assert!(may_have_written(&error));
            let path = root.join("a.rs");
            assert_eq!(fs::read(&path)?, b"new");
            if undo_by_rename {
                let restored = root.join("restored");
                fs::write(&restored, b"old")?;
                fs::rename(restored, &path)?;
            } else {
                fs::write(&path, b"old")?;
            }
            let progress = intent.expect("durable exchange intent");
            let error = ApprovedPublication::inspect(root, &edit, &progress, &|| true)?
                .finish(&|| true, |_| Ok(()), |_| Ok(()))
                .expect_err("undo must survive recovery");
            assert!(error.to_string().contains("failed a.rs:1:1"));
            assert_eq!(fs::read(path)?, b"old");
            assert_eq!(fs::read(root.join("b.rs"))?, b"old");
        }
        Ok(())
    }

    #[test]
    fn recovery_preserves_a_backup_changed_during_the_final_checkpoint() -> io::Result<()> {
        let (dir, edit) = fixture()?;
        let root = dir.path();
        let mut last = Progress::default();
        publish(
            root,
            &edit,
            &|| true,
            |progress| {
                if progress.completed == edit.files.len() {
                    return Err(io::Error::other("lost final checkpoint"));
                }
                last = progress.clone();
                Ok(())
            },
            |_| Ok(()),
        )
        .expect_err("missing checkpoint");
        let exchange = last.exchanging.as_ref().expect("pending exchange");
        let backup = root.join(Replacement::displaced_path(&exchange.candidate_path()));
        let interrupted = ApprovedPublication::inspect(root, &edit, &last, &|| true)?;
        let error = interrupted
            .finish(&|| true, |_| fs::write(&backup, b"external"), |_| Ok(()))
            .expect_err("changed backup");
        assert!(error.to_string().contains("backup changed"), "{error}");
        assert_eq!(fs::read(backup)?, b"external");
        Ok(())
    }

    #[test]
    fn recovery_verifies_both_sides_of_an_interrupted_final_exchange() -> io::Result<()> {
        for displaced_write in [None, Some(b"external".as_slice()), Some(b"old".as_slice())] {
            let (dir, edit) = fixture()?;
            let root = dir.path();
            let mut last_intent = None;
            let error = publish(
                root,
                &edit,
                &|| true,
                |progress| {
                    if progress.completed == edit.files.len() {
                        return Err(io::Error::other("lost final checkpoint"));
                    }
                    last_intent = Some(progress.clone());
                    Ok(())
                },
                |_| Ok(()),
            )
            .expect_err("final exchange remains in flight");
            assert!(may_have_written(&error));
            let progress = last_intent.expect("final intent");
            let exchange = progress.exchanging.as_ref().expect("exchange");
            let backup = root.join(Replacement::displaced_path(&exchange.candidate_path()));
            if let Some(bytes) = displaced_write {
                if bytes == b"old" {
                    // Identical bytes from an editor's replacement still belong to a different file.
                    let editor = root.join("editor");
                    fs::write(&editor, bytes)?;
                    fs::rename(editor, &backup)?;
                } else {
                    fs::write(&backup, bytes)?;
                }
            }
            let published = ApprovedPublication::inspect(root, &edit, &progress, &|| true)?;
            let result = published.finish(
                &|| true,
                |_| Ok(()),
                |_| Err(io::Error::other("all approved writes reached disk")),
            );
            if let Some(bytes) = displaced_write {
                let error = result
                    .expect_err("the editor's displaced version must be kept")
                    .to_string();
                assert!(
                    error.contains("failed c.rs:1:1") && error.contains(&*backup.to_string_lossy()),
                    "{error}"
                );
                assert_eq!(fs::read(&backup)?, bytes);
            } else {
                result?;
                assert!(!backup.exists());
                assert_eq!(
                    fs::read_dir(
                        root.join(layout::ARDENT_DIR)
                            .join(layout::WORKSPACE_MOVES_DIR)
                    )?
                    .count(),
                    0
                );
            }
            assert_eq!(fs::read(root.join("c.rs"))?, b"new");
        }
        Ok(())
    }

    #[test]
    fn recovery_finishes_with_orphaned_cache_stages_and_settles_without_a_new_grant()
    -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        let root = dir.path();
        let cache = layout::create_dir(&root.join(layout::ARDENT_DIR), "cache/tmp")?;
        let abandoned = crate::staging::Stage::new(&cache)?;
        fs::write(abandoned.path().join("candidate"), "displaced original")?;
        abandoned.keep();
        fs::write(root.join("a.rs"), "new")?;
        ApprovedPublication::inspect(root, &edit, &Progress::completed(1), &|| true)?.finish(
            &|| true,
            |_| Ok(()),
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )?;
        ApprovedPublication::inspect(root, &edit, &Progress::completed(edit.files.len()), &|| {
            true
        })?
        .finish(
            &|| true,
            |_| Ok(()),
            |_| Err(io::Error::other("grant no longer exists")),
        )?;
        for file in edit.files.keys() {
            assert_eq!(fs::read(root.join(file))?, b"new");
        }
        Ok(())
    }

    #[test]
    fn recovery_preserves_intervening_edits_and_reports_each_location() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        fs::write(dir.path().join("a.rs"), "my edit")?;
        fs::write(dir.path().join("b.rs"), "new")?;
        for _ in 0..2 {
            let error =
                ApprovedPublication::inspect(dir.path(), &edit, &Progress::completed(2), &|| true)?
                    .finish(
                        &|| true,
                        |_| Ok(()),
                        |inputs| inputs.verify(&project, "resolver", &|| true),
                    )
                    .expect_err("conflicting source");
            assert!(
                error
                    .to_string()
                    .contains("failed a.rs:1:1\napplied b.rs:1:1\nskipped c.rs:1:1")
            );
            assert_eq!(fs::read(dir.path().join("a.rs"))?, b"my edit");
            assert_eq!(fs::read(dir.path().join("b.rs"))?, b"new");
            assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        }
        Ok(())
    }

    #[test]
    fn recovery_reports_an_output_changed_after_inspection() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        fs::write(dir.path().join("a.rs"), "new")?;
        let publication =
            ApprovedPublication::inspect(dir.path(), &edit, &Progress::completed(1), &|| true)?;
        fs::write(dir.path().join("a.rs"), "subsequent edit")?;
        let error = publication
            .finish(
                &|| true,
                |_| Ok(()),
                |inputs| inputs.verify(&project, "resolver", &|| true),
            )
            .expect_err("previously published file was edited");
        assert!(
            error
                .to_string()
                .contains("failed a.rs:1:1\nskipped b.rs:1:1\nskipped c.rs:1:1")
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, b"subsequent edit");
        assert_eq!(fs::read(dir.path().join("b.rs"))?, b"old");
        Ok(())
    }

    #[test]
    fn recovery_rechecks_new_callers_and_revoked_permission() -> io::Result<()> {
        for permission_revoked in [false, true] {
            let (dir, edit, project) = project_fixture()?;
            fs::write(dir.path().join("a.rs"), "new")?;
            if !permission_revoked {
                fs::write(dir.path().join("caller.rs"), "new caller")?;
            }
            let error =
                ApprovedPublication::inspect(dir.path(), &edit, &Progress::completed(1), &|| true)?
                    .finish(
                        &|| true,
                        |_| Ok(()),
                        |inputs| {
                            inputs.verify(&project, "resolver", &|| true)?;
                            if permission_revoked {
                                return Err(io::Error::other("permission revoked"));
                            }
                            Ok(())
                        },
                    )
                    .expect_err("changed resolution inputs or permissions");
            let message = error.to_string();
            assert!(message.contains(if permission_revoked {
                "permission revoked"
            } else {
                "Workspace changed"
            }));
            assert!(message.contains("applied a.rs:1:1\nskipped b.rs:1:1\nskipped c.rs:1:1"));
            assert_eq!(fs::read(dir.path().join("a.rs"))?, b"new");
            assert_eq!(fs::read(dir.path().join("b.rs"))?, b"old");
            assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        }
        Ok(())
    }

    #[test]
    fn fresh_publication_rejects_an_external_after_image() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        fs::write(dir.path().join("b.rs"), "new")?;
        let error = publish(
            dir.path(),
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| inputs.verify(&project, "resolver", &|| true),
        )
        .expect_err("fresh approval requires original bytes");
        assert!(
            error
                .to_string()
                .contains("skipped a.rs:1:1\nfailed b.rs:1:1\nskipped c.rs:1:1")
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, b"old");
        assert_eq!(fs::read(dir.path().join("b.rs"))?, b"new");
        assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        Ok(())
    }

    #[test]
    fn recomputes_resolution_inputs_after_staging_before_the_first_write() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        let error = publish(
            dir.path(),
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| {
                let metadata = dir.path().join(layout::ARDENT_DIR);
                assert_eq!(fs::read_dir(metadata.join("cache/tmp"))?.count(), 2);
                assert_eq!(
                    fs::read_dir(metadata.join(layout::WORKSPACE_MOVES_DIR))?.count(),
                    1
                );
                fs::create_dir(dir.path().join(".ardent-independent"))?;
                fs::write(
                    dir.path().join(".ardent-independent/candidate"),
                    "a new caller",
                )?;
                inputs.verify(&project, "resolver", &|| true)
            },
        )
        .expect_err("added resolution input");
        assert!(error.to_string().contains("Workspace changed"));
        for path in edit.files.keys() {
            assert_eq!(fs::read(dir.path().join(path))?, b"old");
        }
        Ok(())
    }

    #[test]
    fn rechecks_write_scope_after_staging() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        let error = publish(
            dir.path(),
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| {
                fs::write(
                    dir.path().join(".ardent/config.yaml"),
                    "schema: 1\nexclude: [c.rs]\n",
                )?;
                inputs.verify(&project, "resolver", &|| true)
            },
        )
        .expect_err("revoked write scope");
        assert!(error.to_string().contains("Workspace changed"));
        for path in edit.files.keys() {
            assert_eq!(fs::read(dir.path().join(path))?, b"old");
        }
        Ok(())
    }

    #[test]
    fn manifest_conflict_reports_the_changed_pending_target() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        let mut writes = 0;
        let error = publish(
            dir.path(),
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| {
                if writes == 1 {
                    fs::write(dir.path().join("b.rs"), "intervening edit")?;
                }
                inputs.verify(&project, "resolver", &|| true)?;
                writes += 1;
                Ok(())
            },
        )
        .expect_err("pending target changed during publication");
        assert!(may_have_written(&error));
        assert!(
            error
                .to_string()
                .contains("applied a.rs:1:1\nfailed b.rs:1:1\nskipped c.rs:1:1")
        );
        assert_eq!(fs::read(dir.path().join("a.rs"))?, b"new");
        assert_eq!(fs::read(dir.path().join("b.rs"))?, b"intervening edit");
        assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        Ok(())
    }

    #[test]
    fn accepts_its_own_writes_and_stops_when_a_caller_appears_between_files() -> io::Result<()> {
        let (dir, edit, project) = project_fixture()?;
        let mut writes = 0;
        let error = publish(
            dir.path(),
            &edit,
            &|| true,
            |_| Ok(()),
            |inputs| {
                if writes == 2 {
                    fs::write(dir.path().join("further.rs"), "a new caller")?;
                }
                inputs.verify(&project, "resolver", &|| true)?;
                writes += 1;
                Ok(())
            },
        )
        .expect_err("new caller during publication");
        let error = error.to_string();
        assert!(error.contains("applied a.rs:1:1"));
        assert!(error.contains("applied b.rs:1:1"));
        assert!(error.contains("skipped c.rs:1:1"));
        assert_eq!(fs::read(dir.path().join("c.rs"))?, b"old");
        Ok(())
    }
}
