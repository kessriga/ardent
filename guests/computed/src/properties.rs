//! Decode provider values only when CEL indexes a node's property map.
use std::any::Any;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex, OnceLock};

use cel::common::ast::{CallExpr, Expr, operators};
use cel::common::traits::{Container, Indexer, Iterable, Sizer};
use cel::common::types::DYN_TYPE;
use cel::common::types::{
    CelBool, CelList, CelMap, CelMapKey, CelNull, CelString, CelType, MAP_TYPE, Type,
};
use cel::common::value::{BuiltinRef, CowVal, Val};
use cel::objects::Opaque;
use cel::parser::Macro;
use cel::{Env, ExecutionError, Value};
use serde_json::Value as Json;

use super::{InputMode, values};

type Input = Box<dyn Val>;
pub(super) const PENDING: &str = "\0ardent-pending";

// An answer is non-null, even when its value is unknown. A comparison can itself be unknown.
#[derive(Debug, PartialEq, Eq)]
enum Contribution {
    Missing,
    Supplied,
    Unbound,
}
const MISSING: &str = "ardent.MissingInput";
const SUPPLIED: &str = "ardent.SuppliedInput";
const UNBOUND: &str = "ardent.UnboundInput";

impl Opaque for Contribution {
    fn runtime_type_name(&self) -> &str {
        match self {
            Self::Missing => MISSING,
            Self::Supplied => SUPPLIED,
            Self::Unbound => UNBOUND,
        }
    }
}

impl Contribution {
    fn marker(self) -> Result<Input, ExecutionError> {
        Value::Opaque(Arc::new(self)).try_into()
    }
}

fn missing(value: &Value) -> bool {
    matches!(value, Value::Opaque(v) if v.downcast_ref::<Contribution>().is_some())
}

pub(super) fn absent(value: &Value) -> bool {
    matches!(value, Value::Opaque(v) if v.downcast_ref::<Contribution>() == Some(&Contribution::Missing))
}

pub(super) fn unknown(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(unknown),
        Value::Map(map) => map.map.values().any(unknown),
        _ => missing(value) && !absent(value),
    }
}

pub(super) fn needs_input(error: &ExecutionError) -> bool {
    match error {
        ExecutionError::UnsupportedBinaryOperator(_, a, b)
        | ExecutionError::ValuesNotComparable(a, b)
        | ExecutionError::UnsupportedIndex(a, b) => missing(a) || missing(b),
        ExecutionError::UnsupportedKeyType(value)
        | ExecutionError::UnsupportedTargetType { target: value }
        | ExecutionError::NotSupportedAsMethod { target: value, .. } => missing(value),
        ExecutionError::NoSuchOverload(call) => call
            .argument_types()
            .iter()
            .any(|t| t == MISSING || t == SUPPLIED || t == UNBOUND),
        ExecutionError::UnexpectedType { got, .. } => {
            got == MISSING || got == SUPPLIED || got == UNBOUND
        }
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

// A known mismatch settles equality even if another pair is unresolved.
fn all_equal(pairs: impl Iterator<Item = Option<bool>>) -> Option<bool> {
    let mut result = Some(true);
    for pair in pairs {
        match pair {
            Some(false) => return Some(false),
            None => result = None,
            Some(true) => {}
        }
    }
    result
}

// CEL calls equals only on the left. Compare matching containers in pairs so that
// a type probe never reads a pending map, even inside another container.
fn equal(left: &dyn Val, right: &dyn Val) -> Option<bool> {
    if left.get_type().name() == UNBOUND || right.get_type().name() == UNBOUND {
        return None;
    }
    for (answer, other) in [(left, right), (right, left)] {
        if answer.get_type().name() == SUPPLIED {
            let null = visible_type(other) == CelNull::cel_type()
                || CelType::from(CelNull::cel_type()).equals(other);
            return null.then_some(false);
        }
    }
    match (left.as_builtin(), right.as_builtin()) {
        (BuiltinRef::Map(a), BuiltinRef::Map(b)) => {
            for value in [left, right] {
                if let Some(map) = value.as_any().and_then(|v| v.downcast_ref::<Properties>())
                    && map.complete_entries().is_none()
                {
                    return Some(false);
                }
            }
            if a.len() != b.len() {
                return Some(false);
            }
            all_equal(a.inner().iter().map(|(key, value)| {
                b.get(key.inner())
                    .map_or(Some(false), |other| equal(value.as_ref(), other.as_ref()))
            }))
        }
        (BuiltinRef::List(a), BuiltinRef::List(b)) => {
            if a.len() != b.len() {
                return Some(false);
            }
            all_equal(
                a.inner()
                    .iter()
                    .zip(b.inner())
                    .map(|(a, b)| equal(a.as_ref(), b.as_ref())),
            )
        }
        (BuiltinRef::Optional(a), BuiltinRef::Optional(b)) => match (a.inner(), b.inner()) {
            (Some(a), Some(b)) => equal(a, b),
            (None, None) => Some(true),
            _ => Some(false),
        },
        _ if left.get_type().name() == MISSING || right.get_type().name() == MISSING => {
            Some(visible_type(left) == visible_type(right))
        }
        _ => Some(left.equals(right)),
    }
}

pub(super) fn register_comparisons(env: &mut Env) -> Result<(), String> {
    for (op, name) in [
        (operators::EQUALS, "@ardentEqual"),
        (operators::NOT_EQUALS, "@ardentNotEqual"),
        (operators::IN, "@ardentIn"),
        ("type", "@ardentType"),
    ] {
        let arity = if op == "type" { 1 } else { 2 };
        env.add_macro(Macro::global(op, arity, move |helper, _, args| {
            Ok(Some(helper.next_expr(Expr::Call(CallExpr {
                func_name: name.into(),
                args: std::mem::take(args),
                target: None,
            }))))
        }))
        .map_err(|e| e.to_string())?;
        if op == "type" {
            env.add_overload_with(name, name, vec![DYN_TYPE], |args| {
                let [value] = args.as_slice() else {
                    return Err(ExecutionError::invalid_argument_count(1, args.len()));
                };
                if matches!(value.get_type().name(), SUPPLIED | UNBOUND) {
                    return Ok(CowVal::Owned(value.as_ref().clone_as_boxed()));
                }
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
                operators::IN if let BuiltinRef::List(items) = right.as_builtin() => {
                    let misses = items
                        .inner()
                        .iter()
                        .map(|item| equal(item.as_ref(), left.as_ref()).map(|matched| !matched));
                    all_equal(misses).map(|none| !none)
                }
                operators::IN
                    if matches!(left.get_type().name(), SUPPLIED | UNBOUND)
                        && let BuiltinRef::Map(entries) = right.as_builtin() =>
                {
                    entries.is_empty().then_some(false)
                }
                operators::IN => Some(
                    right
                        .as_container()
                        .ok_or_else(|| {
                            let types = args.iter().map(|arg| arg.get_type().name().to_owned());
                            ExecutionError::no_such_overload(op, types.collect())
                        })?
                        .contains(left.as_ref())?,
                ),
                operators::EQUALS => equal(left.as_ref(), right.as_ref()),
                _ => equal(left.as_ref(), right.as_ref()).map(|same| !same),
            };
            match result {
                Some(known) => Ok(CowVal::owned(CelBool::from(known))),
                None => Ok(CowVal::Owned(Contribution::Unbound.marker()?)),
            }
        })
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub(super) type Pending = Arc<OnceLock<String>>;
pub(super) type Reads = Arc<Mutex<BTreeSet<String>>>;

pub(super) fn collected(reads: Reads) -> Vec<String> {
    Arc::into_inner(reads)
        .and_then(|set| set.into_inner().ok())
        .map(|set| set.into_iter().collect())
        .unwrap_or_default()
}

pub(super) fn variable(
    name: &str,
    value: Json,
    pending: &Pending,
    reads: Option<&Reads>,
    mode: &InputMode,
) -> Result<Input, ExecutionError> {
    if name == "this"
        && let Json::Object(mut fields) = value
    {
        match mode {
            InputMode::Actual => {}
            InputMode::Unknown => {
                let mut entries = HashMap::new();
                for (key, _) in fields {
                    entries.insert(CelMapKey::from(key), Contribution::Supplied.marker()?);
                }
                return Ok(Box::new(CelMap::from(entries)));
            }
            InputMode::Answer(text) => {
                let answer: Json = serde_json::from_str(text)
                    .map_err(|e| ExecutionError::function_error("this", e.to_string()))?;
                for field in fields.values_mut() {
                    field.clone_from(&answer);
                }
            }
        }
        return Properties::decode(fields, pending, name, None);
    }
    if name == "arguments" {
        return match value {
            Json::Object(fields) => Properties::decode(fields, pending, name, None),
            value => raw(value),
        };
    }
    match value {
        Json::Array(nodes) => {
            let nodes = nodes
                .into_iter()
                .map(|value| node(value, pending, None))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Box::new(CelList::from(nodes)))
        }
        value => node(value, pending, reads),
    }
}

fn node(value: Json, pending: &Pending, reads: Option<&Reads>) -> Result<Input, ExecutionError> {
    let Json::Object(fields) = value else {
        return raw(value);
    };
    let mut node = HashMap::new();
    for (name, value) in fields {
        let field = match (name.as_str(), value) {
            ("properties", Json::Object(properties)) => {
                Properties::decode(properties, pending, &name, reads)?
            }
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
struct Stored {
    input: Json,
    decoded: OnceLock<Result<Input, ExecutionError>>,
}

impl Stored {
    fn value(&self) -> Result<&(dyn Val + 'static), ExecutionError> {
        self.decoded
            .get_or_init(|| values::parse(&self.input)?.try_into())
            .as_deref()
            .map_err(Clone::clone)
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

#[derive(Clone, Debug)]
struct Properties {
    entries: CelMap<'static>,
    errors: HashMap<String, ExecutionError>,
    pending: Option<(String, Pending)>,
    reads: Option<Reads>,
}

impl Properties {
    fn check(&self, key: &dyn Val) -> Result<(), ExecutionError> {
        if let Some(name) = key.downcast_ref::<CelString>() {
            if let Some(reads) = &self.reads {
                reads
                    .lock()
                    .map_err(|_| {
                        ExecutionError::function_error("properties", "cannot record read")
                    })?
                    .insert(name.inner().to_owned());
            }
            if let Some(error) = self.errors.get(name.inner()) {
                return Err(error.clone());
            }
        }
        Ok(())
    }

    fn decode(
        fields: serde_json::Map<String, Json>,
        read: &Pending,
        variable: &str,
        reads: Option<&Reads>,
    ) -> Result<Input, ExecutionError> {
        let mut entries = HashMap::new();
        let mut errors = HashMap::new();
        let mut stored = false;
        let mut pending = None;
        for (name, mut value) in fields {
            // Defer provider decoding and individual property failures until the key is read.
            let field: Input = if let Some(marker) = value.get_mut(values::KEY) {
                if let Json::Bool(current) = marker {
                    if !*current {
                        pending.get_or_insert_with(|| (name.clone(), Arc::clone(read)));
                    }
                    let error = ExecutionError::function_error(PENDING, &name);
                    errors.insert(name, error);
                    continue;
                }
                if let Json::String(error) = marker {
                    // A failed calculation can report a read error but contributes no map entry.
                    errors.insert(
                        name,
                        ExecutionError::function_error("properties", error.as_str()),
                    );
                    continue;
                }
                stored = true;
                Box::new(Stored {
                    input: marker.take(),
                    decoded: OnceLock::new(),
                })
            } else if variable == "this" && value.is_null() {
                Contribution::Missing.marker()?
            } else {
                raw(value)?
            };
            entries.insert(CelMapKey::from(name), field);
        }
        let entries = CelMap::from(entries);
        if errors.is_empty() && !stored && reads.is_none() {
            return Ok(Box::new(entries));
        }
        Ok(Box::new(Self {
            entries,
            errors,
            pending,
            reads: reads.cloned(),
        }))
    }

    fn complete_entries(&self) -> Option<&CelMap<'static>> {
        if let Some((key, read)) = &self.pending {
            // CEL's iteration, size and equality traits cannot return a pending-property error.
            read.get_or_init(|| key.clone());
            return None;
        }
        Some(&self.entries)
    }
}

impl Container for Properties {
    fn contains(&self, key: &dyn Val) -> Result<bool, ExecutionError> {
        self.check(key)?;
        self.entries.contains(key)
    }
}

impl Indexer for Properties {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Result<CowVal<'b, 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.check(key)?;
        let value = self.entries.get(key)?;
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

impl Val for Properties {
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
        matches!(other.as_builtin(), BuiltinRef::Map(_)) && equal(self, other) == Some(true)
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
