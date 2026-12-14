use crate::sync::Project;
use ardent_core::project_tags::TagHost;
use std::io;

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::{config, layout};
    use std::{fs, time::Duration};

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
        let request = project.clone();
        let (ready, started) = std::sync::mpsc::channel();
        let read = ardent_execution::spawn(move || {
            request.catalog(&|| {
                let _ = ready.send(());
                !ardent_execution::cancelled()
            })
        })?;
        started
            .recv_timeout(Duration::from_secs(3))
            .map_err(io::Error::other)?;
        read.cancel();
        assert!(read.join()?.is_err());
        drop(lock);
        assert!(
            project
                .catalog(&|| true)?
                .definitions
                .contains_tag("review")
        );
        Ok(())
    }
}
