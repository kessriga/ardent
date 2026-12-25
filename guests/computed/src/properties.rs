//! Decode provider values on selection or when a rule needs the complete map.
use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::iter;
use std::sync::{Arc, OnceLock};

use cel::common::ast::{CallExpr, Expr, operators};
use cel::common::traits::{Container, Indexer, Iterable, Sizer};
use cel::common::types::DYN_TYPE;
use cel::common::types::{
    CelBool, CelList, CelMap, CelMapKey, CelNull, CelString, CelStruct, CelType, MAP_TYPE, Type,
};
use cel::common::value::{BuiltinRef, CowVal, Val};
use cel::objects::Opaque;
use cel::parser::Macro;
use cel::{Env, ExecutionError, Value};
use serde_json::Value as Json;

use super::bindings::ardent::computed::types::EntityKind;
mod deferred;
use super::{entities, numbers, values};
use deferred::DeferredMap;
use deferred::MapInputs;
mod environment;
mod node;
pub(super) use environment::Environment;

type Input = Box<dyn Val>;
pub(super) const PENDING_ARGUMENT: &str = "\0ardent-argument";
pub(super) const PENDING: &str = "\0ardent-pending";
pub(super) const DEPENDENCY: &str = "\0ardent-dependency";

// Distinguish an operation on an absent contribution from an error on a literal null.
#[derive(Debug, PartialEq, Eq)]
struct Missing;
const MISSING: &str = "ardent.MissingInput";

impl Opaque for Missing {
    fn runtime_type_name(&self) -> &str {
        MISSING
    }
}

pub(super) fn absent(value: &Value) -> bool {
    matches!(value, Value::Opaque(v) if v.downcast_ref::<Missing>().is_some())
}

pub(super) fn needs_input(error: &ExecutionError) -> bool {
    match error {
        ExecutionError::UnsupportedBinaryOperator(_, a, b)
        | ExecutionError::ValuesNotComparable(a, b)
        | ExecutionError::UnsupportedIndex(a, b) => absent(a) || absent(b),
        ExecutionError::UnsupportedKeyType(value)
        | ExecutionError::UnsupportedTargetType { target: value }
        | ExecutionError::NotSupportedAsMethod { target: value, .. } => absent(value),
        ExecutionError::NoSuchOverload(call) => call.argument_types().iter().any(|t| t == MISSING),
        ExecutionError::UnexpectedType { got, .. } => got == MISSING,
        _ => false,
    }
}

fn visible_type(value: &dyn Val) -> &Type {
    let kind = value.get_type();
    if kind.name() == MISSING {
        CelNull::cel_type()
    } else {
        kind
    }
}

// CEL calls equals only on the left. Either side can contain a map that must record its reads.
fn equal(left: &dyn Val, right: &dyn Val) -> bool {
    if let Some(map) = DeferredMap::from_val(left) {
        return map.equals(right);
    }
    if let Some(map) = DeferredMap::from_val(right) {
        return map.equals(left);
    }
    match (left.as_builtin(), right.as_builtin()) {
        // A tag receiver carries effective values where a lookup carries declaration metadata.
        (BuiltinRef::Struct(a), BuiltinRef::Struct(b))
            if let (Some(id), Some(other)) = (
                a.field_value("qualified_name"),
                b.field_value("qualified_name"),
            ) =>
        {
            a.name() == b.name() && id.equals(other)
        }
        (BuiltinRef::Map(a), BuiltinRef::Map(b)) => {
            for value in [left, right] {
                if let Some(map) = value.as_any().and_then(|v| v.downcast_ref::<InputMap>()) {
                    if map.complete_entries().is_none() {
                        return false;
                    }
                    if map.contribution {
                        map.maps.contribution.get_or_init(|| ());
                    }
                }
            }
            a.len() == b.len()
                && a.inner().iter().all(|(key, value)| {
                    b.get(key.inner())
                        .is_ok_and(|other| equal(value.as_ref(), other.as_ref()))
                })
        }
        (BuiltinRef::List(a), BuiltinRef::List(b)) => {
            a.len() == b.len()
                && a.inner()
                    .iter()
                    .zip(b.inner())
                    .all(|(a, b)| equal(a.as_ref(), b.as_ref()))
        }
        (BuiltinRef::Optional(a), BuiltinRef::Optional(b)) => match (a.inner(), b.inner()) {
            (Some(a), Some(b)) => equal(a, b),
            (None, None) => true,
            _ => false,
        },
        _ if left.get_type().name() == MISSING || right.get_type().name() == MISSING => {
            visible_type(left) == visible_type(right)
        }
        _ => numbers::mixed_order(left, right)
            .map_or_else(|| left.equals(right), |order| order.is_eq()),
    }
}

pub(super) fn register_comparisons(env: &mut Env) -> Result<(), String> {
    for (op, name) in numbers::COMPARISONS.into_iter().chain([
        (operators::EQUALS, "@ardentEqual"),
        (operators::NOT_EQUALS, "@ardentNotEqual"),
        (operators::IN, "@ardentIn"),
        ("type", "@ardentType"),
    ]) {
        let arity = if op == "type" { 1 } else { 2 };
        // The runtime expands macros before it resolves absolute function names.
        for spelling in iter::once(op).chain((op == "type").then_some(".type")) {
            env.add_macro(Macro::global(spelling, arity, move |helper, _, args| {
                Ok(Some(helper.next_expr(Expr::Call(CallExpr {
                    func_name: name.into(),
                    args: std::mem::take(args),
                    target: None,
                }))))
            }))
            .map_err(|e| e.to_string())?;
        }
        if op == "type" {
            env.add_overload_with(name, name, vec![DYN_TYPE], |args| {
                let [value] = args.as_slice() else {
                    return Err(ExecutionError::invalid_argument_count(1, args.len()));
                };
                Ok(CowVal::owned(CelType::from(visible_type(value.as_ref()))))
            })
            .map_err(|e| e.to_string())?;
            continue;
        }
        env.add_overload_with(name, name, vec![DYN_TYPE, DYN_TYPE], move |args| {
            let [left, right] = args.as_slice() else {
                return Err(ExecutionError::invalid_argument_count(2, args.len()));
            };
            let result = match op {
                operators::IN if let BuiltinRef::List(items) = right.as_builtin() => items
                    .inner()
                    .iter()
                    .any(|item| equal(item.as_ref(), left.as_ref())),
                operators::IN => right
                    .as_container()
                    .ok_or_else(|| {
                        let types = args.iter().map(|arg| arg.get_type().name().to_owned());
                        ExecutionError::no_such_overload(op, types.collect())
                    })?
                    .contains(left.as_ref())?,
                operators::EQUALS => equal(left.as_ref(), right.as_ref()),
                operators::NOT_EQUALS => !equal(left.as_ref(), right.as_ref()),
                _ => numbers::compare(op, left.as_ref(), right.as_ref())?,
            };
            Ok(CowVal::owned(CelBool::from(result)))
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug)]
pub(super) struct MapReads {
    pub is_rule: bool,
    pub failure: OnceLock<ExecutionError>,
    pub contribution: OnceLock<()>,
}

pub(super) fn dependency(detail: &Json) -> ExecutionError {
    ExecutionError::function_error(DEPENDENCY, detail.to_string())
}

impl MapInputs {
    pub(super) fn variable(
        self: &Arc<Self>,
        name: &str,
        value: Json,
        catalog: &entities::Catalog,
    ) -> Result<Input, ExecutionError> {
        if name == "this" {
            return self.input(value, name);
        }
        if name == "arguments" {
            return match value {
                Json::Object(fields) => {
                    InputMap::decode(fields, &self.maps, name, Some(catalog)).map(InputMap::boxed)
                }
                value => raw(value),
            };
        }
        // Nodes bind entity as an alias. Only tag rules supply a separate receiver.
        if name == "entity" {
            let invalid = || ExecutionError::function_error("entity", "expected a tag receiver");
            let Json::Object(mut fields) = value else {
                return Err(invalid());
            };
            let Some(Json::String(id)) = fields.remove("qualified_name") else {
                return Err(invalid());
            };
            let Some(props) = fields.remove("properties") else {
                return Err(invalid());
            };
            let mut tag = entities::Catalog::named_entity(EntityKind::Tag, &id);
            let props = self.input(props, "properties")?;
            tag.add_field_value("properties".into(), CowVal::Owned(props));
            return Ok(Box::new(tag));
        }
        match value {
            Json::Array(nodes) => {
                let nodes = nodes
                    .into_iter()
                    .map(|value| self.node(value))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Box::new(CelList::from(nodes)))
            }
            value => self.node(value),
        }
    }

    fn node(self: &Arc<Self>, value: Json) -> Result<Input, ExecutionError> {
        let Json::Object(mut fields) = value else {
            return raw(value);
        };
        let mut index = fields
            .remove("node_id")
            .map(|index| {
                index
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .ok_or_else(|| ExecutionError::function_error("node", "invalid node index"))
            })
            .transpose()?;
        let mut node = CelStruct::new(entities::NODE.into());
        if index.is_some() {
            fields
                .entry("properties")
                .or_insert_with(|| Json::Object(Default::default()));
        }
        for (name, value) in fields {
            let field = match (name.as_str(), value) {
                ("properties" | "views", map) => {
                    let field = self.input(map, &name)?;
                    if let Some(handle) = DeferredMap::from_val(field.as_ref()) {
                        if index.is_some_and(|id| id != handle.node()) {
                            return Err(ExecutionError::function_error(
                                "node",
                                "conflicting node indices",
                            ));
                        }
                        index = Some(handle.node());
                    }
                    field
                }
                (_, value) => raw(value)?,
            };
            node.add_field_value(name, CowVal::Owned(field));
        }
        Ok(Box::new(node::Node::supplied(index, self, node)))
    }
}

// Keep CEL map operations on this. Only a host contribution can supply inheritance inputs.
pub(super) struct Contribution<'a>(&'a (dyn Indexer + 'static));

impl<'a> Contribution<'a> {
    pub(super) fn from_val(value: &'a dyn Val) -> Option<Self> {
        if let Some(map) = DeferredMap::from_val(value) {
            return map.is_contribution().then_some(Self(map));
        }
        let map = value.as_any()?.downcast_ref::<InputMap>()?;
        map.contribution.then_some(Self(map))
    }

    pub(super) fn read<'b, 'v>(&self, name: &str) -> Result<CowVal<'b, 'v>, ExecutionError> {
        let value = self.0.get(&CelString::from(name))?;
        Ok(CowVal::Owned(value.into_owned()))
    }
}

pub(super) fn node_id(value: &dyn Val) -> Option<u32> {
    node::Node::index(value)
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
struct Stored {
    input: Json,
    decoded: OnceLock<Result<Input, PropertyError>>,
    maps: Arc<MapReads>,
}

impl Stored {
    fn value(&self) -> Result<&(dyn Val + 'static), ExecutionError> {
        self.decoded
            .get_or_init(|| {
                values::parse(&self.input)
                    .and_then(TryInto::try_into)
                    .map_err(PropertyError::Failed)
            })
            .as_deref()
            .map_err(|error| error.read(&self.maps))
    }
}

// Keep the real value in the map without decoding unrelated providers on a key lookup.
impl Val for Stored {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
    fn equals(&self, other: &dyn Val) -> bool {
        other
            .as_any()
            .and_then(|v| v.downcast_ref::<Self>())
            .is_some_and(|other| self.input == other.input)
            || self.value().is_ok_and(|value| value.equals(other))
    }
    fn as_builtin<'b, 'v>(&'b self) -> BuiltinRef<'b, 'v>
    where
        Self: 'v,
    {
        self.value()
            .map_or(BuiltinRef::Other, |value| value.as_builtin())
    }
    fn get_type(&self) -> &Type {
        &MAP_TYPE
    }
    fn cel_type() -> &'static Type {
        &MAP_TYPE
    }
    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}

// CEL can recover from an operand error. A pending property still has to run.
#[derive(Clone, Debug)]
enum PropertyError {
    PendingArgument(ExecutionError),
    PendingProperty(ExecutionError),
    Failed(ExecutionError),
}

impl PropertyError {
    fn read(&self, maps: &MapReads) -> ExecutionError {
        match self {
            Self::PendingArgument(error) => error.clone(),
            Self::Failed(error) if !maps.is_rule => error.clone(),
            Self::PendingProperty(error) | Self::Failed(error) => {
                maps.failure.get_or_init(|| error.clone());
                error.clone()
            }
        }
    }
}

#[derive(Debug)]
struct ProviderFailure {
    error: ExecutionError,
    known: HashSet<String>,
}

#[derive(Clone, Debug)]
struct InputMap {
    contribution: bool,
    entries: CelMap<'static>,
    errors: HashMap<String, PropertyError>,
    maps: Arc<MapReads>,
    provider: Option<Arc<ProviderFailure>>,
    incomplete: Option<ExecutionError>,
    whole_read: OnceLock<Result<(), ExecutionError>>,
}

impl InputMap {
    fn check(&self, key: &dyn Val) -> Result<(), ExecutionError> {
        if let Some(name) = key.downcast_ref::<CelString>() {
            if let Some(error) = self.errors.get(name.inner()) {
                return Err(error.read(&self.maps));
            }
            if let Some(provider) = &self.provider
                && !provider.known.contains(name.inner())
            {
                return Err(PropertyError::Failed(provider.error.clone()).read(&self.maps));
            }
        }
        Ok(())
    }

    fn decode(
        mut fields: serde_json::Map<String, Json>,
        maps: &Arc<MapReads>,
        variable: &str,
        catalog: Option<&entities::Catalog>,
    ) -> Result<Self, ExecutionError> {
        let mut entries = HashMap::new();
        let mut errors = HashMap::new();
        let provider = if let Some(failure) = fields.remove("\0ardent-unavailable") {
            let (reason, known): (String, _) = serde_json::from_value(failure)
                .map_err(|e| ExecutionError::function_error(variable, e.to_string()))?;
            Some(Arc::new(ProviderFailure {
                error: ExecutionError::function_error(variable, reason),
                known,
            }))
        } else {
            None
        };
        let mut incomplete = provider.as_ref().map(|failure| failure.error.clone());
        for (name, mut value) in fields {
            if variable == "arguments" && value.get(values::KEY).is_some_and(Json::is_null) {
                let error = ExecutionError::function_error(PENDING_ARGUMENT, &name);
                incomplete.get_or_insert_with(|| error.clone());
                errors.insert(name, PropertyError::PendingArgument(error));
                continue;
            }
            // Defer provider decoding and individual property failures until the key is read.
            let field: Input = if let Some(catalog) = catalog
                && let Some(entity) = catalog.argument(&name, &value)?
            {
                entity
            } else if let Some(marker) = value.get_mut(values::KEY) {
                if let Json::Bool(current) = marker {
                    let error = ExecutionError::function_error(PENDING, &name);
                    if !*current {
                        incomplete.get_or_insert_with(|| error.clone());
                    }
                    errors.insert(name, PropertyError::PendingProperty(error));
                    continue;
                }
                // CEL can recover from a failed read. Carry the structured failure through its
                // string-valued function error and decode it only if it escapes evaluation.
                let failure = if let Some(detail) = marker.get("dependency") {
                    Some(dependency(detail))
                } else {
                    marker
                        .as_str()
                        .map(|error| ExecutionError::function_error(variable, error))
                };
                if let Some(error) = failure {
                    // A whole-map read needs every view. Rules also require complete property maps.
                    if maps.is_rule || variable == "views" {
                        incomplete.get_or_insert_with(|| error.clone());
                    }
                    errors.insert(name, PropertyError::Failed(error));
                    continue;
                }
                Box::new(Stored {
                    input: marker.take(),
                    decoded: OnceLock::new(),
                    maps: Arc::clone(maps),
                })
            } else if variable == "this" && value.is_null() {
                Value::Opaque(Arc::new(Missing)).try_into()?
            } else {
                raw(value)?
            };
            entries.insert(CelMapKey::from(name), field);
        }
        Ok(Self {
            contribution: variable == "this",
            entries: CelMap::from(entries),
            errors,
            maps: Arc::clone(maps),
            provider,
            incomplete,
            whole_read: OnceLock::new(),
        })
    }

    fn boxed(self) -> Input {
        Box::new(self)
    }

    fn read_all(&self) -> Result<(), ExecutionError> {
        if let Some(error) = &self.incomplete {
            return Err(error.clone());
        }
        if self.maps.is_rule {
            for value in self.entries.inner().values() {
                if let Some(stored) = value.as_any().and_then(|v| v.downcast_ref::<Stored>()) {
                    stored.value()?;
                }
            }
        }
        Ok(())
    }

    fn complete_entries(&self) -> Option<&CelMap<'static>> {
        // CEL's iteration, size and equality traits cannot return an error.
        if let Err(error) = self.whole_read.get_or_init(|| self.read_all()) {
            self.maps.failure.get_or_init(|| error.clone());
            return None;
        }
        Some(&self.entries)
    }
}

impl Container for InputMap {
    fn contains(&self, key: &dyn Val) -> Result<bool, ExecutionError> {
        self.check(key)?;
        self.entries.contains(key)
    }
}

impl Indexer for InputMap {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Result<CowVal<'b, 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.check(key)?;
        let value = self.entries.get(key)?;
        if self.contribution {
            self.maps.contribution.get_or_init(|| ());
        }
        if let CowVal::Borrowed(value) = value
            && let Some(stored) = value.as_any().and_then(|v| v.downcast_ref::<Stored>())
        {
            return Ok(CowVal::Borrowed(stored.value()?));
        }
        Ok(value)
    }

    fn steal<'v>(self: Box<Self>, key: &dyn Val) -> Result<Box<dyn Val + 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.get(key).map(CowVal::into_owned)
    }
}

impl Val for InputMap {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
    fn as_builtin<'b, 'v>(&'b self) -> BuiltinRef<'b, 'v>
    where
        Self: 'v,
    {
        BuiltinRef::Map(&self.entries)
    }
    fn equals(&self, other: &dyn Val) -> bool {
        matches!(other.as_builtin(), BuiltinRef::Map(_)) && equal(self, other)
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
        Some(self)
    }
    fn into_indexer<'v>(self: Box<Self>) -> Option<Box<dyn Indexer + 'v>>
    where
        Self: 'v,
    {
        Some(self)
    }
    fn as_sizer(&self) -> Option<&dyn Sizer> {
        Some(self.complete_entries()?)
    }
    fn as_iterable<'b, 'v>(&'b self) -> Option<&'b (dyn Iterable + 'v)>
    where
        Self: 'v,
    {
        Some(self.complete_entries()?)
    }
    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}
