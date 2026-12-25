use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};
use std::sync::Arc;

use ardent_core::outline::{self, Node, Outline};
use ardent_core::tags::{
    PropertyInputs, RangeValue, RequiredValueError, SOURCE_RANGE, TAG_VIEW, ValueType, local,
};
use ardent_core::view::FieldValue;
use ardent_format::{CEL_INPUT_BYTES, CelError, CelInput, CelMapKind, CelMapRequest, CelMaps};
use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};
use serde_json::{Value, json};

use crate::{
    ResolvedFile, SourceInputs, StoredInputs,
    file::{ReferenceReads, Slot, Values},
};

#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub properties: &'a SourceInputs,
    pub source_error: Option<&'a str>,
    pub stored: &'a StoredInputs,
}

// Account for host work even when oversized input never reaches the guest.
const FUEL_PER_BYTE: u64 = 8;

pub(super) const DECLARATIONS: &str = "\0ardent-declarations";

pub(super) fn byte_limit(remaining: u64) -> usize {
    (remaining / FUEL_PER_BYTE).min(CEL_INPUT_BYTES as u64) as usize
}

pub(super) struct Encoded<'a> {
    maps: Option<&'a dyn CelMaps>,
    json: Result<String, String>,
    cost: u64,
}

pub(super) fn pending_argument() -> Value {
    json!({"\0ardent-value": null})
}

fn property_failure(error: String) -> Value {
    json!({"\0ardent-value": error})
}

pub(super) fn dependency_failure(key: &str, error: &RequiredValueError) -> Value {
    let failure = error.through(key);
    json!({"\0ardent-value": {"dependency": [failure.cause, failure.path]}})
}

// A membership reply uses the same keys and read metadata as a lookup. It never carries the value.
// A presence marker must fit even when the real value is a single JSON digit.
const PRESENT: u8 = 1;

pub(super) fn requested_value(request: &CelMapRequest, encode: impl FnOnce() -> Value) -> Value {
    match request {
        CelMapRequest::Contains(_) => Value::from(PRESENT),
        CelMapRequest::Key(_) | CelMapRequest::Remaining(_) => encode(),
    }
}

pub(super) fn encode_value(kind: ValueType, key: &str, value: Option<&FieldValue>) -> Value {
    match (kind, value) {
        (ValueType::Range, Some(FieldValue::Text(text))) => text
            .parse::<RangeValue>()
            .map(|r| json!(r.start..r.end))
            .unwrap_or_default(),
        (ValueType::Plugin(id), Some(FieldValue::Text(text))) => {
            json!({"\0ardent-value":[local::display(key),id.as_str(),text]})
        }
        _ => json!(value),
    }
}

pub(super) struct Contribution<'a>(pub(super) PropertyInputs<'a>);

impl CelMaps for Contribution<'_> {
    fn read(
        &self,
        _: usize,
        kind: CelMapKind,
        request: &CelMapRequest,
    ) -> Result<String, CelError> {
        if kind != CelMapKind::Contribution {
            return Err(CelError::Evaluation(
                "expected a property contribution".into(),
            ));
        }
        let inputs = &self.0;
        let mut fields = json!({});
        if request.includes("value") {
            fields["value"] = requested_value(request, || {
                encode_value(inputs.kind, inputs.key, inputs.local)
            });
        }
        if request.includes("replace") {
            fields["replace"] = requested_value(request, || {
                encode_value(inputs.kind, inputs.key, inputs.replacement)
            });
        }
        if inputs.kind.item_type().is_some() && request.includes("union") {
            fields["union"] = requested_value(request, || json!(inputs.union()));
        }
        map_json(&fields)
    }
}

impl<'a> Encoded<'a> {
    pub(super) fn tag(property: &'a Contribution<'_>) -> Self {
        Self {
            maps: Some(property),
            json: Ok(r#"{"this":[0,false]}"#.into()),
            cost: 0,
        }
    }

    fn write(limit: usize, write: impl FnOnce(&mut LimitedJson) -> Result<(), String>) -> Self {
        let mut buffer = LimitedJson {
            bytes: Vec::new(),
            limit,
            attempted: 0,
        };
        let result = write(&mut buffer);
        Self {
            maps: None,
            cost: (buffer.attempted as u64 + 1) * FUEL_PER_BYTE,
            json: result.and_then(|()| String::from_utf8(buffer.bytes).map_err(|e| e.to_string())),
        }
    }

    pub(super) fn read(&self, remaining: &mut u64) -> Result<CelInput<'_>, String> {
        *remaining = remaining.saturating_sub(self.cost);
        Ok(CelInput {
            json: self.json.as_deref().map_err(Clone::clone)?,
            maps: self.maps,
        })
    }
}

/// A calculation passes its reads on to its consumers. A rule collects only its own reads.
#[derive(Clone, Copy)]
pub(super) enum Observer<'a> {
    Calculation(&'a RefCell<ReferenceReads>),
    Rule(&'a RefCell<BTreeSet<Arc<str>>>),
}

#[derive(Clone, Copy)]
pub(super) struct Projected<'a> {
    pub(super) observer: Option<Observer<'a>>,
    pub(super) file: &'a ResolvedFile,
    pub(super) current: Option<Slot>,
    pub(super) typed_scalars: bool,
    pub(super) list_positions: &'a BTreeMap<usize, usize>,
    pub(super) computes: &'a dyn Fn(usize, usize) -> bool,
}

impl Projected<'_> {
    pub(super) fn observe(&self, slot: Slot) {
        match self.observer {
            Some(Observer::Calculation(calculated)) => {
                let mut reads = calculated.borrow_mut();
                if let Some(owner) = self.current
                    && let Some(paths) = reads.get(&slot).cloned()
                {
                    reads.entry(owner).or_default().extend(paths);
                }
            }
            Some(Observer::Rule(selected)) => {
                if let Some(paths) = self.file.reference_reads.get(&slot) {
                    selected.borrow_mut().extend(paths.iter().cloned());
                }
            }
            None => {}
        }
    }

    pub(super) fn record_target(&self, path: &str) {
        if let Some(Observer::Calculation(reads)) = self.observer
            && let Some(slot) = self.current
        {
            reads
                .borrow_mut()
                .entry(slot)
                .or_default()
                .insert(path.into());
        }
    }
}

pub(super) type ChildIndex = OnceCell<HashMap<String, Vec<usize>>>;

pub(super) struct DocumentInputs<'a> {
    rows: RefCell<HashMap<usize, PropertyRows<'a>>>,
    pub(super) source: Inputs<'a>,
    outline: &'a Outline,
    receiver: usize,
    sections: OnceCell<Vec<bool>>,
    pub(super) projected: Option<Projected<'a>>,
    pub(super) scope: Option<Arc<BTreeMap<String, String>>>,
    pub(super) this: Option<Contribution<'a>>,
    pub(super) calculated: Values,
    pub(super) children: Cow<'a, ChildIndex>,
}

impl<'a> Inputs<'a> {
    pub(super) fn for_outline(self, outline: &'a Outline) -> DocumentInputs<'a> {
        DocumentInputs {
            rows: RefCell::default(),
            calculated: Values::new(),
            projected: None,
            scope: None,
            this: None,
            source: self,
            outline,
            receiver: 0,
            sections: OnceCell::new(),
            children: Cow::Owned(OnceCell::new()),
        }
    }
}
impl DocumentInputs<'_> {
    fn children_of(&self, path: &str) -> &[usize] {
        let children = self.children.get_or_init(|| {
            let mut children = HashMap::<_, Vec<_>>::new();
            for (index, node) in self.outline.nodes.iter().enumerate() {
                if let Some(parent) = outline::parent_path(&node.path) {
                    children.entry(parent.to_owned()).or_default().push(index);
                }
            }
            children
        });
        children.get(path).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn select(&mut self, index: usize) {
        self.receiver = index;
        self.sections.take();
    }

    pub(super) fn encode(&self, limit: usize) -> Encoded<'_> {
        let index = self.receiver;
        let mut context = json!({"\0ardent-node":index});
        if self.this.is_some() {
            context["this"] = json!([index, false]);
        }
        if let Some(scope) = &self.scope {
            for (key, id) in scope.iter() {
                if local::name(key).is_some() {
                    context[DECLARATIONS][key] = json!(id);
                }
            }
        }
        let mut encoded = Encoded::write(limit, |buffer| {
            serde_json::to_writer(buffer, &context).map_err(|e| e.to_string())
        });
        encoded.maps = Some(self);
        encoded
    }

    fn descendants(&self) -> &[Node] {
        let nodes = &self.outline.nodes;
        let tail = &nodes[self.receiver + 1..];
        if self.receiver == 0 {
            return tail;
        }
        let prefix = format!("{}/", nodes[self.receiver].path);
        &tail[..tail.partition_point(|node| node.path.starts_with(&prefix))]
    }

    fn in_section(&self, index: usize) -> bool {
        if index == self.receiver {
            return true;
        }
        let sections = self.sections.get_or_init(|| {
            let kind = &self.outline.nodes[self.receiver].kind;
            let mut nested_root: Option<&str> = None;
            self.descendants()
                .iter()
                .map(|node| {
                    if !nested_root.is_some_and(|path| {
                        node.path
                            .strip_prefix(path)
                            .is_some_and(|suffix| suffix.starts_with('/'))
                    }) {
                        nested_root = (&node.kind == kind).then_some(node.path.as_str());
                    }
                    nested_root.is_none()
                })
                .collect()
        });
        index
            .checked_sub(self.receiver + 1)
            .and_then(|i| sections.get(i))
            .copied()
            .unwrap_or(false)
    }

    fn fields(
        &self,
        index: usize,
        node: &Node,
        request: &CelMapRequest,
    ) -> Result<String, CelError> {
        let mut fields = BTreeMap::new();
        let source = self.source.properties;
        if request.includes("kind") {
            fields.insert("kind", json!(node.kind));
        }
        if request.includes("source_range")
            && let Some(span) = source_range(source, index)
        {
            let range = span
                .parse::<RangeValue>()
                .map_err(|e| CelError::Evaluation(e.to_string()))?;
            fields.insert("source_range", json!(range.start..range.end));
        }
        if request.includes("list_position")
            && let Some(position) = self.projected.and_then(|p| p.list_positions.get(&index))
        {
            fields.insert("list_position", json!(position));
        }
        if request.includes("name") {
            let name = source
                .declarations
                .range((index, 0)..=(index, usize::MAX))
                .find(|(_, declaration)| declaration.as_str() == "system.root.name")
                .and_then(|((_, row), _)| source.rows.get(&index)?.get(*row))
                .map_or_else(|| node.name(), |field| field.value.as_str());
            fields.insert("name", json!(name));
        }
        if request.includes("in_section") {
            fields.insert("in_section", json!(self.in_section(index)));
        }
        if request.includes("label") {
            fields.insert("label", json!(node.label));
        }
        map_json(&fields)
    }
}

/// The canonical row is supplied only after the outline range passes the source buffer bounds check.
pub(super) fn source_range(source: &SourceInputs, index: usize) -> Option<&str> {
    let (&(_, row), _) = source
        .declarations
        .range((index, 0)..=(index, usize::MAX))
        .find(|(_, id)| id.as_str() == SOURCE_RANGE)?;
    Some(&source.rows.get(&index)?.get(row)?.value)
}

pub(super) fn map_json(value: &impl Serialize) -> Result<String, CelError> {
    let encoded = Encoded::write(CEL_INPUT_BYTES, |buffer| {
        serde_json::to_writer(buffer, value).map_err(|error| error.to_string())
    });
    encoded.json.map_err(|error| {
        if encoded.cost > FUEL_PER_BYTE * CEL_INPUT_BYTES as u64 {
            CelError::InputTooLarge
        } else {
            CelError::Evaluation(error)
        }
    })
}

// Index only immutable declaration names. Values, scope and pending calculations can change on each read.
#[derive(Default)]
struct PropertyRows<'a>(Vec<(Slot, &'a str, &'a str)>);

impl<'a> PropertyRows<'a> {
    fn new(file: &'a ResolvedFile, node: usize) -> Self {
        let mut rows: Vec<_> = file
            .declarations
            .range((node, 0)..=(node, usize::MAX))
            .map(|(&slot, key)| {
                let id = file.view_declarations.get(key).unwrap_or(key).as_str();
                (slot, id, id.rsplit('.').next().unwrap_or(id))
            })
            .collect();
        rows.sort_by_key(|row| row.2);
        Self(rows)
    }

    fn select(&self, key: Option<&str>) -> &[(Slot, &'a str, &'a str)] {
        let Some(key) = key else { return &self.0 };
        let short = key.rsplit('.').next().unwrap_or(key);
        let start = self.0.partition_point(|row| row.2 < short);
        let end = self.0.partition_point(|row| row.2 <= short);
        &self.0[start..end]
    }
}

impl CelMaps for DocumentInputs<'_> {
    fn read(
        &self,
        node: usize,
        kind: CelMapKind,
        request: &CelMapRequest,
    ) -> Result<String, CelError> {
        let receiver = self
            .outline
            .nodes
            .get(node)
            .ok_or_else(|| CelError::Evaluation("invalid node index".into()))?;
        match kind {
            CelMapKind::Properties | CelMapKind::ChildProperties => {
                let mut index = self.rows.borrow_mut();
                let rows = index.entry(node).or_insert_with(|| {
                    self.projected
                        .map(|p| PropertyRows::new(p.file, node))
                        .unwrap_or_default()
                });
                map_json(&SourceFields {
                    rows: rows.select(request.key()),
                    source: self.source,
                    calculated: &self.calculated,
                    projected: self.projected,
                    scope: self.scope.as_deref(),
                    node,
                    type_tag: &receiver.type_tag,
                    request,
                    direct_child: kind == CelMapKind::ChildProperties,
                })
            }
            CelMapKind::NodeFields => self.fields(node, receiver, request),
            CelMapKind::Outline => match request.key() {
                Some("children") => map_json(&self.children_of(&receiver.path)),
                Some("descendants") => {
                    let start = self.receiver + 1;
                    map_json(&(start..start + self.descendants().len()).collect::<Vec<_>>())
                }
                _ => Err(CelError::Evaluation("invalid outline variable".into())),
            },
            CelMapKind::Contribution => self
                .this
                .as_ref()
                .ok_or_else(|| CelError::Evaluation("missing contribution".into()))?
                .read(node, kind, request),
            CelMapKind::Views => map_json(&ViewFields {
                stored: self.source.stored,
                node,
                request,
            }),
        }
    }
}

struct ViewFields<'a> {
    stored: &'a StoredInputs,
    node: usize,
    request: &'a CelMapRequest,
}

impl Serialize for ViewFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        if let Some(entries) = self.stored.entries.get(&self.node) {
            for (name, fields) in entries {
                if self.request.includes(name) && self.stored.error_at(name, self.node).is_none() {
                    if matches!(self.request, CelMapRequest::Contains(_)) {
                        map.serialize_entry(name, &PRESENT)?;
                    } else {
                        map.serialize_entry(name, fields)?;
                    }
                }
            }
        }
        for name in self.stored.errors.keys() {
            if self.request.includes(name)
                && let Some(error) = self.stored.error_at(name, self.node)
            {
                map.serialize_entry(name, &property_failure(error))?;
            }
        }
        map.end()
    }
}

struct SourceFields<'a> {
    rows: &'a [(Slot, &'a str, &'a str)],
    source: Inputs<'a>,
    calculated: &'a Values,
    projected: Option<Projected<'a>>,
    scope: Option<&'a BTreeMap<String, String>>,
    direct_child: bool,
    node: usize,
    type_tag: &'a str,
    request: &'a CelMapRequest,
}

struct FieldMap<'a, M> {
    map: M,
    request: &'a CelMapRequest,
    scope: Option<&'a BTreeMap<String, String>>,
    written: Option<BTreeSet<Cow<'a, str>>>,
    projected_ids: BTreeMap<&'a str, usize>,
}

pub(super) fn requested_keys<'a>(
    select: Option<&str>,
    scope: Option<&'a BTreeMap<String, String>>,
    display: &'a str,
    id: &'a str,
) -> [Option<Cow<'a, str>>; 2] {
    let local = id.rsplit('.').next().unwrap_or(id);
    let short = match scope.and_then(|scope| scope.get(local)) {
        Some(bound) if bound == id => Some(local),
        Some(_) if display == local => None,
        _ => Some(display),
    }
    .map(local::display);
    // Resolve the author's short name against the entry ID before exposing the receiver's public name.
    let qualified = scope
        .map(|_| local::display(id))
        .filter(|name| short.as_ref() != Some(name));
    [short, qualified].map(|key| key.filter(|name| select.is_none_or(|key| key == name.as_ref())))
}

impl<'a, M: SerializeMap> FieldMap<'a, M> {
    fn emit<'v>(
        &mut self,
        display: &'a str,
        id: &'a str,
        value: impl FnOnce() -> Option<&'v str>,
    ) -> Result<(), M::Error> {
        let names = requested_keys(self.request.key(), self.scope, display, id).map(|name| {
            name.filter(|key| {
                self.request.includes(key)
                    && self
                        .written
                        .as_ref()
                        .is_none_or(|written| !written.contains(key))
            })
        });
        if names.iter().all(Option::is_none) {
            return Ok(());
        }
        if let Some(value) = value() {
            let presence = matches!(self.request, CelMapRequest::Contains(_));
            let range = if !presence && id == SOURCE_RANGE {
                let span: RangeValue = value.parse().map_err(serde::ser::Error::custom)?;
                Some(span.start..span.end)
            } else {
                None
            };
            for name in names.into_iter().flatten() {
                if presence {
                    self.map.serialize_entry(name.as_ref(), &PRESENT)?;
                } else if let Some(range) = &range {
                    self.map.serialize_entry(name.as_ref(), range)?;
                } else {
                    self.map.serialize_entry(name.as_ref(), value)?;
                }
                if let Some(written) = &mut self.written {
                    written.insert(name);
                }
            }
        }
        Ok(())
    }
}

// Fall back to a receiver's short name only when it denotes one declaration.
pub(super) fn unique_names<'a>(ids: impl Iterator<Item = &'a str>) -> BTreeMap<&'a str, &'a str> {
    let mut names = BTreeMap::new();
    for id in ids {
        let short = id.rsplit('.').next().unwrap_or(id);
        names
            .entry(short)
            .and_modify(|prior| {
                if *prior != id {
                    *prior = "";
                }
            })
            .or_insert(id);
    }
    names
}

impl SourceFields<'_> {
    fn projected_value(
        &self,
        projected: Projected<'_>,
        slot: Slot,
        id: &str,
        suppliers: usize,
    ) -> Option<Value> {
        let fact = match self.calculated.get(&slot) {
            Some(result) => result,
            None if (projected.computes)(slot.0, slot.1) => {
                // Enumerating the map excludes the current calculation. A direct self-read still waits.
                return Some(json!({"\0ardent-value": projected.current == Some(slot)}));
            }
            None => projected.file.at(slot)?,
        };
        projected.observe(slot);
        let kind = projected.file.kind(slot);
        if suppliers > 1 && matches!(kind, ValueType::Plugin(_)) {
            return Some(requested_value(
                self.request,
                || json!({"\0ardent-value":[local::display(id)]}),
            ));
        }
        let value = match &fact.effective {
            Ok(value) => value.as_ref()?,
            Err(RequiredValueError::InvalidStored(reason)) => {
                return Some(requested_value(
                    self.request,
                    || json!({"\0ardent-value":[local::display(id),reason]}),
                ));
            }
            Err(error) => return Some(dependency_failure(id, error)),
        };
        Some(if suppliers > 1 {
            property_failure(format!(
                "{}: multiple supplying entries",
                local::display(id)
            ))
        } else if matches!(self.request, CelMapRequest::Contains(_)) {
            Value::from(PRESENT)
        } else if !projected.typed_scalars
            && matches!(
                kind,
                ValueType::Integer
                    | ValueType::BoundedInteger(_)
                    | ValueType::Number
                    | ValueType::Boolean
            )
        {
            json!(kind.display(value))
        } else {
            encode_value(kind, id, Some(value))
        })
    }
}

impl Serialize for SourceFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut output = FieldMap {
            map: serializer.serialize_map(None)?,
            request: self.request,
            scope: self.scope,
            projected_ids: BTreeMap::new(),
            written: (self.projected.is_some() || self.source.source_error.is_some())
                .then(BTreeSet::new),
        };
        // The tag view determines which declarations and values belong to this node.
        if let Some(error) = self.source.stored.error_at(TAG_VIEW, self.node) {
            output
                .map
                .serialize_entry("\0ardent-unavailable", &(error, [] as [&str; 0]))?;
            return output.map.end();
        }
        let candidate = |display: &str| {
            if self.scope.is_none() {
                return self.request.includes(display);
            }
            let suffix = display.rsplit('.').next();
            self.request
                .key()
                .is_none_or(|key| key.rsplit('.').next() == suffix)
        };
        let fallback_content =
            self.direct_child && self.source.properties.fallback_content.contains(&self.node);

        let mut text_declared = self.scope.is_some_and(|scope| scope.contains_key("text"));
        if let Some(projected) = self.projected {
            let fields = self.rows.iter().copied();
            for (_, id, _) in fields.clone() {
                *output.projected_ids.entry(id).or_default() += 1;
            }
            let aliases = unique_names(output.projected_ids.keys().copied().filter(|id| {
                let short = id.rsplit('.').next().unwrap_or(id);
                self.scope.is_none_or(|scope| !scope.contains_key(short))
            }));
            text_declared |= aliases.contains_key("text");
            for (slot, id, short) in fields {
                if fallback_content
                    && self.source.source_error.is_none()
                    && id == "system.node.content"
                {
                    continue;
                }
                let display = if aliases.get(short) == Some(&"") {
                    id
                } else {
                    short
                };
                let names = requested_keys(self.request.key(), self.scope, display, id);
                if names.iter().all(Option::is_none) {
                    continue;
                }
                if !names
                    .iter()
                    .flatten()
                    .any(|name| self.request.includes(name))
                {
                    if let Some(written) = &mut output.written {
                        written.extend(names.into_iter().flatten());
                    }
                    continue;
                }
                let encoded = self.projected_value(projected, slot, id, output.projected_ids[id]);
                if encoded.is_none() && self.source.source_error.is_none() {
                    continue;
                }
                for name in names.into_iter().flatten() {
                    if let Some(written) = &mut output.written
                        && !written.insert(name.clone())
                    {
                        continue;
                    }
                    if !self.request.includes(&name) {
                        continue;
                    }
                    if let Some(value) = &encoded {
                        output.map.serialize_entry(name.as_ref(), value)?;
                    }
                }
            }
        }
        if !text_declared {
            output.emit("text", "text", || {
                self.source.properties.legacy_text(self.node, self.type_tag)
            })?;
        }
        for (row, field) in self
            .source
            .properties
            .rows
            .get(&self.node)
            .into_iter()
            .flatten()
            .enumerate()
        {
            if !candidate(&field.name) {
                continue;
            }
            let id = self
                .source
                .properties
                .declarations
                .get(&(self.node, row))
                .map_or(field.name.as_str(), String::as_str);
            if fallback_content && id == "system.node.content" {
                if let Some(written) = &mut output.written {
                    written.insert(Cow::Borrowed(&field.name));
                }
            } else if !output.projected_ids.contains_key(id) {
                output.emit(&field.name, id, || Some(&field.value))?;
            }
        }
        // A failed scanner may have omitted undeclared fields. A bound absence is still trustworthy.
        if let (Some(error), Some(known)) = (self.source.source_error, output.written) {
            let reason = format!("source properties unavailable: {error}");
            output
                .map
                .serialize_entry("\0ardent-unavailable", &(reason, known))?;
        }
        output.map.end()
    }
}

struct LimitedJson {
    bytes: Vec<u8>,
    limit: usize,
    attempted: usize,
}
impl Write for LimitedJson {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.attempted = self.bytes.len().saturating_add(bytes.len()).min(self.limit);
        if bytes.len() > self.limit - self.bytes.len() {
            return Err(io::Error::other(if self.limit == CEL_INPUT_BYTES {
                "CEL input exceeds 1 MiB"
            } else {
                "document work limit reached while preparing CEL input"
            }));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use ardent_core::properties::Property;
    use ardent_core::tags::TagDefinitions;

    use super::*;
    use crate::predicates::ReceiverInputs;

    #[test]
    fn repeated_size_checks_on_a_complete_rule_map_fit_the_execution_budget()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_format::{CelEngine, CelScope, CelUsage};

        let outline = Outline::build("test", "notes", b"", &[]);
        let mut source = SourceInputs::default();
        Arc::make_mut(&mut source.rows).insert(
            0,
            (0..900)
                .map(|i| Property {
                    name: format!("item{i:04}"),
                    value: i.to_string(),
                    inline: false,
                })
                .collect(),
        );
        let stored = StoredInputs::default();
        let inputs = Inputs {
            properties: &source,
            source_error: None,
            stored: &stored,
        }
        .for_outline(&outline);
        let scope = CelScope {
            purpose: CelUsage::Invariant,
            properties: vec![],
            bindings: Arc::default(),
            qualified: Arc::default(),
            declarations: Arc::default(),
        };
        let mut rule = CelEngine::new(None)?.check(
            "node.properties.all(k, size(k) < size(node.properties)) && size(node.properties) == 900",
            &[],
            scope,
        )?;
        let encoded = inputs.encode(CEL_INPUT_BYTES);
        let mut budget = u64::MAX;
        assert_eq!(
            rule.evaluate_metered(encoded.read(&mut budget)?, &mut budget)?,
            "true"
        );
        Ok(())
    }

    fn map_context<'a>(file: &'a ResolvedFile, receiver: &'a ReceiverInputs) -> DocumentInputs<'a> {
        let mut context = receiver.inputs().for_outline(&file.outline);
        context.scope = Some(Arc::default());
        context.projected = Some(Projected {
            observer: None,
            file,
            current: None,
            typed_scalars: true,
            list_positions: &receiver.positions,
            computes: &|_, _| false,
        });
        context
    }

    fn pad_to_input_limit(json: &str, map: &str) -> (String, usize) {
        let width = CEL_INPUT_BYTES - map.len();
        assert!(width > json.len());
        let mut padded = json.to_owned();
        padded.push_str(&" ".repeat(width + 1 - json.len()));
        (padded, width)
    }

    #[test]
    fn a_complete_map_reuses_selected_values() -> Result<(), Box<dyn std::error::Error>> {
        use ardent_format::CelEngine;

        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::new(),
        );
        let text = "x".repeat(524_000);
        file.bind((0, 0), "review.note".into(), None, Some(&text));
        file.bind((0, 1), "review.empty".into(), None, None);
        let receiver = ReceiverInputs::default();
        let context = map_context(&file, &receiver);
        let engine = CelEngine::new(None)?;
        let encoded = context.encode(CEL_INPUT_BYTES);
        let mut fuel = u64::MAX;
        let input = encoded.read(&mut fuel)?;
        let full = context.read(0, CelMapKind::Properties, &CelMapRequest::Remaining(vec![]))?;
        let (padded, width) = pad_to_input_limit(input.json, &full);
        for expr in [
            "node.properties.note.size() == 524000 && size(node.properties) == 2",
            "size(node.properties) == 2 && node.properties.note.size() == 524000",
            "!has(node.properties.empty) && size(node.properties) == 2",
            "!has(node.properties.empty) && node.properties.note.size() == 524000 && size(node.properties) == 2",
            "'note' in node.properties && size(node.properties) == 2",
            "'note' in node.properties && node.properties.note == node.properties['review.note'] && size(node.properties) == 2",
        ] {
            let mut formula = engine.compile(expr)?;
            for bytes in [width - 1, width, width + 1] {
                let json = &padded[..bytes];
                let mut fuel = u64::MAX;
                let result = formula.evaluate_property(
                    CelInput { json, ..input },
                    &mut fuel,
                    None,
                    Some(ValueType::Boolean),
                );
                if json.len() > width {
                    assert!(matches!(result, Err(CelError::InputTooLarge)), "{expr}");
                } else {
                    assert_eq!(result?.0.as_deref(), Some("true"), "{expr}");
                }
            }
        }
        for expr in [
            "'note' in node.properties && !('empty' in node.properties) && node.properties.note.size() == 524000",
            "'note' in node.properties && node.properties.exists(k,k=='note') && node.properties.note == node.properties['review.note']",
        ] {
            let mut formula = engine.compile(expr)?;
            let mut fuel = u64::MAX;
            let (value, _) =
                formula.evaluate_property(input, &mut fuel, None, Some(ValueType::Boolean))?;
            assert_eq!(value.as_deref(), Some("true"), "{expr}");
        }
        Ok(())
    }

    #[test]
    fn local_keys_keep_their_slot_without_exposing_the_entry_id()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_format::CelEngine;

        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::new(),
        );
        let id = local::identity("4k2m9qx7tb", "note");
        let text = "x".repeat(350_000);
        file.bind((0, 0), id.clone(), None, Some(&text));
        let receiver = ReceiverInputs::default();
        let mut context = map_context(&file, &receiver);
        context.scope = Some(file.receiver_scope(0, Arc::default()));
        let full = context.read(0, CelMapKind::Properties, &CelMapRequest::Remaining(vec![]))?;
        assert!(!full.contains("4k2m9qx7tb"));
        let encoded = context.encode(CEL_INPUT_BYTES);
        let mut fuel = u64::MAX;
        let input = encoded.read(&mut fuel)?;
        let (padded, limit) = pad_to_input_limit(input.json, &full);
        let engine = CelEngine::new(None)?;
        for expr in [
            "size(node.properties.note) == 350000 && size(node.properties) == 2",
            "size(node.properties) == 2 && node.properties['self.note'] == node.properties.note",
            "!('self:4k2m9qx7tb.note' in node.properties) && node.properties.all(k, k in ['note', 'self.note'])",
        ] {
            let mut formula = engine.compile(expr)?;
            let (value, _) = formula.evaluate_property(
                CelInput {
                    json: &padded[..limit],
                    ..input
                },
                &mut fuel,
                None,
                Some(ValueType::Boolean),
            )?;
            assert_eq!(value.as_deref(), Some("true"), "{expr}");
        }
        let shadowed = BTreeMap::from([("note".to_owned(), "review.note".to_owned())]);
        assert_eq!(
            requested_keys(None, Some(&shadowed), "note", &id),
            [None, Some("self.note".into())]
        );
        Ok(())
    }

    #[test]
    fn read_order_preserves_the_result_dependencies_and_input_size()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::tags::PropertyDefinition;
        use ardent_format::{CelEngine, CelScope, CelUsage};
        use proptest::strategy::{Just, Strategy};
        use proptest::test_runner::{Config, RngSeed, TestRunner};
        use proptest::{prop_assert, prop_assert_eq};

        let mut file = ResolvedFile::new(
            Outline::build("test", "notes", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::new(),
        );
        file.property_definitions.insert(
            "review.x".into(),
            PropertyDefinition::new(ValueType::Integer, false),
        );
        file.bind((0, 0), "review.x".into(), None, Some("1"));
        file.bind((0, 1), "review.empty".into(), None, None);
        let receiver = ReceiverInputs::default();
        let context = map_context(&file, &receiver);
        let engine = CelEngine::new(None)?;
        let scope = Arc::new(CelScope {
            purpose: CelUsage::Property(ValueType::Boolean.into()),
            properties: vec![],
            bindings: Arc::default(),
            qualified: Arc::default(),
            declarations: Arc::default(),
        });
        let encoded = context.encode(CEL_INPUT_BYTES);
        let mut fuel = u64::MAX;
        let input = encoded.read(&mut fuel)?;
        let full = context.read(0, CelMapKind::Properties, &CelMapRequest::Remaining(vec![]))?;
        let eager = format!(r#"{{"node":{{"properties":{full}}}}}"#);
        let (padded, width) = pad_to_input_limit(input.json, &full);
        let reads = Just([
            "'x' in node.properties",
            "'x' in entity.properties",
            "node.properties.x == 1",
            "node.properties['review.x'] == 1",
            "!('empty' in node.properties)",
            "size(node.properties) == 2",
            "node.properties.exists(k, k == 'x')",
            "node.properties == entity.properties",
        ])
        .prop_shuffle();
        let mut runner = TestRunner::new(Config {
            cases: 32,
            rng_seed: RngSeed::Fixed(68),
            failure_persistence: None,
            ..Config::default()
        });
        runner.run(&reads, |order| {
            let expr = order.join(" && ");
            let mut formula = engine.check(&expr, &[], Arc::clone(&scope))?;
            let mut run = |input| {
                let mut fuel = u64::MAX;
                formula.evaluate_property(input, &mut fuel, None, Some(ValueType::Boolean))
            };
            let expected = run(CelInput::from(&eager))?;
            prop_assert_eq!(expected.0.as_deref(), Some("true"));
            for bytes in [width - 1, width, width + 1] {
                let actual = run(CelInput {
                    json: &padded[..bytes],
                    ..input
                });
                if bytes > width {
                    prop_assert!(matches!(actual, Err(CelError::InputTooLarge)));
                } else {
                    prop_assert_eq!(&actual?, &expected);
                }
            }
            Ok(())
        })?;
        Ok(())
    }

    #[test]
    fn provider_errors_follow_the_selected_node_and_map_operation()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::ProviderErrors;
        use ardent_core::outline::ScannedNode;
        use ardent_format::CelEngine;

        let child = |label: &str| ScannedNode {
            kind: "entry".into(),
            label: label.into(),
            declared_name: true,
            range: 0..1,
            label_ranges: vec![],
            children: vec![],
        };
        let outline = Outline::build("test", "notes", b"x", &[child("A"), child("B")]);
        let source = SourceInputs::default();
        let mut stored = StoredInputs::default();
        stored.errors.insert(
            TAG_VIEW.into(),
            ProviderErrors {
                file: None,
                entries: [(2, "broken assignment".into())].into(),
            },
        );
        let engine = CelEngine::new(None)?;
        for (input, reason) in [
            (
                Inputs {
                    properties: &source,
                    source_error: None,
                    stored: &stored,
                },
                "broken assignment",
            ),
            (
                Inputs {
                    properties: &source,
                    source_error: Some("scanner failed"),
                    stored: &StoredInputs::default(),
                },
                "scanner failed",
            ),
        ] {
            let mut context = input.for_outline(&outline);
            for (index, expr, fails) in [
                (2, "true ? 7 : node.properties['review.priority']", false),
                (2, "node.name == 'B' ? 7 : size(node.properties)", false),
                (2, "node.properties['review.priority']", true),
                (2, "has(node.properties.priority)", true),
                (2, "node.name in node.properties", true),
                (2, "size(node.properties)", true),
                (2, "node.properties.exists(k, true)", true),
                (2, "{} == node.properties", true),
                (0, "children[1].properties.score", true),
                (0, "descendants[1].properties.score", true),
                (0, "true ? 7 : children[1].properties.score", false),
                (0, "true ? 7 : size(descendants[1].properties)", false),
                (
                    0,
                    "has(children[0].properties.score) ? 8 : 7",
                    input.source_error.is_some(),
                ),
            ] {
                let mut formula = engine.compile(expr)?;
                context.select(index);
                let encoded = context.encode(CEL_INPUT_BYTES);
                let mut budget = u64::MAX;
                let result = formula.evaluate_metered(encoded.read(&mut budget)?, &mut budget);
                if fails {
                    assert!(
                        result.is_err_and(|e| e.to_string().contains(reason)),
                        "{expr}: {reason}"
                    );
                } else {
                    assert_eq!(result?, "7", "{expr}: {reason}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn requested_properties_preserve_evaluation_even_when_one_operand_fails()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_format::{CelAtom, CelEngine, CelError, CelScope, CelType, CelUsage};

        let engine = CelEngine::new(None)?;
        let outline = Outline::build("yaml", "test.yml", b"", &[]);
        let mut source = SourceInputs::default();
        Arc::make_mut(&mut source.rows).insert(
            0,
            ["count", "active-fallback"]
                .map(|name| Property {
                    name: name.into(),
                    value: "4".into(),
                    inline: false,
                })
                .into(),
        );
        let stored = StoredInputs::default();
        let inputs = Inputs {
            properties: &source,
            stored: &stored,
            source_error: None,
        }
        .for_outline(&outline);
        let scope = CelScope {
            declarations: Arc::default(),
            purpose: CelUsage::Invariant,
            properties: vec![
                (
                    "count".into(),
                    CelType {
                        item: CelAtom::Text,
                        is_list: false,
                    },
                ),
                (
                    "active".into(),
                    CelType {
                        item: CelAtom::Boolean,
                        is_list: false,
                    },
                ),
            ],
            bindings: Arc::default(),
            qualified: Arc::default(),
        };
        let conditions = [
            ("[].only() && false", Some("false")),
            ("true || [].only()", Some("true")),
            ("[false].filter(x,x).only() || true", Some("true")),
            ("!node.in_section && [].only()", Some("false")),
            (
                "(node.in_section ? [] : [true]).only() && (node.in_section ? false : true)",
                Some("false"),
            ),
            ("[].only() && true", None),
        ];
        let expressions = conditions.into_iter().map(|(condition, expected)| {
            (
                format!("!({{false:'count',true:'other'}}[{condition}] in node.properties)"),
                expected,
            )
        });
        for (expr, expected) in expressions.chain([
            ("['active','count'].exists(k, type(node.properties[k]) == bool || k+'-fallback' in node.properties)".into(), Some("true")),
            ("['count','other'].all(k, (k=='other' ? [true] : [false,true]).only() && !(k in node.properties))".into(), Some("false")),
            ("['count','other'].exists(k,type(k=='count' ? 's'.matches('[') : 'x')==bool || k in node.properties)".into(), Some("true")),
            ("['count','other'].all(k,type(k=='count' ? 's'.matches('[') : 'x')!=bool && !(k in node.properties))".into(), Some("false")),
        ]) {
            let mut formula = engine.check(&expr, &[], scope.clone())?;
            let encoded = inputs.encode(CEL_INPUT_BYTES);
            let mut budget = u64::MAX;
            let input = encoded.read(&mut budget)?;
            let mut full = json!({});
            full["node"]=serde_json::from_str(&inputs.read(0, CelMapKind::NodeFields, &CelMapRequest::Remaining(vec![]))?)?;
            full["node"]["properties"] = serde_json::from_str(&inputs.read(0, CelMapKind::Properties, &CelMapRequest::Remaining(vec![]))?)?;
            let result = |value| match value {
                Ok(value) => Ok(Ok(value)),
                Err(CelError::Evaluation(reason)) => Ok(Err(reason)),
                Err(other) => Err(other),
            };
            let reference = result(formula.evaluate(&full.to_string()))?;
            assert_eq!(reference.as_deref().ok(), expected, "{expr}: {reference:?}");
            assert_eq!(result(formula.evaluate_metered(input, &mut budget))?, reference, "{expr}");
        }
        Ok(())
    }

    #[test]
    fn unscoped_dynamic_reads_keep_source_names_empty_strings_and_suppress_fallback_child_content()
    -> Result<(), serde_json::Error> {
        let row = |name: &str, value: &str| Property {
            name: name.into(),
            value: value.into(),
            inline: false,
        };
        let mut source = SourceInputs::default();
        Arc::make_mut(&mut source.rows).insert(
            0,
            vec![row("provider.answer", ""), row("content", "raw mapping")],
        );
        Arc::make_mut(&mut source.declarations).extend([
            ((0, 0), "provider.answer".into()),
            ((0, 1), "system.node.content".into()),
        ]);
        source.fallback_content.insert(0);
        let mut file = ResolvedFile::new(
            Outline::build("yaml", "test.yml", b"", &[]),
            TagDefinitions::default(),
            BTreeMap::new(),
        );
        file.bind((0, 0), "other".into(), None, Some("ok"));
        file.bind(
            (0, 1),
            "system.node.content".into(),
            None,
            Some("raw mapping"),
        );
        let positions = BTreeMap::new();
        let rows = PropertyRows::new(&file, 0);
        let fields = SourceFields {
            rows: rows.select(None),
            source: Inputs {
                properties: &source,
                source_error: None,
                stored: &StoredInputs::default(),
            },
            calculated: &Values::new(),
            projected: Some(Projected {
                observer: None,
                file: &file,
                current: None,
                typed_scalars: true,
                list_positions: &positions,
                computes: &|_, _| false,
            }),
            scope: None,
            direct_child: true,
            node: 0,
            type_tag: "yaml.entry",
            request: &CelMapRequest::Remaining(vec![]),
        };
        assert_eq!(
            serde_json::to_value(&fields)?,
            serde_json::json!({"provider.answer": "", "other":"ok"})
        );
        assert_eq!(
            serde_json::to_value(SourceFields {
                request: &CelMapRequest::Key("answer".into()),
                ..fields
            })?,
            serde_json::json!({})
        );
        Ok(())
    }

    #[test]
    fn projected_values_are_requested_by_name_before_testing_or_copying_their_contents()
    -> Result<(), String> {
        let mut source = SourceInputs::default();
        Arc::make_mut(&mut source.rows).insert(
            0,
            vec![
                Property {
                    name: "source-only".into(),
                    value: "x".repeat(CEL_INPUT_BYTES + 1),
                    inline: false,
                },
                Property {
                    name: "source.answer".into(),
                    value: "yes".into(),
                    inline: false,
                },
            ],
        );
        Arc::make_mut(&mut source.declarations).insert((0, 1), "yaml.source.answer".to_owned());
        let stored = StoredInputs::default();
        let outline = Outline::build("yaml", "test.yml", b"", &[]);
        let mut file = ResolvedFile::new(outline, TagDefinitions::default(), BTreeMap::new());
        file.bind(
            (0, 0),
            "noise.unrelated".into(),
            None,
            Some(&"x".repeat(CEL_INPUT_BYTES + 1)),
        );
        file.bind((0, 1), "utils.labeled.key-name".into(), None, Some("name"));
        let visits = Cell::new(0);
        let computes = |node, row| {
            assert_eq!((node, row), (0, 1));
            visits.set(visits.get() + 1);
            false
        };
        let mut inputs = Inputs {
            properties: &source,
            stored: &stored,
            source_error: None,
        }
        .for_outline(&file.outline);
        inputs.scope = Some(Arc::new(BTreeMap::from([
            ("key-name".into(), "utils.labeled.key-name".into()),
            ("answer".into(), "yaml.source.answer".into()),
        ])));
        let positions = BTreeMap::new();
        inputs.projected = Some(Projected {
            observer: None,
            file: &file,
            current: None,
            typed_scalars: false,
            list_positions: &positions,
            computes: &computes,
        });
        for (key, expected) in [
            ("answer", json!({"answer":"yes"})),
            ("key-name", json!({"key-name":"name"})),
        ] {
            let json = inputs
                .read(0, CelMapKind::Properties, &CelMapRequest::Key(key.into()))
                .map_err(|e| e.to_string())?;
            let parsed: Value = serde_json::from_str(&json).map_err(|err| err.to_string())?;
            assert_eq!(parsed, expected);
        }
        assert_eq!(visits.get(), 1);
        inputs
            .projected
            .as_mut()
            .expect("projected inputs")
            .computes = &|_, _| false;
        for key in ["source-only", "unrelated"] {
            let reply = inputs
                .read(
                    0,
                    CelMapKind::Properties,
                    &CelMapRequest::Contains(key.into()),
                )
                .map_err(|e| e.to_string())?;
            assert_eq!(reply, json!({(key): 1}).to_string());
            assert!(matches!(
                inputs.read(0, CelMapKind::Properties, &CelMapRequest::Key(key.into())),
                Err(CelError::InputTooLarge)
            ));
        }
        Ok(())
    }
}
