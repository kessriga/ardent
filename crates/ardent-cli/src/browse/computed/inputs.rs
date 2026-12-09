use std::collections::BTreeMap;
use std::io::{self, Write};
use std::ops::Range;

use ardent_core::outline::{Node, Outline};
use ardent_core::view::Fields;
use ardent_format::{CEL_INPUT_BYTES, FactInputs, FormulaInputs};
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};

use crate::sync::views::{SourceInputs, StoredInputs};

pub(in crate::browse) struct Inputs<'a> {
    pub(in crate::browse) properties: &'a SourceInputs,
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

impl Inputs<'_> {
    pub(super) fn encode(
        &self,
        outline: &Outline,
        index: usize,
        needs: &FormulaInputs,
        limit: usize,
    ) -> Encoded {
        let mut buffer = LimitedJson {
            bytes: Vec::new(),
            limit,
            attempted: 0,
        };
        let result = self.write_context(outline, index, needs, &mut buffer);
        Encoded {
            cost: (buffer.attempted as u64 + 1) * FUEL_PER_BYTE,
            json: result.and_then(|()| String::from_utf8(buffer.bytes).map_err(|e| e.to_string())),
        }
    }

    fn write_context(
        &self,
        outline: &Outline,
        index: usize,
        needs: &FormulaInputs,
        buffer: &mut LimitedJson,
    ) -> Result<(), String> {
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
            self.check(facts, index..index + 1)?;
        }
        if let Some(facts) = &needs.descendants {
            self.check(facts, index + 1..index + 1 + length)?;
        }
        #[derive(Serialize)]
        struct Context<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            node: Option<Fact<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            descendants: Option<Descendants<'a>>,
        }
        let context = Context {
            node: needs
                .node
                .as_ref()
                .map(|facts| Fact(self, node, index, facts, true)),
            descendants: needs
                .descendants
                .as_ref()
                .map(|facts| Descendants(self, &tail[..length], index + 1, facts, &node.kind)),
        };
        serde_json::to_writer(buffer, &context).map_err(|e| e.to_string())
    }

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

struct Fact<'a>(&'a Inputs<'a>, &'a Node, usize, &'a FactInputs, bool);
impl Serialize for Fact<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", &self.1.kind)?;
        map.serialize_entry("in_section", &self.4)?;
        map.serialize_entry("label", &self.1.label)?;
        let properties = self.0.properties;
        map.serialize_entry(
            "properties",
            &SourceFields {
                properties,
                node: self.2,
                type_tag: &self.1.type_tag,
                names: self.3.properties.as_deref(),
            },
        )?;
        let stored = self.0.stored.entries.get(&self.2);
        map.serialize_entry("views", &ViewFields(stored, self.3.views.as_deref()))?;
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
        if requested("text")
            && let Some(text) = self.properties.legacy_text(self.node, self.type_tag)
        {
            map.serialize_entry("text", text)?;
        }
        for field in self.properties.rows.get(&self.node).into_iter().flatten() {
            if requested(&field.name) {
                map.serialize_entry(&field.name, &field.value)?;
            }
        }
        map.end()
    }
}

struct Descendants<'a>(&'a Inputs<'a>, &'a [Node], usize, &'a FactInputs, &'a str);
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
            seq.serialize_element(&Fact(
                self.0,
                node,
                self.2 + i,
                self.3,
                nested_root.is_none(),
            ))?;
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
