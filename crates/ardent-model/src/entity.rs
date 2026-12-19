use std::collections::{BTreeMap, BTreeSet};

use crate::{Error, MemberId, Value};

pub type Fields = BTreeMap<MemberId, Value>;
pub type Constraint = fn(&Value) -> Result<(), Error>;

#[derive(Clone, Debug)]
pub struct Field {
    pub kind: String,
    pub required: bool,
    pub check: Option<Constraint>,
}

impl Field {
    pub fn required(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            required: true,
            check: None,
        }
    }

    pub fn optional(kind: &str) -> Self {
        Self {
            required: false,
            ..Self::required(kind)
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Inheritance {
    Local,
    #[default]
    Replace,
    Union,
}

#[derive(Clone, Debug)]
pub struct Property {
    pub kind: String,
    pub inheritance: Inheritance,
    pub default: Option<Value>,
    pub check: Option<Constraint>,
}

impl Property {
    pub fn new(kind: &str) -> Self {
        Self {
            kind: kind.into(),
            inheritance: Inheritance::Replace,
            default: None,
            check: None,
        }
    }
}

/// A missing map entry means omission. A clear masks inherited replacement values until restored.
#[derive(Clone, Debug)]
pub enum Contribution<T = Value> {
    Clear,
    Set(T),
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Action {
    pub name: String,
    pub target: String,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Rule {
    pub action: Option<String>,
    pub name: String,
}

/// A named declaration or receiver. Fields describe the representation of a value type.
/// A child maps each qualified property to its scoped default.
#[derive(Clone, Debug, Default)]
pub struct Entity {
    pub base: Option<String>,
    pub tags: Vec<String>,
    pub fields: BTreeMap<String, Field>,
    pub property_base: Option<String>,
    pub properties: BTreeMap<String, Property>,
    pub values: BTreeMap<MemberId, Contribution>,
    pub children: BTreeMap<String, Fields>,
    pub grants: BTreeSet<Action>,
    pub enabled: BTreeMap<Action, bool>,
    pub requirements: BTreeSet<MemberId>,
    pub rules: BTreeSet<Rule>,
}

impl Entity {
    pub(crate) fn parents(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.base
            .as_deref()
            .into_iter()
            .chain(self.tags.iter().map(String::as_str))
    }
}
