//! Keep the host map attached to the CEL value across copies, collection operations and function calls.
use super::{Input, InputMap, MapReads, equal};
use crate::bindings::ardent::computed::{
    functions,
    types::{MapKind, MapRequest},
};
use cel::ExecutionError;
use cel::common::traits::{Container, Indexer, Iterable, Sizer};
use cel::common::types::{CelMap, CelString, MAP_TYPE, Type};
use cel::common::value::{CowVal, Val};
use serde_json::Value as Json;
use std::any::Any;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone)]
pub(super) struct DeferredMap(Arc<Source>);

#[derive(Debug)]
struct Source {
    pub(super) node: u32,
    kind: MapKind,
    maps: Arc<MapReads>,
    selected: Mutex<BTreeMap<String, Selection>>,
    complete: OnceLock<Result<InputMap, ExecutionError>>,
}

#[derive(Debug)]
enum Selection {
    Presence(Result<bool, ExecutionError>),
    Value(Box<InputMap>),
}

impl Selection {
    fn value(&self) -> Option<&InputMap> {
        match self {
            Self::Value(map) => Some(map),
            Self::Presence(_) => None,
        }
    }
}

// Own the handles while building one CEL context. A handle never points back to this table.
#[derive(Debug)]
pub(crate) struct MapInputs {
    pub(super) maps: Arc<MapReads>,
    handles: Mutex<BTreeMap<(u32, MapKind), DeferredMap>>,
}

impl MapInputs {
    pub(crate) fn new(maps: &Arc<MapReads>) -> Self {
        Self {
            maps: Arc::clone(maps),
            handles: Mutex::default(),
        }
    }

    pub(super) fn input(&self, value: Json, name: &str) -> Result<Input, ExecutionError> {
        if let Json::Object(fields) = value {
            return InputMap::decode(fields, &self.maps, name, None).map(InputMap::boxed);
        }
        let (node, child): (u32, bool) = serde_json::from_value(value)
            .map_err(|e| ExecutionError::function_error(name, e.to_string()))?;
        let kind = match (name, child) {
            ("views", _) => MapKind::Views,
            ("this", _) => MapKind::Contribution,
            (_, true) => MapKind::ChildProperties,
            _ => MapKind::Properties,
        };
        Ok(Box::new(self.handle(node, kind)?))
    }

    pub(super) fn handle(&self, node: u32, kind: MapKind) -> Result<DeferredMap, ExecutionError> {
        let mut handles = self.handles.lock().map_err(|_| invalid_map())?;
        let handle = handles.entry((node, kind)).or_insert_with(|| {
            DeferredMap(Arc::new(Source {
                node,
                kind,
                maps: Arc::clone(&self.maps),
                selected: Mutex::default(),
                complete: OnceLock::new(),
            }))
        });
        Ok(handle.clone())
    }
}

impl DeferredMap {
    pub(super) fn from_val(value: &dyn Val) -> Option<&Self> {
        value.as_any()?.downcast_ref()
    }

    pub(super) fn node(&self) -> u32 {
        self.0.node
    }

    pub(super) fn is_contribution(&self) -> bool {
        self.0.kind == MapKind::Contribution
    }

    fn fetch(&self, request: MapRequest) -> Result<InputMap, ExecutionError> {
        let name = match self.0.kind {
            MapKind::NodeFields => "node",
            MapKind::Views => "views",
            MapKind::Contribution => "this",
            _ => "properties",
        };
        let text = functions::read_map(self.0.node, self.0.kind, &request)
            .map_err(|reason| ExecutionError::function_error(name, reason))?;
        let fields = serde_json::from_str(&text)
            .map_err(|e| ExecutionError::function_error(name, e.to_string()))?;
        InputMap::decode(fields, &self.0.maps, name, None)
    }

    fn complete(&self) -> Result<InputMap, ExecutionError> {
        let selected = std::mem::take(&mut *self.0.selected.lock().map_err(|_| invalid_map())?);
        let cached = selected
            .iter()
            .filter_map(|(name, entry)| entry.value().map(|_| name.clone()))
            .collect();
        let mut map = self.fetch(MapRequest::Remaining(cached))?;
        let mut entries = map.entries.into_inner();
        for entry in selected.into_values() {
            let Selection::Value(part) = entry else {
                continue;
            };
            entries.extend(part.entries.into_inner());
            map.errors.extend(part.errors);
            map.incomplete = map.incomplete.or(part.incomplete);
        }
        map.entries = CelMap::from(entries);
        Ok(map)
    }

    fn all(&self) -> Option<&(dyn Val + 'static)> {
        match self.0.complete.get_or_init(|| self.complete()) {
            Ok(map) => Some(map),
            Err(error) => {
                self.0.maps.failure.get_or_init(|| error.clone());
                None
            }
        }
    }
}

impl Container for DeferredMap {
    fn contains(&self, key: &dyn Val) -> Result<bool, ExecutionError> {
        if let Some(Ok(map)) = self.0.complete.get() {
            return map.contains(key);
        }
        let Some(name) = key.downcast_ref::<CelString>().map(CelString::inner) else {
            return CelMap::default().contains(key);
        };
        let mut selected = self.0.selected.lock().map_err(|_| invalid_map())?;
        if let Some(entry) = selected.get(name) {
            return match entry {
                Selection::Value(map) => map.contains(key),
                Selection::Presence(present) => present.clone(),
            };
        }
        let present = self
            .fetch(MapRequest::Contains(name.to_owned()))?
            .contains(key);
        selected.insert(name.to_owned(), Selection::Presence(present.clone()));
        present
    }
}

fn invalid_map() -> ExecutionError {
    ExecutionError::function_error("properties", "invalid host map")
}

impl Indexer for DeferredMap {
    fn get<'b, 'v>(&'b self, key: &dyn Val) -> Result<CowVal<'b, 'v>, ExecutionError>
    where
        Self: 'v,
    {
        if let Some(Ok(map)) = self.0.complete.get() {
            return map.get(key);
        }
        let Some(name) = key.downcast_ref::<CelString>().map(CelString::inner) else {
            return CelMap::default()
                .get(key)
                .map(|value| CowVal::Owned(value.into_owned()));
        };
        let mut selected = self.0.selected.lock().map_err(|_| invalid_map())?;
        if let Some(map) = selected.get(name).and_then(Selection::value) {
            return map.get(key).map(|value| CowVal::Owned(value.into_owned()));
        }
        let map = self.fetch(MapRequest::Key(name.to_owned()))?;
        let result = map.get(key).map(|value| CowVal::Owned(value.into_owned()));
        selected.insert(name.to_owned(), Selection::Value(Box::new(map)));
        result
    }

    fn steal<'v>(self: Box<Self>, key: &dyn Val) -> Result<Box<dyn Val + 'v>, ExecutionError>
    where
        Self: 'v,
    {
        self.get(key).map(CowVal::into_owned)
    }
}

impl Val for DeferredMap {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }
    fn equals(&self, other: &dyn Val) -> bool {
        other.get_type().name() == MAP_TYPE.name()
            && self.all().is_some_and(|map| equal(map, other))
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
        self.all()?.as_sizer()
    }
    fn as_iterable<'b, 'v>(&'b self) -> Option<&'b (dyn Iterable + 'v)>
    where
        Self: 'v,
    {
        self.all()?.as_iterable()
    }
    fn clone_as_boxed<'v>(&self) -> Box<dyn Val + 'v>
    where
        Self: 'v,
    {
        Box::new(self.clone())
    }
}
