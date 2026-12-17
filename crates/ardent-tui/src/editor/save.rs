//! Keep write results available through draft cancellation, reloads and terminal shutdown.

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Weak};

use ardent_core::layout::{PublishedDirectory, RecoveryRequired};
use ardent_core::properties::{EditKind, EditTarget, SaveError, SaveResult};

use super::{Draft, PickerPreview, PropertyCursor, PropertyList, SavedDeclaration};
use crate::message_bar::Bar;
use crate::{Browser, Document, SavedSelection};

#[derive(Default)]
pub(super) struct PendingSave {
    receiver: Option<Receiver<SaveResult>>,
    command: Option<Box<Bar>>,
}

impl Drop for PendingSave {
    fn drop(&mut self) {
        if let Some(result) = self.receiver.take() {
            crate::writes::retain(move || {
                match result
                    .recv()
                    .map_err(|_| io::Error::other("The save worker stopped."))?
                {
                    Ok(_) => Ok(()),
                    Err(SaveError::Rejected(error))
                        if error.kind() == io::ErrorKind::Interrupted =>
                    {
                        Ok(())
                    }
                    Err(error) => Err(crate::writes::diagnostic(error)),
                }
            });
        }
    }
}

impl PendingSave {
    fn poll(&mut self) -> Option<SaveResult> {
        let result = match self.receiver.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(SaveError::RecoveryRequired(RecoveryRequired(
                "The save worker stopped before reporting the outcome.".into(),
            ))),
            Ok(result) => result,
        };
        self.receiver = None;
        Some(result)
    }
}

pub(super) enum Retry {
    Directory(PublishedDirectory),
    Sync,
    Reload,
}

impl Retry {
    fn operation(&self) -> &'static str {
        match self {
            Self::Directory(_) => "directory sync",
            Self::Sync => "sync",
            Self::Reload => "reload",
        }
    }

    pub(super) fn target(&self, original: &EditTarget) -> EditTarget {
        let kind = match self {
            Self::Directory(directory) => EditKind::SyncDirectory(directory.clone()),
            Self::Sync | Self::Reload => EditKind::RefreshSource,
        };
        EditTarget {
            kind,
            ..original.clone()
        }
    }
}

impl Draft {
    pub(super) fn start_save(&mut self, receiver: Receiver<SaveResult>) {
        self.pending.receiver = Some(receiver);
    }

    pub(crate) fn saving(&self) -> bool {
        self.pending.receiver.is_some()
    }

    fn retry_refresh(&mut self, retry: Retry, node_path: Option<String>, error: &str) -> String {
        if let Some(node_path) = node_path {
            self.target.node = node_path;
        }
        let operation = retry.operation();
        self.retry = Some(retry);
        self.picker = None;
        self.choices = None;
        self.list = None;
        self.composite = None;
        self.ordinary_list = None;
        self.confirmation = None;
        format!("Saved. Press Enter to retry {operation}. {error}")
    }
}

impl PropertyCursor {
    pub(super) fn submitted(&mut self, result: io::Result<Receiver<SaveResult>>) {
        let Some(draft) = &mut self.draft else { return };
        self.error_scroll = 0;
        self.error = match result {
            Ok(pending) => {
                draft.start_save(pending);
                None
            }
            Err(error) => Some(error.to_string()),
        };
    }

    fn save_failed(&mut self, error: SaveError) {
        let Some(draft) = &mut self.draft else { return };
        self.error = Some(match error {
            SaveError::Rejected(error) => {
                if let Some(input) = error
                    .get_ref()
                    .and_then(|e| e.downcast_ref::<ardent_core::properties::RequiredInput>())
                {
                    draft.target.kind.prompt(input.clone());
                    draft.text = input.field.suggestion.clone().unwrap_or_default();
                    draft.caret = draft.text.len();
                    draft.list = None;
                    draft.ordinary_list = None;
                    draft.choices = None;
                    draft.confirmation = None;
                }
                if matches!(
                    draft.target.kind,
                    EditKind::Command { .. } | EditKind::RestoreValue { .. }
                ) {
                    self.draft = None;
                }
                error.to_string()
            }
            SaveError::RecoveryRequired(_) => {
                self.draft = None;
                error.to_string()
            }
            SaveError::DirectorySync { node_path, error } => draft.retry_refresh(
                Retry::Directory(error.directory),
                node_path,
                &error.source.to_string(),
            ),
            SaveError::Sync { node_path, error } => {
                draft.retry_refresh(Retry::Sync, Some(node_path), &error)
            }
            SaveError::Reload { node_path, error } => {
                draft.retry_refresh(Retry::Reload, Some(node_path), &error)
            }
        });
        self.error_scroll = 0;
    }
}

impl Browser {
    pub(crate) fn submit_command(
        &mut self,
        target: &EditTarget,
        candidate: String,
        retry: &mut Option<Bar>,
        submit: impl FnOnce(&EditTarget, &str, Weak<()>) -> io::Result<Receiver<SaveResult>>,
    ) -> io::Result<()> {
        let cursor = self
            .opened
            .as_mut()
            .and_then(|file| file.screen.editor_page_mut())
            .and_then(|page| page.cursor.as_mut())
            .ok_or_else(|| io::Error::other("Selection changed"))?;
        let mut draft = Draft::new(target, self.property_editor, None);
        draft.start_save(submit(target, &candidate, Arc::downgrade(&draft.lifetime))?);
        draft.pending.command = retry.take().map(Box::new);
        draft.text = candidate;
        draft.caret = draft.text.len();
        cursor.start_draft(Ok(draft));
        Ok(())
    }

    pub(crate) fn poll_save(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        let Some(file) = &mut self.opened else {
            return false;
        };
        let Some(page) = file.screen.editor_page_mut() else {
            return false;
        };
        let Some(cursor) = &mut page.cursor else {
            return false;
        };
        let Some(draft) = &mut cursor.draft else {
            return false;
        };
        if let Some(result) = draft.picker.as_mut().and_then(PickerPreview::poll) {
            cursor.error = result.err().map(|error| error.to_string());
            cursor.error_scroll = 0;
            return true;
        }
        let Some(result) = draft.pending.poll() else {
            return false;
        };
        let selected = match (result, draft.pending.command.take()) {
            (Ok(selected), _) => selected,
            (Err(SaveError::Rejected(error)), Some(bar)) => {
                cursor.draft = None;
                self.restore_bar(Some(*bar), error.to_string());
                return true;
            }
            (Err(error), _) => {
                cursor.save_failed(error);
                return true;
            }
        };
        if matches!(draft.target.kind, EditKind::RenameProperty { .. })
            && let Some((owner, _)) = draft.target.row_name.rsplit_once('.')
        {
            cursor.saved_declaration = Some(SavedDeclaration::Renamed(
                draft.target.row_name.clone(),
                format!("{owner}.{}", draft.text),
            ));
        } else if matches!(draft.target.kind, EditKind::DeleteProperty { .. }) {
            cursor.saved_declaration = Some(SavedDeclaration::Deleted);
        }
        let added = draft.add_property.as_ref().map(|_| draft.target.clone());
        let saved = selected.map(|node| SavedSelection {
            node,
            moved_rows: None,
            property: (cursor.list != PropertyList::Node)
                .then(|| (cursor.list, draft.target.row_name.clone())),
        });
        cursor.draft = None;
        cursor.error = None;
        if cursor.list == PropertyList::Node || saved.is_some() {
            page.saved_selection = saved;
            page.cursor = None;
        }
        page.added_property = added;
        if let Some(opened) = self.opened.take() {
            self.reload(opened, None, load);
        }
        true
    }
}
