//! Resolve declarations, typed values and their origins in a caller-owned catalog.

mod catalog;
mod composite;
mod edit;
mod encoding;
mod entity;
mod error;
mod graph;
mod inputs;
mod membership;
mod resolve;
mod value;

pub use catalog::Model;
pub use composite::{List, Record};
pub use entity::{
    Action, Constraint, Contribution, Entity, Field, Fields, Inheritance, Property, Rule,
};
pub use error::Error;
pub use graph::{MemberId, Visit, WalkError, walk};
pub use inputs::{default_value, union};
pub use membership::{Child, Choice, RuleScope};
pub use resolve::{Calculation, ResolvedInstance, ResolvedProperty, Source};
pub use value::{Value, ValueType};
