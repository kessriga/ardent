//! Report preparation done by the initial sync before it can publish the file list.
use crate::tracked::TrackedFile;
use ardent_format::{FormatPlugin, RuntimeError};
use std::collections::BTreeSet;

pub(crate) enum Event<'a> {
    Status(String),
    VerifiedFormats(&'a [FormatPlugin]),
}

pub(super) struct Preparation<'a> {
    total: usize,
    remaining: BTreeSet<String>,
    status: &'a dyn Fn(Event<'_>),
}

impl<'a> Preparation<'a> {
    pub(super) fn new(
        files: &[TrackedFile],
        formats: &[FormatPlugin],
        status: &'a dyn Fn(Event<'_>),
    ) -> Self {
        let used: BTreeSet<_> = files.iter().map(|file| file.format).collect();
        let total = used.len();
        let remaining = used
            .into_iter()
            .map(|index| &formats[index])
            .filter(|plugin| !plugin.is_prepared())
            .map(|plugin| plugin.name.clone())
            .collect();
        Self {
            total,
            remaining,
            status,
        }
    }

    pub(super) fn prepare(&mut self, plugin: &FormatPlugin) -> Result<(), RuntimeError> {
        if self.remaining.contains(&plugin.name) {
            let ready = self.total - self.remaining.len();
            (self.status)(Event::Status(format!(
                "Loading formats {ready}/{} · {}",
                self.total, plugin.name
            )));
            plugin.warm_up()?;
            self.remaining.remove(&plugin.name);
            (self.status)(Event::Status(format!(
                "Scanning project files · {}/{} formats ready",
                ready + 1,
                self.total
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{self as sync, Project};
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::io;
    use std::path::Path;

    #[test]
    fn progress_counts_formats_on_the_first_scan_and_skips_current_structures() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let ardent = root.join(".ardent");
        for name in ["markdown", "rust"] {
            let bundled = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../plugins")
                .join(name);
            let installed = ardent.join("plugins").join(name);
            fs::create_dir_all(&installed)?;
            for file in ["plugin.yaml", "format.wasm"] {
                fs::copy(bundled.join(file), installed.join(file))?;
            }
        }
        fs::write(
            ardent.join("config.yaml"),
            "schema: 1\nformats: {markdown: {}, rust: {}}\n",
        )?;
        fs::write(root.join("a.md"), "# A\n")?;
        fs::write(root.join("b.md"), "# B\n")?;
        fs::write(root.join("z.rs"), "impl Engine {}\n")?;
        let progress = RefCell::new(Vec::new());
        let verified = Cell::new(false);
        let browse = || {
            sync::initial_browse(&Project::new(root), &|message| {
                match message {
                    super::Event::VerifiedFormats(formats) => {
                        assert!(formats.iter().any(|format| format.name == "rust" && format.language_server.is_some()));
                        verified.set(true);
                    }
                    super::Event::Status(message) => {
                        if message.starts_with("Loading formats") {
                            assert!(verified.get(), "start the servers before the scan prepares its formats");
                        }
                        progress.borrow_mut().push(message);
                    }
                }
            })
            .map_err(|error| io::Error::other(error.to_string()))
        };
        assert_eq!(browse()?.scanned, 3);
        let messages = progress.take();
        let loading: Vec<_> = messages
            .iter()
            .filter(|s| s.starts_with("Loading formats"))
            .map(String::as_str)
            .collect();
        assert_eq!(
            loading,
            [
                "Loading formats 0/2 · markdown",
                "Loading formats 1/2 · rust"
            ]
        );
        verified.set(false);
        assert_eq!(browse()?.scanned, 0);
        assert!(verified.get(), "cached formats also start their servers");
        assert!(progress.take().is_empty());
        Ok(())
    }
}
