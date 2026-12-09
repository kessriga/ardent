//! Evaluate a project's rules at document load, before the browser renders or edits any rows.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::config::{ComputedRule, ComputedRules};
use ardent_core::outline::{Node, Outline};
use ardent_core::properties::{EditKind, EditTarget, EditTargets, NodeProperties, Property};
use ardent_format::{CelEngine, Formula, FormulaInputs};

mod inherited;
mod inputs;
mod strings;
pub(super) use inputs::Inputs;

// Divide each document load's fuel among its active formulas so a costly property cannot starve its peers.
const DOCUMENT_FUEL: u64 = 240_000_000;

#[derive(Default)]
pub(super) struct Rules {
    tag_budget: u64,
    tag_programs: BTreeMap<String, PropertyFormula>,
    settings: ComputedRules,
    engine: Option<Result<CelEngine, String>>,
    cache_dir: Option<PathBuf>,
    formats: BTreeMap<String, BTreeMap<String, Rule>>,
}

struct Rule {
    properties: BTreeMap<String, PropertyFormula>,
    definitions: ComputedRule,
}

struct PropertyFormula {
    program: Result<Formula, String>,
}

impl PropertyFormula {
    fn evaluate(
        &mut self,
        remaining: &mut u64,
        inputs: &inputs::DocumentInputs<'_>,
        index: usize,
        encoded: &mut BTreeMap<(FormulaInputs, usize), inputs::Encoded>,
    ) -> Result<String, String> {
        let program = self.program.as_mut().map_err(|error| error.clone())?;
        let needs = program.inputs();
        let limit = inputs::byte_limit(*remaining);
        let json = encoded
            .entry((needs.clone(), limit))
            .or_insert_with(|| inputs.encode(index, needs, limit))
            .read(remaining)?;
        program
            .evaluate_metered(json, remaining)
            .map_err(|error| error.to_string())
    }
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
                    .and_then(|engine| engine.compile(expr).map_err(|e| e.to_string()));
                (name.clone(), PropertyFormula { program: formula })
            })
            .collect();
        Self {
            properties,
            definitions: rule.clone(),
        }
    }
}

impl Rules {
    pub(super) fn configure(&mut self, rules: ComputedRules, cache_dir: Option<&Path>) {
        if self.cache_dir.as_deref() != cache_dir {
            self.engine = None;
            self.tag_programs.clear();
            self.cache_dir = cache_dir.map(Path::to_owned);
        } else if rules == self.settings {
            return;
        }
        self.formats.clear();
        if !rules.is_empty() {
            let engine = self
                .engine
                .get_or_insert_with(|| CelEngine::new(cache_dir).map_err(|e| e.to_string()));
            for (format, nodes) in &rules {
                let compiled = nodes
                    .iter()
                    .map(|(path, rule)| (path.clone(), Rule::compile(rule, engine)))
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
        let presentation = evaluate_document(
            self.formats.get_mut(format),
            format,
            outline,
            inputs,
            rows,
            DOCUMENT_FUEL,
        );
        self.tag_budget = DOCUMENT_FUEL - presentation.consumed;
        presentation
    }
}

fn evaluate_document(
    rules: Option<&mut BTreeMap<String, Rule>>,
    format: &str,
    outline: &Outline,
    inputs: Inputs<'_>,
    rows: &mut Arc<NodeProperties>,
    budget: u64,
) -> Presentation {
    let mut presentation = Presentation::default();
    let Some(rules) = rules else {
        return presentation;
    };
    let inputs = inputs.for_outline(outline);
    let count: usize = outline
        .nodes
        .iter()
        .filter_map(|node| rules.get(&node.path))
        .flat_map(|rule| rule.properties.values())
        .filter(|formula| formula.program.is_ok())
        .count();
    let allowance = budget / count.max(1) as u64;
    for (index, node) in outline.nodes.iter().enumerate() {
        let Some(rule) = rules.get_mut(&node.path) else {
            continue;
        };
        let mut display = NodeRows {
            index,
            node,
            file: &outline.nodes[0].label,
            format,
            properties: Arc::make_mut(rows).entry(index).or_default(),
            presentation: &mut presentation,
            failed: BTreeSet::new(),
        };
        let mut encoded = BTreeMap::new();
        for (name, formula) in &mut rule.properties {
            let mut remaining = allowance;
            let result = formula.evaluate(&mut remaining, &inputs, index, &mut encoded);
            display.presentation.consumed += allowance - remaining;
            let value = display.result(name, result);
            display.add(
                name,
                &rule.definitions.properties[name],
                value,
                EditKind::Formula,
            );
        }
        let template_start = display.properties.len();
        for (name, raw) in &rule.definitions.strings {
            display.add(name, raw, raw.clone(), EditKind::String);
        }
        if let Some(raw) = &rule.definitions.name {
            display.add("name", raw, raw.clone(), EditKind::String);
        }
        display.interpolate(
            template_start,
            inputs.source.properties.legacy_text(index, &node.type_tag),
        );
        if rule.definitions.name.is_some()
            && !display.failed.contains("name")
            && let Some(name) = display.properties.last()
            && !name.value.is_empty()
        {
            display.presentation.names.insert(index, name.value.clone());
        }
    }
    presentation
}

struct NodeRows<'a> {
    index: usize,
    node: &'a Node,
    file: &'a str,
    format: &'a str,
    properties: &'a mut Vec<Property>,
    presentation: &'a mut Presentation,
    failed: BTreeSet<String>,
}

impl NodeRows<'_> {
    fn result(&mut self, field: &str, result: Result<String, String>) -> String {
        result.unwrap_or_else(|error| {
            self.failed.insert(field.to_owned());
            self.presentation
                .diagnostics
                .push(format!("{}: {field}: {error}", self.node.path));
            "<error>".to_owned()
        })
    }

    fn add(&mut self, field: &str, raw: &str, value: String, kind: EditKind) {
        let target = EditTarget {
            kind,
            file: self.file.to_owned(),
            node: self.node.path.clone(),
            plugin: self.format.to_owned(),
            entry: String::new(),
            field: field.to_owned(),
            row_name: field.to_owned(),
            original: raw.to_owned(),
        };
        self.presentation
            .edits
            .insert((self.index, self.properties.len()), target);
        self.properties.push(Property {
            name: field.to_owned(),
            value,
            inline: true,
        });
    }

    fn interpolate(&mut self, template_start: usize, legacy_text: Option<&str>) {
        if template_start == self.properties.len() {
            return;
        }
        for (index, result) in strings::expand(
            &self.node.label,
            self.properties,
            template_start,
            legacy_text,
            &self.failed,
        ) {
            let field = self.properties[index].name.clone();
            self.properties[index].value = self.result(&field, result);
        }
    }
}

#[derive(Default)]
pub(super) struct Presentation {
    consumed: u64,
    pub(super) names: BTreeMap<usize, String>,
    pub(super) diagnostics: Vec<String>,
    pub(super) edits: EditTargets,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::views::{SourceInputs, StoredInputs};
    use ardent_core::outline::ScannedNode;

    #[test]
    fn former_text_and_current_content_are_available_to_cel_and_templates()
    -> Result<(), Box<dyn std::error::Error>> {
        let outline = Outline::build(
            "markdown",
            "notes.md",
            b"Hi",
            &[ScannedNode {
                kind: "paragraph".into(),
                label: "paragraph".into(),
                declared_name: false,
                range: 0..2,
                label_ranges: vec![],
                children: vec![],
            }],
        );
        let mut source = SourceInputs::default();
        Arc::make_mut(&mut source.rows).insert(
            1,
            vec![Property {
                name: "content".into(),
                value: "Hi".into(),
                inline: false,
            }],
        );
        Arc::make_mut(&mut source.declarations).insert((1, 0), "system.node.content".into());
        let engine = Ok(CelEngine::new(None)?);
        let mut settings = ComputedRule {
            properties: BTreeMap::from([(
                "check".into(),
                "node.properties.text == node.properties.content".into(),
            )]),
            strings: BTreeMap::new(),
            name: Some("$text $content $check".into()),
        };
        for (explicit_text, expected) in [(None, "Hi Hi true"), (Some("own"), "own Hi true")] {
            if let Some(value) = explicit_text {
                settings.strings.insert("text".into(), value.into());
            }
            let mut rules = BTreeMap::from([(
                outline.nodes[1].path.clone(),
                Rule::compile(&settings, &engine),
            )]);
            let mut display = source.rows.clone();
            let result = evaluate_document(
                Some(&mut rules),
                "markdown",
                &outline,
                Inputs {
                    properties: &source,
                    resolved: None,
                    stored: &StoredInputs::default(),
                    source_error: None,
                },
                &mut display,
                DOCUMENT_FUEL,
            );
            assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
            assert_eq!(result.names[&1], expected);
            assert_eq!(
                display[&1].iter().filter(|row| row.name == "text").count(),
                usize::from(explicit_text.is_some())
            );
        }
        Ok(())
    }

    #[test]
    fn child_positions_and_keyed_content_follow_the_refreshed_outline()
    -> Result<(), Box<dyn std::error::Error>> {
        fn entry(name: &str, children: Vec<ScannedNode>) -> ScannedNode {
            ScannedNode {
                kind: "entry".into(),
                label: name.into(),
                declared_name: true,
                range: 0..1,
                label_ranges: vec![],
                children,
            }
        }

        let engine = CelEngine::new(None)?;
        let mut position = engine.compile("children[1].name")?;
        let mut matching = engine.compile(
            "children.filter(c, c.name == node.properties['key-name']).only().properties.content",
        )?;
        let mut count = engine.compile("children.size()")?;
        let mut contents =
            engine.compile("children.filter(c, has(c.properties.content)).size()")?;
        let mut descendant_count = engine.compile("descendants.size()")?;
        let rows = BTreeMap::from([(
            0,
            vec![Property {
                name: "key-name".into(),
                value: "name".into(),
                inline: false,
            }],
        )]);
        let stored = StoredInputs::default();

        for removed in 0..=2 {
            let source_children = [
                entry("metadata", vec![entry("name", vec![])]),
                entry("name", vec![]),
                entry("last", vec![]),
            ];
            let outline =
                Outline::build("yaml", "services.yaml", b"x", &source_children[removed..]);
            let mut source = SourceInputs::default();
            for (index, node) in outline.nodes.iter().enumerate() {
                if node.name() == "name" {
                    let value = if node.path.contains('/') {
                        "nested"
                    } else {
                        "api"
                    };
                    Arc::make_mut(&mut source.rows).insert(
                        index,
                        vec![Property {
                            name: "content".into(),
                            value: value.into(),
                            inline: false,
                        }],
                    );
                    Arc::make_mut(&mut source.declarations)
                        .insert((index, 0), "system.node.content".into());
                }
                source.include_source(index, node, b"x");
            }
            let inputs = Inputs {
                properties: &source,
                resolved: Some(&rows),
                source_error: None,
                stored: &stored,
            }
            .for_outline(&outline);
            let evaluate = |program: &mut Formula| -> Result<String, String> {
                let encoded = inputs.encode(0, program.inputs(), ardent_format::CEL_INPUT_BYTES);
                let mut budget = DOCUMENT_FUEL;
                program
                    .evaluate_metered(encoded.read(&mut budget)?, &mut budget)
                    .map_err(|e| e.to_string())
            };
            if removed == 2 {
                assert!(evaluate(&mut position).is_err());
                assert!(evaluate(&mut matching).is_err_and(|err| err.contains("no matching item")));
            } else {
                assert_eq!(
                    evaluate(&mut position)?,
                    if removed == 0 { "name" } else { "last" }
                );
                assert_eq!(evaluate(&mut matching)?, "api");
            }
            assert_eq!(
                evaluate(&mut contents)?,
                if removed == 2 { "0" } else { "1" }
            );
            assert_eq!(evaluate(&mut count)?, (3 - removed).to_string());
            assert_eq!(
                evaluate(&mut descendant_count)?,
                (outline.nodes.len() - 1).to_string()
            );
        }
        for (children, message) in [
            (
                vec![entry("metadata", vec![entry("name", vec![])])],
                "no matching item",
            ),
            (
                vec![entry("name", vec![]), entry("name", vec![])],
                "ambiguous match",
            ),
        ] {
            let outline = Outline::build("yaml", "services.yaml", b"x", &children);
            let source = SourceInputs::default();
            let inputs = Inputs {
                properties: &source,
                resolved: Some(&rows),
                source_error: None,
                stored: &stored,
            }
            .for_outline(&outline);
            let encoded = inputs.encode(0, matching.inputs(), ardent_format::CEL_INPUT_BYTES);
            let mut remaining = DOCUMENT_FUEL;
            let error = matching
                .evaluate_metered(encoded.read(&mut remaining)?, &mut remaining)
                .expect_err("summary needs one direct match");
            assert!(error.to_string().contains(message), "{error}");
        }
        Ok(())
    }

    #[test]
    fn source_lookups_charge_only_the_properties_the_formula_reads()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = vec![b'x'; ardent_format::CEL_INPUT_BYTES];
        let outline = Outline::build("markdown", "notes.md", &bytes, &[]);
        let mut source = SourceInputs::default();
        source.include_source(0, &outline.nodes[0], &bytes);
        let inputs = Inputs {
            properties: &source,
            resolved: None,
            stored: &StoredInputs::default(),
            source_error: None,
        };
        let inputs = inputs.for_outline(&outline);
        let engine = CelEngine::new(None)?;
        let mut encoded = BTreeMap::new();
        let mut evaluate = |expression| {
            let mut remaining = DOCUMENT_FUEL;
            PropertyFormula {
                program: engine.compile(expression).map_err(|e| e.to_string()),
            }
            .evaluate(&mut remaining, &inputs, 0, &mut encoded)
        };
        assert_eq!(
            evaluate("node.properties['source-range']")?,
            format!("0..{}", bytes.len())
        );
        for expression in [
            "node.properties.content",
            "size(node.properties)",
            "node.properties[node.label]",
        ] {
            assert!(
                evaluate(expression).is_err_and(|error| error.contains("1 MiB")),
                "{expression}"
            );
        }
        Ok(())
    }

    #[test]
    fn document_limit_preserves_independent_names_and_resets_on_refresh()
    -> Result<(), Box<dyn std::error::Error>> {
        let engine = Ok(CelEngine::new(None)?);
        let settings = ComputedRule {
            properties: BTreeMap::from([
                ("costly".into(), "node.label".into()),
                ("small".into(), "1".into()),
            ]),
            strings: BTreeMap::new(),
            name: Some("$small".into()),
        };

        let heading = |label| ScannedNode {
            kind: "heading".into(),
            declared_name: false,
            label,
            range: 0..0,
            label_ranges: vec![],
            children: vec![],
        };
        let outline = Outline::build(
            "test",
            "file",
            b"",
            &[
                heading("before".into()),
                heading("x".repeat(40_000)),
                heading("after".into()),
            ],
        );
        let mut kinds = outline
            .nodes
            .iter()
            .skip(1)
            .map(|n| (n.path.clone(), Rule::compile(&settings, &engine)))
            .collect();
        let stored = StoredInputs::default();
        let source = SourceInputs::default();
        let evaluate = |kinds: &mut BTreeMap<String, Rule>, budget| {
            let mut rows = Arc::new(NodeProperties::new());
            let result = evaluate_document(
                Some(kinds),
                "markdown",
                &outline,
                Inputs {
                    properties: &source,
                    resolved: None,
                    stored: &stored,
                    source_error: None,
                },
                &mut rows,
                budget,
            );
            (result, rows)
        };
        let (limited, rows) = evaluate(&mut kinds, 500_000);
        assert_eq!(limited.names.len(), 3, "{:?}", limited.diagnostics);
        assert!(rows[&1].iter().any(|p| p.name == "costly"));
        assert!(
            rows[&2]
                .iter()
                .any(|p| p.name == "costly" && p.value == "<error>")
        );
        assert!(
            rows[&3]
                .iter()
                .any(|p| p.name == "costly" && p.value == "after")
        );
        assert!(
            limited
                .diagnostics
                .iter()
                .any(|e| e.contains("costly:") && e.contains("limit"))
        );
        let (fresh, rows) = evaluate(&mut kinds, DOCUMENT_FUEL);
        assert!(fresh.diagnostics.is_empty(), "{:?}", fresh.diagnostics);
        assert!(
            rows[&3]
                .iter()
                .any(|p| p.name == "costly" && p.value == "after")
        );
        Ok(())
    }
}
