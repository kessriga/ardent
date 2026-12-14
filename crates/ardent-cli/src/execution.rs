use std::fs::TryLockError;
use std::io;
use std::time::Duration;

/// Retry the OS lock without reserving a worker. Immediate busy callers use try_lock directly.
pub(crate) fn lock(attempt: impl Fn() -> Result<(), TryLockError>) -> io::Result<()> {
    if lock_while(attempt, &|| true)? {
        Ok(())
    } else {
        Err(io::ErrorKind::Interrupted.into())
    }
}

/// Return false only for cancellation, preserving errors from the OS and runtime.
pub(crate) fn lock_while(
    attempt: impl Fn() -> Result<(), TryLockError>,
    active: &dyn Fn() -> bool,
) -> io::Result<bool> {
    while active() && !ardent_execution::cancelled() && !ardent_execution::stopping() {
        match attempt() {
            Ok(()) => return Ok(true),
            Err(TryLockError::Error(error)) => return Err(error),
            Err(TryLockError::WouldBlock) => ardent_execution::sleep(Duration::from_millis(50))?,
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, sync::mpsc};

    #[test]
    fn cancelled_draft_stops_retrying_even_when_the_job_is_active() -> io::Result<()> {
        let attempts = std::cell::Cell::new(0);
        let acquired = lock_while(
            || {
                attempts.set(attempts.get() + 1);
                Err(TryLockError::WouldBlock)
            },
            &|| attempts.get() == 0,
        )?;
        assert!(!acquired);
        assert_eq!(attempts.get(), 1);
        Ok(())
    }

    #[test]
    fn cancelled_writer_cannot_publish_after_the_lock_is_released() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("lock");
        let held = File::create(&file)?;
        held.lock()?;
        let pending = File::options().write(true).open(&file)?;
        let output = dir.path().join("published");
        let write = output.clone();
        let (started, waiting) = mpsc::channel();
        let request = ardent_execution::spawn(move || {
            lock(|| {
                let result = pending.try_lock();
                let _ = started.send(());
                result
            })?;
            std::fs::write(write, "edit")
        })?;
        waiting
            .recv_timeout(Duration::from_secs(3))
            .map_err(io::Error::other)?;
        request.cancel();
        drop(held);
        assert_eq!(
            request.join()?.expect_err("cancelled").kind(),
            io::ErrorKind::Interrupted
        );
        assert!(!output.exists());
        Ok(())
    }
}
