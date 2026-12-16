//! Decode provider values only when CEL indexes a node's property map.
use std::any::Any;
use std::collections::HashMap;

use cel::common::traits::{Container, Indexer, Iterable, Sizer};
use cel::common::types::{CelList, CelMap, CelMapKey, CelNull, CelString, MAP_TYPE, Type};
use cel::common::value::{CowVal, Val};
use cel::{ExecutionError, Value};
use serde_json::Value as Json;

use super::values;

type Input = Box<dyn Val>;

pub(super) fn property(value: Json) -> Result<Input, ExecutionError> {
    let Json::Object(fields) = value else {
        return raw(value);
    };
    Properties::decode(fields)
}

pub(super) fn variable(value: Json) -> Result<Input, ExecutionError> {
    match value {
        Json::Array(nodes) => {
            let nodes = nodes.into_iter().map(node).collect::<Result<Vec<_>, _>>()?;
            Ok(Box::new(CelList::from(nodes)))
        }
        value => node(value),
    }
}

fn node(value: Json) -> Result<Input, ExecutionError> {
    let Json::Object(fields) = value else {
        return raw(value);
    };
    let mut node = HashMap::new();
    for (name, value) in fields {
        let field = match (name.as_str(), value) {
            ("properties", Json::Object(properties)) => Properties::decode(properties)?,
            (_, value) => raw(value)?,
        };
        node.insert(CelMapKey::from(name), field);
    }
    Ok(Box::new(CelMap::from(node)))
}

fn raw(value: Json) -> Result<Input, ExecutionError> {
    match value {
        Json::Null => Ok(Box::new(CelNull)),
        Json::Bool(flag) => Value::Bool(flag).try_into(),
        Json::String(text) => Value::from(text).try_into(),
        Json::Number(n) => {
            if let Some(n) = n.as_i64() {
                Value::Int(n).try_into()
            } else if let Some(n) = n.as_u64() {
                Value::UInt(n).try_into()
            } else {
                let number = n.as_f64().ok_or_else(|| {
                    ExecutionError::function_error("input", "invalid numeric input")
                })?;
                Value::Float(number).try_into()
            }
        }
        Json::Array(items) => {
            let items = items.into_iter().map(raw).collect::<Result<Vec<_>, _>>()?;
            Ok(Box::new(CelList::from(items)))
        }
        Json::Object(fields) => {
            let entries = fields
                .into_iter()
                .map(|(key, value)| Ok((CelMapKey::from(key), raw(value)?)))
                .collect::<Result<HashMap<_, _>, ExecutionError>>()?;
            Ok(Box::new(CelMap::from(entries)))
        }
    }
}

#[derive(Clone, Debug)]
struct Properties {
    entries: CelMap<'static>,
    typed: HashMap<String, Json>,
}

impl Properties {
    fn decode(fields: serde_json::Map<String, Json>) -> Result<Input, ExecutionError> {
        let mut entries = HashMap::new();
        let mut typed = HashMap::new();
        for (name, mut value) in fields {
            // Presence, iteration and size need the key, even when reading its value would fail.
            let field: Input = if let Some(marker) = value.get_mut(values::KEY) {
                typed.insert(name.clone(), marker.take());
                Box::new(CelNull)
            } else {
                raw(value)?
            };
            entries.insert(CelMapKey::from(name), field);
        }
        let entries = CelMap::from(entries);
        if typed.is_empty() {
            return Ok(Box::new(entries));
        }
        Ok(Box::new(Self { entries, typed }))
    }
}

impl Indexer for Properties {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Result<CowVal<'b, 'v>, ExecutionError>
    where
        Self: 'v,
    {
        if let Some(name) = key.downcast_ref::<CelString>()
            && let Some(input) = self.typed.get(name.inner())
        {
            return Ok(CowVal::Owned(values::parse(input)?.try_into()?));
        }
        self.entries.get(key)
    }

    fn steal<'v>(self: Box<Self>, key: &dyn Val) -> Result<Box<dyn Val + 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.get(key).map(CowVal::into_owned)
    }
}

impl Val for Properties {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
    fn equals(&self, other: &dyn Val) -> bool {
        other
            .as_any()
            .and_then(|value| value.downcast_ref::<Self>())
            .is_some_and(|other| self.typed == other.typed && self.entries.equals(&other.entries))
    }
    fn get_type(&self) -> &Type {
        &MAP_TYPE
    }
    fn cel_type() -> &'static Type {
        &MAP_TYPE
    }
    fn as_indexer<'b, 'v>(&'b self) -> Option<&'b (dyn Indexer + 'v)>
    where
        Self: 'v,
    {
        Some(self)
    }
    fn as_container(&self) -> Option<&dyn Container> {
        Some(&self.entries)
    }
    fn as_sizer(&self) -> Option<&dyn Sizer> {
        Some(&self.entries)
    }
    fn as_iterable<'b, 'v>(&'b self) -> Option<&'b (dyn Iterable + 'v)>
    where
        Self: 'v,
    {
        Some(&self.entries)
    }
    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}
