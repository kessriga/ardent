//! A tag grants creation of a type. Its format plugin describes the arguments for each invocation.

use std::io;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Verb {
    Create,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub struct CreateGrant(Verb, String);

impl CreateGrant {
    pub fn new(child_type: String) -> Self {
        Self(Verb::Create, child_type)
    }

    pub fn child_type(&self) -> &str {
        &self.1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateSignature {
    pub child_type: String,
    pub arguments: Vec<CreateArgument>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateArgument {
    pub name: String,
    pub required: bool,
}

/// A write has committed even if the following sync failed.
#[derive(Debug)]
pub struct Created {
    pub node_path: String,
    pub refresh_error: Option<String>,
}

/// Actions available for the source revision displayed by an interactive caller.
pub trait SourceActions {
    fn list(&mut self, parent: &str, revision: &str) -> io::Result<Vec<CreateSignature>>;

    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        child_type: &str,
        arguments: &[String],
    ) -> io::Result<Created>;

    /// Retry sync for an already committed child without issuing another edit.
    fn refresh(&mut self, node_path: &str) -> io::Result<()>;
}
