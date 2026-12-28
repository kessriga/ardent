//! The exact authored files selected by heading reconciliation, including both ends of a move.
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::{config, layout, structure};
use serde::{Deserialize, Serialize};

use super::files::{at_path, conflict, valid_view_path};
use super::{CheckedView, Files, Plan, files, parse_view};
use crate::sync::actions::TagRevisions;
use crate::sync::settings;
use crate::sync::source_insertion::{Directory, Replacement, Target};
use crate::sync::views::read_regular;

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
pub(in crate::sync::views) struct Publication(BTreeMap<PathBuf, Change>);

#[derive(Clone, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Contents {
    hash: String,
    text: String,
}

impl Contents {
    fn new(text: String) -> Self {
        Self {
            hash: structure::content_hash(text.as_bytes()),
            text,
        }
    }
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    #[serde(deserialize_with = "Option::deserialize")]
    before: Option<String>,
    #[serde(deserialize_with = "Option::deserialize")]
    after: Option<Contents>,
    // A view that both receives and sends entries must keep its originals until all arrivals are safe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    merged: Option<Contents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    donor: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    destinations: BTreeSet<PathBuf>,
}

fn current(dir: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    match read_regular(dir, path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(at_path(path, error)),
    }
}

// A previous attempt may have removed the view and pruned its empty directories before flushing.
fn sync_parent(
    dir: &Path,
    path: &Path,
    sync: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    for parent in path.ancestors().skip(1) {
        match Directory::open(dir, parent) {
            Ok(directory) => return sync(&directory.pinned_path()?),
            Err(error) if error.kind() == io::ErrorKind::NotFound && parent != Path::new("") => {}
            Err(error) => return Err(error),
        }
    }
    Err(conflict(path))
}

impl Publication {
    pub(super) fn prepare(
        files: &Files,
        plan: &Plan,
        results: BTreeMap<&Path, CheckedView<'_>>,
        config: Option<(&str, &str)>,
    ) -> io::Result<Self> {
        let mut writes = BTreeMap::new();
        if let Some((original, text)) = config {
            writes.insert(
                PathBuf::from(config::FILE_NAME),
                Change {
                    before: Some(structure::content_hash(original.as_bytes())),
                    after: Some(Contents::new(text.to_owned())),
                    ..Change::default()
                },
            );
        }
        for (path, checked) in results {
            writes.insert(
                path.to_owned(),
                Change {
                    before: files.get(path).and_then(|stored| stored.digest.clone()),
                    after: (!checked.view.entries.is_empty()).then(|| Contents::new(checked.text)),
                    merged: checked.merged.map(Contents::new),
                    ..Change::default()
                },
            );
        }
        for (path, _, entries) in plan.moves.iter().flat_map(files::Batch::arrivals) {
            let change = writes.get_mut(path).ok_or_else(|| conflict(path))?;
            if change.before.is_none() {
                change.donor = entries.first().map(|(source, _)| source.clone());
            }
            for (source, _) in entries {
                writes
                    .get_mut(source)
                    .ok_or_else(|| conflict(source))?
                    .destinations
                    .insert(path.to_owned());
            }
        }
        Ok(Self(writes))
    }

    pub(in crate::sync::views) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(in crate::sync::views) fn contains(&self, path: &Path) -> bool {
        self.0.contains_key(path)
    }

    pub(super) fn track(&self, expected: &mut TagRevisions) {
        for (path, change) in &self.0 {
            if path != Path::new(config::FILE_NAME) {
                expected.insert(
                    path.clone(),
                    change.after.as_ref().map(|contents| contents.hash.clone()),
                );
            }
        }
    }

    fn incoming_counts(&self) -> BTreeMap<&Path, usize> {
        let mut counts = BTreeMap::new();
        for path in self.0.values().flat_map(|change| &change.destinations) {
            *counts.entry(path.as_path()).or_default() += 1;
        }
        counts
    }

    pub(in crate::sync::views) fn validate(&self, dir: &Path) -> io::Result<()> {
        let pending = files::pending_endpoints(dir)?;
        let receiving = self.incoming_counts();
        for (path, change) in &self.0 {
            let invalid = || {
                io::Error::other(format!(
                    "Invalid heading replacement for {}",
                    path.display()
                ))
            };
            if let Some(before) = &change.before {
                blake3::Hash::from_hex(before).map_err(|_| invalid())?;
            }
            for contents in change.after.iter().chain(&change.merged) {
                if structure::content_hash(contents.text.as_bytes()) != contents.hash {
                    return Err(invalid());
                }
            }
            if path.as_os_str() == config::FILE_NAME {
                if change.before.is_none()
                    || change.merged.is_some()
                    || !change.destinations.is_empty()
                    || change.donor.is_some()
                {
                    return Err(invalid());
                }
                settings::project(
                    dir,
                    &change.after.as_ref().ok_or_else(invalid)?.text,
                    settings::Read::Browse,
                )
                .map_err(|error| at_path(path, io::Error::other(error)))?;
                continue;
            }
            if !valid_view_path(path)
                || pending.contains(path)
                || change.before.is_none() != change.donor.is_some()
                || change.donor.as_ref().is_some_and(|source| {
                    self.0
                        .get(source)
                        .is_none_or(|c| !c.destinations.contains(path))
                })
                || change.destinations.iter().any(|dest| {
                    dest == path
                        || dest == Path::new(config::FILE_NAME)
                        || self.0.get(dest).is_none_or(|c| c.after.is_none())
                })
                || change.merged.is_some()
                    != (receiving.contains_key(path.as_path()) && !change.destinations.is_empty())
                || change.before.is_none()
                    && (change.after.is_none() || !change.destinations.is_empty())
            {
                return Err(invalid());
            }
            for contents in change.after.iter().chain(&change.merged) {
                if parse_view(path, contents.text.as_bytes())
                    .map_err(|error| at_path(path, error))?
                    .entries
                    .is_empty()
                {
                    return Err(invalid());
                }
            }
        }
        Ok(())
    }

    pub(in crate::sync::views) fn originals(&self, dir: &Path) -> io::Result<()> {
        for (path, change) in &self.0 {
            files::check_revision(dir, path, change.before.as_deref())?;
        }
        Ok(())
    }

    pub(in crate::sync::views) fn preflight(
        &self,
        dir: &Path,
    ) -> io::Result<BTreeMap<&Path, Replacement>> {
        let mut moves = BTreeMap::new();
        let receiving = self.incoming_counts();
        for (path, change) in &self.0 {
            let original = current(dir, path)?;
            if change.finished(original.as_deref()) {
                continue;
            }
            let stored = change.stored(path, original.as_deref())?;
            if change.after.is_none()
                && change.destinations.is_empty()
                && let Some(bytes) = &original
                && !parse_view(path, bytes)
                    .map_err(|error| at_path(path, error))?
                    .entries
                    .is_empty()
            {
                return Err(conflict(path));
            }
            let candidate = change.after.as_ref().map_or(&[][..], |v| v.text.as_bytes());
            stored
                .preflight_from(
                    dir,
                    path,
                    change.donor.as_deref().unwrap_or(path),
                    original.as_deref(),
                    candidate,
                )
                .map_err(|error| at_path(path, error))?;
            if let Some(source) = &change.donor
                && receiving.get(path.as_path()) == Some(&1)
                && let Some(sender) = self.0.get(source)
                && sender.after.is_none()
                && sender.destinations.len() == 1
            {
                let bytes = current(dir, source)?.ok_or_else(|| conflict(source))?;
                sender.stored(source, Some(&bytes))?;
                let target =
                    Target::open(dir, source, &bytes).map_err(|error| at_path(source, error))?;
                let staged = target
                    .stage_in(candidate, &layout::create_dir(dir, "cache/tmp")?)
                    .map_err(|error| at_path(source, error))?;
                target
                    .verify(&bytes)
                    .map_err(|error| at_path(source, error))?;
                moves.insert(path.as_path(), staged);
            }
        }
        Ok(moves)
    }

    pub(in crate::sync::views) fn publish(
        &self,
        dir: &Path,
        mut after_write: impl FnMut(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut moves = self.preflight(dir)?;
        for (path, change) in &self.0 {
            if let Some(staged) = moves.remove(path.as_path()) {
                staged
                    .publish_new(dir, path)
                    .map_err(|error| at_path(path, error))?;
            } else if change.destinations.is_empty() {
                change.write(dir, path, change.after.as_ref(), || Ok(()))?;
            } else if let Some(merged) = &change.merged {
                change.write(dir, path, Some(merged), || Ok(()))?;
            } else {
                continue;
            }
            after_write(path)?;
        }
        for (path, change) in &self.0 {
            if change.destinations.is_empty() {
                continue;
            }
            change.write(dir, path, change.after.as_ref(), || {
                for dest in &change.destinations {
                    let bytes = current(dir, dest)?;
                    let target = self.0.get(dest).ok_or_else(|| conflict(dest))?;
                    if !target.finished(bytes.as_deref()) && !target.has_arrivals(bytes.as_deref())
                    {
                        return Err(conflict(dest));
                    }
                }
                Ok(())
            })?;
            after_write(path)?;
        }
        for (path, change) in &self.0 {
            if !change.finished(current(dir, path)?.as_deref()) {
                return Err(conflict(path));
            }
        }
        Ok(())
    }
}

impl Change {
    fn finished(&self, bytes: Option<&[u8]>) -> bool {
        self.after.as_ref().map(|v| v.text.as_bytes()) == bytes
    }

    fn has_arrivals(&self, bytes: Option<&[u8]>) -> bool {
        self.merged
            .as_ref()
            .is_some_and(|v| Some(v.text.as_bytes()) == bytes)
    }

    fn stored(&self, path: &Path, bytes: Option<&[u8]>) -> io::Result<files::Stored> {
        let digest = bytes.map(structure::content_hash);
        if digest != self.before && !self.has_arrivals(bytes) {
            return Err(conflict(path));
        }
        Ok(files::Stored {
            digest,
            ..Default::default()
        })
    }

    fn write(
        &self,
        dir: &Path,
        path: &Path,
        contents: Option<&Contents>,
        check: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let bytes = current(dir, path)?;
        let bytes = bytes.as_deref();
        let text = contents.map(|v| v.text.as_str());
        if self.finished(bytes) || text.map(str::as_bytes) == bytes {
            return sync_parent(dir, path, layout::sync_dir).map_err(|error| at_path(path, error));
        }
        let mut stored = self.stored(path, bytes)?;
        if self.merged.is_some() && self.after.as_ref() == contents && !self.has_arrivals(bytes) {
            return Err(conflict(path));
        }
        if path == Path::new(config::FILE_NAME) {
            let original = bytes.ok_or_else(|| conflict(path))?;
            let text = text.ok_or_else(|| conflict(path))?;
            return Target::open(dir, path, original)
                .and_then(|target| target.replace(original, text.as_bytes()))
                .map_err(|error| at_path(path, error));
        }
        let view = text
            .map(|text| parse_view(path, text.as_bytes()).map_err(|error| at_path(path, error)))
            .transpose()?
            .unwrap_or_default();
        stored
            .publish(
                dir,
                path,
                view,
                self.donor.as_deref().unwrap_or(path),
                text.unwrap_or_default(),
                check,
            )
            .map_err(|error| at_path(path, error))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::sync::views::Candidate;
    use ardent_core::yaml;
    use ardent_format::MAX_SOURCE_BYTES;

    use super::*;

    const A: &str = "views/a.md/notes.yaml";
    const B: &str = "views/b.md/notes.yaml";
    const C: &str = "views/c.md/notes.yaml";
    const D: &str = "views/d.md/notes.yaml";
    const CONFIG: &str = "schema: 1\n";

    fn prepare(dir: &Path) -> io::Result<Publication> {
        fs::write(dir.join(config::FILE_NAME), CONFIG)?;
        let mut files = Files::new();
        let mut candidates = Vec::new();
        for (source, destination) in [(A, B), (B, A), (C, D)] {
            let text = format!(
                "schema: 1\nentries:\n- anchor: {{path: 'a.md#Plan', fingerprint: '0123456789abcdef', status: confirmed}}\n  fields: {{note: '{source}'}}\n"
            );
            let path = PathBuf::from(source);
            layout::write_atomic(dir, source, text.as_bytes())?;
            let view = parse_view(&path, text.as_bytes())?;
            candidates.push((
                path.clone(),
                vec![Candidate {
                    entry: view.entries[0].clone(),
                    resolved_fields: None,
                    destination: destination.into(),
                    valid: true,
                }],
            ));
            files.insert(
                path,
                files::Stored {
                    view,
                    digest: Some(structure::content_hash(text.as_bytes())),
                },
            );
        }
        let plan = Plan::from_candidates(&files, candidates)?;
        let results = plan.checked_results(MAX_SOURCE_BYTES)?;
        Publication::prepare(
            &files,
            &plan,
            results,
            Some((CONFIG, "schema: 1\n# updated\n")),
        )
    }

    #[test]
    fn replay_every_write_boundary_including_a_cycle_and_a_new_view() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let plan = prepare(temp.path())?;
        #[derive(Serialize, Deserialize)]
        struct Record {
            schema: u32,
            publication: Publication,
        }
        let saved = yaml::to_string(&Record {
            schema: 1,
            publication: plan.clone(),
        })?;
        let mut writes = 0;
        plan.publish(temp.path(), |_| {
            writes += 1;
            Ok(())
        })?;
        assert_eq!(writes, 7);
        let snapshot = |dir: &Path| {
            [config::FILE_NAME, A, B, C, D]
                .map(|path| current(dir, Path::new(path)).expect("read output"))
        };
        let expected = snapshot(temp.path());
        assert!(expected[3].is_none() && expected[4].is_some());
        for stop in 0..=writes {
            let project = tempfile::tempdir()?;
            let dir = project.path();
            prepare(dir)?;
            plan.validate(dir)?;
            plan.originals(dir)?;
            if stop > 0 {
                let mut count = 0;
                let result = plan.publish(dir, |_| {
                    count += 1;
                    if count == stop {
                        return Err(io::Error::other("interrupted"));
                    }
                    Ok(())
                });
                assert_eq!(result.expect_err("interruption").to_string(), "interrupted");
            }
            let replay = yaml::read::<Record>(&saved, 1)
                .map_err(io::Error::other)?
                .publication;
            for _ in 0..2 {
                replay.validate(dir)?;
                replay.publish(dir, |_| Ok(()))?;
                assert_eq!(snapshot(dir), expected, "interrupted after write {stop}");
            }
        }
        Ok(())
    }

    #[test]
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn a_whole_view_keeps_its_extended_attributes_after_replay() -> io::Result<()> {
        use rustix::fs::{self as posix, XattrFlags};
        use rustix::io::Errno;

        let project = tempfile::tempdir()?;
        let dir = project.path();
        let plan = prepare(dir)?;
        let name = "user.ardent-label";
        let file = fs::File::open(dir.join(C))?;
        match posix::fsetxattr(&file, name, b"reviewed", XattrFlags::empty()) {
            Err(Errno::NOTSUP) => return Ok(()),
            result => result?,
        }
        drop(file);
        plan.publish(dir, |path| {
            if path == Path::new(D) {
                return Err(io::Error::other("interrupted"));
            }
            Ok(())
        })
        .expect_err("interrupted before removing the source");
        assert!(dir.join(C).exists());
        plan.publish(dir, |_| Ok(()))?;
        let mut bytes = [0; 32];
        let len = posix::fgetxattr(fs::File::open(dir.join(D))?, name, &mut bytes[..])?;
        assert_eq!(&bytes[..len], b"reviewed");
        assert!(!dir.join(C).exists());
        Ok(())
    }

    #[test]
    fn interrupted_removal_flushes_the_surviving_parent() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path();
        let plan = prepare(dir)?;
        plan.publish(dir, |_| Ok(()))?;
        assert!(!dir.join("views/c.md").exists());
        let error = sync_parent(dir, Path::new(C), |parent| {
            assert!(parent.join("d.md/notes.yaml").exists());
            Err(io::Error::other("flush failed"))
        })
        .expect_err("failed flush must block completion");
        assert_eq!(error.to_string(), "flush failed");
        plan.publish(dir, |_| Ok(()))
    }

    #[test]
    fn file_context_keeps_the_recovery_error() {
        let error = io::Error::other(layout::RecoveryRequired("restore failed".into()));
        let error = at_path(Path::new(C), error);
        assert!(
            error
                .get_ref()
                .is_some_and(|cause| cause.is::<layout::RecoveryRequired>())
        );
        assert!(error.to_string().contains(C));
        let denied = at_path(Path::new(C), io::ErrorKind::PermissionDenied.into());
        assert_eq!(denied.kind(), io::ErrorKind::PermissionDenied);
    }

    #[test]
    fn a_non_regular_input_names_the_affected_view() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path();
        let plan = prepare(dir)?;
        fs::rename(dir.join(C), dir.join("saved"))?;
        fs::create_dir(dir.join(C))?;
        for result in [plan.originals(dir), plan.publish(dir, |_| Ok(()))] {
            let error = result.expect_err("the view is a directory");
            assert!(error.to_string().contains(C), "{error}");
        }
        assert!(!dir.join(D).exists());
        Ok(())
    }

    #[test]
    fn damaged_replacement_does_not_validate() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path();
        let mut plan = prepare(dir)?;
        let change = plan.0.get_mut(Path::new(A)).expect("moved entries");
        change
            .after
            .as_mut()
            .expect("final view")
            .text
            .push_str("# changed");
        assert!(plan.validate(dir).is_err());
        Ok(())
    }

    #[test]
    fn changed_destination_keeps_original_entries_and_blocks_replay() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let dir = project.path();
        let plan = prepare(dir)?;
        let before = fs::read(dir.join(C))?;
        let result = plan.publish(dir, |path| {
            if path == Path::new(D) {
                fs::write(dir.join(D), "external")?;
            }
            Ok(())
        });
        assert!(
            result
                .expect_err("destination changed")
                .to_string()
                .contains(D)
        );
        assert!(plan.publish(dir, |_| Ok(())).is_err());
        assert_eq!(fs::read(dir.join(C))?, before);
        assert_eq!(fs::read(dir.join(D))?, b"external");
        Ok(())
    }
}
