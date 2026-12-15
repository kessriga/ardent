//! Capture a pathname into an owner-only directory before publishing the witnessed object.
use super::*;

const ENTRY: &str = "resource";
fn storage_path() -> PathBuf {
    Path::new(layout::ARDENT_DIR).join(layout::WORKSPACE_MOVES_DIR)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sync::actions::workspace_publish) struct Capture {
    movement: ReviewedMove,
    pub(super) identity: Identity,
    directory: PathBuf,
    directory_identity: FileIdentity,
    publishing: bool,
}

fn name(path: &str) -> io::Result<&OsStr> {
    Path::new(path)
        .file_name()
        .ok_or_else(|| io::Error::other("missing move basename"))
}

pub(in crate::sync::actions::workspace_publish) fn storage(root: &Path) -> io::Result<Directory> {
    let ardent = Directory::open(root, Path::new(layout::ARDENT_DIR))?;
    layout::create_dir(&ardent.pinned_path()?, layout::WORKSPACE_MOVES_DIR)?;
    Directory::open(root, &storage_path())
}

pub(in crate::sync::actions::workspace_publish) fn remove_empty_stage(
    root: &Path,
    directory: &Path,
    identity: FileIdentity,
) {
    let (Some(parent), Some(name)) = (directory.parent(), directory.file_name()) else {
        return;
    };
    let Ok(container) = Directory::open(root, parent) else {
        return;
    };
    let Ok(path) = container.pinned_path() else {
        return;
    };
    if container
        .open_entry(name)
        .and_then(|f| FileIdentity::read(&f))
        .ok()
        != Some(identity)
    {
        return;
    }
    // Never follow a substituted ancestor or recursively remove an unexpected entry.
    let _removed = fs::remove_dir(path.join(name));
    #[cfg(windows)]
    if _removed.is_ok() {
        let outer_id = container.file_id();
        drop(container);
        if let (Ok(id), Some(name), Ok(base)) = (
            outer_id,
            parent.file_name(),
            Directory::open(root, &storage_path()),
        ) && base
            .open_entry(name)
            .and_then(|f| FileIdentity::read(&f))
            .ok()
            == Some(id)
            && let Ok(base) = base.pinned_path()
        {
            let _ = fs::remove_dir(base.join(name));
        }
    }
}

impl Capture {
    pub(super) fn new(root: &Path, endpoints: &Endpoints<'_>) -> io::Result<Self> {
        let identity = endpoints.pending()?;
        let storage = storage(root)?;
        endpoints.parent.require_same_mount(&storage)?;
        let parent = storage.pinned_path()?;
        let stage = Stage::new(&parent)?;
        let dir = storage_path().join(
            stage
                .path()
                .strip_prefix(&parent)
                .map_err(io::Error::other)?,
        );
        let pin = Directory::open(root, &dir)?;
        layout::sync_dir(&pin.pinned_path()?)?;
        layout::sync_dir(&parent)?;
        let capture = Self {
            movement: endpoints.movement.clone(),
            identity,
            directory: dir,
            directory_identity: pin.file_id()?,
            publishing: false,
        };
        // A dropped TempDir must never recursively delete a captured source after a panic or failed checkpoint.
        stage.keep();
        Ok(capture)
    }

    fn location(&self, root: &Path) -> PathBuf {
        root.join(&self.directory).join(ENTRY)
    }

    fn pin(&self, root: &Path) -> io::Result<Directory> {
        if !self.directory.starts_with(storage_path())
            || !self
                .directory
                .components()
                .all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(io::Error::other("invalid private move directory"));
        }
        let stage = Directory::open(root, &self.directory)?;
        if stage.file_id()? != self.directory_identity {
            return Err(io::Error::other("private move directory was replaced"));
        }
        Ok(stage)
    }

    pub(super) fn cleanup(&self, root: &Path) {
        remove_empty_stage(root, &self.directory, self.directory_identity);
    }

    pub(super) fn publish(
        &self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        inputs: &PublicationInputs,
        active: &dyn Fn() -> bool,
        progress: &mut Progress,
        checkpoint: &mut impl FnMut(&Progress) -> io::Result<()>,
    ) -> io::Result<()> {
        let endpoints = Endpoints::open(root, &self.movement)?;
        let from = name(&self.movement.from)?;
        let stage = self.pin(root)?;
        if endpoints.pending()? != self.identity {
            return Err(io::Error::other(
                "move source or parent changed after review",
            ));
        }
        let source = endpoints.parent.open_entry(from)?;
        if FileIdentity::read(&source)? != self.identity.entry {
            return Err(io::Error::other("move source was replaced"));
        }
        endpoints
            .parent
            .move_noreplace(from, &stage, OsStr::new(ENTRY), &source)?;

        let captured = match stage.open_entry(OsStr::new(ENTRY)) {
            Ok(captured) => captured,
            Err(error) => {
                self.restore(&endpoints, &stage, &source)
                    .map_err(|other| self.retained(root, other))?;
                return Err(error);
            }
        };
        if FileIdentity::read(&captured)? != self.identity.entry {
            self.restore(&endpoints, &stage, &captured)
                .map_err(|other| self.retained(root, other))?;
            return Err(io::Error::other("move source was replaced during capture"));
        }
        layout::sync_dir(&stage.pinned_path()?)?;
        layout::sync_dir(&endpoints.parent.pinned_path()?)?;
        progress.capture = Some(Self {
            publishing: true,
            ..self.clone()
        });
        checkpoint(progress)?;
        let current = Endpoints::open(root, &self.movement)?;
        if current.parent.file_id()? != self.identity.parent
            || current.identity(&self.movement.from)?.is_some()
        {
            return Err(self.retained(root, io::Error::other("original path or parent changed")));
        }
        if stage.file_id()? != self.pin(root)?.file_id()?
            || FileIdentity::read(&stage.open_entry(OsStr::new(ENTRY))?)? != self.identity.entry
        {
            return Err(self.retained(root, io::Error::other("captured entry changed")));
        }
        self.verify_contents(root, edit, inputs, active)
            .map_err(|error| self.retained(root, error))?;
        stage
            .move_noreplace(
                OsStr::new(ENTRY),
                &current.parent,
                name(&self.movement.to)?,
                &captured,
            )
            .map_err(|error| self.retained(root, error))?;
        current.published(&self.identity)?;
        layout::sync_dir(&stage.pinned_path()?)?;
        layout::sync_dir(&current.parent.pinned_path()?)
    }

    fn verify_contents(
        &self,
        root: &Path,
        edit: &PreparedWorkspaceEdit,
        inputs: &PublicationInputs,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let physical = crate::tracked::source_path(&self.directory.join(ENTRY))
            .ok_or_else(|| io::Error::other("invalid staging path"))?;
        let dirs = inventory(
            root,
            &physical,
            &self.movement.from,
            &inputs.expected.files,
            active,
        )?;
        let expected = edit
            .move_directories
            .iter()
            .filter(|d| suffix(d, &self.movement.from).is_some())
            .cloned()
            .collect();
        if dirs != expected {
            return Err(io::Error::other(
                "directory contents changed during capture",
            ));
        }
        Ok(())
    }

    fn retained(&self, root: &Path, error: io::Error) -> io::Error {
        io::Error::new(
            error.kind(),
            format!(
                "{error}; inspect the retained move source at {}",
                self.location(root).display()
            ),
        )
    }

    fn restore(
        &self,
        endpoints: &Endpoints<'_>,
        stage: &Directory,
        captured: &fs::File,
    ) -> io::Result<()> {
        if endpoints.parent.file_id()? != self.identity.parent {
            return Err(io::Error::other("original parent changed"));
        }
        stage.move_noreplace(
            OsStr::new(ENTRY),
            &endpoints.parent,
            name(&self.movement.from)?,
            captured,
        )?;
        layout::sync_dir(&endpoints.parent.pinned_path()?)?;
        layout::sync_dir(&stage.pinned_path()?)
    }
}

impl Progress {
    /// Restore a captured source before authority or semantic checks read the project tree.
    pub(in crate::sync::actions) fn settle_capture(
        &mut self,
        root: &Path,
        withdrawing: bool,
        checkpoint: impl Fn(&Progress) -> io::Result<()>,
    ) -> io::Result<()> {
        self.settle_capture_with_sync(root, withdrawing, checkpoint, layout::sync_dir)
    }

    pub(in crate::sync::actions::workspace_publish) fn settle_capture_with_sync(
        &mut self,
        root: &Path,
        withdrawing: bool,
        checkpoint: impl Fn(&Progress) -> io::Result<()>,
        sync_dir: impl Fn(&Path) -> io::Result<()>,
    ) -> io::Result<()> {
        let Some(mut capture) = self.capture.clone() else {
            return Ok(());
        };
        let stage = capture.pin(root).map_err(|e| capture.retained(root, e))?;
        let endpoints = Endpoints::open(root, &capture.movement)?;
        match stage.open_entry(OsStr::new(ENTRY)) {
            Ok(file) => {
                if FileIdentity::read(&file)? != capture.identity.entry {
                    return Err(capture.retained(
                        root,
                        io::Error::other("captured object has a different identity"),
                    ));
                }
                // Persist that the verified object is still in staging before returning it to its original name.
                capture.publishing = false;
                self.capture = Some(capture.clone());
                checkpoint(self)?;
                capture
                    .restore(&endpoints, &stage, &file)
                    .map_err(|e| capture.retained(root, e))?;
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if capture.publishing && !withdrawing {
                    // Once the private directory is empty, the user may have undone the final move.
                    endpoints.published(&capture.identity)?;
                } else if !withdrawing
                    && endpoints.identity(&capture.movement.from)?.as_ref()
                        != Some(&capture.identity)
                {
                    return Err(capture.retained(
                        root,
                        io::Error::other("original move source is missing or changed"),
                    ));
                }
                // The last process may have stopped between the rename and either directory flush.
                sync_dir(&endpoints.parent.pinned_path()?)?;
                sync_dir(&stage.pinned_path()?)?;
                if capture.publishing && !withdrawing {
                    self.completed += 1;
                    self.move_identities.push(capture.identity.clone());
                }
            }
            Err(error) => return Err(capture.retained(root, error)),
        }
        self.capture = None;
        checkpoint(self)?;
        drop(stage);
        capture.cleanup(root);
        Ok(())
    }
}
