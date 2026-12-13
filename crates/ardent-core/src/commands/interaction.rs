use std::future;
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use super::CommandError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    Prompt(String),
    Result(String),
    Confirm(String),
    Review(String),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Response {
    Input(String),
    Continue,
    Confirmed(bool),
    Approved,
}

impl Question {
    fn accepts(&self, answer: &Response) -> bool {
        matches!(
            (self, answer),
            (Self::Prompt(_), Response::Input(_))
                | (Self::Result(_), Response::Continue)
                | (Self::Confirm(_), Response::Confirmed(_))
                | (Self::Review(_), Response::Approved)
        )
    }
}

/// One outstanding interaction per invocation. Dropping the invocation drops its continuation.
#[derive(Clone, Default)]
pub struct Interaction(Arc<Mutex<State>>);

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Waiting(Question, Waker),
    Answered(Response),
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

    pub fn cancelled(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|state| matches!(*state, State::Cancelled))
    }

    pub fn respond(&self, answer: Response) {
        if let Ok(mut state) = self.0.lock()
            && let State::Waiting(question, _) = &*state
            && question.accepts(&answer)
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

    pub async fn prompt(&self, label: String) -> Result<String, CommandError> {
        match self.ask(Question::Prompt(label)).await? {
            Response::Input(text) => Ok(text),
            _ => Err(CommandError::Interaction),
        }
    }

    pub async fn ask(&self, question: Question) -> Result<Response, CommandError> {
        let mut request = Some(question);
        future::poll_fn(|cx| {
            let mut state = self.0.lock().map_err(|_| CommandError::Interaction)?;
            match &mut *state {
                State::Idle => {
                    let question = request.take().ok_or(CommandError::Interaction)?;
                    *state = State::Waiting(question, cx.waker().clone());
                }
                State::Cancelled => return Poll::Ready(Err(CommandError::Cancelled)),
                _ if request.is_some() => return Poll::Ready(Err(CommandError::Interaction)),
                State::Waiting(_, waker) => waker.clone_from(cx.waker()),
                State::Answered(_) => {
                    let State::Answered(answer) = std::mem::take(&mut *state) else {
                        return Poll::Ready(Err(CommandError::Interaction));
                    };
                    return Poll::Ready(Ok(answer));
                }
            }
            Poll::Pending
        })
        .await
    }
}
