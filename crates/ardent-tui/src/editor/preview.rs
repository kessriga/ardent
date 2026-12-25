use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ardent_core::actions::{ActionId, ActionPreview, PreviewRequest, SourceActions};
use ardent_core::properties::{EditKind, EditTarget};
use ardent_execution::{self as execution, Job};

/// A property chosen in the picker keeps its editor open while the host verifies the edit.
pub(super) enum PickerPreview {
    Editing,
    Pending(Option<Job<io::Result<(String, String)>>>),
    Ready { digest: String, review: String },
}

impl Drop for PickerPreview {
    fn drop(&mut self) {
        if let Self::Pending(Some(job)) = self {
            job.cancel();
        }
    }
}

impl PickerPreview {
    pub(super) fn start(
        target: &EditTarget,
        value: String,
        service: Arc<Mutex<dyn SourceActions + Send>>,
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
        let job = execution::spawn(move || {
            preview_when_available(|| {
                execution::acquire(&*service)?
                    .preview(&node, &revision, &request, &|| !execution::cancelled())
            })
            .and_then(property_review)
        })?;
        Ok(Self::Pending(Some(job)))
    }

    pub(super) fn poll(&mut self) -> Option<io::Result<()>> {
        let Self::Pending(pending) = self else {
            return None;
        };
        let job = pending.take_if(|job| job.is_finished())?;
        let result = job.join().and_then(|result| result);
        *self = Self::Editing;
        Some(result.map(|(digest, review)| *self = Self::Ready { digest, review }))
    }
}

fn property_review(preview: ActionPreview) -> io::Result<(String, String)> {
    match preview {
        ActionPreview::Complete {
            digest,
            replacements,
            moves,
            notes,
            ..
        } => {
            let mut lines = crate::replacement_review::lines(&replacements, &moves);
            lines.extend(
                notes
                    .iter()
                    .map(|note| crate::project_dialog::review_text(note)),
            );
            Ok((digest, lines.join("\n")))
        }
        ActionPreview::Outstanding { .. } => {
            Err(io::Error::other("Property edit has unresolved inputs"))
        }
    }
}

// Refresh can briefly hold the project lock after creating the node being edited.
fn preview_when_available(
    mut preview: impl FnMut() -> io::Result<ActionPreview>,
) -> io::Result<ActionPreview> {
    let deadline = Instant::now() + Duration::from_secs(2);
    while !execution::cancelled() {
        match preview() {
            Err(error)
                if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                execution::sleep(Duration::from_millis(50))?;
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
    fn property_review_keeps_the_diff_and_all_host_notes() -> io::Result<()> {
        use ardent_core::actions::ReviewedReplacement;
        let edit = ReviewedReplacement::from_range(
            "notes.md",
            Some("notes.md#Plan"),
            b"# Plan",
            2..6,
            "Design",
        )?;
        let notes = [
            "notes.md#Plan → notes.md#Design",
            "other.md#Index · update references",
        ];
        let (digest, review) = property_review(ActionPreview::Complete {
            digest: "approved".into(),
            replacements: vec![edit],
            moves: vec![],
            node_path: "notes.md#Design".into(),
            notes: notes.map(String::from).into(),
        })?;
        assert_eq!(digest, "approved");
        assert!(review.contains("old: \"Plan\"") && review.contains("new: \"Design\""));
        assert!(review.ends_with(&notes.join("\n")));
        Ok(())
    }

    #[test]
    fn replacing_a_preview_stops_its_lock_retries() -> io::Result<()> {
        use std::sync::mpsc;
        let (started, waiting) = mpsc::channel();
        let (done, result) = mpsc::channel();
        let job = execution::spawn(move || {
            let error = preview_when_available(|| {
                let _ = started.send(());
                Err(io::ErrorKind::WouldBlock.into())
            })
            .expect_err("interrupted");
            let _ = done.send(error.kind());
            Ok((String::new(), String::new()))
        })?;
        let preview = PickerPreview::Pending(Some(job));
        waiting
            .recv_timeout(Duration::from_secs(3))
            .map_err(io::Error::other)?;
        drop(preview);
        assert_eq!(
            result
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?,
            io::ErrorKind::Interrupted
        );
        Ok(())
    }

    #[test]
    fn a_refresh_can_release_the_project_lock_before_preview_retries() -> io::Result<()> {
        let mut calls = 0;
        let preview = preview_when_available(|| {
            calls += 1;
            if calls == 1 {
                return Err(io::ErrorKind::WouldBlock.into());
            }
            Ok(ActionPreview::Complete {
                notes: Vec::new(),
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
