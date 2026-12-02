//! Keep early file opens off the terminal thread until their format is ready.
use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::{Browser, Document};

/// Progress for the format plugins selected by the initial project sync.
#[derive(Default)]
pub struct FormatWarmup {
    remaining: BTreeMap<String, BTreeSet<String>>,
    total: usize,
    requested: Option<String>,
    pub(super) sync_status: Option<String>,
}

impl FormatWarmup {
    /// Track the files that must wait for preparation. The total includes formats ready during sync.
    pub fn new(remaining: BTreeMap<String, BTreeSet<String>>, already_ready: usize) -> Self {
        let total = already_ready + remaining.len();
        Self {
            remaining,
            total,
            requested: None,
            sync_status: None,
        }
    }

    pub(super) fn pending(self) -> Option<Self> {
        (!self.remaining.is_empty()).then_some(self)
    }

    pub(super) fn status(&self) -> String {
        match self.remaining.first_key_value() {
            Some((name, _)) => format!(
                "Loading formats {}/{} · {name}",
                self.total - self.remaining.len(),
                self.total
            ),
            None => self
                .sync_status
                .as_deref()
                .unwrap_or("Finding project files…")
                .into(),
        }
    }

    pub(super) fn defer(&mut self, path: &str) -> bool {
        if self.remaining.values().any(|paths| paths.contains(path)) {
            self.requested = Some(path.to_owned());
            return true;
        }
        false
    }
}

impl Browser {
    pub(super) fn cancel_pending_open(&mut self) {
        if let Some(startup) = &mut self.startup {
            startup.requested = None;
        }
    }

    pub(super) fn format_prepared(
        &mut self,
        format: &str,
        error: Option<String>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let Some(startup) = &mut self.startup else {
            return;
        };
        let Some(paths) = startup.remaining.remove(format) else {
            return;
        };
        let requested = startup.requested.take_if(|path| paths.contains(path));
        if startup.remaining.is_empty() {
            self.startup = None;
        }
        if let Some(error) = error {
            self.list
                .messages
                .push(format!("Could not prepare format {format}: {error}"));
            return;
        }
        if requested.is_some_and(|path| {
            self.explorer
                .selected_entry()
                .is_some_and(|entry| entry.path == path)
        }) {
            self.enter(load);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrowserUpdate, FileList};
    use std::cell::RefCell;

    #[test]
    fn early_enter_waits_only_for_the_selected_format() {
        let paths = ["a.md", "b.rs"];
        let files = FileList {
            files: paths.map(|s| (s.to_owned(), None)).into(),
            ..FileList::default()
        };
        let formats = BTreeMap::from([
            ("markdown".into(), BTreeSet::from(["a.md".into()])),
            ("rust".into(), BTreeSet::from(["b.rs".into()])),
        ]);
        let opened = RefCell::new(Vec::new());
        let load = |path: &str| {
            opened.borrow_mut().push(path.to_owned());
            Ok(crate::tests::scanned_document(
                "markdown",
                path,
                String::new(),
                &[],
            ))
        };
        let mut browser = Browser::new(FileList::default());
        browser.apply(
            BrowserUpdate::Startup {
                files,
                formats: FormatWarmup::new(formats, 0),
            },
            &load,
        );
        browser.enter(&load);
        assert!(opened.borrow().is_empty());
        assert_eq!(
            browser
                .startup
                .as_ref()
                .map(FormatWarmup::status)
                .as_deref(),
            Some("Loading formats 0/2 · markdown")
        );
        browser.key(crate::KeyCode::Char('j'), 4, false, &load);
        browser.key(crate::KeyCode::Char('k'), 4, false, &load);
        browser.format_prepared("markdown", None, &load);
        assert!(opened.borrow().is_empty());
        browser.enter(&load);
        assert_eq!(opened.borrow().as_slice(), ["a.md"]);
        assert_eq!(
            browser
                .startup
                .as_ref()
                .map(FormatWarmup::status)
                .as_deref(),
            Some("Loading formats 1/2 · rust")
        );
        browser.close();
        browser.key(crate::KeyCode::Char('j'), 4, false, &load);
        browser.enter(&load);
        browser.key(crate::KeyCode::Char('?'), 4, false, &load);
        browser.format_prepared("rust", None, &load);
        assert_eq!(opened.borrow().as_slice(), ["a.md", "b.rs"]);
        assert!(browser.startup.is_none());
        browser.startup = FormatWarmup::new(
            BTreeMap::from([("rust".into(), BTreeSet::from(["b.rs".into()]))]),
            1,
        )
        .pending();
        browser.format_prepared("rust", Some("test failure".into()), &load);
        assert!(browser.startup.is_none());
        assert!(
            browser
                .messages()
                .any(|message| message.contains("test failure"))
        );
    }
}
