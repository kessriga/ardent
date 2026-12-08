//! Read plugin declarations off the terminal thread. Dropping the request cancels lock acquisition.
use std::io;
use std::sync::{Arc, mpsc};
use std::thread;

use ardent_core::project_tags::{TagCatalog, TagHost};

use crate::sync::Project;

struct Request {
    _lifetime: Arc<()>,
    result: mpsc::Receiver<io::Result<TagCatalog>>,
}

#[derive(Default)]
pub(super) struct CatalogRead {
    pending: Option<Request>,
    ready: Option<io::Result<TagCatalog>>,
}

impl CatalogRead {
    pub fn load(&mut self, project: &Project) -> io::Result<TagCatalog> {
        if let Some(result) = self.ready.take() {
            return result;
        }
        let lifetime = Arc::new(());
        let active = Arc::downgrade(&lifetime);
        let (send, receive) = mpsc::channel();
        let project = project.clone();
        thread::Builder::new()
            .name("tag-catalog".into())
            .spawn(move || {
                let _ = send.send(project.catalog(&|| active.strong_count() > 0));
            })?;
        self.pending = Some(Request {
            _lifetime: lifetime,
            result: receive,
        });
        Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "Loading project tags…",
        ))
    }

    pub fn cancel(&mut self) {
        self.pending = None;
        self.ready = None;
    }

    pub fn poll(&mut self) -> bool {
        let Some(request) = &self.pending else {
            return false;
        };
        self.ready = Some(match request.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(io::Error::other("The tag catalog worker stopped."))
            }
        });
        self.pending = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::{config, layout};
    use std::{
        fs,
        time::{Duration, Instant},
    };

    #[test]
    fn closing_a_catalog_waiting_on_sync_discards_its_result() -> io::Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path().join(layout::ARDENT_DIR);
        fs::create_dir_all(dir.join(layout::CACHE_DIR))?;
        fs::write(
            dir.join(config::FILE_NAME),
            "schema: 1\ntag-definitions: {review: {}}\n",
        )?;
        let lock = layout::open_lock(&dir.join(layout::LOCK_FILE))?;
        lock.lock()?;
        let project = Project::new(temp.path());
        let mut read = CatalogRead::default();
        assert_eq!(
            read.load(&project).err().expect("pending read").kind(),
            io::ErrorKind::WouldBlock
        );
        assert!(!read.poll());
        read.cancel();
        drop(lock);
        assert!(!read.poll());
        assert_eq!(
            read.load(&project).err().expect("new request").kind(),
            io::ErrorKind::WouldBlock
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !read.poll() {
            assert!(
                Instant::now() < deadline,
                "catalog could not reopen after cancellation"
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert!(read.load(&project)?.definitions.contains_tag("review"));
        Ok(())
    }
}
