//! Run sync and the filesystem checks on a worker so a slow project cannot hold up terminal input.

use ardent_execution as execution;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{
    mpsc::{self, Receiver, Sender, error::TryRecvError},
    watch,
};

use ardent_core::tags::TagDefinitions;
use ardent_eval::ReferenceTargets;
use ardent_format::{FormatPlugin, ValuePlugins, ViewPlugin};
use ardent_tui::{FileList, FormatWarmup};

use super::watch::{Batch, Changes};
use crate::sync::{self, Run, actions::lsp::BrowserServers, source};
use crate::update;

/// The source currently on screen, including a file whose scan failed.
/// Record its revision before verifying it, so a second edit during sync is still detectable.
#[derive(Clone)]
pub(super) struct Preview {
    path: String,
    revision: Option<Revision>,
    recheck: bool,
}

impl Preview {
    pub(super) fn loaded(path: &str, revision: Revision) -> Self {
        Self {
            path: path.to_owned(),
            revision: Some(revision),
            recheck: false,
        }
    }

    pub(super) fn recheck(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            revision: None,
            recheck: true,
        }
    }

    fn needs_check(&mut self, root: &Path, poll: bool) -> Option<&str> {
        if !self.recheck && !poll {
            return None;
        }
        let current = Revision::read(&root.join(&self.path));
        if !self.recheck && current == self.revision {
            return None;
        }
        self.revision = current;
        self.recheck = false;
        Some(&self.path)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Revision {
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
    #[cfg(not(unix))]
    hash: String,
}

impl Revision {
    #[cfg(unix)]
    pub(super) fn from_source(metadata: &Metadata, _hash: String) -> Self {
        Self {
            identity: Self::identity(metadata),
        }
    }

    #[cfg(unix)]
    fn identity(metadata: &Metadata) -> (u64, u64, i64, i64) {
        use std::os::unix::fs::MetadataExt;
        // An in-place edit can restore mtime. A rename can also replace the inode.
        (
            metadata.dev(),
            metadata.ino(),
            metadata.ctime(),
            metadata.ctime_nsec(),
        )
    }

    #[cfg(unix)]
    fn read(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        meta.is_file().then(|| Self {
            identity: Self::identity(&meta),
        })
    }

    #[cfg(not(unix))]
    pub(super) fn from_source(_metadata: &Metadata, hash: String) -> Self {
        Self { hash }
    }

    #[cfg(not(unix))]
    fn read(path: &Path) -> Option<Self> {
        use ardent_core::structure;
        use ardent_format::MAX_SOURCE_BYTES;
        // The fallback watcher cannot distinguish two revisions with the same size and mtime.
        let file = source::open_regular(path).ok()?;
        let size = file.metadata().ok()?.len();
        let bytes = source::read(file, size, MAX_SOURCE_BYTES).ok()?;
        Some(Self {
            hash: structure::content_hash(&bytes),
        })
    }
}

pub(super) struct Update {
    pub files: FileList,
    pub failed: bool,
    pub formats: Vec<FormatPlugin>,
    pub views: Vec<ViewPlugin>,
    pub values: ValuePlugins,
    pub reference_targets: Arc<ReferenceTargets>,
    pub compilation_dir: Option<PathBuf>,
    pub authored_view_nodes: BTreeSet<String>,
    pub orphaned_references: BTreeSet<String>,
    pub conflicting_tag_nodes: BTreeSet<String>,
    pub tag_definitions: TagDefinitions,
}

pub(super) enum Event {
    StartupStatus(String),
    Files(Box<Update>, Option<FormatWarmup>),
    Prepared {
        format: String,
        error: Option<String>,
    },
}

pub(super) struct Refresh {
    servers: Arc<Mutex<Option<BrowserServers>>>,
    updates: Receiver<io::Result<Event>>,
    previews: watch::Sender<Option<Preview>>,
    watcher: execution::Job<()>,
    displayed: Option<String>,
}

impl Refresh {
    pub(super) fn start(project: sync::Project) -> io::Result<Self> {
        let (sender, updates) = mpsc::channel(1);
        let (previews, opened) = watch::channel(None);
        let servers = Arc::new(Mutex::new(Some(BrowserServers::new(project.clone()))));
        let background = servers.clone();
        let watcher = execution::spawn(move || {
            let configure = |formats: &[FormatPlugin]| {
                if let Some(servers) = background
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
                    servers.update(formats);
                }
            };
            if let Err(error) = watch(&project, &sender, opened, &configure) {
                let _ = deliver(&sender, Err(error));
            }
        })?;
        Ok(Self {
            servers,
            watcher,
            updates,
            previews,
            displayed: None,
        })
    }

    pub(super) fn servers_ready(&self) -> bool {
        self.servers
            .try_lock()
            .is_ok_and(|mut slot| slot.as_mut().is_some_and(BrowserServers::poll))
    }

    pub(super) fn ready(
        &mut self,
        path: Option<&str>,
        observed: Option<Preview>,
    ) -> io::Result<Option<Event>> {
        // Successful loads supply their exact revision. Error screens can open without loading
        // a document, and returning to the picker ends monitoring of the former source.
        if self.displayed.as_deref() != path || observed.is_some() {
            let selected = path.map(|path| {
                observed
                    .filter(|p| p.path == path)
                    .unwrap_or_else(|| Preview::recheck(path))
            });
            self.displayed = path.map(str::to_owned);
            let _ = self.previews.send(selected);
        }
        match self.updates.try_recv() {
            Ok(update) => update.map(Some),
            Err(TryRecvError::Empty) => Ok(None),
            Err(error) => Err(io::Error::other(error)),
        }
    }
}

impl Drop for Refresh {
    fn drop(&mut self) {
        self.watcher.cancel();
        // The watcher may still be scanning. Take ownership so it cannot enqueue another startup after exit.
        let servers = self
            .servers
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        drop(servers);
    }
}

fn deliver(updates: &Sender<io::Result<Event>>, event: io::Result<Event>) -> io::Result<()> {
    execution::wait(updates.send(event))?.map_err(|_| io::ErrorKind::BrokenPipe)?;
    execution::wake();
    Ok(())
}

fn watch(
    project: &sync::Project,
    updates: &Sender<io::Result<Event>>,
    mut opened: watch::Receiver<Option<Preview>>,
    configure_servers: &dyn Fn(&[FormatPlugin]),
) -> io::Result<()> {
    let root = project.root.as_path();
    // Register before the first sync to catch edits that happen during the scan.
    let mut changes = Changes::new(root)?;
    let mut denied: Vec<String> = Vec::new();
    let mut preview: Option<Preview> = None;
    let mut initial = true;
    let mut available = Ok(update::Report::default());
    let mut checked = Instant::now();
    loop {
        if execution::cancelled() {
            return Ok(());
        }
        let startup = initial;
        let batch = if initial {
            initial = false;
            Some(Batch {
                warnings: Vec::new(),
                check_plugins: true,
            })
        } else {
            match execution::wait(async {
                tokio::time::timeout(Duration::from_millis(75), opened.changed()).await
            })? {
                Ok(Ok(())) => preview = opened.borrow_and_update().clone(),
                Ok(Err(_)) => return Ok(()),
                Err(_) => {}
            }
            changes.ready()?
        };
        let check_access = checked.elapsed() >= Duration::from_secs(1);
        if check_access {
            checked = Instant::now();
        }
        let verify = preview
            .as_mut()
            .and_then(|p| p.needs_check(root, check_access && changes.is_polling()));
        // A permission repair can leave both size and modification time unchanged.
        let repaired = check_access
            && denied
                .iter()
                .any(|path| source::open_regular(&root.join(path)).is_ok());
        if batch.is_none() && verify.is_none() && !repaired {
            continue;
        }
        let report = if startup {
            sync::initial_browse(project, &|event| match event {
                sync::StartupEvent::Status(message) => {
                    let _ = deliver(updates, Ok(Event::StartupStatus(message)));
                }
                sync::StartupEvent::VerifiedFormats(formats) => configure_servers(formats),
            })
        } else {
            sync::run_at(project, Run::Browse { verify })
        }
        .map_err(|error| io::Error::other(error.to_string()))?;
        if !startup {
            configure_servers(&report.browse_formats);
        }
        if let Some(open) = &preview
            && report
                .files
                .binary_search_by(|(path, _)| path.cmp(&open.path))
                .is_err()
        {
            preview = None;
        }
        denied = report.read_denied;
        changes.update(report.discovery)?;
        let failed =
            !report.errors.is_empty() || report.files.iter().any(|(_, error)| error.is_some());
        let mut messages = report.errors;
        messages.extend(report.warnings);
        if batch.as_ref().is_some_and(|b| b.check_plugins) {
            available = update::available(root);
        }
        if let Some(batch) = batch {
            messages.extend(batch.warnings);
        }
        let update_notice = match &available {
            Ok(report) => {
                messages.extend(
                    report
                        .errors
                        .iter()
                        .map(|e| format!("Cannot check plugin updates: {e}")),
                );
                report
                    .names()
                    .map(|names| format!("Plugin updates: {names}. Run ardent update"))
            }
            Err(error) => {
                messages.push(format!("Cannot check plugin updates: {error}"));
                None
            }
        };
        let mut warmup = Vec::new();
        let startup_files = startup.then(|| {
            let mut formats = BTreeMap::<String, BTreeSet<String>>::new();
            for file in report.tracked_files {
                let name = &report.browse_formats[file.format].name;
                formats.entry(name.clone()).or_default().insert(file.path);
            }
            let mut ready = 0;
            for plugin in &report.browse_formats {
                if formats.contains_key(&plugin.name) {
                    if plugin.is_prepared() {
                        formats.remove(&plugin.name);
                        ready += 1;
                    } else {
                        warmup.push(plugin.clone());
                    }
                }
            }
            warmup.sort_by(|a, b| a.name.cmp(&b.name));
            FormatWarmup::new(formats, ready)
        });
        let list = FileList {
            files: report.files,
            messages,
            update_notice,
        };
        if deliver(
            updates,
            Ok(Event::Files(
                Box::new(Update {
                    files: list,
                    failed,
                    formats: report.browse_formats,
                    views: report.views,
                    values: report.values,
                    reference_targets: report.reference_targets.0,
                    compilation_dir: report.compilation_dir,
                    authored_view_nodes: report.authored_view_nodes,
                    orphaned_references: report.orphaned_references,
                    conflicting_tag_nodes: report.conflicting_tag_nodes,
                    tag_definitions: report.tag_definitions,
                }),
                startup_files,
            )),
        )
        .is_err()
        {
            return Ok(());
        }
        for plugin in warmup {
            let error = plugin.warm_up().err().map(|error| error.to_string());
            if deliver(
                updates,
                Ok(Event::Prepared {
                    format: plugin.name,
                    error,
                }),
            )
            .is_err()
            {
                return Ok(());
            }
        }
    }
}
