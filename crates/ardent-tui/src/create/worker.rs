use ardent_execution::Job;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::{io, slice};

use ardent_core::actions::ActionId;
use ardent_core::actions::{
    ActionPreview, CreateSignature, Created, DraftProperty, PreviewRequest, SiblingPlacement,
    SourceActions,
};
use ardent_core::commands::{Command, CommandError, NodeCommand, NodeCommands, Target};
use ardent_core::properties::SaveError;
use crossterm::event::KeyEvent;

use super::Pick;
use crate::message_bar::Bar;
use crate::tree::OpenRows;

pub(super) struct DraftCommand {
    pub command: Arc<Command>,
    pub fields: Vec<DraftProperty>,
}

impl DraftCommand {
    fn bound(&self) -> Result<NodeCommand<'_>, CommandError> {
        Ok(self.command.node_command()?.with_draft_fields(&self.fields))
    }
}

pub(super) enum Operation {
    List(NodeCommands),
    Selected(Box<Command>, Option<PreviewRequest>),
    Move(SiblingPlacement, OpenRows),
    Pick(Pick),
    Refresh {
        selected: Option<String>,
    },
    Preview(PreviewRequest, Option<DraftCommand>),
    Create {
        command: Option<DraftCommand>,
        request: PreviewRequest,
        digest: String,
    },
}

pub(super) enum Response {
    Types(
        Vec<CreateSignature>,
        Option<(PreviewRequest, ActionPreview)>,
        Option<Arc<Command>>,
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
    pub(super) retry: Option<Bar>,
    activity: Activity,
    state: Arc<AtomicU8>,
    handle: Option<Job<io::Result<Response>>>,
}

const QUEUED: u8 = 0;
const STARTED: u8 = 1;
const CANCELLED: u8 = 2;

fn creation_types(
    service: &mut dyn SourceActions,
    command: Command,
    request: Option<PreviewRequest>,
    still_active: &dyn Fn() -> bool,
) -> io::Result<Response> {
    let Target::Create { choices, .. } = command.target() else {
        return Err(io::Error::other("Expected a creation command"));
    };
    let request = match (request, choices.as_slice()) {
        (None, [only]) => Some(command.request(slice::from_ref(&only.child_type))?),
        (supplied, _) => supplied,
    };
    let mut types = choices.clone();
    let preview = if let Some(request) = request {
        types.retain(|t| request.arguments.first() == Some(&t.child_type));
        let result = command
            .node_command()?
            .preview(service, &request, still_active)?;
        Some((request, result))
    } else {
        None
    };
    Ok(Response::Types(types, preview, Some(Arc::new(command))))
}

impl Pending {
    pub(super) fn start(
        service: Arc<Mutex<dyn SourceActions + Send>>,
        file: String,
        parent: String,
        revision: String,
        operation: Operation,
    ) -> io::Result<Self> {
        let activity = match &operation {
            Operation::List(_) | Operation::Selected(..) => Activity::List,
            Operation::Move(..) => Activity::Move,
            Operation::Pick(_) => Activity::Pick,
            Operation::Preview(..) => Activity::Preview,
            Operation::Create { .. } => Activity::Create,
            Operation::Refresh { .. } => Activity::Refresh,
        };
        let state = Arc::new(AtomicU8::new(QUEUED));
        let active = state.clone();
        let target = parent.clone();
        let hash = revision.clone();
        let handle = ardent_execution::spawn(move || {
            let mut service = ardent_execution::acquire(&*service)?;
            active
                .compare_exchange(QUEUED, STARTED, Ordering::AcqRel, Ordering::Acquire)
                .map_err(|_| io::Error::other("source action cancelled"))?;
            let still_active = || active.load(Ordering::Acquire) != CANCELLED;
            match operation {
                Operation::List(commands) => {
                    let Some(command) = commands.create(&mut *service)? else {
                        return Ok(Response::Types(Vec::new(), None, None));
                    };
                    creation_types(&mut *service, command, None, &still_active)
                }
                Operation::Selected(command, request) => {
                    creation_types(&mut *service, *command, request, &still_active)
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
                    Ok(Response::Types(
                        vec![signature],
                        Some((request, preview)),
                        None,
                    ))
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
                Operation::Preview(request, command) => {
                    let result = match command {
                        Some(cmd) => {
                            cmd.bound()?
                                .preview(&mut *service, &request, &still_active)?
                        }
                        None => service.preview(&target, &hash, &request, &still_active)?,
                    };
                    Ok(Response::Preview(request, result))
                }
                Operation::Create {
                    command,
                    request,
                    digest,
                } => {
                    let created = match command {
                        Some(cmd) => cmd.bound()?.approve(&mut *service, &request, &digest)?,
                        None => service.execute_preview(&target, &hash, &request, &digest)?,
                    };
                    Ok(Response::Created(created, None))
                }
            }
        })?;
        Ok(Self {
            parent,
            revision,
            file,
            activity,
            input: Vec::new(),
            retry: None,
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
            if let Some(handle) = &self.handle {
                handle.cancel();
            }
            true
        } else {
            self.state
                .compare_exchange(QUEUED, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        }
    }

    pub(super) fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(Job::is_finished)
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
        if matches!(self.activity, Activity::Create | Activity::Move)
            && self.state.load(Ordering::Acquire) == STARTED
            && let Some(handle) = self.handle.take()
        {
            crate::writes::retain(move || {
                if let Response::Created(created, _) = handle.join()??
                    && let Some(error) = created.refresh_error
                {
                    return Err(crate::writes::diagnostic(SaveError::Sync {
                        node_path: created.node_path,
                        error,
                    }));
                }
                Ok(())
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;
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
            let handle = ardent_execution::spawn(move || {
                wait.recv().expect("release worker");
                Ok(Response::Created(
                    Created {
                        node_path: "file.rs#item".into(),
                        refresh_error: Some("disk full".into()),
                        remapped: Default::default(),
                    },
                    None,
                ))
            })
            .expect("submit");
            let pending = Pending {
                file: String::new(),
                parent: String::new(),
                revision: String::new(),
                input: Vec::new(),
                retry: None,
                activity,
                state: Arc::new(AtomicU8::new(STARTED)),
                handle: Some(handle),
            };
            let (starting, dropping) = mpsc::channel();
            let (finished, dropped) = mpsc::channel();
            let shutdown = thread::spawn(move || {
                starting.send(()).expect("announce shutdown");
                let result = crate::writes::run(move || {
                    drop(pending);
                    Ok(())
                });
                if matches!(activity, Activity::Create | Activity::Move) {
                    assert!(
                        result
                            .expect_err("committed edit")
                            .to_string()
                            .contains("disk full")
                    );
                } else {
                    result.expect("no pending writes");
                }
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
