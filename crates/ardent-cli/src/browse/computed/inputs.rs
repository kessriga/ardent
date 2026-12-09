use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};
use std::ops::Range;

use ardent_core::outline::{self, Node, Outline};
use ardent_core::properties::NodeProperties;
use ardent_core::view::Fields;
use ardent_format::{CEL_INPUT_BYTES, FactInputs, FormulaInputs};
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};

use crate::sync::views::{SourceInputs, StoredInputs};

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

impl Encoded {
    pub(super) fn read(&self, remaining: &mut u64) -> Result<&str, String> {
        *remaining = remaining.saturating_sub(self.cost);
        self.json.as_deref().map_err(Clone::clone)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Projected<'a> {
    pub(super) rows: &'a NodeProperties,
    pub(super) supplied_scalar: &'a dyn Fn(usize, usize) -> bool,
}

struct Facts<'a> {
    source: &'a Inputs<'a>,
    resolved: &'a NodeProperties,
    projected: Option<Projected<'a>>,
}

pub(super) struct DocumentInputs<'a> {
    pub(super) source: Inputs<'a>,
    outline: &'a Outline,
    pub(super) projected: Option<Projected<'a>>,
    pub(super) resolved: Cow<'a, NodeProperties>,
    children: OnceCell<HashMap<&'a str, Vec<usize>>>,
}

impl<'a> Inputs<'a> {
    pub(super) fn for_outline(self, outline: &'a Outline) -> DocumentInputs<'a> {
        DocumentInputs {
            resolved: self
                .resolved
                .map_or_else(|| Cow::Owned(NodeProperties::new()), Cow::Borrowed),
            projected: None,
            source: self,
            outline,
            children: OnceCell::new(),
        }
    }
}
impl DocumentInputs<'_> {
    fn children_of(&self, path: &str) -> &[usize] {
        let children = self.children.get_or_init(|| {
            let mut children = HashMap::<_, Vec<_>>::new();
            for (index, node) in self.outline.nodes.iter().enumerate() {
                if let Some(parent) = outline::parent_path(&node.path) {
                    children.entry(parent).or_default().push(index);
                }
            }
            children
        });
        children.get(path).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn encode(&self, index: usize, needs: &FormulaInputs, limit: usize) -> Encoded {
        let mut buffer = LimitedJson {
            bytes: Vec::new(),
            limit,
            attempted: 0,
        };
        let result = self.write_context(index, needs, &mut buffer);
        Encoded {
            cost: (buffer.attempted as u64 + 1) * FUEL_PER_BYTE,
            json: result.and_then(|()| String::from_utf8(buffer.bytes).map_err(|e| e.to_string())),
        }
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
            self.source.check(facts, index..index + 1)?;
        }
        if let Some(facts) = &needs.descendants {
            self.source.check(facts, index + 1..index + 1 + length)?;
        }
        #[derive(Serialize)]
        struct Context<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            node: Option<Fact<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            children: Option<Children<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            descendants: Option<Descendants<'a>>,
        }
        let context = Context {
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

impl Inputs<'_> {
    fn check(&self, facts: &FactInputs, nodes: Range<usize>) -> Result<(), String> {
        if !nodes.is_empty()
            && facts.properties.as_deref() != Some(&[])
            && let Some(error) = self.source_error
        {
            return Err(format!("source properties unavailable: {error}"));
        }
        if let Some(error) = self.stored.error(facts.views.as_deref(), nodes) {
            return Err(error);
        }
        Ok(())
    }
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
        map.serialize_entry("label", &self.node.label)?;
        let properties = self.inputs.source.properties;
        map.serialize_entry(
            "properties",
            &SourceFields {
                properties,
                resolved: self.inputs.resolved,
                projected: self.inputs.projected,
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
    direct_child: bool,
    node: usize,
    type_tag: &'a str,
    names: Option<&'a [String]>,
}

impl Serialize for SourceFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        if self.names == Some(&[]) {
            return map.end();
        }
        let requested = |key: &str| {
            self.names
                .is_none_or(|names| names.binary_search_by(|n| n.as_str().cmp(key)).is_ok())
        };
        let resolved = self.resolved.get(&self.node);
        let merging = resolved.is_some() || self.projected.is_some();
        let mut source_names = BTreeSet::new();
        if requested("text")
            && let Some(text) = self.properties.legacy_text(self.node, self.type_tag)
        {
            map.serialize_entry("text", text)?;
            if merging {
                source_names.insert("text");
            }
        }
        for (i, field) in self
            .properties
            .rows
            .get(&self.node)
            .into_iter()
            .flatten()
            .enumerate()
        {
            if !requested(&field.name) {
                continue;
            }
            if merging {
                source_names.insert(field.name.as_str());
            }
            if self.direct_child
                && self.properties.fallback_content.contains(&self.node)
                && self
                    .properties
                    .declarations
                    .get(&(self.node, i))
                    .is_some_and(|key| key == "system.node.content")
            {
                continue;
            }
            map.serialize_entry(&field.name, &field.value)?;
        }
        for field in resolved.into_iter().flatten() {
            if requested(&field.name) && !source_names.contains(field.name.as_str()) {
                map.serialize_entry(&field.name, &field.value)?;
            }
        }
        if let Some(projected) = self.projected {
            for (row, field) in projected
                .rows
                .get(&self.node)
                .into_iter()
                .flatten()
                .enumerate()
            {
                if requested(&field.name)
                    && !source_names.contains(field.name.as_str())
                    && (projected.supplied_scalar)(self.node, row)
                {
                    map.serialize_entry(&field.name, &field.value)?;
                }
            }
        }
        map.end()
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
                .source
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
    fn projected_values_are_requested_by_name_before_testing_or_copying_their_contents()
    -> Result<(), String> {
        let source = SourceInputs::default();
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
        let mut inputs = Inputs {
            properties: &source,
            stored: &stored,
            resolved: None,
            source_error: None,
        }
        .for_outline(&outline);
        inputs.projected = Some(Projected {
            rows: &rows,
            supplied_scalar: &supplied_scalar,
        });
        let needs = FormulaInputs {
            children: None,
            descendants: None,
            node: Some(FactInputs {
                views: Some(vec![]),
                name: false,
                properties: Some(vec!["key-name".into()]),
            }),
        };
        let mut budget = 2048;
        let encoded = inputs.encode(0, &needs, 256);
        let json = encoded.read(&mut budget)?;
        let parsed: serde_json::Value =
            serde_json::from_str(json).map_err(|err| err.to_string())?;
        assert_eq!(
            parsed["node"]["properties"],
            serde_json::json!({"key-name":"name"})
        );
        assert_eq!(visits.get(), 1);
        Ok(())
    }
}
