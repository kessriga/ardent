//! Keep write results available through draft cancellation, reloads and terminal shutdown.

use std::io;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Weak};

use ardent_core::properties::{EditKind, EditTarget, SaveError, SaveResult};

use super::{Draft, PickerPreview, PropertyList, SavedDeclaration};
use crate::{Browser, Document, SavedSelection};

#[derive(Default)]
pub(super) struct PendingSave(Option<Receiver<SaveResult>>);

impl Drop for PendingSave {
    fn drop(&mut self) {
        if let Some(result) = self.0.take() {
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
        let result = match self.0.as_ref()?.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err(io::Error::other("The save worker stopped.").into())
            }
            Ok(result) => result,
        };
        self.0 = None;
        Some(result)
    }
}

impl Draft {
    pub(super) fn start_save(&mut self, receiver: Receiver<SaveResult>) {
        self.pending.0 = Some(receiver);
    }

    pub(crate) fn saving(&self) -> bool {
        self.pending.0.is_some()
    }

    fn retry_refresh(&mut self, node_path: String, operation: &str, error: &str) -> String {
        self.target.node = node_path;
        self.target.kind = EditKind::RefreshSource;
        self.picker = None;
        format!("Source saved. Press Enter to retry {operation}. {error}")
    }
}

impl Browser {
    pub(crate) fn submit_command(
        &mut self,
        target: &EditTarget,
        candidate: String,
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
        let selected = match result {
            Ok(selected) => selected,
            Err(error) => {
                cursor.error = Some(match error {
                    SaveError::Rejected(error) => {
                        if matches!(draft.target.kind, EditKind::Command { .. }) {
                            cursor.draft = None;
                        }
                        error.to_string()
                    }
                    SaveError::Sync { node_path, error } => {
                        draft.retry_refresh(node_path, "sync", &error)
                    }
                    SaveError::Reload { node_path, error } => {
                        draft.retry_refresh(node_path, "reload", &error)
                    }
                });
                cursor.error_scroll = 0;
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
