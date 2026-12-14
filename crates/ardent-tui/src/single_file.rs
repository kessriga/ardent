//! Open a source document with the reload and save operations for that file.

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use ardent_core::actions::AvailableActions;
use ardent_core::config::BrowserPreferences;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_execution::Job;
use crossterm::event::{KeyCode, KeyEvent};

use crate::keymap::Action;
use crate::{
    Browser, BrowserTheme, Document, FileList, Focus, OpenFile, Page, Screen, configured, terminal,
};

pub(super) type Inspect = dyn Fn(&str, &str) -> io::Result<AvailableActions> + Send + Sync;

pub(super) type Save =
    dyn Fn(&EditTarget, &str, &dyn Fn() -> bool) -> io::Result<Option<String>> + Send + Sync;

pub use ardent_core::config::ConfigScope as SettingsScope;

/// A settings file with its own source operations, or the expected path of an absent file.
pub enum SettingsFile {
    File(Box<SingleFile>),
    Missing(PathBuf),
}

pub(super) type OpenSettings = dyn Fn(SettingsScope) -> io::Result<SettingsFile> + Send + Sync;
type Reload = dyn Fn() -> io::Result<Document> + Send + Sync;

pub(super) struct OpeningSettings {
    scope: SettingsScope,
    job: Job<io::Result<SettingsFile>>,
    keys: Vec<KeyEvent>,
}

pub(super) enum EmbeddedFile {
    Source(Box<SingleFile>),
    Settings(SettingsScope, SettingsFile, Vec<KeyEvent>),
}

pub(super) struct EmbeddedSession {
    pub browser: Browser,
    pub reload: Box<Reload>,
    pub save: Arc<Save>,
}

/// A file snapshot and the host operations that act on its source.
pub struct SingleFile {
    pub(super) document: Document,
    pub(super) reload: Box<Reload>,
    pub(super) inspect: Arc<Inspect>,
    pub(super) save: Arc<Save>,
}

impl SingleFile {
    /// Bind reload, source action inspection and save to the same file. Inspection receives the
    /// node path and document revision. A successful rename returns the new node path.
    pub fn new(
        document: Document,
        reload: impl Fn() -> io::Result<Document> + Send + Sync + 'static,
        inspect: impl Fn(&str, &str) -> io::Result<AvailableActions> + Send + Sync + 'static,
        save: impl Fn(&EditTarget, &str, &dyn Fn() -> bool) -> io::Result<Option<String>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self {
            document,
            reload: Box::new(reload),
            inspect: Arc::new(inspect),
            save: Arc::new(save),
        }
    }
}

impl Browser {
    pub(super) fn shows_project_explorer(&self) -> bool {
        self.settings_scope.is_some() || !self.is_single_file()
    }

    pub(super) fn is_single_file(&self) -> bool {
        self.inspect_source.is_some() || self.settings_scope.is_some()
    }

    pub(super) fn open_single_document(
        &mut self,
        document: Document,
        inspect: Arc<Inspect>,
    ) -> io::Result<()> {
        let mut page = if self.settings_scope.is_some() {
            Page::settings(document)?
        } else {
            Page::new(document)?
        };
        page.restrict_to_source();
        self.opened = Some(OpenFile {
            path: page.document.outline.nodes[0].label.clone(),
            screen: Screen::Outline(page),
        });
        self.focus = Focus::Outline;
        self.inspect_source = Some(inspect);
        Ok(())
    }

    pub(super) fn cancel_settings(&mut self) -> Option<SettingsScope> {
        self.opening_settings.take().map(|opening| {
            opening.job.cancel();
            opening.scope
        })
    }

    pub(super) fn queue_settings_key(&mut self, key: KeyEvent, action: Option<Action>) -> bool {
        let Some(opening) = &mut self.opening_settings else {
            return false;
        };
        if key.code == KeyCode::Esc {
            self.cancel_settings();
            return true;
        }
        if opening.keys.is_empty() {
            if matches!(action, Some(Action::FocusExplorer | Action::SwitchFocus)) {
                self.cancel_settings();
                return false;
            }
            if action == Some(Action::BrowseSettings)
                || (self.focus == Focus::Explorer && action == Some(Action::Open))
                || (key.code == KeyCode::Char('q') && key.modifiers.is_empty())
            {
                return false;
            }
        }
        opening.keys.push(key);
        true
    }

    pub(super) fn cycle_settings(&mut self) -> bool {
        let Some(open) = self.open_settings.clone() else {
            return false;
        };
        self.cancel_pending_open();
        let current = self.cancel_settings().or(self.settings_scope);
        let scope = match current {
            None => SettingsScope::Project,
            Some(SettingsScope::Project) => SettingsScope::User,
            Some(SettingsScope::User) => return self.settings_scope.is_some(),
        };
        match ardent_execution::spawn(move || open(scope)) {
            Ok(job) => {
                self.opening_settings = Some(OpeningSettings {
                    scope,
                    job,
                    keys: Vec::new(),
                })
            }
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
        false
    }

    pub(super) fn settings_ready(&mut self) -> bool {
        let Some(OpeningSettings { scope, job, keys }) = self
            .opening_settings
            .take_if(|opening| opening.job.is_finished())
        else {
            return false;
        };
        match job.join().and_then(|file| file) {
            Ok(file) => self.pending_file = Some(EmbeddedFile::Settings(scope, file, keys)),
            Err(error) => self.closed_draft_message = Some(error.to_string()),
        }
        true
    }

    pub(super) fn embedded_session(&self, file: EmbeddedFile) -> io::Result<EmbeddedSession> {
        let mut browser = Self::new(FileList::default());
        browser.theme = self.theme.clone();
        browser.keymap = self.keymap.clone();
        browser.keymap_error = self.keymap_error.clone();
        browser.property_editor = self.property_editor;
        browser.message_hold = self.message_hold;
        browser.dropdown_visible_rows = self.dropdown_visible_rows;
        browser.show_key_hints = self.show_key_hints;
        let file = match file {
            EmbeddedFile::Source(file) => file,
            EmbeddedFile::Settings(scope, file, _) => {
                browser.settings_scope = Some(scope);
                browser.explorer = self.explorer.clone();
                browser.list = self.list.clone();
                browser.open_settings.clone_from(&self.open_settings);
                match file {
                    SettingsFile::File(file) => file,
                    SettingsFile::Missing(path) => {
                        browser.focus = Focus::Outline;
                        browser.opened = Some(OpenFile {
                            path: path.display().to_string(),
                            screen: Screen::Unavailable {
                                message: format!("No settings file at {}", path.display()),
                                scroll: 0,
                                previous: None,
                            },
                        });
                        return Ok(EmbeddedSession {
                            browser,
                            reload: Box::new(|| Err(io::Error::other("No settings file to load"))),
                            save: Arc::new(|_, _, _| {
                                Err(io::Error::other("No settings file to edit"))
                            }),
                        });
                    }
                }
            }
        };
        browser.open_single_document(file.document, file.inspect)?;
        Ok(EmbeddedSession {
            browser,
            reload: file.reload,
            save: file.save,
        })
    }
}

impl Page {
    pub(super) fn restrict_to_source(&mut self) {
        self.source_only = true;
        self.document
            .edits
            .retain(|_, target| matches!(target.kind, EditKind::Source { .. }));
    }
}

/// Open a file while accepting terminal events during format selection and preparation.
///
/// # Errors
///
/// Returns opening errors and the same terminal, refresh and write errors as [`run_single_file`].
pub fn load_single_file(
    open: impl FnOnce() -> io::Result<SingleFile> + Send + 'static,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    mut refresh_theme: impl FnMut() -> io::Result<Option<BrowserTheme>>,
) -> io::Result<()> {
    let mut browser = configured(FileList::default(), theme, preferences);
    browser.opening_file = Some(ardent_execution::spawn(open)?);
    terminal::run(
        browser,
        |_| Err(io::Error::other("File not loaded")),
        |_| Ok(refresh_theme()?.map(crate::BrowserUpdate::Theme)),
        |_, _, _| Err(io::Error::other("File not loaded")),
    )
}

/// Browse a source file in a new terminal session. Existing views can open it with
/// [`crate::BrowserUpdate::OpenSingleFile`].
///
/// # Errors
///
/// Returns an error for an invalid outline, an unavailable terminal or a failed theme refresh.
/// After restoring the terminal, reports unread write errors, including sync failures after a committed edit.
pub fn run_single_file(
    file: SingleFile,
    theme: BrowserTheme,
    preferences: Result<BrowserPreferences, String>,
    mut refresh_theme: impl FnMut() -> io::Result<Option<BrowserTheme>>,
) -> io::Result<()> {
    let mut browser = configured(FileList::default(), theme, preferences);
    browser.open_single_document(file.document, file.inspect)?;
    browser.loader = Some(Arc::new(move |_| (file.reload)()));
    terminal::run(
        browser,
        |_| Err(io::Error::other("File not loaded")),
        |_| Ok(refresh_theme()?.map(crate::BrowserUpdate::Theme)),
        move |target, text, active| (file.save)(target, text, active),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::{Paging, snapshot};
    use crate::tests::{editing_document, files};
    use ardent_core::actions::ArgumentEditor;
    use crossterm::event::KeyCode;

    fn file_document(value: &str) -> io::Result<Document> {
        use ardent_core::properties::Property;
        use ardent_core::tags::FormatTag;
        let mut doc = editing_document(value)?;
        let ty = doc.outline.nodes[1].type_tag.clone();
        doc.tag_definitions.extend_format_metadata(
            [(
                ty.clone(),
                FormatTag {
                    show_when_empty: Some(false),
                    ..Default::default()
                },
            )]
            .into(),
        );
        Arc::make_mut(&mut doc.properties)
            .get_mut(&1)
            .expect("properties")[0] = Property {
            name: "base".into(),
            value: ty,
            inline: false,
        };
        doc.declarations.insert((1, 0), "system.root.base".into());
        doc.declarations.insert((1, 2), "demo.deadline".into());
        let target = doc.edits.get_mut(&(1, 2)).expect("deadline target");
        target.kind = EditKind::Source {
            revision: doc.action_revision.clone(),
            editor: ArgumentEditor::SingleLine,
        };
        target.row_name = "demo.deadline".into();
        Ok(doc)
    }

    #[test]
    fn opening_a_project_file_supersedes_pending_settings() {
        let mut browser = Browser::new(files(None));
        browser.open_settings = Some(Arc::new(|_| Ok(SettingsFile::Missing("settings".into()))));
        browser.cycle_settings();
        assert!(browser.opening_settings.is_some());
        browser.enter(&|_| editing_document("file"));
        assert!(browser.opening_settings.is_none());
        assert!(!browser.settings_ready());
        assert_eq!(browser.open_path(), Some("notes.md"));
    }

    #[test]
    fn settings_cycle_through_both_scopes_and_keep_the_parent_selection() -> io::Result<()> {
        use crossterm::event::KeyCode::{Char, Down, Esc};
        let wait = |browser: &mut Browser| {
            let start = std::time::Instant::now();
            while !browser.settings_ready() {
                assert!(start.elapsed() < std::time::Duration::from_secs(3));
                std::thread::yield_now();
            }
        };

        let load = |_: &str| editing_document("parent");
        let press = |browser: &mut Browser, key: KeyCode| {
            browser.handle_key(key.into(), &Paging::default(), &load, |_, _, _| {
                Err(io::Error::other("unexpected save"))
            })
        };
        let mut parent = Browser::new(files(None));
        parent.enter(&load);
        press(&mut parent, Down);
        parent.open_settings = Some(Arc::new(|scope| match scope {
            SettingsScope::Project => Ok(SettingsFile::File(Box::new(SingleFile::new(
                file_document("project")?,
                || file_document("project"),
                |_, _| Ok(AvailableActions::default()),
                |_, _, _| Err(io::Error::other("unexpected save")),
            )))),
            SettingsScope::User => Ok(SettingsFile::Missing("user/config.yaml".into())),
        }));
        assert!(!press(&mut parent, Char('S')));
        wait(&mut parent);
        let file = parent.pending_file.take().expect("project request");
        let mut project = parent.embedded_session(file)?.browser;
        let frame = snapshot(&project, 110, 30).0.join("\n");
        assert!(
            frame.contains("Project Settings") && frame.contains("system"),
            "{frame}"
        );
        assert!(press(&mut project, Esc));
        assert!(!press(&mut project, Char('S')));
        wait(&mut project);
        let file = project.pending_file.take().expect("user request");
        let mut user = parent.embedded_session(file)?.browser;
        let frame = snapshot(&user, 110, 30).0.join("\n");
        assert!(
            frame.contains("User Settings") && frame.contains("user/config.yaml"),
            "{frame}"
        );
        assert!(!press(&mut user, Char('e')));
        assert!(press(&mut user, Esc));
        assert!(press(&mut user, Char('S')));
        assert!(user.pending_file.is_none());
        assert!(matches!(parent.screen(), Some(Screen::Outline(page)) if page.tree.selected == 1));
        Ok(())
    }

    #[test]
    fn embedded_file_edits_source_and_inspects_format_declarations_read_only() -> io::Result<()> {
        use KeyCode::{Char, Down, Enter, Esc};
        use std::sync::{Mutex, mpsc};
        let project_load = |_: &str| editing_document("project");
        let mut parent = Browser::new(files(None));
        parent.enter(&project_load);
        parent.key(Down, 8, false, &project_load);
        let source = Arc::new(Mutex::new("standalone".to_owned()));
        let read = Arc::clone(&source);
        let write = Arc::clone(&source);
        let file = SingleFile::new(
            file_document("standalone")?,
            move || file_document(&read.lock().expect("file")),
            |_, _| Ok(AvailableActions::default()),
            move |target, text, active| {
                assert!(active());
                assert_eq!(target.row_name, "demo.deadline");
                text.clone_into(&mut write.lock().expect("file"));
                Ok(None)
            },
        );
        parent.apply(
            crate::BrowserUpdate::OpenSingleFile(Box::new(file)),
            &project_load,
        );
        let file = parent.pending_file.take().expect("file open request");
        let session = parent.embedded_session(file)?;
        let mut child = session.browser;
        child.set_focus(Focus::Explorer);
        assert_eq!(child.focus, Focus::Outline);
        let load = |_: &str| (session.reload)();
        child.key(Down, 8, false, &load);
        child.key(Char('p'), 8, false, &load);
        child.show_key_hints = true;
        let frame = snapshot(&child, 110, 30).0.join("\n");
        assert!(frame.contains("standalone"), "{frame}");
        assert!(
            !frame.contains("Explorer")
                && !frame.contains("add property")
                && !frame.contains("@create-node"),
            "{frame}"
        );

        child.select_inspector_path(&["demo.deadline"], &load);
        child.key(Char('e'), 8, false, &load);
        child.key(Char('!'), 8, false, &load);
        child.handle_key(
            Enter.into(),
            &Paging::default(),
            &load,
            |target, text, active| {
                let (send, receive) = mpsc::channel();
                send.send((session.save)(target, text, &|| active.strong_count() > 0))
                    .expect("save");
                Ok(receive)
            },
        );
        assert!(child.poll_save(&load));
        assert_eq!(&*source.lock().expect("saved file"), "standalone!");
        child.select_inspector_path(&["system.root.base"], &load);
        child.key(Char('t'), 8, false, &load);
        child.select_inspector_path(&["system.root.show-when-empty"], &load);
        for key in ['e', 'x', 'o', 'a', 'd'] {
            child.key(Char(key), 8, false, &load);
            assert!(!child.typing());
        }
        let frame = snapshot(&child, 110, 30).0.join("\n");
        assert!(frame.contains("show-when-empty: false"), "{frame}");
        assert!(
            !frame.contains("append item") && !frame.contains("add property"),
            "{frame}"
        );
        let escape = |browser: &mut Browser| {
            browser.handle_key(Esc.into(), &Paging::default(), &load, |_, _, _| {
                Err(io::Error::other("unexpected save"))
            })
        };
        assert!(!escape(&mut child));
        assert!(!escape(&mut child));
        assert!(escape(&mut child));
        assert!(
            matches!(parent.screen(), Some(Screen::Outline(page)) if page.tree.selected == 1 && page.properties(1)[2].value == "project")
        );
        Ok(())
    }
}
