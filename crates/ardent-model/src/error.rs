use std::sync::Arc;

use crate::MemberId;
use thiserror::Error;

#[derive(Clone, Debug, Error)]
pub enum Error {
    #[error("duplicate entity {0}")]
    Duplicate(String),
    #[error("unknown entity {0}")]
    Unknown(String),
    #[error("cyclic prototype hierarchy involving {0}")]
    Cycle(String),
    #[error("{0} is not a registered value type")]
    UnknownType(String),
    #[error("unexpected Rust representation for {0}")]
    Representation(String),
    #[error("cannot assign {actual} to {expected}")]
    Incompatible { expected: String, actual: String },
    #[error("undeclared member {0}")]
    Undeclared(MemberId),
    #[error("missing required field {0}")]
    Required(MemberId),
    #[error("{member}: {source}")]
    Member {
        member: MemberId,
        source: Box<Error>,
    },
    #[error("invalid value: {0}")]
    Invalid(String),
    #[error("value nesting exceeds {0} levels")]
    NestingLimit(usize),
    #[error("invalid encoding: {0}")]
    Encoding(#[source] Arc<serde_json::Error>),
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self::Encoding(Arc::new(error))
    }
}

impl Error {
    pub(crate) fn at(self, member: &MemberId) -> Self {
        Self::Member {
            member: member.clone(),
            source: Box::new(self),
        }
    }
}
