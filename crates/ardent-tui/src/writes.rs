//! Keep unclaimed write outcomes until the terminal has been restored.
use std::cell::RefCell;
use std::io;

use ardent_core::properties::{NodeSourceSyncFailure, SourceSyncFailure};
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
            failures.push(diagnostic(error));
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

fn diagnostic(error: io::Error) -> String {
    if let Some(cause) = error.get_ref() {
        if let Some(saved) = cause.downcast_ref::<NodeSourceSyncFailure>() {
            return format!(
                "Saved {}. Sync failed. Retry with ardent sync. {}",
                saved.node_path, saved.error
            );
        }
        if let Some(saved) = cause.downcast_ref::<SourceSyncFailure>() {
            return format!(
                "Source saved. Sync failed. Retry with ardent sync. {}",
                saved.0
            );
        }
    }
    error.to_string()
}
