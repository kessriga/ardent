use std::future;
use std::io;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    Prompt(String),
    Result(String),
    Confirm(String),
    Review(String),
}

/// One outstanding interaction per invocation. Dropping the invocation drops its continuation.
#[derive(Clone, Default)]
pub struct Interaction(Arc<Mutex<State>>);

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Waiting(Question, Waker),
    Answered(String),
    Cancelled,
}

impl Interaction {
    pub fn waiting(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| matches!(*state, State::Waiting(..)))
    }

    pub fn pending(&self) -> Option<Question> {
        match &*self.0.lock().ok()? {
            State::Waiting(question, _) => Some(question.clone()),
            _ => None,
        }
    }

    pub fn respond(&self, answer: String) {
        if let Ok(mut state) = self.0.lock()
            && matches!(*state, State::Waiting(..))
            && let State::Waiting(_, waker) =
                std::mem::replace(&mut *state, State::Answered(answer))
        {
            drop(state);
            waker.wake();
        }
    }

    pub fn cancel(&self) {
        if let Ok(mut state) = self.0.lock()
            && let State::Waiting(_, waker) = std::mem::replace(&mut *state, State::Cancelled)
        {
            drop(state);
            waker.wake();
        }
    }

    pub async fn ask(&self, question: Question) -> io::Result<String> {
        let mut request = Some(question);
        future::poll_fn(|cx| {
            let mut state = self
                .0
                .lock()
                .map_err(|_| io::Error::other("Command failed"))?;
            match &mut *state {
                State::Idle => {
                    let question = request
                        .take()
                        .ok_or_else(|| io::Error::other("Missing prompt"))?;
                    *state = State::Waiting(question, cx.waker().clone());
                }
                State::Waiting(_, waker) => waker.clone_from(cx.waker()),
                State::Answered(answer) => {
                    let answer = std::mem::take(answer);
                    *state = State::Idle;
                    return Poll::Ready(Ok(answer));
                }
                State::Cancelled => return Poll::Ready(Err(io::Error::other("Command cancelled"))),
            }
            Poll::Pending
        })
        .await
    }
}
