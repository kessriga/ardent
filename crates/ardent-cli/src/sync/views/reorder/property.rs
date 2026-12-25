//! A property edit can replace the project config and several tag views under one project lock.
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use ardent_core::layout::{self, ARDENT_DIR};
use ardent_core::{config, structure, yaml};
use ardent_format::MAX_SOURCE_BYTES;
use serde::{Deserialize, Serialize};
use tempfile::{Builder, NamedTempFile};

use super::{RECORD, files, parse_view, tags};
use crate::staging::Stage;
use crate::sync::source_insertion::{self, Directory, Target};
use crate::sync::{settings, source};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    schema: u32,
    writes: BTreeMap<PathBuf, Change>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Change {
    before: Option<String>,
    after: String,
}

fn conflict(path: &Path) -> io::Error {
    io::Error::other(format!(
        "Property edit conflicts with the current {}",
        path.display()
    ))
}

fn current(dir: &Path, path: &Path) -> io::Result<Option<Vec<u8>>> {
    match source_insertion::open_project_file(dir, path) {
        Ok(file) => source::read(&file, file.metadata()?.len(), MAX_SOURCE_BYTES).map(Some),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn size_limit(size: usize) -> io::Result<()> {
    if size > MAX_SOURCE_BYTES {
        return Err(io::Error::other(
            "Property edit exceeds the recovery record size limit",
        ));
    }
    Ok(())
}

impl Receipt {
    pub(super) fn recover(&self, dir: &Path, text: &str) -> io::Result<()> {
        size_limit(text.len())?;
        self.validate(dir)?;
        self.finish(dir, text)?;
        layout::sync_dir(dir)
    }

    fn validate(&self, dir: &Path) -> io::Result<()> {
        if self.writes.is_empty() {
            return Err(io::Error::other("Invalid property edit recovery record"));
        }
        let pending = files::pending_endpoints(dir)?;
        let mut size = 0usize;
        for (path, change) in &self.writes {
            size = size
                .saturating_add(path.as_os_str().len())
                .saturating_add(change.after.len());
            size_limit(size)?;
            let config = path.as_os_str() == config::FILE_NAME;
            let name = path
                .to_str()
                .ok_or_else(|| io::Error::other("Invalid property edit path"))?;
            let normal = !name
                .split(['/', '\\'])
                .any(|s| matches!(s, "" | "." | ".." | ".git" | ARDENT_DIR))
                && path.components().all(|c| matches!(c, Component::Normal(_)));
            let view = normal
                && path.starts_with("views")
                && path.components().count() >= 3
                && path.extension().is_some_and(|ext| ext == "yaml")
                && tags::is_tag_file(path);
            if !(config || view) || (config && change.before.is_none()) || pending.contains(path) {
                return Err(io::Error::other(format!(
                    "Invalid or unavailable property edit target {}",
                    path.display()
                )));
            }
            if change.before.as_ref().is_some_and(|digest| {
                digest.len() != 64
                    || !digest
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            }) {
                return Err(io::Error::other("Invalid property edit revision"));
            }
            if config {
                settings::project(dir, &change.after, settings::Read::Browse)
                    .map_err(io::Error::other)?;
            } else {
                parse_view(path, change.after.as_bytes())?;
            }
        }
        Ok(())
    }

    fn originals(&self, dir: &Path) -> io::Result<()> {
        for (path, change) in &self.writes {
            change.check_before(path, current(dir, path)?.as_deref())?;
        }
        Ok(())
    }

    fn finish(&self, dir: &Path, text: &str) -> io::Result<()> {
        for (path, change) in &self.writes {
            let bytes = current(dir, path)?;
            if bytes.as_deref() != Some(change.after.as_bytes()) {
                change.check_before(path, bytes.as_deref())?;
                change.preflight(dir, path, bytes.as_deref())?;
            }
        }
        check_record(dir, text)?;
        for (path, change) in &self.writes {
            let bytes = current(dir, path)?;
            if bytes.as_deref() == Some(change.after.as_bytes()) {
                continue;
            }
            change.check_before(path, bytes.as_deref())?;
            if let Some(bytes) = bytes {
                Target::open(dir, path, &bytes)?.replace(&bytes, change.after.as_bytes())?;
            } else {
                create_view(dir, path, change.after.as_bytes())?;
            }
        }
        for (path, change) in &self.writes {
            if current(dir, path)?.as_deref() != Some(change.after.as_bytes()) {
                return Err(conflict(path));
            }
            let parent = Directory::open(dir, parent(path)?)?;
            layout::sync_dir(&parent.pinned_path()?)?;
        }
        check_record(dir, text)?;
        fs::remove_file(dir.join(RECORD))
    }
}

impl Change {
    fn check_before(&self, path: &Path, bytes: Option<&[u8]>) -> io::Result<()> {
        if bytes.map(structure::content_hash) != self.before {
            return Err(conflict(path));
        }
        Ok(())
    }

    fn preflight(&self, dir: &Path, path: &Path, original: Option<&[u8]>) -> io::Result<()> {
        let stored = files::Stored {
            digest: self.before.clone(),
            ..Default::default()
        };
        stored.preflight_save(dir, path, original, self.after.as_bytes())
    }
}

fn parent(path: &Path) -> io::Result<&Path> {
    path.parent()
        .ok_or_else(|| io::Error::other("Missing property file directory"))
}

fn restrict_if_cancelled(active: &dyn Fn() -> bool) -> io::Result<()> {
    if !active() {
        return Err(io::Error::other("Property edit cancelled"));
    }
    Ok(())
}

fn check_record(dir: &Path, text: &str) -> io::Result<()> {
    if current(dir, Path::new(RECORD))?.as_deref() != Some(text.as_bytes()) {
        return Err(conflict(Path::new(RECORD)));
    }
    Ok(())
}

fn create_view(dir: &Path, path: &Path, contents: &[u8]) -> io::Result<()> {
    // Preflight has established the parent. Pin it again across access inheritance and publication.
    let directory = Directory::open(dir, parent(path)?)?;
    let pinned = directory.pinned_path()?;
    let stage = Stage::new(&layout::create_dir(dir, "cache/tmp")?)?;
    let mut file = NamedTempFile::new_in(stage.path())?;
    file.write_all(contents)?;
    let mut builder = Builder::new();
    builder.prefix(".ardent-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o666));
    }
    let reference = builder.tempfile_in(&pinned)?;
    crate::update::prepare_access(file.path(), reference.path()).map_err(io::Error::other)?;
    file.as_file().sync_all()?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::other("Missing tag view file name"))?;
    file.persist_noclobber(pinned.join(name))
        .map_err(|err| err.error)?;
    layout::sync_dir(&pinned)
}

pub(in crate::sync) fn publish(
    dir: &Path,
    writes: BTreeMap<PathBuf, (Option<String>, String)>,
    active: &dyn Fn() -> bool,
    validate_inputs: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    restrict_if_cancelled(active)?;
    if writes.is_empty() {
        return validate_inputs();
    }
    let mut receipt = Receipt {
        schema: 1,
        writes: BTreeMap::new(),
    };
    for (path, (before, after)) in writes {
        if let Some(original) = &before {
            size_limit(original.len())?;
        }
        receipt.writes.insert(
            path,
            Change {
                before: before.map(|s| structure::content_hash(s.as_bytes())),
                after,
            },
        );
    }
    receipt.validate(dir)?;
    receipt.originals(dir)?;
    for (path, change) in &receipt.writes {
        let original = current(dir, path)?;
        change.check_before(path, original.as_deref())?;
        change.preflight(dir, path, original.as_deref())?;
    }
    let text = yaml::to_string(&receipt)?;
    size_limit(text.len())?;
    let stage = Stage::new(&layout::create_dir(dir, "cache/tmp")?)?;
    let mut journal = NamedTempFile::new_in(stage.path())?;
    journal.write_all(text.as_bytes())?;
    journal.as_file().sync_all()?;
    let parent = layout::PublishedDirectory::capture(dir)?;
    restrict_if_cancelled(active)?;
    receipt.originals(dir)?;
    validate_inputs()?;
    restrict_if_cancelled(active)?;
    journal
        .persist_noclobber(dir.join(RECORD))
        .map_err(|err| err.error)?;
    layout::sync_dir(dir)
        .and_then(|()| receipt.finish(dir, &text))
        .map_err(|error| {
            io::Error::other(layout::RecoveryRequired(format!(
                "Property edit recorded in {}. Run ardent sync to finish it. {error}",
                dir.join(RECORD).display()
            )))
        })?;
    parent.sync().map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    const BEFORE: &str = "schema: 1\n";
    const AFTER: &str = "schema: 1\nexclude: [out]\n";
    const VIEW: &str = "schema: 1\nentries: []\n";
    const TAGS: &str = "views/a.md/@tags.yaml";

    fn project() -> io::Result<TempDir> {
        let dir = tempfile::tempdir()?;
        fs::write(dir.path().join(config::FILE_NAME), BEFORE)?;
        Ok(dir)
    }

    fn writes() -> BTreeMap<PathBuf, (Option<String>, String)> {
        BTreeMap::from([
            (
                config::FILE_NAME.into(),
                (Some(BEFORE.into()), AFTER.into()),
            ),
            (TAGS.into(), (None, VIEW.into())),
        ])
    }

    fn recover(dir: &Path, text: &str) -> io::Result<()> {
        yaml::read::<Receipt>(text, 1)
            .map_err(io::Error::other)?
            .recover(dir, text)
    }

    fn record(dir: &Path) -> io::Result<String> {
        let receipt = Receipt {
            schema: 1,
            writes: writes()
                .into_iter()
                .map(|(path, (before, after))| {
                    (
                        path,
                        Change {
                            before: before.map(|s| structure::content_hash(s.as_bytes())),
                            after,
                        },
                    )
                })
                .collect(),
        };
        let text = yaml::to_string(&receipt)?;
        fs::write(dir.join(RECORD), &text)?;
        Ok(text)
    }

    #[test]
    fn published_edit_replays_partial_and_complete_records() -> io::Result<()> {
        let project = project()?;
        let dir = project.path();
        let text = record(dir)?;
        fs::write(dir.join(config::FILE_NAME), AFTER)?;
        recover(dir, &text)?;
        assert_eq!(fs::read_to_string(dir.join(TAGS))?, VIEW);
        assert!(!dir.join(RECORD).exists());
        fs::write(dir.join(RECORD), &text)?;
        recover(dir, &text)?;
        assert!(!dir.join(RECORD).exists());
        Ok(())
    }

    #[test]
    fn conflicting_later_file_preserves_every_original_and_journal() -> io::Result<()> {
        let project = project()?;
        let dir = project.path();
        layout::create_dir(dir, "views/a.md")?;
        fs::write(dir.join(TAGS), "# external\n")?;
        assert!(publish(dir, writes(), &|| true, || Ok(())).is_err());
        assert!(!dir.join(RECORD).exists());
        let text = record(dir)?;
        assert!(recover(dir, &text).is_err());
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, BEFORE);
        assert_eq!(fs::read_to_string(dir.join(TAGS))?, "# external\n");
        assert_eq!(fs::read_to_string(dir.join(RECORD))?, text);
        Ok(())
    }

    #[test]
    fn published_journal_requires_recovery_if_an_input_changes() -> io::Result<()> {
        use ardent_core::properties::SaveError;

        let project = project()?;
        let dir = project.path();
        let config = dir.join(config::FILE_NAME);
        let error = publish(dir, writes(), &|| true, || fs::write(&config, "changed"))
            .expect_err("the published record conflicts with a later edit");
        let outcome = SaveError::from(error);
        assert!(matches!(outcome, SaveError::RecoveryRequired(_)));
        assert!(outcome.to_string().contains(RECORD));
        assert_eq!(fs::read_to_string(&config)?, "changed");
        let text = fs::read_to_string(dir.join(RECORD))?;
        fs::write(&config, BEFORE)?;
        recover(dir, &text)?;
        assert_eq!(fs::read_to_string(config)?, AFTER);
        Ok(())
    }

    #[test]
    fn publication_honors_cancellation_and_existing_record() -> io::Result<()> {
        let project = project()?;
        let dir = project.path();
        assert!(publish(dir, writes(), &|| false, || Ok(())).is_err());
        assert!(!dir.join(RECORD).exists());
        fs::write(dir.join(RECORD), "existing")?;
        assert!(publish(dir, writes(), &|| true, || Ok(())).is_err());
        assert_eq!(fs::read_to_string(dir.join(RECORD))?, "existing");
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, BEFORE);
        fs::remove_file(dir.join(RECORD))?;
        publish(dir, writes(), &|| true, || Ok(()))?;
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, AFTER);
        assert_eq!(fs::read_to_string(dir.join(TAGS))?, VIEW);
        Ok(())
    }

    #[test]
    fn rejects_unexpected_paths_and_invalid_documents() -> io::Result<()> {
        let project = project()?;
        let dir = project.path();
        for path in [
            "elsewhere",
            "views/a.md/notes.yaml",
            "views/a.md/../@tags.yaml",
            "views/.git/@tags.yaml",
        ] {
            let changes = BTreeMap::from([(PathBuf::from(path), (None, VIEW.into()))]);
            assert!(
                publish(dir, changes, &|| true, || Ok(())).is_err(),
                "{path}"
            );
        }
        let changes = BTreeMap::from([(PathBuf::from(TAGS), (None, "schema: 255".into()))]);
        assert!(publish(dir, changes, &|| true, || Ok(())).is_err());
        assert!(!dir.join(RECORD).exists());
        Ok(())
    }
}
