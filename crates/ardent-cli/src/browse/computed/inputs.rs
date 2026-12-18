use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};
use std::ops::Range;
use std::sync::Arc;

use ardent_core::outline::{self, Node, Outline};
use ardent_core::properties::NodeProperties;
use ardent_core::tags::{
    PropertyDefinition, RangeValue, SOURCE_RANGE, TAG_VIEW, TagDefinitions, ValueType,
};
use ardent_core::view::{FieldValue, Fields};
use ardent_format::{CEL_INPUT_BYTES, FactInputs, FormulaInputs};
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};
use serde_json::{Value, json};

use crate::sync::views::{SourceInputs, StoredInputs};

#[derive(Clone, Copy)]
pub(in crate::browse) struct Inputs<'a> {
    pub(in crate::browse) properties: &'a SourceInputs,
    pub(in crate::browse) resolved: Option<&'a NodeProperties>,
    pub(in crate::browse) source_error: Option<&'a str>,
    pub(in crate::browse) stored: &'a StoredInputs,
}

// Account for host work even when oversized input never reaches the guest.
const FUEL_PER_BYTE: u64 = 8;

pub(super) fn byte_limit(remaining: u64) -> usize {
    (remaining / FUEL_PER_BYTE).min(CEL_INPUT_BYTES as u64) as usize
}

pub(super) struct Encoded {
    json: Result<String, String>,
    cost: u64,
}

pub(super) fn encode_value(kind: ValueType, key: &str, value: Option<&FieldValue>) -> Value {
    match (kind, value) {
        (ValueType::Range, Some(FieldValue::Text(text))) => text
            .parse::<RangeValue>()
            .map(|r| json!(r.start..r.end))
            .unwrap_or_default(),
        (ValueType::Plugin(id), Some(FieldValue::Text(text))) => {
            json!({"\0ardent-value":[key,id.as_str(),text]})
        }
        _ => json!(value),
    }
}

pub(super) fn property(
    defs: &TagDefinitions,
    base: &str,
    tags: &[String],
    key: &str,
    kind: ValueType,
    local: Option<&Option<FieldValue>>,
) -> Value {
    let own = local.and_then(Option::as_ref);
    let replace = local
        .cloned()
        .unwrap_or_else(|| defs.replacement_value(base, tags, key));
    let union = kind
        .item_type()
        .and_then(|_| defs.union_value(base, tags, key, kind, own));
    let encode = |value| encode_value(kind, key, value);
    json!({"value":encode(own),"replace":encode(replace.as_ref()),"union":union})
}

impl Encoded {
    pub(super) fn tag(property: Value, limit: usize) -> Self {
        Self::write(limit, |buffer| {
            serde_json::to_writer(buffer, &json!({"this":property})).map_err(|e| e.to_string())
        })
    }

    fn write(limit: usize, write: impl FnOnce(&mut LimitedJson) -> Result<(), String>) -> Self {
        let mut buffer = LimitedJson {
            bytes: Vec::new(),
            limit,
            attempted: 0,
        };
        let result = write(&mut buffer);
        Self {
            cost: (buffer.attempted as u64 + 1) * FUEL_PER_BYTE,
            json: result.and_then(|()| String::from_utf8(buffer.bytes).map_err(|e| e.to_string())),
        }
    }

    pub(super) fn read(&self, remaining: &mut u64) -> Result<&str, String> {
        *remaining = remaining.saturating_sub(self.cost);
        self.json.as_deref().map_err(Clone::clone)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Projected<'a> {
    pub(super) tags: &'a TagDefinitions,
    pub(super) assigned_tags: &'a BTreeMap<usize, Vec<String>>,
    pub(super) typed_scalars: bool,
    pub(super) failed: Option<&'a BTreeMap<(usize, usize), String>>,
    pub(super) definitions: &'a BTreeMap<String, PropertyDefinition>,
    pub(super) list_positions: &'a BTreeMap<usize, usize>,
    pub(super) rows: &'a NodeProperties,
    pub(super) supplied_scalar: &'a dyn Fn(usize, usize) -> bool,
    pub(super) declarations: &'a BTreeMap<(usize, usize), String>,
    pub(super) view_declarations: &'a BTreeMap<String, String>,
}

struct Facts<'a> {
    source: &'a Inputs<'a>,
    resolved: &'a NodeProperties,
    projected: Option<Projected<'a>>,
    scope: Option<&'a BTreeMap<String, String>>,
}

pub(super) type ChildIndex = OnceCell<HashMap<String, Vec<usize>>>;

pub(super) struct DocumentInputs<'a> {
    pub(super) source: Inputs<'a>,
    outline: &'a Outline,
    pub(super) projected: Option<Projected<'a>>,
    pub(super) scope: Option<Arc<BTreeMap<String, String>>>,
    pub(super) this: Option<serde_json::Value>,
    pub(super) resolved: Cow<'a, NodeProperties>,
    pub(super) children: Cow<'a, ChildIndex>,
}

impl<'a> Inputs<'a> {
    pub(super) fn for_outline(self, outline: &'a Outline) -> DocumentInputs<'a> {
        DocumentInputs {
            resolved: self
                .resolved
                .map_or_else(|| Cow::Owned(NodeProperties::new()), Cow::Borrowed),
            projected: None,
            scope: None,
            this: None,
            source: self,
            outline,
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

    pub(super) fn encode(&self, index: usize, needs: &FormulaInputs, limit: usize) -> Encoded {
        Encoded::write(limit, |buffer| self.write_context(index, needs, buffer))
    }

    fn write_context(
        &self,
        index: usize,
        needs: &FormulaInputs,
        buffer: &mut LimitedJson,
    ) -> Result<(), String> {
        let source = Facts {
            source: &self.source,
            resolved: self.resolved.as_ref(),
            projected: self.projected,
            scope: self.scope.as_deref(),
        };
        let outline = self.outline;
        let node = &outline.nodes[index];
        let tail = &outline.nodes[index + 1..];
        // All descendants form one contiguous run. A slash after the complete escaped path
        // distinguishes children from siblings whose labels merely share a prefix.
        let length = if needs.descendants.is_none() {
            0
        } else if index == 0 {
            tail.len()
        } else {
            let prefix = format!("{}/", node.path);
            tail.partition_point(|n| n.path.starts_with(&prefix))
        };
        if let Some(facts) = &needs.node {
            source.check(facts, index..index + 1)?;
        }
        if let Some(facts) = &needs.descendants {
            source.check(facts, index + 1..index + 1 + length)?;
        }
        #[derive(Serialize)]
        struct Context<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            this: Option<&'a serde_json::Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            node: Option<Fact<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            children: Option<Children<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            descendants: Option<Descendants<'a>>,
        }
        let context = Context {
            this: self.this.as_ref(),
            node: needs.node.as_ref().map(|facts| Fact {
                inputs: &source,
                node,
                index,
                needs: facts,
                in_section: true,
                direct_child: false,
            }),
            children: needs.children.as_ref().map(|facts| Children {
                inputs: &source,
                nodes: &outline.nodes,
                indices: self.children_of(&node.path),
                needs: facts,
                parent_kind: &node.kind,
            }),
            descendants: needs
                .descendants
                .as_ref()
                .map(|facts| Descendants(&source, &tail[..length], index + 1, facts, &node.kind)),
        };
        serde_json::to_writer(buffer, &context).map_err(|e| e.to_string())
    }
}

impl Facts<'_> {
    fn check(&self, facts: &FactInputs, nodes: Range<usize>) -> Result<(), String> {
        if !nodes.is_empty()
            && facts.properties.as_deref() != Some(&[])
            && let Some(error) = self.source.source_error
        {
            return Err(format!("source properties unavailable: {error}"));
        }
        if let Some(projected) = self.projected
            && self.source.stored.has_errors()
        {
            if facts.properties.as_deref() != Some(&[])
                && let Some(error) = self
                    .source
                    .stored
                    .error(Some(&[TAG_VIEW.into()]), nodes.clone())
            {
                return Err(error);
            }
            let check_view = |key: &String| -> Result<(), String> {
                let key = self.scope.and_then(|scope| scope.get(key)).unwrap_or(key);
                if let Some(view) = projected.tags.property_view(key)
                    && let Some(error) = self
                        .source
                        .stored
                        .error(Some(&[view.to_owned()]), nodes.clone())
                {
                    return Err(format!("{key}: {error}"));
                }
                Ok(())
            };
            match &facts.properties {
                Some(keys) => keys.iter().try_for_each(check_view)?,
                None => projected.definitions.keys().try_for_each(check_view)?,
            }
        }
        if let Some(error) = self.source.stored.error(facts.views.as_deref(), nodes) {
            return Err(error);
        }
        Ok(())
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

struct Fact<'a> {
    inputs: &'a Facts<'a>,
    node: &'a Node,
    index: usize,
    needs: &'a FactInputs,
    in_section: bool,
    direct_child: bool,
}
impl Serialize for Fact<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", &self.node.kind)?;
        if self.needs.source_range
            && let Some(span) = source_range(self.inputs.source.properties, self.index)
        {
            let range: RangeValue = span.parse().map_err(serde::ser::Error::custom)?;
            map.serialize_entry("source_range", &(range.start..range.end))?;
        }
        if self.needs.node_id {
            map.serialize_entry("node_id", &self.index)?;
        }
        if self.needs.list_position
            && let Some(position) = self
                .inputs
                .projected
                .and_then(|p| p.list_positions.get(&self.index))
        {
            map.serialize_entry("list_position", position)?;
        }
        if self.needs.name {
            let source = self.inputs.source.properties;
            let name = source
                .declarations
                .range((self.index, 0)..=(self.index, usize::MAX))
                .find(|(_, declaration)| declaration.as_str() == "system.root.name")
                .and_then(|((_, row), _)| source.rows.get(&self.index)?.get(*row))
                .map_or_else(|| self.node.name(), |field| field.value.as_str());
            map.serialize_entry("name", name)?;
        }
        map.serialize_entry("in_section", &self.in_section)?;
        if self.needs.label {
            map.serialize_entry("label", &self.node.label)?;
        }
        let properties = self.inputs.source.properties;
        map.serialize_entry(
            "properties",
            &SourceFields {
                properties,
                resolved: self.inputs.resolved,
                projected: self.inputs.projected,
                scope: self.inputs.scope,
                node: self.index,
                type_tag: &self.node.type_tag,
                names: self.needs.properties.as_deref(),
                direct_child: self.direct_child,
            },
        )?;
        let stored = self.inputs.source.stored.entries.get(&self.index);
        map.serialize_entry("views", &ViewFields(stored, self.needs.views.as_deref()))?;
        map.end()
    }
}

struct ViewFields<'a>(
    Option<&'a BTreeMap<String, Vec<Fields>>>,
    Option<&'a [String]>,
);
impl Serialize for ViewFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Some(entries) = self.0 else {
            return serializer.serialize_map(Some(0))?.end();
        };
        let Some(names) = self.1 else {
            return entries.serialize(serializer);
        };
        serializer.collect_map(names.iter().filter_map(|name| entries.get_key_value(name)))
    }
}

struct SourceFields<'a> {
    properties: &'a SourceInputs,
    resolved: &'a NodeProperties,
    projected: Option<Projected<'a>>,
    scope: Option<&'a BTreeMap<String, String>>,
    direct_child: bool,
    node: usize,
    type_tag: &'a str,
    names: Option<&'a [String]>,
}

struct FieldMap<'a, M> {
    definitions: Option<&'a BTreeMap<String, PropertyDefinition>>,
    typed_scalars: bool,
    assigned_tags: Option<&'a [String]>,
    map: M,
    names: Option<&'a [String]>,
    scope: Option<&'a BTreeMap<String, String>>,
    written: Option<BTreeSet<&'a str>>,
    projected_ids: BTreeMap<&'a str, usize>,
}

impl<'a, M: SerializeMap> FieldMap<'a, M> {
    fn requested(&self, key: &str) -> bool {
        self.names
            .is_none_or(|names| names.binary_search_by(|n| n.as_str().cmp(key)).is_ok())
    }

    fn requested_keys(&self, display: &'a str, id: &'a str) -> [Option<&'a str>; 3] {
        let local = id.rsplit('.').next().unwrap_or(id);
        let short = match self.scope.and_then(|scope| scope.get(local)) {
            Some(bound) if bound == id => Some(local),
            Some(_) if display == local => None,
            _ => Some(display),
        };
        let alias = self
            .scope
            .filter(|_| id.starts_with("@self:"))
            .and_then(|scope| scope.get_key_value(&format!("@self.{local}")))
            .filter(|(_, key)| *key == id)
            .map(|(name, _)| name.as_str());
        [
            short,
            self.scope.map(|_| id).filter(|key| Some(*key) != short),
            alias,
        ]
        .map(|key| key.filter(|name| self.requested(name)))
    }

    fn emit<'v>(
        &mut self,
        display: &'a str,
        id: &'a str,
        value: impl FnOnce() -> Option<&'v str>,
    ) -> Result<(), M::Error> {
        let names = self.requested_keys(display, id).map(|name| {
            name.filter(|key| {
                self.written
                    .as_ref()
                    .is_none_or(|written| !written.contains(*key))
            })
        });
        if names.iter().all(Option::is_none) {
            return Ok(());
        }
        if id == "system.root.tags"
            && let Some(tags) = self.assigned_tags
        {
            for name in names.into_iter().flatten() {
                self.map.serialize_entry(name, tags)?;
                if let Some(written) = &mut self.written {
                    written.insert(name);
                }
            }
            return Ok(());
        }
        if let Some(value) = value() {
            let range = if id == SOURCE_RANGE
                || self
                    .definitions
                    .and_then(|defs| defs.get(id))
                    .and_then(PropertyDefinition::kind)
                    == Some(ValueType::Range)
            {
                let range: RangeValue = value.parse().map_err(serde::ser::Error::custom)?;
                Some(range.start..range.end)
            } else {
                None
            };
            for name in names.into_iter().flatten() {
                if let Some(ValueType::Plugin(kind)) = self
                    .definitions
                    .and_then(|defs| defs.get(id))
                    .and_then(PropertyDefinition::kind)
                {
                    let marker = if self.projected_ids.get(id).is_some_and(|count| *count > 1) {
                        serde_json::json!({"\0ardent-value":[id]})
                    } else {
                        serde_json::json!({"\0ardent-value":[id,kind.as_str(),value]})
                    };
                    self.map.serialize_entry(name, &marker)?;
                } else if let Some(kind) = self
                    .definitions
                    .and_then(|defs| defs.get(id))
                    .and_then(PropertyDefinition::kind)
                    .filter(|kind| {
                        kind.item_type().is_some()
                            || self.typed_scalars
                                && matches!(
                                    kind,
                                    ValueType::Integer
                                        | ValueType::BoundedInteger(_)
                                        | ValueType::Number
                                        | ValueType::Boolean
                                )
                    })
                {
                    let typed = kind.parse(value).ok_or_else(|| {
                        serde::ser::Error::custom(format!("{id}: expected {}", kind.type_name()))
                    })?;
                    self.map.serialize_entry(name, &typed)?;
                } else if let Some(range) = &range {
                    self.map.serialize_entry(name, range)?;
                } else {
                    self.map.serialize_entry(name, value)?;
                }
                if let Some(written) = &mut self.written {
                    written.insert(name);
                }
            }
        }
        Ok(())
    }
}

impl Serialize for SourceFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let resolved = self.resolved.get(&self.node);
        let mut output = FieldMap {
            definitions: self.projected.map(|p| p.definitions),
            typed_scalars: self.projected.is_some_and(|p| p.typed_scalars),
            assigned_tags: self
                .projected
                .and_then(|p| p.assigned_tags.get(&self.node))
                .map(Vec::as_slice),
            map: serializer.serialize_map(None)?,
            names: self.names,
            scope: self.scope,
            projected_ids: BTreeMap::new(),
            written: (resolved.is_some() || self.projected.is_some()).then(BTreeSet::new),
        };
        if self.names == Some(&[]) {
            return output.map.end();
        }
        let candidate = |display: &str| {
            if self.scope.is_none() {
                return self.names.is_none_or(|names| {
                    names
                        .binary_search_by(|name| name.as_str().cmp(display))
                        .is_ok()
                });
            }
            let suffix = display.rsplit('.').next();
            self.names
                .is_none_or(|names| names.iter().any(|name| name.rsplit('.').next() == suffix))
        };
        let fallback_content =
            self.direct_child && self.properties.fallback_content.contains(&self.node);

        // A row's displayed suffix identifies possible matches without inspecting its declaration or value.
        // The declaration then decides which of two identically named members is in scope.
        if let Some(projected) = self.projected {
            let fields = projected
                .rows
                .get(&self.node)
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, field)| candidate(&field.name))
                .filter_map(|(row, field)| {
                    let key = projected.declarations.get(&(self.node, row))?;
                    let id = projected.view_declarations.get(key).unwrap_or(key);
                    Some((row, field, id.as_str()))
                });
            for (_, _, id) in fields.clone() {
                *output.projected_ids.entry(id).or_default() += 1;
            }
            for (row, field, id) in fields {
                if fallback_content && id == "system.node.content" {
                    continue;
                }
                if let Some(error) = projected
                    .failed
                    .and_then(|rows| rows.get(&(self.node, row)))
                    && output
                        .requested_keys(&field.name, id)
                        .iter()
                        .any(Option::is_some)
                {
                    return Err(serde::ser::Error::custom(format!("{id}: {error}")));
                }
                output.emit(&field.name, id, || {
                    resolved
                        .and_then(|values| values.iter().find(|field| field.name == id))
                        .map(|field| field.value.as_str())
                        .or_else(|| {
                            (projected.supplied_scalar)(self.node, row)
                                .then_some(field.value.as_str())
                        })
                })?;
            }
        }
        output.emit("text", "text", || {
            self.properties.legacy_text(self.node, self.type_tag)
        })?;
        for (row, field) in self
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
                .properties
                .declarations
                .get(&(self.node, row))
                .map_or(field.name.as_str(), String::as_str);
            if fallback_content && id == "system.node.content" {
                if let Some(written) = &mut output.written {
                    written.insert(&field.name);
                }
            } else if !output.projected_ids.contains_key(id) {
                output.emit(&field.name, id, || Some(&field.value))?;
            }
        }
        if self.projected.is_none() {
            for field in resolved.into_iter().flatten() {
                output.emit(&field.name, &field.name, || Some(&field.value))?;
            }
        }
        output.map.end()
    }
}

struct Children<'a> {
    inputs: &'a Facts<'a>,
    nodes: &'a [Node],
    indices: &'a [usize],
    needs: &'a FactInputs,
    parent_kind: &'a str,
}
impl Serialize for Children<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.indices.len()))?;
        for &index in self.indices {
            let node = &self.nodes[index];
            self.inputs
                .check(self.needs, index..index + 1)
                .map_err(serde::ser::Error::custom)?;
            seq.serialize_element(&Fact {
                inputs: self.inputs,
                node,
                index,
                needs: self.needs,
                in_section: node.kind != self.parent_kind,
                direct_child: true,
            })?;
        }
        seq.end()
    }
}

struct Descendants<'a>(&'a Facts<'a>, &'a [Node], usize, &'a FactInputs, &'a str);
impl Serialize for Descendants<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.1.len()))?;
        let mut nested_root: Option<&str> = None;
        for (i, node) in self.1.iter().enumerate() {
            let within_nested = nested_root.is_some_and(|path| {
                node.path
                    .strip_prefix(path)
                    .is_some_and(|suffix| suffix.starts_with('/'))
            });
            if !within_nested {
                nested_root = (node.kind == self.4).then_some(node.path.as_str());
            }
            seq.serialize_element(&Fact {
                inputs: self.0,
                node,
                index: self.2 + i,
                needs: self.3,
                in_section: nested_root.is_none(),
                direct_child: false,
            })?;
        }
        seq.end()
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

    use super::*;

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
        let resolved = BTreeMap::from([(
            0,
            vec![
                row("content", "raw mapping"),
                row("provider.answer", "obsolete"),
                row("other", "ok"),
            ],
        )]);
        let fields = SourceFields {
            properties: &source,
            resolved: &resolved,
            projected: None,
            scope: None,
            direct_child: true,
            node: 0,
            type_tag: "yaml.entry",
            names: None,
        };
        assert_eq!(
            serde_json::to_value(&fields)?,
            serde_json::json!({"provider.answer": "", "other":"ok"})
        );
        let names = vec!["answer".into()];
        assert_eq!(
            serde_json::to_value(SourceFields {
                names: Some(&names),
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
        let rows = BTreeMap::from([(
            0,
            vec![
                Property {
                    name: "unrelated".into(),
                    value: "x".repeat(CEL_INPUT_BYTES + 1),
                    inline: false,
                },
                Property {
                    name: "key-name".into(),
                    value: "name".into(),
                    inline: false,
                },
            ],
        )]);
        let visits = Cell::new(0);
        let supplied_scalar = |node, row| {
            assert_eq!((node, row), (0, 1));
            visits.set(visits.get() + 1);
            true
        };
        let declarations = BTreeMap::from([
            ((0, 0), "noise.unrelated".to_owned()),
            ((0, 1), "utils.labeled.key-name".to_owned()),
        ]);
        let view_declarations = BTreeMap::new();
        let mut inputs = Inputs {
            properties: &source,
            stored: &stored,
            resolved: None,
            source_error: None,
        }
        .for_outline(&outline);
        inputs.scope = Some(Arc::new(BTreeMap::from([
            ("key-name".into(), "utils.labeled.key-name".into()),
            ("answer".into(), "yaml.source.answer".into()),
        ])));
        let positions = BTreeMap::new();
        let definitions = BTreeMap::new();
        let tags = Default::default();
        let assigned_tags = BTreeMap::new();
        inputs.projected = Some(Projected {
            typed_scalars: false,
            failed: None,
            tags: &tags,
            assigned_tags: &assigned_tags,
            definitions: &definitions,
            list_positions: &positions,
            rows: &rows,
            supplied_scalar: &supplied_scalar,
            declarations: &declarations,
            view_declarations: &view_declarations,
        });
        let needs = FormulaInputs {
            call_error: None,
            variables: vec!["node".into()],
            arguments: vec![],
            all_arguments: false,
            children: None,
            descendants: None,
            node: Some(FactInputs {
                views: Some(vec![]),
                name: false,
                label: false,
                source_range: false,
                list_position: false,
                node_id: false,
                properties: Some(vec!["answer".into(), "key-name".into()]),
            }),
        };
        let mut budget = 2048;
        let encoded = inputs.encode(0, &needs, 256);
        let json = encoded.read(&mut budget)?;
        let parsed: serde_json::Value =
            serde_json::from_str(json).map_err(|err| err.to_string())?;
        assert_eq!(
            parsed["node"]["properties"],
            serde_json::json!({"key-name":"name","answer":"yes"})
        );
        assert_eq!(visits.get(), 1);
        Ok(())
    }
}
