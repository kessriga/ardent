use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::file::Slot;
use crate::requirements::{Answers, DraftInputs};
use crate::{ProviderFields, ReferenceTarget, ReferenceTargets, ResolvedFile};
use ardent_core::actions::DraftProperty;
use ardent_core::config::NameTemplate;
use ardent_core::outline;
use ardent_core::project_tags::TagResults;
use ardent_core::tags::RequiredValueError::Invalid;
use ardent_core::tags::{
    AssignmentError, Calculation, Members, PropertyDefinition, PropertyExpression,
    PropertyReceiver, ROOT, RequiredValueError, RequirementError, ResolvedProperty, SOURCE_RANGE,
    TagDefinitions, ValueType,
};
use ardent_core::view::{FieldValue, Reference, ViewEntry};
use ardent_format::{CelError, Formula, InputMode, NodeFunctions};

use super::inputs::{self, DocumentInputs, Projected};
use super::{DOCUMENT_FUEL, Inputs, Rules};
use crate::SourceInputs;

const LABEL: &str = "system.node.label";

fn reads_this(formula: &Formula) -> bool {
    formula.inputs().variables.iter().any(|name| name == "this")
}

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

pub fn tag_results(defs: &TagDefinitions, environment: &impl crate::Environment) -> TagResults {
    Rules::from_environment(environment).resolve_tags(defs)
}

impl Rules {
    /// Evaluate a catalog once, independently of the number of files and their formula budgets.
    pub fn resolve_tags(&mut self, defs: &TagDefinitions) -> TagResults {
        let mut plan = Plan::default();
        plan.include_tags(defs);
        let mut fuel = self.prepare_formulas(&plan);
        plan.evaluate_tags(defs, &mut self.programs, &mut fuel)
    }
}

impl Plan {
    fn include_tags(&mut self, defs: &TagDefinitions) {
        let mut owners = BTreeMap::<_, Vec<usize>>::new();
        for (owner, key, definition, text) in defs.project_formulas() {
            owners.entry(owner).or_default().push(self.tags.len());
            self.tags.push(TagField {
                key,
                definition,
                text,
                receivers: Vec::new(),
            });
        }
        if owners.is_empty() {
            return;
        }
        for id in defs.tag_names() {
            let mut include = |owner: &str| {
                if let Some(fields) = owners.get(owner) {
                    for &index in fields {
                        self.tags[index].receivers.push(id.to_owned());
                    }
                }
            };
            if defs
                .visit_prototypes(std::iter::once(id), &mut include)
                .is_err()
            {
                // An unavailable prototype does not hide the tag's own declarations.
                include(id);
            }
        }
        for field in &self.tags {
            *self.expressions.entry(field.text.clone()).or_default() += field.receivers.len();
        }
    }

    fn evaluate_tags(
        &self,
        defs: &TagDefinitions,
        programs: &mut Programs,
        fuel: &mut Fuel,
    ) -> TagResults {
        let mut results = TagResults::new();
        let required: BTreeSet<_> = defs.project_requirements().collect();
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
            let prototype = if required.contains(key.as_str())
                && programs
                    .get(text)
                    .and_then(|program| program.as_ref().ok())
                    .is_some_and(reads_this)
            {
                DraftProperty::required_stored(key, definition.clone()).ok()
            } else {
                None
            };
            for receiver in receivers {
                let mut property = defs.resolve_tag_property(&results, receiver, key);
                if property.local.is_none()
                    && let Some(field) = &prototype
                    && fuel.draft.answers(receiver, key).is_none()
                {
                    fuel.draft.include(receiver, field);
                }
                let result = programs
                    .get_mut(text)
                    .ok_or_else(|| Invalid("missing compiled formula".into()))
                    .and_then(|formula| {
                        fuel.run(
                            formula,
                            FormulaField {
                                defs,
                                definition: Some(definition),
                                receiver,
                                key,
                                expected: Some(kind),
                            },
                            None,
                            |formula, limit| {
                                let this = reads_this(formula).then(|| {
                                    inputs::property(
                                        formula.inputs(),
                                        defs.property_inputs(
                                            PropertyReceiver::Tag(receiver),
                                            key,
                                            kind,
                                            None,
                                            &property,
                                        ),
                                    )
                                });
                                inputs::Encoded::tag(this, limit)
                            },
                        )
                    })
                    .and_then(|evaluation| {
                        property.input_dependent = evaluation.input_dependent;
                        evaluation
                            .value
                            .map(|(_, value)| {
                                permitted_result(defs, definition, value, &fuel.references)
                            })
                            .transpose()
                            .map_err(Invalid)
                    });
                property.calculation = Some(Calculation::Formula);
                property.effective = result;
                results
                    .entry(receiver.clone())
                    .or_default()
                    .insert(key.clone(), property);
            }
        }
        results
    }

    fn computes(&self, index: usize, row: usize) -> bool {
        self.fields
            .get(&index)
            .is_some_and(|fields| fields.binary_search_by_key(&row, |field| field.row).is_ok())
    }

    fn evaluate(
        &self,
        document: &ResolvedFile,
        source: Inputs<'_>,
        programs: &mut Programs,
        fuel: &mut Fuel,
        validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
    ) -> BTreeMap<usize, Results> {
        let computes = |index, row| self.computes(index, row);
        let mut inputs = source.for_outline(&document.outline);
        if fuel.formulas > 0 {
            inputs.projected = Some(Projected {
                file: document,
                current: None,
                typed_scalars: true,
                list_positions: &self.positions,
                computes: &computes,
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
                    &mut inputs,
                    programs,
                    fuel,
                    validate,
                );
                (index, results)
            })
            .collect()
    }

    fn collect(document: &mut ResolvedFile, source: &SourceInputs) -> Self {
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
                if document
                    .at((index, *row))
                    .is_some_and(|property| property.effective.is_err())
                {
                    continue;
                }
                let supplied = document.text((index, *row));
                let Some((expression, author)) =
                    sources.for_field(key, supplied.as_deref()).or_else(|| {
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
                    let span = inputs::source_range(source, index);
                    if let Some(field) = document.values.get_mut(&(index, *row)) {
                        field.calculation = Some(Calculation::Provider);
                        field.effective = ResolvedProperty::from_text(ValueType::Range, span);
                    }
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
                    name: key.rsplit('.').next().unwrap_or(key).into(),
                    declaration: key.clone(),
                    expression,
                });
            }
        }
        plan
    }
}

pub fn validate_requirements(
    defs: &TagDefinitions,
    environment: &impl crate::Environment,
) -> Result<(), String> {
    RequirementValidator::new(environment).catalog(defs, environment)
}

impl Rules {
    pub(super) fn load_signatures(
        &mut self,
        environment: &impl crate::Environment,
        text: &str,
        loaded: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        for plugin in environment.formats() {
            if !loaded.contains(&plugin.name) && text.contains(&plugin.name.replace('-', "_")) {
                self.signatures.extend(
                    NodeFunctions::declared_signatures(plugin)
                        .map_err(|error| error.to_string())?,
                );
                loaded.insert(plugin.name.clone());
            }
        }
        Ok(())
    }
}

/// Share compiled formulas across receivers in one provider revision.
pub struct RequirementValidator {
    rules: Rules,
    loaded: BTreeSet<String>,
}

impl RequirementValidator {
    pub fn new(environment: &impl crate::Environment) -> Self {
        Self {
            rules: Rules::from_environment(environment),
            loaded: BTreeSet::new(),
        }
    }

    /// Validate every base before checking combinations supplied by individual entries.
    pub fn catalog(
        &mut self,
        defs: &TagDefinitions,
        environment: &impl crate::Environment,
    ) -> Result<(), String> {
        super::predicates::validate_declarations(defs, environment)?;
        for name in defs.tag_names() {
            self.check(defs, environment, name, &[], None)?;
        }
        Ok(())
    }

    fn reads(
        &mut self,
        environment: &impl crate::Environment,
        scope: BTreeMap<String, String>,
        expression: &PropertyExpression,
    ) -> Result<Vec<String>, String> {
        let mut keys = BTreeSet::new();
        let program = match expression {
            PropertyExpression::Formula(text) => Some(text.clone()),
            PropertyExpression::Template(template)
            | PropertyExpression::ConditionalTemplate { template, .. } => {
                let parsed = NameTemplate::parse(template).map_err(|e| e.to_string())?;
                keys.extend(parsed.references().map(template_key).map(str::to_owned));
                match expression {
                    PropertyExpression::ConditionalTemplate { when, .. } => {
                        Some(predicate_program(when))
                    }
                    _ => None,
                }
            }
        };
        if let Some(text) = program {
            if !self.rules.programs.contains_key(&text) {
                self.rules
                    .load_signatures(environment, &text, &mut self.loaded)?;
            }
            let inputs = self.rules.compiled(&text)?.inputs();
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
    }

    /// Rebind names in the current receiver's scope even when its formula has already compiled.
    pub fn check(
        &mut self,
        defs: &TagDefinitions,
        environment: &impl crate::Environment,
        base: &str,
        tags: &[String],
        entry: Option<&ViewEntry>,
    ) -> Result<BTreeMap<String, usize>, String> {
        let dependencies = |owner: &str, expression: &PropertyExpression| {
            let scope = if owner == "@self"
                && let Some(entry) = entry
            {
                local_scope(defs, base, tags, owner, &entry.properties)
            } else {
                scope_keys(defs, owner, &[])
            };
            self.reads(environment, scope, expression)
        };
        match defs.check_required_formulas(base, tags, entry, dependencies) {
            Ok(order) => Ok(order),
            Err(RequirementError::Resolution {
                source: AssignmentError::UnavailableTag(_),
                ..
            }) if tags.is_empty() && entry.is_none() => Ok(BTreeMap::new()),
            Err(error) => Err(match entry {
                Some(entry) => format!("{}: {error}", entry.anchor.link.path),
                None => error.to_string(),
            }),
        }
    }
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
    members
        .entry("name".into())
        .or_insert_with(|| "system.root.name".into());
    members
}

// $name always refers to the source name, even if a declaration shadows it in CEL.
fn template_key(name: &str) -> &str {
    if name == "name" {
        "system.root.name"
    } else {
        name
    }
}

fn bound<'a>(scope: &'a BTreeMap<String, String>, name: &'a str) -> &'a str {
    scope.get(name).map_or(name, String::as_str)
}

impl Rules {
    pub fn resolve(
        &mut self,
        document: &mut ResolvedFile,
        receiver: &mut super::predicates::ReceiverInputs,
        restore: Option<(usize, usize)>,
    ) -> Result<(), String> {
        receiver.children.take();
        receiver.scopes.clear();
        if receiver.stored.has_errors() || receiver.source_error.is_some() {
            for (&slot, id) in &document.declarations {
                let key = document.view_declarations.get(id).unwrap_or(id);
                if let Some(reason) = receiver.property_error(document, slot.0, key)
                    && let Some(property) = document.values.get_mut(&slot)
                {
                    property.calculation = Some(Calculation::Provider);
                    property.effective = Err(RequiredValueError::Invalid(reason));
                }
            }
        }
        let plan = Plan::collect(document, &receiver.source);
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
        let mut fuel = self.prepare_formulas(&plan);
        fuel.functions = receiver.functions.clone();
        document.checked_references = plan.fields.iter().any(|(&index, fields)| {
            fields.iter().any(|field| {
                document.kind((index, field.row)).choice_kind() == ValueType::Reference
            })
        });
        if document.checked_references {
            fuel.references.bind(document);
        }
        let inputs = receiver.inputs();
        let mut provider_fields = ProviderFields::new();
        let mut validate = |kind: &str, text: &str| {
            let fields = provider_fields.entry(kind.to_owned()).or_default();
            if !fields.contains_key(text) {
                let parsed = self
                    .values
                    .parse(kind, text)
                    .map_err(|error| error.to_string())?;
                fields.insert(text.to_owned(), parsed);
            }
            Ok(())
        };
        let mut outputs = plan.evaluate(
            document,
            inputs,
            &mut self.programs,
            &mut fuel,
            &mut validate,
        );
        document.draft_reads = fuel.reads;
        receiver.positions = plan.positions;
        for (node, fields) in plan.fields {
            let mut results = outputs.remove(&node).unwrap_or_default();
            for field in fields {
                let slot = (node, field.row);
                let Some(value) = results.remove(&field.row) else {
                    continue;
                };
                if let Err(error) = &value.effective {
                    document.diagnostics.push(format!(
                        "{}: {}: {error}",
                        document.outline.nodes[node].path, field.declaration
                    ));
                }
                document.values.insert(slot, value);
                document.expressions.insert(slot, field.expression);
            }
        }

        let mut requirements = BTreeMap::new();
        document.requirements.clear();
        document.requirement_errors.clear();
        for (index, node) in document.outline.nodes.iter().enumerate() {
            let tags = document.tags.get(&index).map_or(&[][..], Vec::as_slice);
            let required = requirements
                .entry((&node.type_tag, tags))
                .or_insert_with(|| {
                    document
                        .tag_definitions
                        .requirements(&node.type_tag, tags)
                        .map(|keys| Arc::new(keys.into_keys().collect::<BTreeSet<_>>()))
                })
                .as_ref()
                .map_err(|error| format!("{}: {error}", node.path))?;
            document.requirements.push(Arc::clone(required));
            for (&slot, id) in document
                .declarations
                .range((index, 0)..=(index, usize::MAX))
            {
                let key = document.view_declarations.get(id).unwrap_or(id);
                let Some(definition) = document.property_definitions.get(key) else {
                    continue;
                };
                let Some(property) = document.values.get_mut(&slot) else {
                    continue;
                };
                if let Some(ValueType::Plugin(kind)) = definition.kind() {
                    let failed = match &property.effective {
                        Ok(Some(FieldValue::Text(text))) => {
                            validate(kind.as_str(), text).err().map(|cause| {
                                (
                                    RequiredValueError::InvalidStored(cause),
                                    format!("invalid stored {kind} value"),
                                )
                            })
                        }
                        Ok(None) if self.values.require_type(&kind).is_err() => {
                            let reason = format!("unknown value type {kind}");
                            Some((RequiredValueError::Invalid(reason.clone()), reason))
                        }
                        _ => None,
                    };
                    if let Some((cause, description)) = failed {
                        property.effective = Err(cause);
                        document.diagnostics.push(format!("{key}: {description}"));
                    }
                }
                if restore == Some(slot) {
                    if let Err(err) = &property.effective {
                        return Err(format!("{key}: {err}"));
                    }
                    if document
                        .tag_definitions
                        .custom_formula(definition)
                        .is_some()
                        && !document.expressions.contains_key(&slot)
                    {
                        return Err(format!("{key}: could not evaluate formula"));
                    }
                }
                if (required.contains(key)
                    || definition.required
                        && document
                            .tag_definitions
                            .declared_property_definition(key)
                            .is_none())
                    && let Err(reason) = property.required()
                {
                    if restore == Some(slot) {
                        return Err(format!("{key} is required"));
                    }
                    let message = if document.expressions.contains_key(&slot) {
                        &RequiredValueError::Missing
                    } else {
                        &reason
                    };
                    document
                        .diagnostics
                        .push(format!("{}: {key}: {message}", node.path));
                    document.requirement_errors.insert(slot, reason);
                }
            }
        }
        document.provider_fields = provider_fields;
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

    fn prepare_formulas(&mut self, plan: &Plan) -> Fuel {
        // Recovery within a document is metered. A new file or catalog gets a fresh compilation budget.
        self.programs
            .retain(|_, program| !matches!(program, Ok(f) if f.needs_recovery()));
        let mut fuel = Fuel {
            references: References {
                project: self.reference_targets.clone(),
                local: None,
            },
            draft: std::mem::take(&mut self.draft),
            reads: BTreeMap::new(),
            analysis: DOCUMENT_FUEL,
            functions: None,
            remaining: DOCUMENT_FUEL,
            formulas: 0,
            properties: Some(BTreeSet::new()),
        };
        for (text, uses) in &plan.expressions {
            if let Ok(program) = self.compiled(text) {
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

type Results = BTreeMap<usize, ResolvedProperty>;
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
                .map(template_key)
                .filter_map(|key| names.get(bound(scope, key)).copied())
                .collect();
        }
        Vec::new()
    }
}

/// Split the evaluation order from the fields blocked by cycles.
fn dependency_order(
    prerequisites: &[Vec<usize>],
    dynamic: &BTreeSet<usize>,
) -> (VecDeque<usize>, impl Iterator<Item = usize> + use<>) {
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
    let mut ordered = VecDeque::with_capacity(counts.len());
    while let Some(i) = ready[0].pop_front().or_else(|| ready[1].pop_front()) {
        ordered.push_back(i);
        for &user in &users[i] {
            counts[user] -= 1;
            if counts[user] == 0 {
                ready[usize::from(dynamic.contains(&user))].push_back(user);
            }
        }
    }
    let blocked = counts
        .into_iter()
        .enumerate()
        .filter_map(|(i, count)| (count > 0).then_some(i));
    (ordered, blocked)
}

struct NodeValues<'a> {
    doc: &'a ResolvedFile,
    index: usize,
    source: Inputs<'a>,
    aliases: BTreeMap<&'a str, &'a str>,
    spellings: BTreeMap<usize, String>,
}

impl NodeValues<'_> {
    fn template(
        &self,
        parsed: &Result<NameTemplate, String>,
        scope: &BTreeMap<String, String>,
        results: &Results,
        validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
    ) -> Result<String, String> {
        let template = parsed.as_ref().map_err(Clone::clone)?;
        let node = &self.doc.outline.nodes[self.index];
        let mut values = BTreeMap::new();
        for name in template.references() {
            if values.contains_key(name) {
                continue;
            }
            let key = bound(scope, template_key(name));
            let key = self.aliases.get(key).copied().unwrap_or(key);
            if key.is_empty() {
                return Err(format!("ambiguous property {name}"));
            }
            let slot = self
                .doc
                .property_slot(self.index, key)
                .map_err(|e| e.to_string())?;
            let text = if let Some(slot) = slot {
                let calculated = results.get(&slot.1);
                let fact = calculated.or_else(|| self.doc.at(slot));
                if let Some(Err(error)) = fact.map(|p| &p.effective) {
                    return Err(format!("{key}: {error}"));
                }
                if calculated.is_some() {
                    self.spellings.get(&slot.1).cloned()
                } else {
                    self.doc.text(slot)
                }
            } else {
                None
            };
            let text = text.or_else(|| match key {
                "system.root.name" => Some(node.name().to_owned()),
                "text" => self
                    .source
                    .properties
                    .legacy_text(self.index, &node.type_tag)
                    .map(str::to_owned),
                _ => None,
            });
            if let Some(text) = text {
                if let Some(slot) = slot
                    && let ValueType::Plugin(kind) = self.doc.kind(slot)
                {
                    validate(kind.as_str(), &text)
                        .map_err(|cause| format!("{key}: invalid stored {kind} value: {cause}"))?;
                }
                values.insert(name, text);
            }
        }
        template
            .render_with(&node.label, |key| values.get(key).map(String::as_str))
            .map_err(|error| error.to_string())
    }
}

struct Evaluation {
    // Templates interpolate the original spelling. Formula readers use the typed result.
    value: Option<(String, FieldValue)>,
    input_dependent: bool,
}

struct References {
    project: Arc<ReferenceTargets>,
    local: Option<(String, ReferenceTargets)>,
}

impl References {
    // The candidate replaces the entire file, including paths it removed or renamed.
    fn bind(&mut self, file: &ResolvedFile) {
        let Some(root) = file.outline.nodes.first() else {
            return;
        };
        let nodes = file.outline.nodes.iter().enumerate().map(|(i, node)| {
            (
                node.path.clone(),
                ReferenceTarget {
                    type_tag: node.type_tag.clone(),
                    assigned: file.tags.get(&i).cloned().unwrap_or_default(),
                },
            )
        });
        self.local = Some((root.label.clone(), nodes.collect()));
    }

    fn check(
        &self,
        marker: &str,
        required: Option<&str>,
        defs: &TagDefinitions,
    ) -> Result<(), String> {
        let path = Reference::path_in_text(marker).ok_or("expected a node reference")?;
        let targets = match &self.local {
            Some((file, nodes)) if outline::source_file(path) == *file => nodes,
            _ => self.project.as_ref(),
        };
        if targets
            .get(path)
            .is_some_and(|target| target.accepts(required, defs))
        {
            return Ok(());
        }
        Err(format!(
            "{marker}: reference target is unavailable or outside its declaration"
        ))
    }
}

struct Fuel {
    references: References,
    draft: DraftInputs,
    reads: BTreeMap<Slot, BTreeSet<String>>,
    analysis: u64,
    functions: Option<Arc<NodeFunctions>>,
    remaining: u64,
    formulas: usize,
    properties: Option<BTreeSet<String>>,
}

struct FormulaField<'a> {
    defs: &'a TagDefinitions,
    definition: Option<&'a PropertyDefinition>,
    receiver: &'a str,
    key: &'a str,
    expected: Option<ValueType>,
}

impl FormulaField<'_> {
    fn parse(&self, text: &str) -> Result<FieldValue, String> {
        if let Some(definition) = self.definition {
            return parse_result(definition, text);
        }
        // Template predicates have a Boolean result independent of the destination property.
        self.expected
            .and_then(|kind| kind.parse(text))
            .ok_or_else(|| format!("invalid result for {}", self.key))
    }

    fn can_supply(
        &self,
        references: &References,
        answers: &Answers,
        mut evaluate: impl FnMut(InputMode) -> Result<Option<String>, CelError>,
    ) -> bool {
        let Some(definition) = self.definition else {
            return false;
        };
        if matches!(answers, Answers::Fixed(choices) if choices.is_empty()) {
            return false;
        }
        let check = |result: Result<Option<String>, CelError>| match result {
            Ok(Some(text)) => Some(
                self.parse(&text)
                    .and_then(|value| permitted_result(self.defs, definition, value, references))
                    .is_ok_and(|value| !value.is_empty()),
            ),
            Ok(None)
            | Err(
                CelError::Evaluation(_)
                | CelError::MissingNodeInput(_)
                | CelError::UnsupportedResult,
            ) => Some(false),
            Err(CelError::MissingInput) => None,
            // A resource limit cannot prove that no answer works.
            Err(_) => Some(true),
        };
        if let Some(valid) = check(evaluate(InputMode::Unknown)) {
            return valid;
        }
        let Some(kind) = definition.kind() else {
            return false;
        };
        let Answers::Fixed(choices) = answers else {
            return true;
        };
        choices.iter().any(|choice| {
            let answer = inputs::encode_value(kind, self.key, Some(choice));
            check(evaluate(InputMode::Answer(answer.to_string()))).unwrap_or(true)
        })
    }
}

impl Fuel {
    fn run(
        &mut self,
        formula: &mut Result<Formula, String>,
        field: FormulaField<'_>,
        mut reads: Option<&mut Vec<String>>,
        encode: impl FnOnce(&Formula, usize) -> inputs::Encoded,
    ) -> Result<Evaluation, RequiredValueError> {
        let formula = formula.as_mut().map_err(|e| Invalid(e.clone()))?;
        let allowance = self.remaining / self.formulas.max(1) as u64;
        self.formulas = self.formulas.saturating_sub(1);
        let mut remaining = allowance;
        let encoded = encode(formula, inputs::byte_limit(remaining));
        let result = encoded
            .read(&mut remaining)
            .map_err(Invalid)
            .and_then(|json| {
                let value = formula.evaluate_property(
                    json,
                    &mut remaining,
                    self.functions.clone(),
                    field.expected,
                    reads.as_deref_mut(),
                    InputMode::Actual,
                );
                let value = match value {
                    Ok(Some(text)) => {
                        let parsed = field.parse(&text).map_err(Invalid)?;
                        Ok(Some((text, parsed)))
                    }
                    Ok(None) => Ok(None),
                    Err(CelError::MissingInput) => Err(RequiredValueError::MissingInput),
                    Err(CelError::MissingNodeInput(reason)) => {
                        return Err(RequiredValueError::MissingNodeInput(reason));
                    }
                    Err(error) => return Err(Invalid(error.to_string())),
                };
                let missing = match &value {
                    Ok(Some((_, value))) => value.is_empty(),
                    _ => true,
                };
                let draft = self
                    .draft
                    .answers(field.receiver, field.key)
                    .filter(|_| missing && reads_this(formula));
                let input_dependent = draft.is_some_and(|answers| {
                    field.can_supply(&self.references, answers, |mode| {
                        formula.evaluate_property(
                            json,
                            &mut self.analysis,
                            self.functions.clone(),
                            field.expected,
                            reads.as_deref_mut(),
                            mode,
                        )
                    })
                });
                let value = value.map_err(|error| {
                    if draft.is_some() && !input_dependent {
                        RequiredValueError::Missing
                    } else {
                        error
                    }
                })?;
                Ok(Evaluation {
                    value,
                    input_dependent,
                })
            });
        self.remaining -= allowance - remaining;
        result
    }
}

fn evaluate_node(
    doc: &ResolvedFile,
    index: usize,
    fields: &[Field],
    inputs: &mut DocumentInputs<'_>,
    programs: &mut Programs,
    fuel: &mut Fuel,
    validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
) -> Results {
    let aliases = inputs::unique_names(
        doc.declarations
            .range((index, 0)..=(index, usize::MAX))
            .filter_map(|(&slot, _)| doc.key(slot)),
    );
    let mut by_name = BTreeMap::new();
    for (i, field) in fields.iter().enumerate() {
        by_name.insert(field.declaration.as_str(), i);
        if aliases.get(field.name.as_str()) == Some(&field.declaration.as_str()) {
            by_name.insert(field.name.as_str(), i);
        }
    }
    let mut values = NodeValues {
        doc,
        index,
        source: inputs.source,
        aliases,
        spellings: BTreeMap::new(),
    };
    let path = doc.outline.nodes[index].path.as_str();
    let track = fuel.draft.has_receiver(path);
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
    let (mut ready, blocked) = dependency_order(&dependencies, &dynamic);
    // Try apparent cycles last. A conditional may never read the pending dependency.
    ready.extend(blocked);
    let mut waiting = vec![Vec::new(); fields.len()];
    let mut results = Results::new();
    while results.len() < fields.len() {
        if ready.is_empty() {
            // Each waiter has one outstanding read. Peeling the reverse graph leaves only cycle members.
            let (_, cycles) = dependency_order(&waiting, &BTreeSet::new());
            for i in cycles {
                let slot = (index, fields[i].row);
                let property =
                    calculated(doc, slot, Err(Invalid("cyclic property reference".into())));
                inputs.calculated.insert(slot, property.clone());
                results.insert(fields[i].row, property);
                ready.extend(waiting[i].drain(..));
            }
            ready.retain(|&i| !results.contains_key(&fields[i].row));
        }
        let Some(i) = ready.pop_front() else { break };
        if expressions[i].program().is_none()
            && let Some(&prerequisite) = dependencies[i]
                .iter()
                .find(|&&j| !results.contains_key(&fields[j].row))
        {
            waiting[prerequisite].push(i);
            continue;
        }
        let field = &fields[i];
        inputs.scope = Some(Arc::clone(&field.scope));
        if let Some(projected) = &mut inputs.projected {
            projected.current = Some((index, field.row));
            // Existing computed rules compare source scalars to their display text.
            projected.typed_scalars = !field.legacy_computed;
        }
        let expression = &mut expressions[i];
        let definition = doc.property_definitions.get(&field.declaration);
        let declaration = || {
            definition.ok_or_else(|| {
                Invalid(format!(
                    "missing property declaration {}",
                    field.declaration
                ))
            })
        };
        let kind = definition.and_then(PropertyDefinition::kind);
        let result_kind = if matches!(expression, Expression::Formula(_)) {
            kind.unwrap_or(ValueType::String)
        } else {
            ValueType::Boolean
        };
        inputs.this = expression
            .program()
            .and_then(|text| programs.get(text)?.as_ref().ok())
            .filter(|formula| reads_this(formula))
            .and_then(|formula| {
                let bound = doc.at((index, field.row))?;
                Some(inputs::property(
                    formula.inputs(),
                    doc.tag_definitions.property_inputs(
                        doc.receiver(index)?,
                        &field.declaration,
                        result_kind,
                        doc.child_defaults
                            .get(&(index, field.row))
                            .map(|d| &d.value),
                        bound,
                    ),
                ))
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
                None
            }
            _ => Some(result_kind),
        };
        let mut input_dependent = false;
        let mut reads = track.then(Vec::new);
        let evaluated = expression.program().map(|text| {
            programs
                .get_mut(text)
                .ok_or_else(|| Invalid("missing compiled formula".into()))
                .and_then(|formula| {
                    let definition = match expression {
                        Expression::Formula(_) => Some(declaration()?),
                        Expression::Template { .. } => None,
                    };
                    fuel.run(
                        formula,
                        FormulaField {
                            defs: &doc.tag_definitions,
                            definition,
                            receiver: path,
                            key: &field.declaration,
                            expected,
                        },
                        reads.as_mut(),
                        |formula, limit| inputs.encode(index, formula.inputs(), limit),
                    )
                })
                .map(|evaluation| {
                    input_dependent = evaluation.input_dependent;
                    evaluation.value
                })
        });
        // Only a read that executes has to wait. Each retry still consumes fuel.
        if let Some(Err(Invalid(error))) = &evaluated
            && let Some(prerequisite) = error
                .strip_prefix("Pending property: ")
                .and_then(|key| by_name.get(bound(&field.scope, key)))
            && !results.contains_key(&fields[*prerequisite].row)
        {
            fuel.formulas += 1;
            waiting[*prerequisite].push(i);
            continue;
        }
        let slot = (index, field.row);
        if let Some(mut reads) = reads {
            if let Expression::Template {
                predicate: None,
                template: Ok(template),
            } = expression
            {
                reads.extend(template.references().map(template_key).map(str::to_owned));
            }
            fuel.reads.entry(slot).or_default().extend(
                reads
                    .iter()
                    .map(|name| bound(&field.scope, name).to_owned()),
            );
        }
        if let Expression::Template { predicate, .. } = expression
            && matches!(&evaluated, Some(Ok(Some((_, FieldValue::Flag(true))))))
        {
            // Only an active template depends on its interpolated properties.
            *predicate = None;
            dependencies[i] = expression.dependencies(programs, &by_name, &field.scope);
            ready.push_front(i);
            continue;
        }
        let template_result = |text: String| {
            let value = parse_result(declaration()?, &text).map_err(Invalid)?;
            Ok(Some((text, value)))
        };
        let result = match (expression, evaluated) {
            (_, Some(Err(error))) => Err(error),
            (Expression::Formula(_), Some(value)) => value,
            (Expression::Template { .. }, Some(Ok(Some((_, FieldValue::Flag(false)))))) => {
                template_result(String::new())
            }
            (Expression::Template { template, .. }, None) => values
                .template(template, &field.scope, &results, validate)
                .map_err(Invalid)
                .and_then(template_result),
            _ => Err(Invalid("expected a Boolean template predicate".into())),
        };
        let result = result.and_then(|output| {
            let Some((text, value)) = output else {
                return Ok(None);
            };
            let value = permitted_result(
                &doc.tag_definitions,
                declaration()?,
                value,
                &fuel.references,
            )
            .map_err(Invalid)?;
            values.spellings.insert(field.row, text);
            Ok(Some(value))
        });
        let mut property = calculated(doc, slot, result);
        property.input_dependent = input_dependent;
        if fuel.formulas > 0
            && fuel
                .properties
                .as_ref()
                .is_none_or(|keys| keys.contains(&field.name) || keys.contains(&field.declaration))
        {
            inputs.calculated.insert(slot, property.clone());
        }
        results.insert(field.row, property);
        ready.extend(waiting[i].drain(..));
    }
    results
}

fn parse_result(definition: &PropertyDefinition, text: &str) -> Result<FieldValue, String> {
    let Some(kind) = definition.kind() else {
        return Err(format!(
            "unsupported computed result type {}",
            definition.value_type
        ));
    };
    kind.parse(text)
        .ok_or_else(|| format!("result does not satisfy {kind}"))
}

fn permitted_result(
    defs: &TagDefinitions,
    definition: &PropertyDefinition,
    value: FieldValue,
    references: &References,
) -> Result<FieldValue, String> {
    if !definition.permits(defs, &value) {
        return Err("result is outside the declaration's allowed values".into());
    }
    let check =
        |marker: &String| references.check(marker, definition.value_type.target_tag(), defs);
    match (definition.kind(), &value) {
        (Some(ValueType::Reference), FieldValue::Text(marker)) => check(marker)?,
        (Some(ValueType::ReferenceList), FieldValue::Texts(markers)) => {
            markers.iter().try_for_each(check)?
        }
        _ => {}
    }
    Ok(value)
}

fn calculated(
    doc: &ResolvedFile,
    slot: (usize, usize),
    result: Result<Option<FieldValue>, RequiredValueError>,
) -> ResolvedProperty {
    ResolvedProperty {
        calculation: Some(Calculation::Formula),
        input_dependent: false,
        local: doc.at(slot).and_then(|value| value.local.clone()),
        effective: result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::outline::{Outline, ScannedNode};
    use ardent_format::CelEngine;

    #[test]
    fn catalog_visits_each_inherited_formula_once_in_declaration_order()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      second: {type: integer, formula: '1'}
      first: {type: integer, formula: '1'}
  left: {tags: [review]}
  right: {tags: [review]}
  both: {tags: [left, right]}
  other: {properties: {answer: {type: integer, formula: '2'}}}
"#,
        )?;
        let mut plan = Plan::default();
        plan.include_tags(&config.tag_definitions);
        assert_eq!(plan.expressions["1"], 8);
        assert_eq!(plan.expressions["2"], 1);
        let review: Vec<_> = plan.tags.iter().filter(|field| field.text == "1").collect();
        assert_eq!(
            review
                .iter()
                .map(|field| field.key.as_str())
                .collect::<Vec<_>>(),
            ["review.second", "review.first"]
        );
        for field in review {
            assert_eq!(field.receivers, ["both", "left", "review", "right"]);
        }
        Ok(())
    }

    #[test]
    fn keep_declared_invariants_between_documents_and_drop_removed_rules()
    -> Result<(), Box<dyn std::error::Error>> {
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
        let stored = crate::StoredInputs::default();
        let inputs = Inputs {
            properties: &source,
            source_error: None,
            stored: &stored,
        }
        .for_outline(&outline);
        let mut rules = Rules::default();
        let plan = Plan {
            expressions: [("node.label".into(), 2)].into(),
            ..Plan::default()
        };
        let mut limited = rules.prepare_formulas(&plan);
        limited.remaining = 500_000;
        let defs = TagDefinitions::default();
        let evaluate = |fuel: &mut Fuel, rules: &mut Rules, index| {
            let formula = rules
                .programs
                .get_mut("node.label")
                .expect("compiled label");
            fuel.run(
                formula,
                FormulaField {
                    defs: &defs,
                    definition: None,
                    receiver: "",
                    key: LABEL,
                    expected: Some(ValueType::String),
                },
                None,
                |formula, limit| inputs.encode(index, formula.inputs(), limit),
            )
        };
        assert!(
            evaluate(&mut limited, &mut rules, 1)
                .is_err_and(|e| matches!(e, Invalid(message) if message.contains("limit")))
        );
        assert_eq!(
            evaluate(&mut limited, &mut rules, 2)?
                .value
                .ok_or("absent")?
                .0,
            "small"
        );

        let mut fresh = rules.prepare_formulas(&plan);
        assert_eq!(
            evaluate(&mut fresh, &mut rules, 1)?
                .value
                .ok_or("absent")?
                .0,
            outline.nodes[1].label
        );
        Ok(())
    }
}

#[cfg(test)]
mod requirements_tests {
    use super::*;
    use ardent_core::config::Config;

    #[test]
    fn catalog_and_entries_share_compilation_but_recheck_each_scope()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::Environment;
        use crate::requirements::InputOrder;
        use ardent_core::view::ViewFile;
        use ardent_format::FormatPlugin;
        use std::cell::Cell;
        struct Counted<'a>(&'a TagDefinitions, Cell<usize>);
        impl Environment for Counted<'_> {
            fn definitions(&self) -> &TagDefinitions {
                self.0
            }
            fn formats(&self) -> &[FormatPlugin] {
                self.1.set(self.1.get() + 1);
                &[]
            }
        }
        let defs = Config::from_yaml(
            "schema: 1\ntag-definitions:\n  task:\n    properties: {due: {type: integer, formula: 'node.properties.start + 1'}, start: integer}\n  scheduled: {base: task, requires: [task.due, task.start]}\n",
        )?.tag_definitions;
        let env = Counted(&defs, Cell::new(0));
        let mut validator = RequirementValidator::new(&env);
        validator.catalog(&defs, &env)?;
        let mut entry = ViewFile::from_yaml(
            "schema: 1\nentries:\n- anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}\n  properties: {due: {type: integer, formula: 'node.properties.start + 1'}, start: integer}\n  requires: ['@self.due', '@self.start']\n  fields: {}\n"
        )?.entries.remove(0);
        validator.check(&defs, &env, "task", &[], Some(&entry))?;
        let mut order = InputOrder::default();
        for base in ["scheduled", "task"] {
            order.validate(&mut validator, &defs, &env, [(base, &[][..], Some(&entry))])?;
        }
        assert_eq!(
            env.1.get(),
            1,
            "the plan reuses the catalog's compiled formula"
        );
        entry.requires.pop();
        let error = validator
            .check(&defs, &env, "task", &[], Some(&entry))
            .expect_err("missing requirement");
        assert!(error.contains("@self.due → @self.start"), "{error}");
        assert_eq!(env.1.get(), 1);
        Ok(())
    }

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
        let error =
            validate_requirements(&defs, &TagDefinitions::default()).expect_err("optional count");
        assert!(error.contains("badge.caption → badge.count"), "{error}");
        let guaranteed = Config::from_yaml(&config.replace("marked.count]", "badge.count]"))?;
        validate_requirements(&guaranteed.tag_definitions, &TagDefinitions::default())?;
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
        validate_requirements(&defs, &TagDefinitions::default())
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
