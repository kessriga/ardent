//! Run native callbacks on a bounded set of Tokio blocking workers.
//! A callback can park its stack at an async boundary without parking its worker.
use std::future::poll_fn;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use corosensei::{Coroutine, CoroutineResult, Yielder, stack::DefaultStack};
use scoped_tls_hkt::scoped_thread_local;
use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::task::{self, LocalSet};

type Work = Box<dyn FnOnce() + Send>;
type Cleanup = Box<dyn FnOnce() -> io::Result<()> + Send>;
static SESSION: OnceLock<io::Result<Session>> = OnceLock::new();
static EVENTS: Notify = Notify::const_new();

pub struct Session {
    runtime: Runtime,
    queue: mpsc::Sender<Work>,
    running: watch::Sender<bool>,
    ready: Arc<Notify>,
    after_shutdown: Mutex<Option<Cleanup>>,
}

pub fn session() -> io::Result<&'static Session> {
    SESSION
        .get_or_init(Session::new)
        .as_ref()
        .map_err(|error| io::Error::new(error.kind(), error.to_string()))
}

fn worker_count() -> usize {
    std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4))
}

impl Session {
    fn new() -> io::Result<Self> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let (queue, rx) = mpsc::channel::<Work>(256);
        let incoming = Arc::new(Mutex::new(rx));
        let running = watch::Sender::new(true);
        let ready = Arc::new(Notify::new());
        for _ in 0..worker_count() {
            let incoming = incoming.clone();
            let ready = ready.clone();
            let stop = running.clone();
            let handle = runtime.handle().clone();
            runtime.spawn_blocking(move || {
                // A suspended stack can contain non-Send borrows. Resume it only on its original worker.
                let local = LocalSet::new();
                handle.block_on(local.run_until(async {
                    loop {
                        let notified = ready.notified();
                        let next = incoming
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .try_recv();
                        if let Ok(job) = next {
                            job();
                            task::yield_now().await;
                        } else if !*stop.borrow() {
                            break;
                        } else {
                            notified.await;
                        }
                    }
                }));
                handle.block_on(local);
            });
        }
        Ok(Self {
            runtime,
            queue,
            running,
            ready,
            after_shutdown: Mutex::default(),
        })
    }

    /// Defer signal delivery until all pending writes and subprocesses have finished.
    pub fn after_shutdown(&self, job: impl FnOnce() -> io::Result<()> + Send + 'static) {
        *self
            .after_shutdown
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(Box::new(job));
    }

    /// Call once on the main thread after the browser or command returns, even on failure.
    /// Wait for workers and report any failure to deliver a deferred signal.
    pub fn shutdown(&self) -> io::Result<()> {
        self.running.send_replace(false);
        self.ready.notify_waiters();
        self.runtime.block_on(self.running.closed());
        let cleanup = self
            .after_shutdown
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        cleanup.map_or(Ok(()), |job| job())
    }
}

static STOPPING: AtomicBool = AtomicBool::new(false);

/// Interrupt outstanding service waits on browser exit. Already published edits still need cleanup.
pub fn stop_waiting() {
    STOPPING.store(true, Ordering::Release);
}

pub fn stopping() -> bool {
    STOPPING.load(Ordering::Acquire)
}

pub fn wake() {
    EVENTS.notify_one();
}
pub async fn changed() {
    EVENTS.notified().await;
}
scoped_thread_local!(static PARK: for<'a> Option<&'a Yielder<(), ()>>);
tokio::task_local! {
    static POLLER: Waker;
    static REQUEST: Arc<Request>;
}

#[derive(Default)]
struct Request {
    done: AtomicBool,
    cancelled: watch::Sender<bool>,
    interrupt: Mutex<Option<Work>>,
}

struct Completion(Arc<Request>);
impl Drop for Completion {
    fn drop(&mut self) {
        self.0.done.store(true, Ordering::Release);
        wake();
    }
}

pub struct Job<T> {
    result: oneshot::Receiver<T>,
    request: Arc<Request>,
}

impl<T> Job<T> {
    pub fn is_finished(&self) -> bool {
        !self.result.is_empty() || self.request.done.load(Ordering::Acquire)
    }
    pub fn join(mut self) -> io::Result<T> {
        match self.result.try_recv() {
            Ok(value) => Ok(value),
            Err(oneshot::error::TryRecvError::Empty) => {
                wait(self.result)?.map_err(io::Error::other)
            }
            Err(error) => Err(io::Error::other(error)),
        }
    }
    pub fn cancel(&self) {
        let mut interrupt = self
            .request
            .interrupt
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.request.cancelled.send_replace(true);
        if let Some(stop) = interrupt.take() {
            stop();
        }
    }
}

pub fn cancelled() -> bool {
    REQUEST
        .try_with(|request| *request.cancelled.borrow())
        .unwrap_or(false)
}

pub async fn cancellation() {
    let Ok(mut state) = REQUEST.try_with(|r| r.cancelled.subscribe()) else {
        return std::future::pending().await;
    };
    let _ = state.wait_for(|v| *v).await;
}

/// Arm only the current invocation. Retire its interrupt before lending the store to another request.
pub fn interruptible<T>(
    stop: impl FnOnce() + Send + 'static,
    run: impl FnOnce() -> T,
) -> Option<T> {
    let Ok(request) = REQUEST.try_with(Arc::clone) else {
        return Some(run());
    };
    let slot = || request.interrupt.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut guard = slot();
        if *request.cancelled.borrow() {
            return None;
        }
        *guard = Some(Box::new(stop));
    }
    let value = run();
    slot().take();
    Some(value)
}

pub fn spawn<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> io::Result<Job<T>> {
    Ok(reserve()?.spawn(work))
}

/// Reserve capacity before moving an editor's draft into a callback.
pub struct Submission {
    stack: DefaultStack,
    permit: mpsc::Permit<'static, Work>,
    running: watch::Ref<'static, bool>,
    session: &'static Session,
}

pub fn reserve() -> io::Result<Submission> {
    reserve_with_stack(|| DefaultStack::new(4 << 20))
}

fn reserve_with_stack(
    allocate: impl FnOnce() -> io::Result<DefaultStack>,
) -> io::Result<Submission> {
    let session = session()?;
    // Hold the admission barrier until the worker has a shutdown ticket and a queued callback.
    let running = session.running.borrow();
    if !*running {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let permit = session.queue.try_reserve().map_err(|error| match error {
        mpsc::error::TrySendError::Full(()) => {
            io::Error::new(io::ErrorKind::ResourceBusy, "Too many pending operations")
        }
        mpsc::error::TrySendError::Closed(()) => io::ErrorKind::BrokenPipe.into(),
    })?;
    Ok(Submission {
        stack: allocate()?,
        permit,
        running,
        session,
    })
}

impl Submission {
    pub fn spawn<T: Send + 'static>(self, work: impl FnOnce() -> T + Send + 'static) -> Job<T> {
        let ticket = self.session.running.subscribe();
        let (send, result) = oneshot::channel();
        let request = Arc::new(Request::default());
        let current = request.clone();
        let completion = Completion(current.clone());
        self.permit.send(Box::new(move || {
            task::spawn_local(REQUEST.scope(current, async move {
                let _ticket = ticket;
                let _completion = completion;
                let mut work =
                    Coroutine::with_stack(self.stack, move |y, ()| PARK.set(Some(y), work));
                let result = poll_fn(|cx| {
                    POLLER.sync_scope(cx.waker().clone(), || match work.resume(()) {
                        CoroutineResult::Yield(()) => Poll::Pending,
                        CoroutineResult::Return(value) => Poll::Ready(value),
                    })
                })
                .await;
                let _ = send.send(result);
            }));
        }));
        drop(self.running);
        self.session.ready.notify_waiters();
        Job { result, request }
    }
}

/// Suspend a synchronous service callback, or drive the root terminal future on the calling thread.
pub fn wait<F: Future>(future: F) -> io::Result<F::Output> {
    if !PARK.is_set() || !PARK.with(|p| p.is_some()) {
        if Handle::try_current().is_ok() {
            return Err(io::Error::other(
                "Cannot block a Tokio runtime. Run this operation on an Ardent worker.",
            ));
        }
        return Ok(session()?.runtime.block_on(future));
    }
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(value) =
            POLLER.with(|w| future.as_mut().poll(&mut Context::from_waker(w)))
        {
            return Ok(value);
        }
        PARK.with(|park| {
            if let Some(y) = park {
                // Hide this stack while a different request runs on the same thread.
                PARK.set(None, || y.suspend(()));
            }
        });
    }
}

pub fn yield_work() {
    if REQUEST.try_with(|_| ()).is_ok() {
        let _ = wait(task::yield_now());
    }
}

pub fn sleep(duration: Duration) -> io::Result<()> {
    wait(async { tokio::time::sleep(duration).await })
}

pub fn background(future: impl Future<Output = ()> + Send + 'static) -> io::Result<()> {
    let session = session()?;
    let ticket = session.running.subscribe();
    session.runtime.spawn(async move {
        let _ticket = ticket;
        future.await;
    });
    Ok(())
}

pub fn acquire<T: ?Sized>(mutex: &Mutex<T>) -> io::Result<MutexGuard<'_, T>> {
    loop {
        if cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        match mutex.try_lock() {
            Ok(guard) => return Ok(guard),
            Err(TryLockError::WouldBlock) => sleep(Duration::from_millis(10))?,
            Err(TryLockError::Poisoned(_)) => {
                return Err(io::Error::other("service unavailable"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static WORKERS: Mutex<()> = Mutex::new(());

    #[test]
    fn shutdown_reports_deferred_errors() -> io::Result<()> {
        let session = Session::new()?;
        session.after_shutdown(|| Err(io::ErrorKind::PermissionDenied.into()));
        assert_eq!(
            session.shutdown().expect_err("deferred failure").kind(),
            io::ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn stack_failure_returns_the_original_error_before_accepting_work() -> io::Result<()> {
        let _workers = WORKERS.lock().expect("exclusive workers");
        let result = reserve_with_stack(|| Err(io::Error::from_raw_os_error(12)));
        assert!(matches!(result, Err(error) if error.raw_os_error() == Some(12)));
        spawn(|| ())?.join()
    }

    #[test]
    fn full_queue_rejects_work_instead_of_signalling_a_pending_read() -> io::Result<()> {
        let _workers = WORKERS.lock().expect("exclusive workers");
        let capacity = session()?.queue.max_capacity();
        let held = (0..capacity)
            .map(|_| reserve())
            .collect::<io::Result<Vec<_>>>()?;
        assert!(matches!(spawn(|| ()), Err(error) if error.kind() == io::ErrorKind::ResourceBusy));
        drop(held);
        spawn(|| ())?.join()
    }

    #[test]
    fn dropping_callers_does_not_free_running_native_slots() -> io::Result<()> {
        let _workers = WORKERS.lock().expect("exclusive workers");
        let (ready, entered) = std::sync::mpsc::channel();
        let mut releases = Vec::new();
        for _ in 0..worker_count() {
            let ready = ready.clone();
            let (release, wait) = std::sync::mpsc::channel::<()>();
            releases.push(release);
            drop(spawn(move || {
                ready.send(()).expect("started");
                let _ = wait.recv_timeout(Duration::from_secs(5));
            })?);
        }
        for _ in &releases {
            entered
                .recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
        }
        let next = spawn(|| 42)?;
        wait(async {
            let (send, recv) = oneshot::channel();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(10)).await;
                let _ = send.send(());
            });
            recv.await.expect("timer ran");
        })?;
        assert!(!next.is_finished());
        drop(releases);
        assert_eq!(next.join()?, 42);
        Ok(())
    }

    #[test]
    fn suspended_callbacks_release_workers_and_wake_on_cancellation() -> io::Result<()> {
        let _workers = WORKERS.lock().expect("exclusive workers");
        let (ready, started) = std::sync::mpsc::channel();
        let jobs = (0..64)
            .map(|_| {
                let ready = ready.clone();
                spawn(move || {
                    ready.send(std::thread::current().id()).expect("ready");
                    wait(cancellation()).expect("worker can suspend");
                    cancelled()
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        let threads = (0..jobs.len())
            .map(|_| {
                started
                    .recv_timeout(Duration::from_secs(3))
                    .expect("all suspended")
            })
            .collect::<std::collections::HashSet<_>>();
        assert!(threads.len() <= 4);
        spawn(|| sleep(Duration::from_millis(1)))?.join()??;
        for job in &jobs {
            job.cancel();
        }
        for job in jobs {
            assert!(job.join()?);
        }
        Ok(())
    }
}
