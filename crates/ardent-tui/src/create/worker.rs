use std::io;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use ardent_core::actions::ActionId;
use ardent_core::actions::{
    ActionPreview, CreateSignature, Created, PreviewRequest, SiblingPlacement, SourceActions,
};
use ardent_core::commands::{NodeCommands, Target};
use crossterm::event::KeyEvent;

use super::Pick;
use crate::tree::OpenRows;

pub(super) enum Operation {
    List(NodeCommands),
    Move(SiblingPlacement, OpenRows),
    Pick(Pick),
    Refresh {
        selected: Option<String>,
    },
    Preview(PreviewRequest),
    Create {
        request: PreviewRequest,
        digest: String,
    },
}

pub(super) enum Response {
    Types(
        Vec<CreateSignature>,
        Option<(PreviewRequest, ActionPreview)>,
    ),
    Preview(PreviewRequest, ActionPreview),
    Property(String),
    Created(Created, Option<OpenRows>),
    Refreshed {
        selected: Option<String>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Activity {
    List,
    Pick,
    Move,
    Preview,
    Create,
    Refresh,
}

pub(crate) struct Pending {
    pub(super) file: String,
    pub(super) parent: String,
    pub(super) revision: String,
    pub(super) input: Vec<KeyEvent>,
    activity: Activity,
    state: Arc<AtomicU8>,
    handle: Option<JoinHandle<io::Result<Response>>>,
}

const QUEUED: u8 = 0;
const STARTED: u8 = 1;
const CANCELLED: u8 = 2;

impl Pending {
    pub(super) fn start(
        service: Arc<Mutex<dyn SourceActions + Send>>,
        file: String,
        parent: String,
        revision: String,
        operation: Operation,
    ) -> io::Result<Self> {
        let activity = match &operation {
            Operation::List(_) => Activity::List,
            Operation::Move(..) => Activity::Move,
            Operation::Pick(_) => Activity::Pick,
            Operation::Preview(_) => Activity::Preview,
            Operation::Create { .. } => Activity::Create,
            Operation::Refresh { .. } => Activity::Refresh,
        };
        let state = Arc::new(AtomicU8::new(QUEUED));
        let active = state.clone();
        let target = parent.clone();
        let hash = revision.clone();
        let handle = thread::Builder::new()
            .name("source-action".into())
            .spawn(move || {
                let mut service = service
                    .lock()
                    .map_err(|_| io::Error::other("source action service unavailable"))?;
                active
                    .compare_exchange(QUEUED, STARTED, Ordering::AcqRel, Ordering::Acquire)
                    .map_err(|_| io::Error::other("source action cancelled"))?;
                let still_active = || active.load(Ordering::Acquire) != CANCELLED;
                match operation {
                    Operation::List(commands) => {
                        let Some(command) = commands.create(&mut *service)? else {
                            return Ok(Response::Types(Vec::new(), None));
                        };
                        let preview = if let Target::Create { choices, .. } = command.target()
                            && let [only] = choices.as_slice()
                        {
                            let request =
                                command.request(std::slice::from_ref(&only.child_type))?;
                            let result = command.node_command()?.preview(
                                &mut *service,
                                &request,
                                &still_active,
                            )?;
                            Some((request, result))
                        } else {
                            None
                        };
                        let Target::Create { choices, .. } = command.into_target() else {
                            return Err(io::Error::other("Expected a creation command"));
                        };
                        Ok(Response::Types(choices, preview))
                    }
                    Operation::Pick(Pick::ChildType(child_type)) => {
                        let signature = service
                            .list(&target, &hash)?
                            .into_iter()
                            .find(|signature| signature.child_type == child_type)
                            .ok_or_else(|| {
                                io::Error::other(format!(
                                    "@create-node {child_type} is no longer available on {target}"
                                ))
                            })?;
                        let request = super::create_request(&child_type);
                        let preview = service.preview(&target, &hash, &request, &still_active)?;
                        Ok(Response::Types(vec![signature], Some((request, preview))))
                    }
                    Operation::Pick(Pick::Property(declaration)) => {
                        let available = service.available(&target, &hash, &still_active)?;
                        if available.revision != hash
                            || !available.set_property.iter().any(|offer| {
                                offer.node_path == target && offer.declaration == declaration
                            })
                        {
                            return Err(io::Error::other(format!(
                                "@set-property {declaration} is no longer available on {target}"
                            )));
                        }
                        Ok(Response::Property(declaration))
                    }
                    Operation::Move(placement, open) => {
                        let request = PreviewRequest {
                            verb: ActionId::MoveNode,
                            arguments: vec![placement.direction.as_str().into(), placement.sibling],
                            initialization: Vec::new(),
                            scope: None,
                        };
                        let ActionPreview::Complete { digest, .. } =
                            service.preview(&target, &hash, &request, &still_active)?
                        else {
                            return Err(io::Error::other("Incomplete sibling move"));
                        };
                        service
                            .execute_preview(&target, &hash, &request, &digest)
                            .map(|result| {
                                let rows = open.remap(&result.remapped);
                                Response::Created(result, Some(rows))
                            })
                    }
                    Operation::Refresh { selected } => service
                        .refresh(&target)
                        .map(|()| Response::Refreshed { selected }),
                    Operation::Preview(request) => {
                        let result = service.preview(&target, &hash, &request, &still_active)?;
                        Ok(Response::Preview(request, result))
                    }
                    Operation::Create { request, digest } => service
                        .execute_preview(&target, &hash, &request, &digest)
                        .map(|result| Response::Created(result, None)),
                }
            })?;
        Ok(Self {
            parent,
            revision,
            file,
            activity,
            input: Vec::new(),
            state,
            handle: Some(handle),
        })
    }

    pub(super) fn listing(&self) -> bool {
        matches!(
            self.activity,
            Activity::List | Activity::Pick | Activity::Preview
        )
    }

    pub(super) fn replays_unavailable_input(&self) -> bool {
        matches!(self.activity, Activity::List | Activity::Move)
    }
    pub(super) fn previewing(&self) -> bool {
        self.activity == Activity::Preview
    }
    pub(super) fn moving(&self) -> bool {
        self.activity == Activity::Move
    }

    pub(super) fn refreshing(&self) -> bool {
        self.activity == Activity::Refresh
    }

    pub(super) fn cancelled(&self) -> bool {
        self.state.load(Ordering::Acquire) == CANCELLED
    }
    pub(crate) fn status(&self) -> Option<&'static str> {
        if self.cancelled() {
            None
        } else {
            Some(match self.activity {
                Activity::List => "Loading child types…",
                Activity::Preview => "Previewing action…",
                Activity::Pick => "Checking the selected action…",
                Activity::Create => "Creating child…",
                Activity::Move => "Moving subtree…",
                Activity::Refresh => "Retrying sync…",
            })
        }
    }

    pub(super) fn cancel(&self) -> bool {
        if self.listing() {
            self.state.store(CANCELLED, Ordering::Release);
            true
        } else {
            self.state
                .compare_exchange(QUEUED, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub(super) fn join(&mut self) -> io::Result<Response> {
        self.handle
            .take()
            .ok_or_else(|| io::Error::other("missing source action"))?
            .join()
            .map_err(|_| io::Error::other("source action worker stopped"))?
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel();
        // Only a confirmed write that has started needs to hold the terminal open.
        if matches!(self.activity, Activity::Create | Activity::Move)
            && self.state.load(Ordering::Acquire) == STARTED
            && let Some(handle) = self.handle.take()
        {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn shutdown_only_waits_for_started_writes() {
        for activity in [
            Activity::List,
            Activity::Refresh,
            Activity::Create,
            Activity::Move,
        ] {
            let (release, wait) = mpsc::channel();
            let handle = thread::spawn(move || {
                wait.recv().expect("release worker");
                Ok(Response::Types(Vec::new(), None))
            });
            let pending = Pending {
                file: String::new(),
                parent: String::new(),
                revision: String::new(),
                input: Vec::new(),
                activity,
                state: Arc::new(AtomicU8::new(STARTED)),
                handle: Some(handle),
            };
            let (starting, dropping) = mpsc::channel();
            let (finished, dropped) = mpsc::channel();
            let shutdown = thread::spawn(move || {
                starting.send(()).expect("announce shutdown");
                drop(pending);
                finished.send(()).expect("report shutdown");
            });
            dropping.recv().expect("shutdown has started");
            if matches!(activity, Activity::Create | Activity::Move) {
                assert_eq!(
                    dropped.recv_timeout(Duration::from_millis(100)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                );
                release.send(()).expect("allow write to finish");
            } else {
                dropped
                    .recv_timeout(Duration::from_secs(2))
                    .expect("shutdown should detach background work");
                release.send(()).expect("allow detached worker to finish");
            }
            shutdown.join().expect("shutdown thread");
        }
    }
}
