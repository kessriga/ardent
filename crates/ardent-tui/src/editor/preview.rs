use std::io;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use ardent_core::actions::ActionId;
use ardent_core::actions::{ActionPreview, PreviewRequest, SourceActions};
use ardent_core::properties::{EditKind, EditTarget};

/// A property chosen in the picker keeps its editor open while the host verifies the edit.
pub(super) enum PickerPreview {
    Editing,
    Pending(Receiver<io::Result<(String, String)>>),
    Ready { digest: String, review: String },
}

impl PickerPreview {
    pub(super) fn start(
        target: &EditTarget,
        value: String,
        service: Arc<Mutex<dyn SourceActions + Send>>,
        lifetime: Weak<()>,
    ) -> io::Result<Self> {
        let EditKind::Source { revision, .. } = &target.kind else {
            return Err(io::Error::other("A source property is required"));
        };
        let revision = revision.clone();
        let node = target.node.clone();
        let request = PreviewRequest {
            verb: ActionId::SetProperty,
            arguments: vec![target.row_name.clone(), value],
            initialization: Vec::new(),
            scope: None,
        };
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("property-preview".into())
            .spawn(move || {
                let result = preview_when_available(&lifetime, || {
                    service
                        .lock()
                        .map_err(|_| io::Error::other("source action service unavailable"))?
                        .preview(&node, &revision, &request, &|| lifetime.strong_count() > 0)
                })
                .and_then(|preview| match preview {
                    ActionPreview::Complete {
                        digest,
                        replacements,
                        moves,
                        ..
                    } => Ok((
                        digest,
                        crate::replacement_review::lines(&replacements, &moves).join("\n"),
                    )),
                    ActionPreview::Outstanding { .. } => {
                        Err(io::Error::other("Property edit has unresolved inputs"))
                    }
                });
                let _ = sender.send(result);
            })?;
        Ok(Self::Pending(receiver))
    }

    pub(super) fn poll(&mut self) -> Option<io::Result<()>> {
        let Self::Pending(receiver) = self else {
            return None;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("The preview worker stopped")),
        };
        *self = Self::Editing;
        Some(result.map(|(digest, review)| *self = Self::Ready { digest, review }))
    }
}

// Refresh can briefly hold the project lock after creating the node being edited.
fn preview_when_available(
    lifetime: &Weak<()>,
    mut preview: impl FnMut() -> io::Result<ActionPreview>,
) -> io::Result<ActionPreview> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while lifetime.strong_count() > 0 {
        match preview() {
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    Err(io::ErrorKind::Interrupted.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refresh_can_release_the_project_lock_before_preview_retries() -> io::Result<()> {
        let lifetime = Arc::new(());
        let mut calls = 0;
        let preview = preview_when_available(&Arc::downgrade(&lifetime), || {
            calls += 1;
            if calls == 1 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            Ok(ActionPreview::Complete {
                moves: Vec::new(),
                replacements: Vec::new(),
                node_path: "file#child".into(),
                digest: "valid".into(),
            })
        })?;
        assert_eq!(calls, 2);
        assert!(matches!(preview, ActionPreview::Complete { .. }));
        Ok(())
    }
}
