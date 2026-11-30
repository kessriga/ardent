//! Evaluate a project's rules at document load, before the browser renders or edits any rows.
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::config::{ComputedRule, ComputedRules, NameTemplate};
use ardent_core::outline::{Node, Outline};
use ardent_core::properties::{NodeProperties, Property};
use ardent_format::{CEL_INPUT_BYTES, CelEngine, Formula, FormulaInputs};
use serde::Serialize;
use serde::ser::{SerializeMap, SerializeSeq, Serializer};

use crate::sync::views::StoredInputs;

#[derive(Default)]
pub(super) struct Rules {
    settings: ComputedRules,
    engine: Option<Result<CelEngine, String>>,
    cache_dir: Option<PathBuf>,
    formats: BTreeMap<String, BTreeMap<String, Rule>>,
}

struct Rule {
    properties: BTreeMap<String, Result<Formula, String>>,
    name: Option<Result<NameTemplate, String>>,
}

impl Rule {
    fn compile(rule: &ComputedRule, engine: &Result<CelEngine, String>) -> Self {
        let properties = rule
            .properties
            .iter()
            .map(|(name, expr)| {
                let formula = engine
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|engine| engine.compile(expr));
                (name.clone(), formula)
            })
            .collect();
        Self {
            properties,
            name: rule.name.as_deref().map(NameTemplate::parse),
        }
    }
}

impl Rules {
    pub(super) fn configure(&mut self, rules: ComputedRules, cache_dir: Option<&Path>) {
        if self.cache_dir.as_deref() != cache_dir {
            self.engine = None;
            self.cache_dir = cache_dir.map(Path::to_owned);
        } else if rules == self.settings {
            return;
        }
        self.formats.clear();
        if !rules.is_empty() {
            let engine = self
                .engine
                .get_or_insert_with(|| CelEngine::new(cache_dir).map_err(|e| e.to_string()));
            for (format, kinds) in &rules {
                let compiled = kinds
                    .iter()
                    .map(|(kind, rule)| (kind.clone(), Rule::compile(rule, engine)))
                    .collect();
                self.formats.insert(format.clone(), compiled);
            }
        }
        self.settings = rules;
    }

    pub(super) fn matches(&self, format: &str) -> bool {
        self.formats.contains_key(format)
    }

    pub(super) fn apply(
        &mut self,
        format: &str,
        outline: &Outline,
        inputs: Inputs<'_>,
        rows: &mut Arc<NodeProperties>,
    ) -> Presentation {
        let mut presentation = Presentation::default();
        let Some(kinds) = self.formats.get_mut(format) else {
            return presentation;
        };
        for (index, node) in outline.nodes.iter().enumerate() {
            let Some(rule) = kinds.get_mut(&node.kind) else {
                continue;
            };
            let mut values = BTreeMap::new();
            let mut encoded = BTreeMap::new();
            for (name, program) in &mut rule.properties {
                let result = program.as_mut().map_err(|e| e.clone()).and_then(|program| {
                    let needs = program.inputs();
                    let json = encoded
                        .entry(needs)
                        .or_insert_with(|| inputs.encode(outline, index, needs))
                        .as_ref()
                        .map_err(Clone::clone)?;
                    program.evaluate(json)
                });
                match result {
                    Ok(value) => {
                        values.insert(name.clone(), value);
                    }
                    Err(error) => {
                        presentation
                            .diagnostics
                            .push(format!("{}: {name}: {error}", node.path));
                    }
                }
            }
            if let Some(template) = &rule.name {
                match template
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(|t| t.render(&node.label, &values))
                {
                    Ok(name) => {
                        presentation.names.insert(index, name);
                    }
                    Err(error) => presentation
                        .diagnostics
                        .push(format!("{}: name: {error}", node.path)),
                }
            }
            if !values.is_empty() {
                Arc::make_mut(rows)
                    .entry(index)
                    .or_default()
                    .extend(values.into_iter().map(|(name, value)| Property {
                        name,
                        value,
                        inline: true,
                    }));
            }
        }
        presentation
    }
}

#[derive(Default)]
pub(super) struct Presentation {
    pub(super) names: BTreeMap<usize, String>,
    pub(super) diagnostics: Vec<String>,
}

pub(super) struct Inputs<'a> {
    pub(super) properties: &'a NodeProperties,
    pub(super) source_error: Option<&'a str>,
    pub(super) stored: &'a StoredInputs,
}

impl Inputs<'_> {
    fn encode(
        &self,
        outline: &Outline,
        index: usize,
        needs: FormulaInputs,
    ) -> Result<String, String> {
        let node = &outline.nodes[index];
        let tail = &outline.nodes[index + 1..];
        // All descendants form one contiguous run. A slash after the complete escaped path
        // distinguishes children from siblings whose labels merely share a prefix.
        let length = if !needs.descendants {
            0
        } else if index == 0 {
            tail.len()
        } else {
            let prefix = format!("{}/", node.path);
            tail.partition_point(|n| n.path.starts_with(&prefix))
        };
        if (needs.node || length > 0)
            && needs.properties
            && let Some(error) = self.source_error
        {
            return Err(format!("source properties unavailable: {error}"));
        }
        if needs.views && (needs.node || length > 0) {
            let start = if needs.node { index } else { index + 1 };
            if let Some(error) = self.stored.file_error.as_ref().or_else(|| {
                self.stored
                    .entry_errors
                    .range(start..index + 1 + length)
                    .next()
                    .map(|(_, error)| error)
            }) {
                return Err(format!("stored view fields unavailable: {error}"));
            }
        }
        #[derive(Serialize)]
        struct Context<'a> {
            #[serde(skip_serializing_if = "Option::is_none")]
            node: Option<Fact<'a>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            descendants: Option<Descendants<'a>>,
        }
        let context = Context {
            node: needs.node.then_some(Fact(self, node, index, needs)),
            descendants: needs.descendants.then_some(Descendants(
                self,
                &tail[..length],
                index + 1,
                needs,
            )),
        };
        let mut buffer = LimitedJson(Vec::new());
        serde_json::to_writer(&mut buffer, &context).map_err(|e| e.to_string())?;
        String::from_utf8(buffer.0).map_err(|e| e.to_string())
    }
}

struct Fact<'a>(&'a Inputs<'a>, &'a Node, usize, FormulaInputs);
impl Serialize for Fact<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("kind", &self.1.kind)?;
        map.serialize_entry("label", &self.1.label)?;
        if self.3.properties {
            let fields = self
                .0
                .properties
                .get(&self.2)
                .map(Vec::as_slice)
                .unwrap_or_default();
            map.serialize_entry("properties", &SourceFields(fields))?;
        }
        if self.3.views {
            let empty = BTreeMap::new();
            map.serialize_entry(
                "views",
                self.0.stored.entries.get(&self.2).unwrap_or(&empty),
            )?;
        }
        map.end()
    }
}

struct SourceFields<'a>(&'a [Property]);
impl Serialize for SourceFields<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for field in self.0 {
            map.serialize_entry(&field.name, &field.value)?;
        }
        map.end()
    }
}

struct Descendants<'a>(&'a Inputs<'a>, &'a [Node], usize, FormulaInputs);
impl Serialize for Descendants<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.1.len()))?;
        for (i, node) in self.1.iter().enumerate() {
            seq.serialize_element(&Fact(self.0, node, self.2 + i, self.3))?;
        }
        seq.end()
    }
}

struct LimitedJson(Vec<u8>);
impl Write for LimitedJson {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > CEL_INPUT_BYTES - self.0.len() {
            return Err(io::Error::other("CEL input exceeds 1 MiB"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
