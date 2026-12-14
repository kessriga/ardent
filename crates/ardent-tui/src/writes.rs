//! Keep unclaimed write outcomes until the terminal has been restored.
use std::cell::RefCell;
use std::io;

use ardent_core::properties::SaveError;
use scoped_tls_hkt::scoped_thread_local;

type Finish = Box<dyn FnOnce() -> io::Result<()>>;
scoped_thread_local!(static WRITES: RefCell<Vec<Finish>>);

pub(super) fn retain(finish: impl FnOnce() -> io::Result<()> + 'static) {
    if WRITES.is_set() {
        WRITES.with(|writes| writes.borrow_mut().push(Box::new(finish)));
    }
}

pub(super) fn run(session: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
    let writes = RefCell::default();
    let result = WRITES.set(&writes, session);
    let mut failures = Vec::new();
    for finish in writes.into_inner() {
        if let Err(error) = finish() {
            failures.push(error.to_string());
        }
    }
    if failures.is_empty() {
        return result;
    }
    if let Err(error) = result {
        failures.push(error.to_string());
    }
    Err(io::Error::other(failures.join("\n")))
}

pub(super) fn diagnostic(error: SaveError) -> io::Error {
    match error {
        SaveError::Rejected(error) => error,
        SaveError::RecoveryRequired(_) => io::Error::other(error),
        SaveError::DirectorySync { node_path, error } => {
            let item = node_path.as_deref().unwrap_or("the edit");
            io::Error::other(format!(
                "Saved {item}. {error} The change may be lost after a crash. Check the directory and sync it before shutting down."
            ))
        }
        SaveError::Sync { node_path, error } => io::Error::other(format!(
            "Saved {node_path}. Sync failed. Retry with ardent sync. {error}"
        )),
        SaveError::Reload { node_path, error } => io::Error::other(format!(
            "Saved {node_path}. Reload failed. Reopen the file. {error}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_after_a_directory_sync_failure_warns_about_durability() -> io::Result<()> {
        let message = diagnostic(SaveError::DirectorySync {
            node_path: Some("file.rs#fn renamed".into()),
            error: ardent_core::layout::DirectorySync {
                directory: ardent_core::layout::PublishedDirectory::capture(std::path::Path::new(
                    "src",
                ))?,
                source: io::Error::other("busy"),
            },
        })
        .to_string();
        assert!(message.contains("src") && message.contains("crash"));
        assert!(!message.contains("Reopen"));
        Ok(())
    }

    #[test]
    fn closing_a_standalone_file_after_a_failed_reload_suggests_reopening_it() {
        let message = diagnostic(SaveError::Reload {
            node_path: "file.rs#fn renamed".into(),
            error: "busy".into(),
        })
        .to_string();
        assert!(message.contains("file.rs#fn renamed") && message.contains("Reopen the file"));
        assert!(!message.contains("ardent sync"));
    }
}
