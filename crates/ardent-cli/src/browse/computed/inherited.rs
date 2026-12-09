use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use ardent_core::config::NameTemplate;
use ardent_core::outline;
use ardent_core::properties::Property;
use ardent_core::tags::{PropertyExpression, TagDefinitions};
use ardent_format::CelEngine;
use ardent_tui::Document;

use super::inputs::{DocumentInputs, Projected};
use super::{Inputs, PropertyFormula, Rules, strings};
use crate::sync::views::{SourceInputs, StoredInputs};

const LABEL: &str = "system.node.label";
const ITEM_LABEL: &str = "utils.li.item-label";

struct Field {
    row: usize,
    name: String,
    declaration: String,
    expression: PropertyExpression,
    scope: Arc<BTreeMap<String, String>>,
}

#[derive(Default)]
struct Plan {
    fields: BTreeMap<usize, Vec<Field>>,
    positions: BTreeMap<usize, usize>,
    expressions: BTreeMap<String, usize>,
}

impl Plan {
    fn supplied_scalar(&self, doc: &Document, index: usize, row: usize) -> bool {
        if self
            .fields
            .get(&index)
            .is_some_and(|fields| fields.binary_search_by_key(&row, |field| field.row).is_ok())
        {
            return false;
        }
        let position = (index, row);
        let Some(key) = doc.declarations.get(&position) else {
            return false;
        };
        let key = doc.view_declarations.get(key).unwrap_or(key);
        let field = &doc.properties[&index][row];
        (!field.value.is_empty() || doc.empty_strings.contains(&position))
            && !key.contains(".@computed.")
            && !doc
                .property_definitions
                .get(key)
                .and_then(|d| d.kind())
                .is_some_and(|kind| kind.item_type().is_some())
    }

    fn evaluate(
        &self,
        document: &Document,
        source: Inputs<'_>,
        programs: &mut BTreeMap<String, PropertyFormula>,
        fuel: &mut Fuel,
    ) -> BTreeMap<usize, Results> {
        let supplied_scalar = |index, row| self.supplied_scalar(document, index, row);
        let mut inputs = source.for_outline(&document.outline);
        if fuel.formulas > 0 {
            inputs.projected = Some(Projected {
                rows: &document.properties,
                declarations: &document.declarations,
                view_declarations: &document.view_declarations,
                supplied_scalar: &supplied_scalar,
            });
        }
        // Descendants precede parents so a child fact can include its own computed properties.
        self.fields
            .iter()
            .rev()
            .map(|(&index, fields)| {
                let results = evaluate_node(
                    document,
                    index,
                    fields,
                    self.positions.get(&index).copied(),
                    &mut inputs,
                    programs,
                    fuel,
                );
                (index, results)
            })
            .collect()
    }

    fn collect(document: &mut Document) -> Self {
        let mut plan = Self::default();
        let mut prototypes = BTreeMap::new();
        let mut positions = BTreeMap::new();
        let mut scopes = BTreeMap::new();
        for (index, node) in document.outline.nodes.iter().enumerate() {
            let tags = document.tags.get(&index).map_or(&[][..], Vec::as_slice);
            let expressions = prototypes.entry((&node.type_tag, tags)).or_insert_with(|| {
                document
                    .tag_definitions
                    .presentation_sources(&node.type_tag, tags)
            });
            let sources = match expressions {
                Ok(value) => value,
                Err(error) => {
                    document.diagnostics.push(format!("{}: {error}", node.path));
                    continue;
                }
            };
            for ((_, row), key) in document
                .declarations
                .range((index, 0)..=(index, usize::MAX))
            {
                let key = document.view_declarations.get(key).unwrap_or(key);
                if key != LABEL && !sources.contains(key) {
                    continue;
                }
                let Some(field) = document
                    .properties
                    .get(&index)
                    .and_then(|fields| fields.get(*row))
                else {
                    continue;
                };
                let supplied =
                    !field.value.is_empty() || document.empty_strings.contains(&(index, *row));
                let Some((expression, author)) =
                    sources.for_field(key, supplied.then_some(field.value.as_str()))
                else {
                    continue;
                };
                match &expression {
                    PropertyExpression::Formula(text) => {
                        *plan.expressions.entry(text.clone()).or_default() += 1;
                    }
                    PropertyExpression::ListPosition => {
                        plan.positions.entry(index).or_insert_with(|| {
                            let count = positions
                                .entry(outline::parent_path(&node.path))
                                .or_insert(0);
                            *count += 1;
                            *count
                        });
                    }
                    PropertyExpression::Template(_) => {}
                }
                let owner = author.unwrap_or(&node.type_tag);
                let scope = scopes
                    .entry(owner.to_owned())
                    .or_insert_with(|| Arc::new(scope_keys(&document.tag_definitions, owner)));
                plan.fields.entry(index).or_default().push(Field {
                    scope: Arc::clone(scope),
                    row: *row,
                    name: field.name.clone(),
                    declaration: key.clone(),
                    expression,
                });
            }
        }
        plan
    }
}

fn scope_keys(definitions: &TagDefinitions, owner: &str) -> BTreeMap<String, String> {
    let keys = definitions.property_keys(owner, &[]).unwrap_or_default();
    let mut members: BTreeMap<String, String> = BTreeMap::new();
    for key in keys {
        if let Some((_, short)) = key.rsplit_once('.') {
            members
                .entry(short.to_owned())
                .and_modify(|id| id.clear())
                .or_insert(key);
        }
    }
    for key in definitions.declared_property_keys(owner) {
        if let Some((_, short)) = key.rsplit_once('.') {
            members.insert(short.to_owned(), key);
        }
    }
    members
        .entry("content".into())
        .or_insert_with(|| "system.node.content".into());
    members.insert("name".into(), "system.root.name".into());
    members
}

fn bound<'a>(scope: &'a BTreeMap<String, String>, name: &'a str) -> &'a str {
    scope.get(name).map_or(name, String::as_str)
}

impl Rules {
    pub(in crate::browse) fn present_tags(
        &mut self,
        document: &mut Document,
        format: &str,
        source: &SourceInputs,
        stored: &StoredInputs,
        source_error: Option<&str>,
    ) {
        let plan = Plan::collect(document);
        let mut fuel = self.prepare_tag_formulas(&plan);
        let inputs = Inputs {
            properties: source,
            resolved: None,
            stored,
            source_error,
        };
        let mut outputs = plan.evaluate(document, inputs, &mut self.tag_programs, &mut fuel);
        for (index, fields) in plan.fields {
            let exact = self
                .settings
                .get(format)
                .and_then(|rules| rules.get(&document.outline.nodes[index].path))
                .is_some_and(|rule| rule.name.is_some());
            if let Some(results) = outputs.remove(&index) {
                publish(document, index, fields, results, exact);
            }
        }
    }

    fn prepare_tag_formulas(&mut self, plan: &Plan) -> Fuel {
        self.tag_programs
            .retain(|text, _| plan.expressions.contains_key(text));
        let mut fuel = Fuel {
            remaining: self.tag_budget,
            formulas: 0,
            properties: Some(BTreeSet::new()),
        };
        for (text, uses) in &plan.expressions {
            let program = self.tag_programs.entry(text.clone()).or_insert_with(|| {
                let engine = self.engine.get_or_insert_with(|| {
                    CelEngine::new(self.cache_dir.as_deref()).map_err(|e| e.to_string())
                });
                PropertyFormula {
                    program: engine
                        .as_ref()
                        .map_err(Clone::clone)
                        .and_then(|engine| engine.compile(text).map_err(|e| e.to_string())),
                }
            });
            if let Ok(program) = &program.program {
                fuel.formulas += uses;
                let inputs = program.inputs();
                for scope in [&inputs.node, &inputs.children, &inputs.descendants]
                    .into_iter()
                    .flatten()
                {
                    match &scope.properties {
                        Some(names) => {
                            if let Some(properties) = &mut fuel.properties {
                                properties.extend(names.iter().cloned());
                            }
                        }
                        None => fuel.properties = None,
                    }
                }
            }
        }
        fuel
    }
}

type Results = BTreeMap<usize, Result<String, String>>;

enum Expression<'a> {
    Position,
    Template(Result<NameTemplate, String>),
    Formula(&'a str),
}

impl<'a> Expression<'a> {
    fn new(field: &'a Field) -> Self {
        match &field.expression {
            PropertyExpression::Template(text) => {
                Self::Template(NameTemplate::parse(text).map_err(|e| e.to_string()))
            }
            PropertyExpression::ListPosition => Self::Position,
            PropertyExpression::Formula(text) => Self::Formula(text),
        }
    }

    fn reads_dynamic_properties(&self, programs: &BTreeMap<String, PropertyFormula>) -> bool {
        let Self::Formula(text) = self else {
            return false;
        };
        programs
            .get(*text)
            .and_then(|p| p.program.as_ref().ok())
            .and_then(|p| p.inputs().node.as_ref())
            .is_some_and(|node| node.properties.is_none())
    }
    fn dependencies(
        &self,
        programs: &BTreeMap<String, PropertyFormula>,
        names: &BTreeMap<&str, usize>,
        scope: &BTreeMap<String, String>,
    ) -> Vec<usize> {
        match self {
            Self::Template(Ok(template)) => template
                .references()
                .filter_map(|key| names.get(bound(scope, key)).copied())
                .collect(),
            Self::Formula(text) => programs
                .get(*text)
                .and_then(|p| p.program.as_ref().ok())
                .and_then(|p| p.inputs().node.as_ref()?.properties.as_deref())
                .unwrap_or_default()
                .iter()
                .filter_map(|key| names.get(bound(scope, key)).copied())
                .collect(),
            _ => Vec::new(),
        }
    }
}

struct NodeValues<'a> {
    ordinary: &'a str,
    values: BTreeMap<&'a str, Cow<'a, str>>,
}

impl<'a> NodeValues<'a> {
    fn gather(
        doc: &'a Document,
        index: usize,
        by_name: &BTreeMap<&str, usize>,
        legacy_text: Option<&'a str>,
    ) -> Self {
        let node = &doc.outline.nodes[index];
        let mut values = BTreeMap::new();
        let rows = &doc.properties[&index];
        for (row, value) in rows.iter().enumerate() {
            if by_name.contains_key(value.name.as_str())
                || (value.value.is_empty() && !doc.empty_strings.contains(&(index, row)))
            {
                continue;
            }
            if let Some(key) = doc.declarations.get(&(index, row)) {
                let key = doc.view_declarations.get(key).unwrap_or(key);
                if key.contains(".@computed.") {
                    continue;
                }
                values.insert(key.as_str(), Cow::Borrowed(value.value.as_str()));
            }
            values.insert(value.name.as_str(), Cow::Borrowed(value.value.as_str()));
        }
        values
            .entry("system.root.name")
            .or_insert(Cow::Borrowed(node.name()));
        if let Some(text) = legacy_text {
            values.entry("text").or_insert(Cow::Borrowed(text));
        }
        Self {
            ordinary: &node.label,
            values,
        }
    }

    fn template(
        &self,
        parsed: &Result<NameTemplate, String>,
        scope: &BTreeMap<String, String>,
    ) -> Result<String, String> {
        let template = parsed.as_ref().map_err(Clone::clone)?;
        template
            .render_with(self.ordinary, |key| {
                self.values.get(bound(scope, key)).map(Cow::as_ref)
            })
            .map_err(|error| error.to_string())
    }
}

struct Fuel {
    remaining: u64,
    formulas: usize,
    properties: Option<BTreeSet<String>>,
}

impl Fuel {
    fn evaluate(
        &mut self,
        formula: &mut PropertyFormula,
        inputs: &DocumentInputs<'_>,
        index: usize,
    ) -> Result<String, String> {
        formula.program.as_ref().map_err(Clone::clone)?;
        let allowance = self.remaining / self.formulas.max(1) as u64;
        self.formulas = self.formulas.saturating_sub(1);
        let mut remaining = allowance;
        let result = formula.evaluate(&mut remaining, inputs, index, &mut BTreeMap::new());
        self.remaining -= allowance - remaining;
        result
    }
}

fn evaluate_node(
    doc: &Document,
    index: usize,
    fields: &[Field],
    position: Option<usize>,
    inputs: &mut DocumentInputs<'_>,
    programs: &mut BTreeMap<String, PropertyFormula>,
    fuel: &mut Fuel,
) -> Results {
    let node = &doc.outline.nodes[index];
    let by_name: BTreeMap<_, _> = fields
        .iter()
        .enumerate()
        .flat_map(|(i, f)| [(f.name.as_str(), i), (f.declaration.as_str(), i)])
        .collect();
    let mut values = NodeValues::gather(
        doc,
        index,
        &by_name,
        inputs.source.properties.legacy_text(index, &node.type_tag),
    );
    let expressions: Vec<_> = fields.iter().map(Expression::new).collect();
    let dependencies: Vec<_> = expressions
        .iter()
        .zip(fields)
        .map(|(e, f)| e.dependencies(programs, &by_name, &f.scope))
        .collect();
    let dynamic: BTreeSet<_> = expressions
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.reads_dynamic_properties(programs).then_some(i))
        .collect();
    let (ordered, _) = strings::dependency_order(&dependencies, &dynamic);
    let mut ready = VecDeque::from(ordered);
    let mut waiting = vec![Vec::new(); fields.len()];
    let mut results = Results::new();
    while let Some(i) = ready.pop_front() {
        if let Some(&prerequisite) = dependencies[i]
            .iter()
            .find(|&&j| !results.contains_key(&fields[j].row))
        {
            waiting[prerequisite].push(i);
            continue;
        }
        let field = &fields[i];
        inputs.scope = Some(Arc::clone(&field.scope));
        let result = match &expressions[i] {
            Expression::Position => position
                .map(|n| n.to_string())
                .ok_or_else(|| "missing list position".to_owned()),
            Expression::Template(template) => values.template(template, &field.scope),
            Expression::Formula(text) => programs
                .get_mut(*text)
                .ok_or_else(|| "missing compiled formula".to_owned())
                .and_then(|formula| fuel.evaluate(formula, inputs, index)),
        };
        // The guest preserves CEL's NoSuchKey diagnostic. Only wait for keys that this
        // node actually computes, then pay for a fresh evaluation with the updated value.
        if dynamic.contains(&i)
            && let Err(error) = &result
            && let Some(prerequisite) = error
                .strip_prefix("No such key: ")
                .and_then(|key| by_name.get(bound(&field.scope, key)))
            && !results.contains_key(&fields[*prerequisite].row)
        {
            fuel.formulas += 1;
            waiting[*prerequisite].push(i);
            continue;
        }
        let result = result.and_then(|value| validate_result(doc, field, value));
        if let Ok(value) = &result {
            values
                .values
                .insert(&field.declaration, Cow::Owned(value.clone()));
            if field.name != field.declaration {
                values.values.insert(&field.name, Cow::Owned(value.clone()));
            }
            if fuel.formulas > 0
                && fuel.properties.as_ref().is_none_or(|keys| {
                    keys.contains(&field.name)
                        || keys.contains(&field.declaration)
                        || field
                            .declaration
                            .rsplit_once('.')
                            .is_some_and(|(_, short)| keys.contains(short))
                })
            {
                inputs
                    .resolved
                    .to_mut()
                    .entry(index)
                    .or_default()
                    .push(Property {
                        name: field.declaration.clone(),
                        value: value.clone(),
                        inline: false,
                    });
            }
        }
        results.insert(field.row, result);
        ready.extend(waiting[i].drain(..));
    }
    for field in fields {
        results
            .entry(field.row)
            .or_insert_with(|| Err("cyclic property reference".to_owned()));
    }
    results
}

fn validate_result(doc: &Document, field: &Field, value: String) -> Result<String, String> {
    let definition = doc
        .property_definitions
        .get(&field.declaration)
        .ok_or_else(|| format!("missing property declaration {}", field.declaration))?;
    let Some(kind) = definition.kind().filter(|kind| kind.item_type().is_none()) else {
        return Err(format!(
            "unsupported computed result type {}",
            definition.value_type
        ));
    };
    if definition.target_tag.is_some() {
        return Err(
            "computed references with a target-tag constraint require target resolution".to_owned(),
        );
    }
    if definition.parse(&value).is_some() {
        Ok(value)
    } else if definition.required && value.is_empty() {
        Err("a value is required".to_owned())
    } else if definition.allowed_values.is_some() && kind.parse(&value).is_some() {
        Err("result is outside the declaration's allowed values".to_owned())
    } else {
        Err(format!("result does not satisfy {kind}"))
    }
}

fn publish(
    doc: &mut Document,
    index: usize,
    fields: Vec<Field>,
    mut results: Results,
    exact: bool,
) {
    let Some(rows) = Arc::make_mut(&mut doc.properties).get_mut(&index) else {
        return;
    };
    let mut label = None;
    let mut item_label = None;
    for field in fields {
        let Some(result) = results.remove(&field.row) else {
            continue;
        };
        let row = &mut rows[field.row];
        if field.declaration == LABEL {
            label = Some(result.as_ref().ok().cloned());
        } else if field.declaration == ITEM_LABEL {
            item_label = result.as_ref().ok().cloned();
        }
        doc.empty_strings.remove(&(index, field.row));
        row.value = match result {
            Ok(value) => {
                if value.is_empty() {
                    doc.empty_strings.insert((index, field.row));
                }
                value
            }
            Err(error) => {
                doc.diagnostics.push(format!(
                    "{}: {}: {error}",
                    doc.outline.nodes[index].path, field.declaration
                ));
                format!("<error: {error}>")
            }
        };
    }
    if exact {
        return;
    }
    if let Some(name) = label
        .and_then(|value| value.or(item_label))
        .filter(|name| !name.is_empty())
    {
        doc.names.insert(index, name);
    }
}
