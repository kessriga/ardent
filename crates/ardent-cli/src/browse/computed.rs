//! Evaluate a project's rules at document load, before the browser renders or edits any rows.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::config::{ComputedRule, ComputedRules, NameTemplate, NameTemplateError};
use ardent_core::outline::Outline;
use ardent_core::properties::{NodeProperties, Property};
use ardent_format::{CelEngine, Formula, FormulaInputs};

mod inputs;
pub(super) use inputs::Inputs;

// Divide each document load's fuel among its active formulas so a costly property cannot starve its peers.
const DOCUMENT_FUEL: u64 = 240_000_000;

#[derive(Default)]
pub(super) struct Rules {
    settings: ComputedRules,
    engine: Option<Result<CelEngine, String>>,
    cache_dir: Option<PathBuf>,
    formats: BTreeMap<String, BTreeMap<String, Rule>>,
}

struct Rule {
    properties: BTreeMap<String, PropertyFormula>,
    name: Option<Result<NameTemplate, NameTemplateError>>,
}

struct PropertyFormula {
    program: Result<Formula, String>,
    remaining: u64,
}

impl PropertyFormula {
    fn evaluate(
        &mut self,
        inputs: &Inputs<'_>,
        outline: &Outline,
        index: usize,
        encoded: &mut BTreeMap<(FormulaInputs, usize), inputs::Encoded>,
    ) -> Result<String, String> {
        let program = self.program.as_mut().map_err(|error| {
            // A compile error is the same for every matching node.
            self.remaining = 0;
            error.clone()
        })?;
        let needs = program.inputs();
        let limit = inputs::byte_limit(self.remaining);
        let json = encoded
            .entry((needs.clone(), limit))
            .or_insert_with(|| inputs.encode(outline, index, needs, limit))
            .read(&mut self.remaining)?;
        program
            .evaluate_metered(json, &mut self.remaining)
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
                (
                    name.clone(),
                    PropertyFormula {
                        program: formula,
                        remaining: 0,
                    },
                )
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
        let Some(kinds) = self.formats.get_mut(format) else {
            return Presentation::default();
        };
        evaluate_document(kinds, outline, inputs, rows, DOCUMENT_FUEL)
    }
}

fn evaluate_document(
    kinds: &mut BTreeMap<String, Rule>,
    outline: &Outline,
    inputs: Inputs<'_>,
    rows: &mut Arc<NodeProperties>,
    budget: u64,
) -> Presentation {
    let mut presentation = Presentation::default();
    reset_budgets(kinds, outline, budget);
    for (index, node) in outline.nodes.iter().enumerate() {
        let Some(rule) = kinds.get_mut(&node.kind) else {
            continue;
        };
        let mut values = BTreeMap::new();
        let mut encoded = BTreeMap::new();
        for (name, formula) in &mut rule.properties {
            if formula.remaining == 0 {
                continue;
            }
            let result = formula.evaluate(&inputs, outline, index, &mut encoded);
            if formula.remaining == 0 && formula.program.is_ok() {
                presentation.diagnostics.push(format!(
                    "{}: {name}: document work limit reached for {}; later values omitted",
                    node.path, node.kind
                ));
            }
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
                Err(NameTemplateError::MissingProperty(name))
                    if rule
                        .properties
                        .get(&name)
                        .is_some_and(|formula| formula.remaining == 0) => {}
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

fn reset_budgets(kinds: &mut BTreeMap<String, Rule>, outline: &Outline, budget: u64) {
    let active_kinds: BTreeSet<_> = outline
        .nodes
        .iter()
        .map(|node| node.kind.as_str())
        .collect();
    let formulas = kinds
        .iter()
        .filter(|(kind, _)| active_kinds.contains(kind.as_str()))
        .flat_map(|(_, rule)| rule.properties.values())
        .filter(|p| p.program.is_ok())
        .count();
    let allowance = budget / formulas.max(1) as u64;
    for rule in kinds.values_mut() {
        for formula in rule.properties.values_mut() {
            formula.remaining = allowance;
        }
    }
}

#[derive(Default)]
pub(super) struct Presentation {
    pub(super) names: BTreeMap<usize, String>,
    pub(super) diagnostics: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::views::StoredInputs;
    use ardent_core::outline::ScannedNode;

    #[test]
    fn document_limit_preserves_independent_names_and_resets_on_refresh()
    -> Result<(), Box<dyn std::error::Error>> {
        let engine = Ok(CelEngine::new(None)?);
        let settings = ComputedRule {
            properties: BTreeMap::from([
                ("costly".into(), "node.label".into()),
                ("small".into(), "1".into()),
            ]),
            name: Some("$small".into()),
        };
        let mut kinds = BTreeMap::from([("heading".into(), Rule::compile(&settings, &engine))]);
        let heading = |label| ScannedNode {
            kind: "heading".into(),
            label,
            range: 0..0,
            label_ranges: vec![],
            children: vec![],
        };
        let outline = Outline::build(
            "file",
            b"",
            &[
                heading("before".into()),
                heading("x".repeat(40_000)),
                heading("after".into()),
            ],
        );
        let stored = StoredInputs::default();
        let source = NodeProperties::new();
        let evaluate = |kinds: &mut BTreeMap<String, Rule>, budget| {
            let mut rows = Arc::new(NodeProperties::new());
            let result = evaluate_document(
                kinds,
                &outline,
                Inputs {
                    properties: &source,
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
        assert!(rows[&3].iter().all(|p| p.name != "costly"));
        assert!(
            limited
                .diagnostics
                .iter()
                .any(|e| e.contains("costly: document work limit"))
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
