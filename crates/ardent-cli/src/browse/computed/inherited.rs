use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use ardent_core::config::NameTemplate;
use ardent_core::outline;
use ardent_core::project_tags::TagResults;
use ardent_core::properties::Property;
use ardent_core::tags::{
    AssignmentError, Members, PropertyDefinition, PropertyExpression, ROOT, RequiredValueError,
    RequirementError, SOURCE_RANGE, TagDefinitions, ValueType,
};
use ardent_core::view::ViewEntry;
use ardent_format::{CelEngine, Formula, NodeFunctions};
use ardent_tui::Document;

use super::inputs::{self, DocumentInputs, Projected};
use super::{DOCUMENT_FUEL, Inputs, Rules};
use crate::sync::views::SourceInputs;

const LABEL: &str = "system.node.label";
const ITEM_LABEL: &str = "utils.li.item-label";

struct Field {
    row: usize,
    name: String,
    declaration: String,
    expression: PropertyExpression,
    legacy_computed: bool,
    scope: Arc<BTreeMap<String, String>>,
}

struct TagField {
    key: String,
    definition: PropertyDefinition,
    text: String,
    receivers: Vec<String>,
}

#[derive(Default)]
struct Plan {
    tags: Vec<TagField>,
    fields: BTreeMap<usize, Vec<Field>>,
    positions: BTreeMap<usize, usize>,
    expressions: BTreeMap<String, usize>,
}

pub(crate) fn tag_results(defs: &TagDefinitions, report: &crate::sync::Report) -> TagResults {
    let mut rules = Rules::default();
    rules.set_cache_dir(report.compilation_dir.as_deref());
    rules.set_values(report.values.clone());
    let mut plan = Plan::default();
    plan.include_tags(defs);
    let mut fuel = rules.prepare_tag_formulas(&plan);
    plan.evaluate_tags(defs, &mut rules.programs, &mut fuel)
}

impl Plan {
    fn include_tags(&mut self, defs: &TagDefinitions) {
        for (owner, key, definition, text) in defs.project_formulas() {
            let receivers: Vec<_> = defs
                .tag_names()
                .filter(|id| *id == owner || defs.matches_tag(id, &[], owner))
                .map(str::to_owned)
                .collect();
            *self.expressions.entry(text.clone()).or_default() += receivers.len();
            self.tags.push(TagField {
                key,
                definition,
                text,
                receivers,
            });
        }
    }

    fn evaluate_tags(
        &self,
        defs: &TagDefinitions,
        programs: &mut Programs,
        fuel: &mut Fuel,
    ) -> TagResults {
        let mut results = TagResults::new();
        for TagField {
            key,
            definition,
            text,
            receivers,
        } in &self.tags
        {
            let Some(kind) = definition.kind() else {
                continue;
            };
            for receiver in receivers {
                let result = programs
                    .get_mut(text)
                    .ok_or_else(|| "missing compiled formula".to_owned())
                    .and_then(|formula| {
                        fuel.run(formula, kind, |_, limit| {
                            let local = defs
                                .local_tag_field_value(receiver, key)
                                .cloned()
                                .map(|value| Some(value.into()))
                                .or_else(|| {
                                    defs.owned_empty_tag_fields(receiver)?
                                        .contains(key)
                                        .then_some(None)
                                });
                            inputs::Encoded::tag(
                                inputs::property(defs, receiver, &[], key, kind, local.as_ref()),
                                limit,
                            )
                        })
                    })
                    .map_err(RequiredValueError::Invalid)
                    .and_then(|value| {
                        let definition =
                            defs.property_for(receiver, &[], key).ok_or_else(|| {
                                RequiredValueError::Invalid(format!(
                                    "missing property declaration {key}"
                                ))
                            })?;
                        if value.is_none() && definition.required {
                            return Err(RequiredValueError::Missing);
                        }
                        validate_result(&definition, value).map_err(RequiredValueError::Invalid)
                    });
                results
                    .entry(receiver.clone())
                    .or_default()
                    .insert(key.clone(), result);
            }
        }
        results
    }

    fn supplied_scalar(&self, doc: &Document, index: usize, row: usize) -> bool {
        if self
            .fields
            .get(&index)
            .is_some_and(|fields| fields.binary_search_by_key(&row, |field| field.row).is_ok())
        {
            return false;
        }
        let position = (index, row);
        let field = &doc.properties[&index][row];
        !field.value.is_empty() || doc.empty_strings.contains(&position)
    }

    fn evaluate(
        &self,
        document: &Document,
        source: Inputs<'_>,
        programs: &mut Programs,
        fuel: &mut Fuel,
    ) -> BTreeMap<usize, Results> {
        let supplied_scalar = |index, row| self.supplied_scalar(document, index, row);
        let mut inputs = source.for_outline(&document.outline);
        if fuel.formulas > 0 {
            inputs.projected = Some(Projected {
                tags: &document.tag_definitions,
                assigned_tags: &document.tags,
                typed_scalars: true,
                failed: None,
                definitions: &document.property_definitions,
                list_positions: &self.positions,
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
                let results = evaluate_node(document, index, fields, &mut inputs, programs, fuel);
                (index, results)
            })
            .collect()
    }

    fn collect(document: &mut Document, source: &SourceInputs) -> Self {
        let mut plan = Self::default();
        let mut prototypes = BTreeMap::new();
        let mut positions = BTreeMap::new();
        let mut scopes = BTreeMap::new();
        for (index, node) in document.outline.nodes.iter().enumerate() {
            let tags = document.tags.get(&index).map_or(&[][..], Vec::as_slice);
            let (expressions, list_item) =
                prototypes.entry((&node.type_tag, tags)).or_insert_with(|| {
                    let definitions = &document.tag_definitions;
                    (
                        definitions.presentation_sources(&node.type_tag, tags),
                        definitions.matches_tag(&node.type_tag, tags, "utils.li"),
                    )
                });
            let sources = match expressions {
                Ok(value) => value,
                Err(error) => {
                    document.diagnostics.push(format!("{}: {error}", node.path));
                    continue;
                }
            };
            if *list_item {
                let position = positions
                    .entry(outline::parent_path(&node.path))
                    .or_insert(0);
                *position += 1;
                plan.positions.insert(index, *position);
            }
            for ((_, row), key) in document
                .declarations
                .range((index, 0)..=(index, usize::MAX))
            {
                let key = document.view_declarations.get(key).unwrap_or(key);
                let custom = document
                    .property_definitions
                    .get(key)
                    .and_then(|definition| document.tag_definitions.custom_formula(definition));
                if key != LABEL && !sources.contains(key) && custom.is_none() {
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
                let Some((expression, author)) = sources
                    .for_field(key, supplied.then_some(field.value.as_str()))
                    .or_else(|| {
                        custom.map(|text| {
                            (
                                PropertyExpression::Formula(text.into()),
                                key.rsplit_once('.').map(|(owner, _)| owner),
                            )
                        })
                    })
                else {
                    continue;
                };
                // The source reader already evaluated this intrinsic for every node. Reuse its
                // exact result so one shared property cannot exhaust the document formula budget.
                if key == SOURCE_RANGE
                    && matches!(&expression, PropertyExpression::Formula(text) if text == "sourceRange(node)")
                {
                    let span = inputs::source_range(source, index).unwrap_or_default();
                    if span != field.value
                        && let Some(field) = Arc::make_mut(&mut document.properties)
                            .get_mut(&index)
                            .and_then(|rows| rows.get_mut(*row))
                    {
                        span.clone_into(&mut field.value);
                    }
                    document.empty_strings.remove(&(index, *row));
                    document.expressions.insert((index, *row), expression);
                    continue;
                }
                match &expression {
                    PropertyExpression::Formula(text) => {
                        *plan.expressions.entry(text.clone()).or_default() += 1;
                    }
                    PropertyExpression::ConditionalTemplate { when, .. } => {
                        *plan.expressions.entry(predicate_program(when)).or_default() += 1;
                    }
                    PropertyExpression::Template(_) => {}
                }
                let owner = author.unwrap_or(&node.type_tag);
                let scope = scopes.entry(owner.to_owned()).or_insert_with(|| {
                    let defs = &document.tag_definitions;
                    let local = owner
                        .strip_prefix("@self:")
                        .and_then(|id| document.local_members.get(id));
                    Arc::new(match local {
                        Some((_, members)) => {
                            local_scope(defs, &node.type_tag, tags, owner, members)
                        }
                        None => scope_keys(defs, owner, &[]),
                    })
                });
                plan.fields.entry(index).or_default().push(Field {
                    scope: Arc::clone(scope),
                    legacy_computed: sources.contains(key),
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

pub(crate) fn validate_requirements(
    defs: &TagDefinitions,
    report: &crate::sync::Report,
) -> Result<(), String> {
    super::predicates::validate_declarations(defs, report)?;
    validate_receivers(
        defs,
        report,
        defs.tag_names().map(|name| (name, &[][..], None)),
    )
    .map(drop)
}

impl Rules {
    pub(super) fn load_signatures<'a>(
        &mut self,
        report: &'a crate::sync::Report,
        text: &str,
        loaded: &mut BTreeSet<&'a str>,
    ) -> Result<(), String> {
        for plugin in &report.browse_formats {
            if text.contains(&plugin.name.replace('-', "_")) && loaded.insert(&plugin.name) {
                self.signatures.extend(
                    NodeFunctions::declared_signatures(plugin)
                        .map_err(|error| error.to_string())?,
                );
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_receivers<'a>(
    defs: &TagDefinitions,
    report: &crate::sync::Report,
    receivers: impl IntoIterator<Item = (&'a str, &'a [String], Option<&'a ViewEntry>)>,
) -> Result<BTreeMap<String, usize>, String> {
    let mut rules = Rules::default();
    rules.set_values(report.values.clone());
    rules.set_cache_dir(report.compilation_dir.as_deref());
    let mut plan = Plan::default();
    let mut loaded = BTreeSet::new();
    let mut reads = |scope: BTreeMap<String, String>,
                     expression: &PropertyExpression|
     -> Result<Vec<String>, String> {
        let mut keys = BTreeSet::new();
        let program = match expression {
            PropertyExpression::Formula(text) => Some(text.clone()),
            PropertyExpression::Template(template)
            | PropertyExpression::ConditionalTemplate { template, .. } => {
                let parsed = NameTemplate::parse(template).map_err(|e| e.to_string())?;
                keys.extend(parsed.references().map(str::to_owned));
                match expression {
                    PropertyExpression::ConditionalTemplate { when, .. } => {
                        Some(predicate_program(when))
                    }
                    _ => None,
                }
            }
        };
        if let Some(text) = program {
            if !rules.programs.contains_key(&text) {
                rules.load_signatures(report, &text, &mut loaded)?;
                plan.expressions.insert(text.clone(), 1);
                rules.prepare_tag_formulas(&plan);
            }
            let inputs = rules
                .programs
                .get(&text)
                .ok_or("missing formula")?
                .as_ref()
                .map_err(Clone::clone)?
                .inputs();
            if let Some(node) = &inputs.node {
                keys.extend(
                    node.properties
                        .as_ref()
                        .ok_or("cannot guarantee a dynamic property read")?
                        .iter()
                        .cloned(),
                );
            }
            for other in [&inputs.children, &inputs.descendants]
                .into_iter()
                .flatten()
            {
                if other
                    .properties
                    .as_ref()
                    .is_none_or(|names| !names.is_empty())
                {
                    return Err("cannot guarantee a property on every child or descendant".into());
                }
            }
        }
        keys.iter()
            .map(|name| {
                let key = bound(&scope, name);
                if key.is_empty() {
                    Err(format!("ambiguous property {name}"))
                } else {
                    Ok(key.to_owned())
                }
            })
            .collect()
    };
    let mut depths = BTreeMap::new();
    for (base, tags, entry) in receivers {
        let dependencies = |owner: &str, expression: &PropertyExpression| {
            let scope = if owner == "@self"
                && let Some(entry) = entry
            {
                local_scope(defs, base, tags, owner, &entry.properties)
            } else {
                scope_keys(defs, owner, &[])
            };
            reads(scope, expression)
        };
        match defs.check_required_formulas(base, tags, entry, dependencies) {
            Ok(order) => {
                for (key, level) in order {
                    let depth = depths.entry(key).or_insert(0);
                    *depth = (*depth).max(level);
                }
            }
            Err(RequirementError::Resolution {
                source: AssignmentError::UnavailableTag(_),
                ..
            }) if tags.is_empty() && entry.is_none() => {}
            Err(error) => {
                return Err(match entry {
                    Some(entry) => format!("{}: {error}", entry.anchor.link.path),
                    None => error.to_string(),
                });
            }
        }
    }
    Ok(depths)
}

fn local_scope(
    defs: &TagDefinitions,
    base: &str,
    tags: &[String],
    owner: &str,
    members: &Members,
) -> BTreeMap<String, String> {
    let base = if defs.contains_tag(base) { base } else { ROOT };
    let mut scope = scope_keys(defs, base, tags);
    for name in members.keys() {
        let key = format!("{owner}.{name}");
        scope.insert(name.clone(), key.clone());
        scope.insert(format!("@self.{name}"), key);
    }
    scope
}

pub(super) fn scope_keys(
    definitions: &TagDefinitions,
    owner: &str,
    tags: &[String],
) -> BTreeMap<String, String> {
    let keys = definitions.property_keys(owner, tags).unwrap_or_default();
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
        receiver: &mut super::predicates::ReceiverInputs,
        restore: Option<(usize, usize)>,
    ) -> Result<(), String> {
        let mut plan = Plan::collect(document, &receiver.source);
        plan.include_tags(&document.tag_definitions);
        let signatures = receiver
            .functions
            .as_ref()
            .map(|f| f.signatures())
            .unwrap_or_default();
        if self.signatures != signatures {
            self.programs.clear();
            self.signatures = signatures;
        } else if !self.programs.is_empty() {
            self.retain_programs(&plan, &document.tag_definitions);
        }
        let mut fuel = self.prepare_tag_formulas(&plan);
        document.tag_results =
            plan.evaluate_tags(&document.tag_definitions, &mut self.programs, &mut fuel);
        fuel.functions = receiver.functions.clone();
        let inputs = receiver.inputs();
        let mut outputs = plan.evaluate(document, inputs, &mut self.programs, &mut fuel);
        if let Some((node, row)) = restore {
            let key = document
                .declarations
                .get(&(node, row))
                .ok_or("missing property declaration")?;
            if let Some(result) = outputs.get(&node).and_then(|results| results.get(&row)) {
                let value = result.as_ref().map_err(|error| format!("{key}: {error}"))?;
                if value.is_none()
                    && document
                        .property_definition(node, row)
                        .is_some_and(|(_, def)| def.required)
                {
                    return Err(format!("{key} is required"));
                }
            } else {
                let (_, definition) = document
                    .property_definition(node, row)
                    .ok_or_else(|| format!("missing declaration {key}"))?;
                if document
                    .tag_definitions
                    .custom_formula(&definition)
                    .is_some()
                {
                    return Err(format!("{key}: could not evaluate formula"));
                }
                if definition.required
                    && (!plan.supplied_scalar(document, node, row)
                        || definition
                            .parse(&document.properties[&node][row].value)
                            .is_none())
                {
                    return Err(format!("{key} is required"));
                }
            }
        }
        for &(node, row) in document.declarations.keys() {
            let Some((key, def)) = document
                .property_definition(node, row)
                .filter(|(_, d)| d.required)
            else {
                continue;
            };
            let present = if let Some(result) = outputs.get(&node).and_then(|rows| rows.get(&row)) {
                matches!(result, Ok(Some(_)))
            } else {
                plan.supplied_scalar(document, node, row)
                    && def.parse(&document.properties[&node][row].value).is_some()
            };
            if !present {
                let reason = outputs
                    .get(&node)
                    .and_then(|rows| rows.get(&row))
                    .and_then(|result| result.as_ref().err())
                    .cloned()
                    .map_or(RequiredValueError::Missing, RequiredValueError::Invalid);
                let key = key.to_owned();
                document.requirement_errors.insert((node, row), reason);
                document.diagnostics.push(format!(
                    "{}: {key}: required value is missing",
                    document.outline.nodes[node].path
                ));
            }
        }
        receiver.positions = plan.positions;
        for (index, fields) in plan.fields {
            if let Some(results) = outputs.remove(&index) {
                for (&row, result) in &results {
                    if let Err(message) = result {
                        receiver.failed.insert((index, row), message.clone());
                    }
                }
                publish(document, index, fields, results);
            }
        }
        if document.tag_definitions.has_invariants() {
            let failures = super::predicates::invariants(document, self, receiver)?;
            document
                .diagnostics
                .extend(failures.values().map(|(_, msg)| msg.clone()));
            document.invariant_failures = failures;
        }
        Ok(())
    }

    fn retain_programs(&mut self, plan: &Plan, defs: &TagDefinitions) {
        let invariants: BTreeSet<_> = defs
            .declared_rules()
            .filter(|rule| rule.action.is_none())
            .map(|rule| rule.rule.formula.as_str())
            .collect();
        self.programs.retain(|text, _| {
            plan.expressions.contains_key(text) || invariants.contains(text.as_str())
        });
    }

    fn prepare_tag_formulas(&mut self, plan: &Plan) -> Fuel {
        let mut fuel = Fuel {
            functions: None,
            remaining: DOCUMENT_FUEL,
            formulas: 0,
            properties: Some(BTreeSet::new()),
        };
        for (text, uses) in &plan.expressions {
            let program = self.programs.entry(text.clone()).or_insert_with(|| {
                let engine = self.engine.get_or_insert_with(|| {
                    CelEngine::new(self.cache_dir.as_deref()).map_err(|e| e.to_string())
                });
                engine.as_ref().map_err(Clone::clone).and_then(|engine| {
                    engine
                        .with_values(self.values.clone())
                        .compile_with_functions(text, &self.signatures)
                        .map_err(|e| e.to_string())
                })
            });
            if let Ok(program) = program {
                fuel.formulas += uses;
                let inputs = program.inputs();
                for scope in [&inputs.node, &inputs.children, &inputs.descendants]
                    .into_iter()
                    .flatten()
                {
                    match &scope.properties {
                        Some(names) => {
                            if let Some(properties) = &mut fuel.properties {
                                properties.extend(names.iter().map(|name| {
                                    name.strip_prefix("@self.").unwrap_or(name).to_owned()
                                }));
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

type Results = BTreeMap<usize, Result<Option<String>, String>>;
type Programs = BTreeMap<String, Result<Formula, String>>;

// The guest returns all scalars as text. CEL's conditional requires a Boolean
// before the guest converts its result, so the string "true" cannot pass a guard.
fn predicate_program(when: &str) -> String {
    format!("({when}\n) ? true : false")
}

enum Expression<'a> {
    Template {
        template: Result<NameTemplate, String>,
        predicate: Option<String>,
    },
    Formula(&'a str),
}

impl<'a> Expression<'a> {
    fn new(field: &'a Field) -> Self {
        match &field.expression {
            PropertyExpression::Template(text) => Self::Template {
                template: NameTemplate::parse(text).map_err(|e| e.to_string()),
                predicate: None,
            },
            PropertyExpression::ConditionalTemplate { when, template } => Self::Template {
                template: NameTemplate::parse(template).map_err(|e| e.to_string()),
                predicate: Some(predicate_program(when)),
            },
            PropertyExpression::Formula(text) => Self::Formula(text),
        }
    }

    fn program(&self) -> Option<&str> {
        match self {
            Self::Template { predicate, .. } => predicate.as_deref(),
            Self::Formula(text) => Some(text),
        }
    }

    fn reads_dynamic_properties(&self, programs: &Programs) -> bool {
        self.program()
            .and_then(|text| programs.get(text)?.as_ref().ok())
            .and_then(|p| p.inputs().node.as_ref())
            .is_some_and(|node| node.properties.is_none())
    }

    fn dependencies(
        &self,
        programs: &Programs,
        names: &BTreeMap<&str, usize>,
        scope: &BTreeMap<String, String>,
    ) -> Vec<usize> {
        if let Some(text) = self.program() {
            return programs
                .get(text)
                .and_then(|p| p.as_ref().ok())
                .and_then(|p| p.inputs().node.as_ref()?.properties.as_deref())
                .unwrap_or_default()
                .iter()
                .filter_map(|key| names.get(bound(scope, key)).copied())
                .collect();
        }
        if let Self::Template {
            template: Ok(template),
            ..
        } = self
        {
            return template
                .references()
                .filter_map(|key| names.get(bound(scope, key)).copied())
                .collect();
        }
        Vec::new()
    }
}

/// Resolve independent fields even if a separate dependency chain contains a cycle.
fn dependency_order(prerequisites: &[Vec<usize>], dynamic: &BTreeSet<usize>) -> Vec<usize> {
    let mut users = vec![Vec::new(); prerequisites.len()];
    let mut counts = Vec::with_capacity(prerequisites.len());
    let mut ready = [VecDeque::new(), VecDeque::new()];
    for (i, dependencies) in prerequisites.iter().enumerate() {
        counts.push(dependencies.len());
        if dependencies.is_empty() {
            ready[usize::from(dynamic.contains(&i))].push_back(i);
        }
        for &prerequisite in dependencies {
            users[prerequisite].push(i);
        }
    }
    let mut ordered = Vec::with_capacity(counts.len());
    while let Some(i) = ready[0].pop_front().or_else(|| ready[1].pop_front()) {
        ordered.push(i);
        for &user in &users[i] {
            counts[user] -= 1;
            if counts[user] == 0 {
                ready[usize::from(dynamic.contains(&user))].push_back(user);
            }
        }
    }
    ordered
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
    functions: Option<Arc<NodeFunctions>>,
    remaining: u64,
    formulas: usize,
    properties: Option<BTreeSet<String>>,
}

impl Fuel {
    fn evaluate(
        &mut self,
        formula: &mut Result<Formula, String>,
        inputs: &DocumentInputs<'_>,
        index: usize,
        kind: ValueType,
    ) -> Result<Option<String>, String> {
        self.run(formula, kind, |f, limit| {
            inputs.encode(index, f.inputs(), limit)
        })
    }

    fn run(
        &mut self,
        formula: &mut Result<Formula, String>,
        kind: ValueType,
        encode: impl FnOnce(&Formula, usize) -> inputs::Encoded,
    ) -> Result<Option<String>, String> {
        let formula = formula.as_mut().map_err(|e| e.clone())?;
        let allowance = self.remaining / self.formulas.max(1) as u64;
        self.formulas = self.formulas.saturating_sub(1);
        let mut remaining = allowance;
        let encoded = encode(formula, inputs::byte_limit(remaining));
        let result = encoded.read(&mut remaining).and_then(|json| {
            formula
                .evaluate_with_functions(json, &mut remaining, self.functions.clone(), kind)
                .map_err(|e| e.to_string())
        });
        self.remaining -= allowance - remaining;
        result
    }
}

fn evaluate_node(
    doc: &Document,
    index: usize,
    fields: &[Field],
    inputs: &mut DocumentInputs<'_>,
    programs: &mut Programs,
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
    let mut expressions: Vec<_> = fields.iter().map(Expression::new).collect();
    let mut dependencies: Vec<_> = expressions
        .iter()
        .zip(fields)
        .map(|(e, f)| e.dependencies(programs, &by_name, &f.scope))
        .collect();
    let dynamic: BTreeSet<_> = expressions
        .iter()
        .enumerate()
        .filter_map(|(i, e)| e.reads_dynamic_properties(programs).then_some(i))
        .collect();
    let ordered = dependency_order(&dependencies, &dynamic);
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
        if let Some(projected) = &mut inputs.projected {
            // Existing computed rules compare source scalars to their display text.
            projected.typed_scalars = !field.legacy_computed;
        }
        let expression = &mut expressions[i];
        let kind = doc
            .property_definitions
            .get(&field.declaration)
            .and_then(|d| d.kind());
        let result_kind = if matches!(expression, Expression::Formula(_)) {
            kind.unwrap_or(ValueType::String)
        } else {
            ValueType::Boolean
        };
        inputs.this = expression
            .program()
            .filter(|text| text.contains("this"))
            .map(|_| {
                let local = doc.local_values.get(&(index, field.row));
                let tags = doc.tags.get(&index).map(Vec::as_slice).unwrap_or_default();
                inputs::property(
                    &doc.tag_definitions,
                    &node.type_tag,
                    tags,
                    &field.declaration,
                    result_kind,
                    local,
                )
            });
        // Legacy computed expressions can return a source scalar as text, such as a checkbox's "true".
        // The declaration parser still validates it before publication.
        let expected = match result_kind {
            ValueType::Boolean
            | ValueType::Integer
            | ValueType::BoundedInteger(_)
            | ValueType::Number
            | ValueType::String
                if field.legacy_computed && matches!(expression, Expression::Formula(_)) =>
            {
                ValueType::Dyn
            }
            _ => result_kind,
        };
        let evaluated = expression.program().map(|text| {
            programs
                .get_mut(text)
                .ok_or_else(|| "missing compiled formula".to_owned())
                .and_then(|formula| fuel.evaluate(formula, inputs, index, expected))
        });
        // The guest preserves CEL's NoSuchKey diagnostic. Only wait for keys that this
        // node actually computes, then pay for a fresh evaluation with the updated value.
        if dynamic.contains(&i)
            && let Some(Err(error)) = &evaluated
            && let Some(prerequisite) = error
                .strip_prefix("No such key: ")
                .and_then(|key| by_name.get(bound(&field.scope, key)))
            && !results.contains_key(&fields[*prerequisite].row)
        {
            fuel.formulas += 1;
            waiting[*prerequisite].push(i);
            continue;
        }
        if let Expression::Template { predicate, .. } = expression
            && matches!(&evaluated, Some(Ok(Some(value))) if value == "true")
        {
            // Only an active template depends on its interpolated properties.
            *predicate = None;
            dependencies[i] = expression.dependencies(programs, &by_name, &field.scope);
            ready.push_front(i);
            continue;
        }
        let result = match (expression, evaluated) {
            (_, Some(Err(error))) => Err(error),
            (Expression::Formula(_), Some(value)) => value,
            (Expression::Template { .. }, Some(Ok(Some(value)))) if value == "false" => {
                Ok(Some(String::new()))
            }
            (Expression::Template { template, .. }, None) => {
                values.template(template, &field.scope).map(Some)
            }
            _ => Err("expected a Boolean template predicate".to_owned()),
        };
        let result = result.and_then(|value| {
            // Absence is a successful evaluation. The receiver reports its missing requirement.
            if value.is_none() {
                return Ok(None);
            }
            let definition = doc
                .property_definitions
                .get(&field.declaration)
                .ok_or_else(|| format!("missing property declaration {}", field.declaration))?;
            let mut definition = definition.clone();
            let node = &doc.outline.nodes[index];
            let tags = doc.tags.get(&index).map_or(&[][..], Vec::as_slice);
            definition.required |= doc
                .tag_definitions
                .requirements(&node.type_tag, tags)
                .is_ok_and(|set| set.contains_key(&field.declaration));
            validate_result(&definition, value)
        });
        if let Ok(Some(value)) = &result {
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

fn validate_result(
    definition: &PropertyDefinition,
    value: Option<String>,
) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return if definition.required {
            Err("a value is required".into())
        } else {
            Ok(None)
        };
    };
    let Some(kind) = definition.kind() else {
        return Err(format!(
            "unsupported computed result type {}",
            definition.value_type
        ));
    };
    if definition.value_type.target_tag().is_some() {
        return Err(
            "computed references with a target-tag constraint require target resolution".to_owned(),
        );
    }
    if definition.parse(&value).is_some() {
        Ok(Some(value))
    } else if definition.required && value.is_empty() {
        Err("a value is required".to_owned())
    } else if definition.choices.allowed().is_some() && kind.parse(&value).is_some() {
        Err("result is outside the declaration's allowed values".to_owned())
    } else {
        Err(format!("result does not satisfy {kind}"))
    }
}

fn publish(doc: &mut Document, index: usize, fields: Vec<Field>, mut results: Results) {
    let Some(rows) = Arc::make_mut(&mut doc.properties).get_mut(&index) else {
        return;
    };
    let mut label = None;
    let mut item_label = None;
    for field in fields {
        let Some(result) = results.remove(&field.row) else {
            continue;
        };
        doc.expressions.insert((index, field.row), field.expression);
        let row = &mut rows[field.row];
        if field.declaration == LABEL {
            label = Some(result.as_ref().ok().cloned().flatten());
        } else if field.declaration == ITEM_LABEL {
            item_label = result.as_ref().ok().cloned().flatten();
        }
        doc.empty_strings.remove(&(index, field.row));
        row.value = match result {
            Ok(None) => String::new(),
            Ok(Some(value)) => {
                if value.is_empty()
                    && !doc
                        .property_definitions
                        .get(&field.declaration)
                        .is_some_and(|d| d.kind() == Some(ValueType::Range))
                {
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
    if let Some(name) = label
        .and_then(|value| value.or(item_label))
        .filter(|name| !name.is_empty())
    {
        doc.names.insert(index, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::outline::{Outline, ScannedNode};

    #[test]
    fn keep_declared_invariants_between_documents_and_drop_removed_rules()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::config::Config;
        let config = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  task:\n    invariants: [{name: ready, formula: 'true', message: Wait}]\n",
        )?;
        let mut rules = Rules::default();
        let plan = Plan::default();
        rules
            .programs
            .insert("true".into(), Ok(CelEngine::new(None)?.compile("true")?));
        rules.retain_programs(&plan, &config.tag_definitions);
        assert!(rules.programs.contains_key("true"));
        rules.retain_programs(&plan, &TagDefinitions::default());
        assert!(rules.programs.is_empty());
        Ok(())
    }

    #[test]
    fn a_costly_tag_formula_leaves_fuel_for_other_nodes_and_the_next_refresh()
    -> Result<(), Box<dyn std::error::Error>> {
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
            &[heading("x".repeat(40_000)), heading("small".into())],
        );
        let source = SourceInputs::default();
        let stored = crate::sync::views::StoredInputs::default();
        let inputs = Inputs {
            properties: &source,
            resolved: None,
            source_error: None,
            stored: &stored,
        }
        .for_outline(&outline);
        let mut rules = Rules::default();
        let plan = Plan {
            expressions: [("node.label".into(), 2)].into(),
            ..Plan::default()
        };
        let mut limited = rules.prepare_tag_formulas(&plan);
        limited.remaining = 500_000;
        let formula = rules
            .programs
            .get_mut("node.label")
            .expect("compiled label");
        assert!(
            limited
                .evaluate(formula, &inputs, 1, ValueType::String)
                .is_err_and(|e| e.contains("limit"))
        );
        assert_eq!(
            limited
                .evaluate(formula, &inputs, 2, ValueType::String)?
                .ok_or("absent")?,
            "small"
        );

        let mut fresh = rules.prepare_tag_formulas(&plan);
        let formula = rules.programs.get_mut("node.label").expect("cached label");
        assert_eq!(
            fresh
                .evaluate(formula, &inputs, 1, ValueType::String)?
                .ok_or("absent")?,
            outline.nodes[1].label
        );
        Ok(())
    }
}

#[cfg(test)]
mod requirements_tests {
    use super::*;
    use crate::sync::Report;
    use ardent_core::config::Config;

    #[test]
    fn required_template_checks_lexical_inputs() -> Result<(), Box<dyn std::error::Error>> {
        let config = r#"schema: 1
tag-definitions:
  badge:
    properties: {caption: string, count: integer}
    computed:
      badge.caption: {template: 'Count ${count}'}
  marked:
    base: badge
    properties: {count: integer}
    requires: [badge.caption, marked.count]
"#;
        let defs = Config::from_yaml(config)?.tag_definitions;
        let error = validate_requirements(&defs, &Report::default()).expect_err("optional count");
        assert!(error.contains("badge.caption → badge.count"), "{error}");
        let guaranteed = Config::from_yaml(&config.replace("marked.count]", "badge.count]"))?;
        validate_requirements(&guaranteed.tag_definitions, &Report::default())?;
        Ok(())
    }

    fn validate(expression: &str, required: &str) -> Result<(), String> {
        let config = format!(
            r#"schema: 1
tag-definitions:
  task:
    properties:
      start: integer
      due: {{type: integer, formula: '{expression}'}}
      alarm: {{type: integer, formula: 'node.properties.due'}}
  task.recurring:
    base: task
    requires: [{required}]
"#
        );
        let defs = Config::from_yaml(&config)
            .map_err(|error| error.to_string())?
            .tag_definitions;
        validate_requirements(&defs, &Report::default())
    }

    #[test]
    fn required_outputs_follow_compiled_reads_in_the_declaring_scope() -> Result<(), String> {
        let formula = "true ? 1 : node.properties.start";
        validate(formula, "")?;
        validate(formula, "task.alarm,task.due,task.start")?;
        let error = validate(formula, "task.alarm,task.due").expect_err("missing start");
        assert!(
            error.contains("task.recurring")
                && error.contains("task.alarm → task.due → task.start"),
            "{error}"
        );
        for invalid in [
            "node.properties[node.name]",
            "children[0].properties.start",
            "node.properties.alarm",
            "null",
            "true ? null : 1",
            "false ? 1 : (true ? null : 2)",
            "node.properties.start > 0 ? (null) : null",
        ] {
            assert!(
                validate(invalid, "task.alarm,task.due,task.start").is_err(),
                "{invalid}"
            );
        }
        validate("this.value", "task.due")?;
        Ok(())
    }
}
