use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use crate::file::{ReferenceReads, Values};
use crate::program::Scopes;
use crate::{ProviderFields, ReferenceTarget, ReferenceTargets, ResolvedFile};
use ardent_core::config::NameTemplate;
use ardent_core::outline;
use ardent_core::project_tags::TagResults;
use ardent_core::tags::RequiredValueError::Invalid;
use ardent_core::tags::{
    Calculation, FormulaOrigin, Members, PropertyDefinition, PropertyExpression, PropertyReceiver,
    ROOT, RequiredValueError, ResolvedProperty, SOURCE_RANGE, TagDefinitions, ValueType, local,
};
use ardent_core::view::{FieldValue, Reference, ViewEntry};
use ardent_format::{CelError, CelUsage, Formula, NodeFunctions, RuntimeError};

use super::inputs::{self, DocumentInputs, Projected};
use super::{DOCUMENT_FUEL, Inputs, Rules};
use crate::{CompilationError, Program, Programs, SourceInputs};

const LABEL: &str = "system.node.label";

struct Field {
    row: usize,
    name: String,
    declaration: String,
    expression: PropertyExpression<Program>,
    scope: Arc<BTreeMap<String, String>>,
}

struct TagField<'a> {
    owner: &'a str,
    key: String,
    definition: PropertyDefinition,
    text: String,
    receivers: Vec<String>,
}

#[derive(Default)]
struct Plan {
    reference_reads: Option<RefCell<ReferenceReads>>,
    fields: BTreeMap<usize, Vec<Field>>,
    positions: BTreeMap<usize, usize>,
    expressions: BTreeMap<Program, usize>,
}

pub fn tag_results(defs: &TagDefinitions, environment: &impl crate::Environment) -> TagResults {
    Rules::from_environment(environment).resolve_tags(defs)
}

impl<'a> TagField<'a> {
    fn collect(defs: &'a TagDefinitions) -> Vec<Self> {
        let mut fields = Vec::new();
        let mut owners = BTreeMap::<_, Vec<usize>>::new();
        for (owner, key, definition, text) in defs.declared_formulas() {
            owners.entry(owner).or_default().push(fields.len());
            fields.push(Self {
                owner,
                key,
                definition,
                text,
                receivers: Vec::new(),
            });
        }
        if owners.is_empty() {
            return fields;
        }
        for id in defs.tag_names() {
            let mut include = |owner: &str| {
                if let Some(indices) = owners.get(owner) {
                    for &index in indices {
                        fields[index].receivers.push(id.to_owned());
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
        fields
    }
}

impl Rules {
    /// Evaluate the catalog in declaration order with its own budget. Only the open
    /// document's programs need to survive a catalog refresh.
    pub fn resolve_tags(&mut self, defs: &TagDefinitions) -> TagResults {
        let fields = TagField::collect(defs);
        let mut scopes = Scopes::new(defs);
        let mut fuel = self.fresh_fuel();
        fuel.formulas = fields.iter().map(|field| field.receivers.len()).sum();
        let mut results = TagResults::new();
        for TagField {
            owner,
            key,
            definition,
            text,
            receivers,
        } in &fields
        {
            let Some(kind) = definition.kind() else {
                continue;
            };
            let program = scopes.tag(owner).formula(text, kind);
            let cached = self.programs.contains_key(&program);
            let mut formula = self.compiled(&program);
            if formula.is_err() {
                fuel.formulas -= receivers.len();
            }
            for receiver in receivers {
                let mut property = defs.resolve_tag_property(&results, receiver, key);
                let result = formula
                    .as_deref_mut()
                    .map_err(|e| Invalid(e.to_string()))
                    .and_then(|formula| {
                        let this = inputs::Contribution(defs.property_inputs(
                            PropertyReceiver::Tag(receiver),
                            key,
                            kind,
                            None,
                            &property,
                        ));
                        fuel.run(
                            formula,
                            FormulaField {
                                definition: Some(definition),
                                key,
                                expected: Some(kind),
                            },
                            |_| inputs::Encoded::tag(&this),
                        )
                    })
                    .and_then(|evaluation| {
                        property.read_contribution = evaluation.read_contribution;
                        evaluation
                            .value
                            .map(|(_, value)| {
                                permitted_result(defs, definition, value, &fuel.references, |_| {})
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
            if !cached {
                self.programs.remove(&program);
            }
        }
        results
    }
}

impl Plan {
    fn computes(&self, index: usize, row: usize) -> bool {
        self.fields
            .get(&index)
            .is_some_and(|fields| fields.binary_search_by_key(&row, |field| field.row).is_ok())
    }

    fn evaluate(
        &self,
        document: &ResolvedFile,
        source: Inputs<'_>,
        rules: &mut Rules,
        fuel: &mut Fuel<'_>,
        validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
    ) -> Values {
        let computes = |index, row| self.computes(index, row);
        let mut inputs = source.for_outline(&document.outline);
        if fuel.formulas > 0 || self.reference_reads.is_some() {
            inputs.projected = Some(Projected {
                observer: self
                    .reference_reads
                    .as_ref()
                    .map(inputs::Observer::Calculation),
                file: document,
                current: None,
                typed_scalars: true,
                list_positions: &self.positions,
                computes: &computes,
            });
        }
        // Descendants precede parents so a child fact can include its own computed properties.
        for (&index, fields) in self.fields.iter().rev() {
            let local = fields
                .iter()
                .filter_map(|field| field.expression.cel())
                .filter(|key| key.is_local());
            for key in local.clone() {
                if rules.compiled(key).is_err() {
                    fuel.formulas -= 1;
                }
            }
            inputs.select(index);
            evaluate_node(
                document,
                index,
                fields,
                &mut inputs,
                &mut rules.programs,
                fuel,
                validate,
            );
            for key in local {
                rules.programs.remove(key);
            }
        }
        inputs.calculated
    }

    fn collect(document: &mut ResolvedFile, source: &SourceInputs) -> Self {
        let mut plan = Self::default();
        let mut prototypes = BTreeMap::new();
        let mut positions = BTreeMap::new();
        let mut scopes = Scopes::new(&document.tag_definitions);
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
            let mut receiver_scopes = BTreeMap::new();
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
                let owner = author.unwrap_or(&node.type_tag);
                let local = owner
                    .strip_prefix("self:")
                    .and_then(|id| document.local_members.get(id))
                    .map(|(_, members)| members);
                let scope = scopes.bind(owner, local, || {
                    let defs = &document.tag_definitions;
                    match local {
                        Some(members) => local_scope(defs, &node.type_tag, tags, owner, members),
                        None => scope_keys(defs, owner, &[]),
                    }
                });
                let kind = document.kind((index, *row));
                let expression = scope.property(expression, kind, sources.formula_origin(key));
                if let Some(program) = expression.cel() {
                    *plan.expressions.entry(program.clone()).or_default() += 1;
                }
                plan.fields.entry(index).or_default().push(Field {
                    scope: Arc::clone(receiver_scopes.entry(owner.to_owned()).or_insert_with(
                        || {
                            let bindings = Arc::clone(&scope.bindings);
                            if local.is_some() {
                                bindings
                            } else {
                                document.receiver_scope(index, bindings)
                            }
                        },
                    )),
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
    pub(super) fn check_declaration(&mut self, program: &Program) -> Result<(), CompilationError> {
        let cached = self.programs.contains_key(program);
        let formula = self.compiled(program)?;
        if !cached {
            formula.release_instances();
        }
        Ok(())
    }

    pub(super) fn catalog_errors(&mut self, defs: &TagDefinitions) -> super::predicates::Failures {
        let mut scopes = Scopes::new(defs);
        let mut errors = super::predicates::rule_errors(&mut scopes, self);
        errors.extend(self.property_errors(scopes));
        errors
    }

    fn property_errors(&mut self, mut scopes: Scopes<'_>) -> super::predicates::Failures {
        let mut errors = super::predicates::Failures::new();
        let defs = scopes.defs;
        let mut examine = |owner: &str, key: &str, program: &Program, scanner: Option<&str>| {
            if let Err(reason) = self.check_declaration(program) {
                let source = scanner.map_or_else(|| key.to_owned(), |id| format!("{key} ({id})"));
                errors.insert(
                    (owner.to_owned(), source),
                    format!("#{owner}: {key}: {reason}"),
                );
            }
        };
        for (owner, key, def, text) in defs.declared_formulas() {
            let program = scopes
                .tag(owner)
                .formula(&text, def.kind().unwrap_or(ValueType::Dyn));
            examine(owner, &key, &program, None);
        }
        let mut computed = |scopes: &mut Scopes<'_>,
                            owner: &str,
                            key: &str,
                            expression: &PropertyExpression,
                            scanner: Option<&str>| {
            let kind = scopes
                .defs
                .declared_property_definition(key)
                .and_then(|d| d.kind())
                .unwrap_or(ValueType::String);
            if let Some(program) = scopes
                .tag(owner)
                .property(expression.clone(), kind, FormulaOrigin::Computed)
                .cel()
            {
                examine(owner, key, program, scanner);
            }
        };
        for (owner, key, expression) in defs.authored_expressions() {
            computed(&mut scopes, owner, key, expression, None);
        }
        for root in defs.scanner_roots().filter(|r| !r.tag.computed.is_empty()) {
            let local = root.bind(defs);
            let mut scopes = Scopes::new(&local);
            for (key, expression) in &root.tag.computed {
                computed(&mut scopes, root.owner, key, expression, Some(root.package));
            }
        }
        errors
    }

    pub(super) fn load_signatures(&mut self) -> Result<(), RuntimeError> {
        while let Some(plugin) = self.pending_formats.last() {
            self.signatures
                .extend(NodeFunctions::declared_signatures(plugin)?);
            self.pending_formats.pop();
        }
        Ok(())
    }
}

/// Share compiled programs across receivers in one provider revision.
pub struct RequirementValidator {
    rules: Rules,
    last_local: Option<Program>,
    revisions: Option<Vec<(String, String)>>,
}

impl RequirementValidator {
    pub fn new(environment: &impl crate::Environment) -> Self {
        Self {
            rules: Rules::without_formats(environment),
            last_local: None,
            revisions: None,
        }
    }

    fn bind(&mut self, environment: &impl crate::Environment) {
        let formats = environment.formats();
        let revisions = formats
            .iter()
            .map(|plugin| (plugin.name.clone(), plugin.revision_hash.clone()))
            .collect();
        if self.revisions.as_ref() != Some(&revisions) {
            self.rules.programs.clear();
            self.rules.signatures.clear();
            self.rules.pending_formats = formats.to_vec();
            self.revisions = Some(revisions);
        }
        let values = environment.values();
        if !self.rules.values.revisions().eq(values.revisions()) {
            self.rules.set_values(values);
        }
    }

    pub fn catalog(
        &mut self,
        defs: &TagDefinitions,
        environment: &impl crate::Environment,
    ) -> Result<(), String> {
        super::predicates::declaration_result(self.catalog_errors(defs, environment))
    }

    /// Collect every invalid declaration, including optional properties on unused tags.
    pub fn catalog_errors(
        &mut self,
        defs: &TagDefinitions,
        environment: &impl crate::Environment,
    ) -> super::predicates::Failures {
        self.bind(environment);
        self.rules.catalog_errors(defs)
    }

    fn compile(
        &mut self,
        environment: &impl crate::Environment,
        key: &Program,
    ) -> Result<(), CompilationError> {
        if self.revisions.is_none() {
            self.bind(environment);
        }
        // The next requirement can reuse this check. Other entries have distinct local owners.
        if key.is_local()
            && self.last_local.as_ref() != Some(key)
            && let Some(previous) = self.last_local.replace(key.clone())
        {
            self.rules.programs.remove(&previous);
        }
        self.rules.check_declaration(key)
    }

    pub fn local_errors(
        &mut self,
        defs: &TagDefinitions,
        environment: &impl crate::Environment,
        base: &str,
        entry: &ViewEntry,
    ) -> super::predicates::Failures {
        let mut errors = super::predicates::Failures::new();
        if entry.properties.is_empty() {
            return errors;
        }
        let mut scopes = Scopes::new(defs);
        let scope = scopes.bind("self", Some(&entry.properties), || {
            entry_scope(defs, base, entry.assigned_tags(), entry)
        });
        for (name, member) in entry.properties.iter() {
            let def = member.property_definition();
            let Some(text) = defs.custom_formula(&def) else {
                continue;
            };
            let program = scope.formula(text, member.declared_type().kind());
            if let Err(reason) = self.compile(environment, &program) {
                let path = &entry.anchor.link.path;
                errors.insert(
                    (path.clone(), name.clone()),
                    format!("{path}: self.{name}: {reason}"),
                );
            }
        }
        errors
    }
}

fn entry_scope(
    defs: &TagDefinitions,
    base: &str,
    tags: &[String],
    entry: &ViewEntry,
) -> BTreeMap<String, String> {
    let owner = entry.id.as_ref().map(|id| format!("self:{id}"));
    local_scope(
        defs,
        base,
        tags,
        owner.as_deref().unwrap_or("self"),
        &entry.properties,
    )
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
        scope.insert(local::key(name), key);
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
    ) -> Result<(), String> {
        self.resolve_with_references(document, receiver, None)
    }

    /// The candidate overrides its own targets. Consult the supplied project revision only
    /// for a calculated reference to another file.
    pub fn resolve_with_references(
        &mut self,
        document: &mut ResolvedFile,
        receiver: &mut super::predicates::ReceiverInputs,
        load: Option<&ReferenceLoader<'_>>,
    ) -> Result<(), String> {
        receiver.children.take();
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
        let mut plan = Plan::collect(document, &receiver.source);
        let signatures = receiver
            .functions
            .as_ref()
            .map(|f| f.signatures())
            .unwrap_or_default();
        let revision = receiver.functions.as_ref().map(|f| f.revision().to_owned());
        self.bind_functions(revision, signatures);
        let mut scopes = Scopes::new(&document.tag_definitions);
        if !self.programs.is_empty() {
            self.retain_programs(&plan, &mut scopes);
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
            if let Some(load) = load {
                plan.reference_reads = Some(RefCell::default());
                fuel.references.project = ProjectReferences::Deferred {
                    load,
                    targets: OnceCell::new(),
                };
            }
        }
        let inputs = receiver.inputs();
        let mut provider_fields = ProviderFields::new();
        let values = self.values.clone();
        let mut validate = |kind: &str, text: &str| {
            let fields = provider_fields.entry(kind.to_owned()).or_default();
            if !fields.contains_key(text) {
                let parsed = values
                    .parse(kind, text)
                    .map_err(|error| error.to_string())?;
                fields.insert(text.to_owned(), parsed);
            }
            Ok(())
        };
        let mut outputs = plan.evaluate(document, inputs, self, &mut fuel, &mut validate);
        // A failed project read aborts this resolution. An invalid target is a property error.
        if let ProjectReferences::Deferred { targets, .. } = fuel.references.project
            && let Some(Err(error)) = targets.into_inner()
        {
            return Err(error);
        }
        document.reference_reads = plan
            .reference_reads
            .map(RefCell::into_inner)
            .unwrap_or_default();
        receiver.positions = plan.positions;
        for (node, fields) in plan.fields {
            for field in fields {
                let slot = (node, field.row);
                let Some(value) = outputs.remove(&slot) else {
                    continue;
                };
                if let Err(error) = &value.effective {
                    document.diagnostics.push(format!(
                        "{}: {}: {error}",
                        document.outline.nodes[node].path,
                        local::display(&field.declaration)
                    ));
                }
                document.values.insert(slot, value);
                document
                    .expressions
                    .insert(slot, field.expression.map_cel(|p| p.text));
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
                if (required.contains(key)
                    || definition.required
                        && document
                            .tag_definitions
                            .declared_property_definition(key)
                            .is_none())
                    && let Err(reason) = property.required()
                {
                    if property.effective.is_ok() || !document.expressions.contains_key(&slot) {
                        document.diagnostics.push(format!(
                            "{}: {}: {reason}",
                            node.path,
                            local::display(key)
                        ));
                    }
                    document.requirement_errors.insert(slot, reason);
                }
            }
        }
        document.provider_fields = provider_fields;
        if document.tag_definitions.has_invariants() {
            let failures = super::predicates::invariants(document, self, receiver, &mut scopes)?;
            document.diagnostics.extend(failures.values().cloned());
            document.invariant_failures = failures;
        }
        Ok(())
    }

    fn retain_programs(&mut self, plan: &Plan, scopes: &mut Scopes<'_>) {
        let invariants: BTreeSet<_> = scopes
            .defs
            .catalog_rules()
            .filter(|rule| rule.action.is_none())
            .map(|rule| scopes.rule(rule))
            .collect();
        self.programs.retain(|program, _| {
            plan.expressions.contains_key(program) || invariants.contains(program)
        });
    }

    fn fresh_fuel<'a>(&mut self) -> Fuel<'a> {
        // Recovery within a document is metered. A new file or catalog gets a fresh compilation budget.
        self.programs
            .retain(|_, program| !matches!(program, Ok(f) if f.needs_recovery()));
        Fuel {
            references: References {
                project: ProjectReferences::Ready(self.reference_targets.clone()),
                local: None,
            },
            functions: None,
            remaining: DOCUMENT_FUEL,
            formulas: 0,
        }
    }

    fn prepare_formulas<'a>(&mut self, plan: &Plan) -> Fuel<'a> {
        let mut fuel = self.fresh_fuel();
        for (program, uses) in &plan.expressions {
            if program.is_local() || self.compiled(program).is_ok() {
                fuel.formulas += uses;
            }
        }
        fuel
    }
}

enum Step<'a> {
    Template {
        template: Result<NameTemplate, String>,
        predicate: Option<&'a Program>,
    },
    Formula(&'a Program),
}

impl<'a> Step<'a> {
    fn new(field: &'a Field) -> Self {
        match &field.expression {
            PropertyExpression::Template(text) => Self::Template {
                template: NameTemplate::parse(text).map_err(|e| e.to_string()),
                predicate: None,
            },
            PropertyExpression::ConditionalTemplate { template, when } => Self::Template {
                template: NameTemplate::parse(template).map_err(|e| e.to_string()),
                predicate: Some(when),
            },
            PropertyExpression::Formula(program) => Self::Formula(program),
        }
    }

    fn program(&self) -> Option<&Program> {
        match self {
            Self::Template { predicate, .. } => *predicate,
            Self::Formula(program) => Some(program),
        }
    }

    fn dependencies(
        &self,
        names: &BTreeMap<&str, usize>,
        scope: &BTreeMap<String, String>,
    ) -> Vec<usize> {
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
pub(super) fn dependency_order(
    prerequisites: &[Vec<usize>],
) -> (VecDeque<usize>, impl Iterator<Item = usize> + use<>) {
    let mut users = vec![Vec::new(); prerequisites.len()];
    let mut counts = Vec::with_capacity(prerequisites.len());
    let mut ready = VecDeque::new();
    for (i, dependencies) in prerequisites.iter().enumerate() {
        counts.push(dependencies.len());
        if dependencies.is_empty() {
            ready.push_back(i);
        }
        for &prerequisite in dependencies {
            users[prerequisite].push(i);
        }
    }
    let mut ordered = VecDeque::with_capacity(counts.len());
    while let Some(i) = ready.pop_front() {
        ordered.push_back(i);
        for &user in &users[i] {
            counts[user] -= 1;
            if counts[user] == 0 {
                ready.push_back(user);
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
        projected: Option<Projected<'_>>,
        parsed: &Result<NameTemplate, String>,
        scope: &BTreeMap<String, String>,
        results: &Values,
        validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
    ) -> Result<String, RequiredValueError> {
        let template = parsed.as_ref().map_err(|error| Invalid(error.clone()))?;
        let node = &self.doc.outline.nodes[self.index];
        let mut values = BTreeMap::new();
        for name in template.references() {
            if values.contains_key(name) {
                continue;
            }
            let key = bound(scope, template_key(name));
            let key = self.aliases.get(key).copied().unwrap_or(key);
            if key.is_empty() {
                return Err(Invalid(format!("ambiguous property {name}")));
            }
            let slot = self.doc.property_slot(self.index, key)?;
            let text = if let Some(slot) = slot {
                if let Some(projected) = projected {
                    projected.observe(slot);
                }
                let calculated = results.get(&slot);
                let fact = calculated.or_else(|| self.doc.at(slot));
                if let Some(Err(error)) = fact.map(|p| &p.effective) {
                    return Err(error.through(key).into());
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
                    validate(kind.as_str(), &text).map_err(|cause| {
                        Invalid(format!("invalid stored {kind} value: {cause}")).through(key)
                    })?;
                }
                values.insert(name, text);
            }
        }
        template
            .render_with(&node.label, |key| values.get(key).map(String::as_str))
            .map_err(|error| Invalid(error.to_string()))
    }
}

struct Evaluation {
    // Templates interpolate the original spelling. Formula readers use the typed result.
    value: Option<(String, FieldValue)>,
    read_contribution: bool,
}

pub type ReferenceLoader<'a> = dyn Fn() -> Result<Arc<ReferenceTargets>, String> + 'a;

enum ProjectReferences<'a> {
    Ready(Arc<ReferenceTargets>),
    Deferred {
        load: &'a ReferenceLoader<'a>,
        targets: OnceCell<Result<Arc<ReferenceTargets>, String>>,
    },
}

struct References<'a> {
    project: ProjectReferences<'a>,
    local: Option<(String, ReferenceTargets)>,
}

impl References<'_> {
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
        observe: &mut impl FnMut(&str),
    ) -> Result<(), String> {
        let path = Reference::path_in_text(marker).ok_or("expected a node reference")?;
        let targets = match &self.local {
            Some((file, nodes)) if outline::source_file(path) == *file => nodes,
            _ => match &self.project {
                ProjectReferences::Ready(project) => project.as_ref(),
                ProjectReferences::Deferred { load, targets } => {
                    let project = targets.get_or_init(load).as_deref().map_err(Clone::clone)?;
                    if project.contains_key(path) {
                        observe(path);
                    }
                    project
                }
            },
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

struct Fuel<'a> {
    references: References<'a>,
    functions: Option<Arc<NodeFunctions>>,
    remaining: u64,
    formulas: usize,
}

struct FormulaField<'a> {
    definition: Option<&'a PropertyDefinition>,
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
}

impl Fuel<'_> {
    fn run<'a>(
        &mut self,
        formula: &mut Formula,
        field: FormulaField<'_>,
        encode: impl FnOnce(usize) -> inputs::Encoded<'a>,
    ) -> Result<Evaluation, RequiredValueError> {
        let allowance = self.remaining / self.formulas.max(1) as u64;
        self.formulas = self.formulas.saturating_sub(1);
        let mut remaining = allowance;
        let encoded = encode(inputs::byte_limit(remaining));
        let result = encoded
            .read(&mut remaining)
            .map_err(Invalid)
            .and_then(|json| {
                let (text, read_contribution) = formula
                    .evaluate_property(json, &mut remaining, self.functions.clone(), field.expected)
                    .map_err(|error| match error {
                        CelError::MissingInput => RequiredValueError::MissingInput,
                        CelError::Dependency(error) => error.into(),
                        CelError::PendingProperty(key) => RequiredValueError::PendingProperty(key),
                        CelError::MissingNodeInput(reason) => {
                            RequiredValueError::MissingNodeInput(reason)
                        }
                        error => Invalid(error.to_string()),
                    })?;
                let value = text
                    .map(|text| {
                        let parsed = field.parse(&text)?;
                        Ok((text, parsed))
                    })
                    .transpose()
                    .map_err(Invalid)?;
                Ok(Evaluation {
                    value,
                    read_contribution,
                })
            });
        self.remaining -= allowance - remaining;
        result
    }
}

fn evaluate_node<'a>(
    doc: &'a ResolvedFile,
    index: usize,
    fields: &'a [Field],
    inputs: &mut DocumentInputs<'a>,
    programs: &mut Programs,
    fuel: &mut Fuel<'_>,
    validate: &mut impl FnMut(&str, &str) -> Result<(), String>,
) {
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
    let mut expressions: Vec<_> = fields.iter().map(Step::new).collect();
    // A formula joins the waiting list only after CEL requests a pending result.
    let mut ready: VecDeque<_> = (0..fields.len()).collect();
    let mut waiting = vec![Vec::new(); fields.len()];
    let completed = inputs.calculated.len() + fields.len();
    while inputs.calculated.len() < completed {
        if ready.is_empty() {
            // Each waiter has one outstanding read. Peeling the reverse graph leaves only cycle members.
            let (_, cycles) = dependency_order(&waiting);
            for i in cycles {
                let slot = (index, fields[i].row);
                let property =
                    calculated(doc, slot, Err(Invalid("cyclic property reference".into())));
                inputs.calculated.insert(slot, property);
                ready.extend(waiting[i].drain(..));
            }
            ready.retain(|&i| !inputs.calculated.contains_key(&(index, fields[i].row)));
        }
        let Some(i) = ready.pop_front() else { break };
        if expressions[i].program().is_none()
            && let Some(prerequisite) = expressions[i]
                .dependencies(&by_name, &fields[i].scope)
                .into_iter()
                .find(|&j| !inputs.calculated.contains_key(&(index, fields[j].row)))
        {
            waiting[prerequisite].push(i);
            continue;
        }
        let field = &fields[i];
        let purpose = field.expression.cel().map(|p| &p.scope.purpose);
        inputs.scope = Some(Arc::clone(&field.scope));
        if let Some(projected) = &mut inputs.projected {
            projected.current = Some((index, field.row));
            // Existing computed rules compare source scalars to their display text.
            projected.typed_scalars =
                !matches!(purpose, Some(CelUsage::Legacy(_) | CelUsage::Guard));
        }
        let expression = &mut expressions[i];
        let definition = doc.property_definitions.get(&field.declaration);
        let declaration = || {
            definition.ok_or_else(|| {
                Invalid(format!(
                    "missing property declaration {}",
                    local::display(&field.declaration)
                ))
            })
        };
        let kind = definition.and_then(PropertyDefinition::kind);
        let result_kind = if matches!(expression, Step::Formula(_)) {
            kind.unwrap_or(ValueType::String)
        } else {
            ValueType::Boolean
        };
        inputs.this = if matches!(expression, Step::Formula(_)) {
            doc.at((index, field.row))
                .zip(doc.receiver(index))
                .map(|(bound, receiver)| {
                    inputs::Contribution(
                        doc.tag_definitions.property_inputs(
                            receiver,
                            &field.declaration,
                            result_kind,
                            doc.child_defaults
                                .get(&(index, field.row))
                                .map(|d| &d.value),
                            bound,
                        ),
                    )
                })
        } else {
            None
        };
        // Legacy computed expressions can return a source scalar as text, such as a checkbox's "true".
        // The declaration parser still validates it before publication.
        let expected = match result_kind {
            ValueType::Boolean
            | ValueType::Integer
            | ValueType::BoundedInteger(_)
            | ValueType::Number
            | ValueType::String
                if matches!(purpose, Some(CelUsage::Legacy(_))) =>
            {
                None
            }
            _ => Some(result_kind),
        };
        let mut read_contribution = false;
        let evaluated = expression.program().map(|text| {
            programs
                .get_mut(text)
                .ok_or_else(|| Invalid("missing compiled formula".into()))
                .and_then(|formula| {
                    let definition = match expression {
                        Step::Formula(_) => Some(declaration()?),
                        Step::Template { .. } => None,
                    };
                    fuel.run(
                        formula.as_mut().map_err(|e| Invalid(e.to_string()))?,
                        FormulaField {
                            definition,
                            key: &field.declaration,
                            expected,
                        },
                        |limit| inputs.encode(limit),
                    )
                })
                .map(|evaluation| {
                    read_contribution = evaluation.read_contribution;
                    evaluation.value
                })
        });
        // Only a read that executes has to wait. Each retry still consumes fuel.
        if let Some(Err(RequiredValueError::PendingProperty(key))) = &evaluated
            && let Some(prerequisite) = by_name.get(bound(&field.scope, key))
            && !inputs
                .calculated
                .contains_key(&(index, fields[*prerequisite].row))
        {
            fuel.formulas += 1;
            waiting[*prerequisite].push(i);
            continue;
        }
        let slot = (index, field.row);
        if let Step::Template { predicate, .. } = expression
            && matches!(&evaluated, Some(Ok(Some((_, FieldValue::Flag(true))))))
        {
            // Only an active template depends on its interpolated properties.
            *predicate = None;
            ready.push_front(i);
            continue;
        }
        let template_result = |text: String| {
            let value = parse_result(declaration()?, &text).map_err(Invalid)?;
            Ok(Some((text, value)))
        };
        let result = match (expression, evaluated) {
            (_, Some(Err(error))) => Err(error),
            (Step::Formula(_), Some(value)) => value,
            (Step::Template { .. }, Some(Ok(Some((_, FieldValue::Flag(false)))))) => {
                template_result(String::new())
            }
            (Step::Template { template, .. }, None) => values
                .template(
                    inputs.projected,
                    template,
                    &field.scope,
                    &inputs.calculated,
                    validate,
                )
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
                |path| {
                    if let Some(projected) = inputs.projected {
                        projected.record_target(path);
                    }
                },
            )
            .map_err(Invalid)?;
            values.spellings.insert(field.row, text);
            Ok(Some(value))
        });
        let mut property = calculated(doc, slot, result);
        property.read_contribution = read_contribution;
        inputs.calculated.insert(slot, property);
        ready.extend(waiting[i].drain(..));
    }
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
    references: &References<'_>,
    mut observe: impl FnMut(&str),
) -> Result<FieldValue, String> {
    if !definition.permits(defs, &value) {
        return Err("result is outside the declaration's allowed values".into());
    }
    let mut check = |marker: &String| {
        references.check(
            marker,
            definition.value_type.target_tag(),
            defs,
            &mut observe,
        )
    };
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
        read_contribution: false,
        local: doc.at(slot).and_then(|value| value.local.clone()),
        effective: result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::predicates::ReceiverInputs;
    use ardent_core::config::Config;
    use ardent_core::outline::{Outline, ScannedNode};
    use ardent_format::CelAtom;

    #[test]
    fn sync_and_browser_agree_on_unused_computed_properties_and_rules()
    -> Result<(), Box<dyn std::error::Error>> {
        let source = r#"schema: 1
tag-definitions:
  review:
    properties: {score: integer}
    computed:
      review.score: {formula: 'node.name + 1'}
    preconditions:
      delete-node: [{name: deny, formula: '1', message: Nope}]
"#;
        let mut rules = Rules::default();
        for (text, count) in [
            (source.to_owned(), 2),
            (source.replace("formula: '1'", "formula: 'true'"), 1),
            (
                source
                    .split("    preconditions:")
                    .next()
                    .ok_or("missing tag")?
                    .to_owned(),
                1,
            ),
            (source.replace("node.name + 1", "1"), 1),
        ] {
            let defs = Config::from_yaml(&text)?.tag_definitions;
            let sync = RequirementValidator::new(&defs).catalog_errors(&defs, &defs);
            assert_eq!(sync.len(), count, "{sync:?}");
            let (_, failures) = rules.inspect_tags(&defs, &[]);
            assert_eq!(failures?, sync);
        }
        Ok(())
    }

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
        let fields = TagField::collect(&config.tag_definitions);
        let mut uses = BTreeMap::new();
        for field in &fields {
            *uses.entry(field.text.as_str()).or_insert(0) += field.receivers.len();
        }
        assert_eq!(uses, BTreeMap::from([("1", 8), ("2", 1)]));
        let review: Vec<_> = fields.iter().filter(|field| field.text == "1").collect();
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
    fn catalog_shares_scopes_across_distinct_formulas() -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  task:
    properties:
      first: {type: integer, formula: '1'}
      second: {type: integer, formula: '2'}
      done: {type: boolean, formula: 'true'}
    requires: [task.first]
  other:
    properties:
      first: string
      answer: {type: integer, formula: "node.properties['task.first'] + 1"}
"#,
        )?
        .tag_definitions;
        let mut validator = RequirementValidator::new(&defs);
        validator.catalog(&defs, &defs)?;
        let programs = &validator.rules.programs;
        let find = |text| {
            programs
                .keys()
                .find(|p| p.text == text)
                .ok_or("missing formula")
        };
        let first = find("1")?;
        let second = find("2")?;
        assert!(Arc::ptr_eq(&first.scope, &second.scope));
        assert!(!Arc::ptr_eq(&first.scope, &find("true")?.scope));
        let other = find("node.properties['task.first'] + 1")?;
        assert!(Arc::ptr_eq(
            &first.scope.declarations,
            &other.scope.declarations
        ));
        assert!(Arc::ptr_eq(&first.scope.qualified, &other.scope.qualified));
        assert!(Arc::ptr_eq(
            &first.scope.qualified,
            &find("true")?.scope.qualified
        ));
        for (program, kind) in [(first, CelAtom::Integer), (other, CelAtom::Text)] {
            let fields = &program.scope.properties;
            assert!(
                fields
                    .iter()
                    .any(|(key, ty)| key == "first" && ty.item == kind)
            );
            assert!(!fields.iter().any(|(key, _)| key == "task.first"));
        }
        Ok(())
    }

    #[test]
    fn catalog_reuses_document_instances_and_drops_temporary_ones()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  open: {properties: {total: {type: integer, formula: '7'}}}
  unused: {properties: {total: {type: integer, formula: '7'}}}
  inherited: {base: unused}
  invalid: {properties: {total: {type: integer, formula: 'true'}}}
"#,
        )?
        .tag_definitions;
        let open = Scopes::new(&defs)
            .tag("open")
            .formula("7", ValueType::Integer);
        let mut rules = Rules::default();
        rules.compiled(&open)?;
        for _ in 0..2 {
            let results = rules.resolve_tags(&defs);
            for (tag, key) in [
                ("open", "open.total"),
                ("unused", "unused.total"),
                ("inherited", "unused.total"),
            ] {
                assert_eq!(
                    defs.resolve_tag_property(&results, tag, key).required()?,
                    &FieldValue::Integer(7)
                );
            }
            assert!(results["invalid"]["invalid.total"].effective.is_err());
            assert_eq!(rules.programs.len(), 1);
            assert!(
                !rules.programs[&open]
                    .as_ref()
                    .map_err(Clone::clone)?
                    .needs_recovery()
            );
        }
        Ok(())
    }

    #[test]
    fn retain_only_invariants_in_the_current_scope() -> Result<(), Box<dyn std::error::Error>> {
        let mut rules = Rules::default();
        let plan = Plan::default();
        for kind in ["integer", "string", "boolean"] {
            let config = Config::from_yaml(&format!(
                "schema: 1\ntag-definitions:\n  task:\n    properties: {{field: {kind}}}\n    invariants: [{{name: ready, formula: 'true', message: Wait}}]\n"
            ))?;
            let mut scopes = Scopes::new(&config.tag_definitions);
            let rule = config
                .tag_definitions
                .declared_rules()
                .next()
                .ok_or("rule")?;
            let key = scopes.rule(rule);
            let property = scopes.tag("task").formula("true", ValueType::Boolean);
            rules.compiled(&property)?;
            rules.retain_programs(&plan, &mut scopes);
            assert!(rules.programs.is_empty());
            rules.compiled(&key)?;
            rules.retain_programs(&plan, &mut Scopes::new(&config.tag_definitions));
            assert_eq!(rules.programs.keys().collect::<Vec<_>>(), [&key]);
        }
        rules.retain_programs(&plan, &mut Scopes::new(&TagDefinitions::default()));
        assert!(rules.programs.is_empty());
        Ok(())
    }

    #[test]
    fn local_instances_live_only_while_evaluating_their_node()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::view::ViewFile;

        let entry = ViewFile::from_yaml(
            r#"schema: 1
entries:
- anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
  properties: {count: {type: integer, formula: 'children.size() + 7'}}
  fields: {}
"#,
        )?
        .entries
        .remove(0);
        let headings: Vec<_> = (0..12)
            .map(|i| ScannedNode {
                kind: "heading".into(),
                declared_name: false,
                label: i.to_string(),
                range: 0..0,
                label_ranges: vec![],
                children: vec![],
            })
            .collect();
        let outline = Outline::build("test", "file", b"", &headings);
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  task:
    invariants:
      - name: local
        formula: "property(self.count).name == 'count' && node.properties['self.count'] == 7"
        message: Missing local count
"#,
        )?
        .tag_definitions;
        let definition = defs
            .entry_property_definition(&entry, "self.count")
            .ok_or("count")?;
        let tags = (1..=headings.len())
            .map(|i| (i, vec!["task".into()]))
            .collect();
        let mut file = ResolvedFile::new(outline, defs, tags);
        for i in 1..=headings.len() {
            let id = format!("4k2m9q{i:04}");
            let key = format!("self:{id}.count");
            file.local_members.insert(id, (i, entry.properties.clone()));
            file.property_definitions
                .insert(key.clone(), definition.clone());
            file.bind((i, 0), key, None, None);
        }
        let mut rules = Rules::default();
        let plan = Plan::collect(&mut file, &SourceInputs::default());
        assert_eq!(rules.prepare_formulas(&plan).formulas, headings.len());
        assert!(rules.programs.is_empty());
        rules.resolve(&mut file, &mut ReceiverInputs::default())?;
        assert!(file.invariant_failures.is_empty(), "{:?}", file.diagnostics);
        assert_eq!(rules.programs.len(), 1, "one shared invariant");
        assert!(rules.programs.keys().all(|program| !program.is_local()));
        for i in 1..=headings.len() {
            assert_eq!(
                file.text((i, 0)).as_deref(),
                Some("7"),
                "{:?}",
                file.diagnostics
            );
        }
        Ok(())
    }

    #[test]
    fn only_external_results_need_a_successful_project_read()
    -> Result<(), Box<dyn std::error::Error>> {
        let config = r#"schema: 1
tag-definitions:
  review:
    properties:
      link: {type: reference, formula: '"@[TARGET]"'}
"#;
        for target in ["notes.md", "other.md"] {
            let defs = Config::from_yaml(&config.replace("TARGET", target))?.tag_definitions;
            let mut outline = Outline::build("test", "notes.md", b"", &[]);
            outline.nodes[0].type_tag = "system.node".into();
            let tags = BTreeMap::from([(0, vec!["review".into()])]);
            let mut file = ResolvedFile::new(outline, defs, tags);
            file.bind((0, 0), "review.link".into(), None, None);
            let result = Rules::default().resolve_with_references(
                &mut file,
                &mut ReceiverInputs::default(),
                Some(&|| Err("project read cancelled".into())),
            );
            if target == "notes.md" {
                result?;
                assert_eq!(file.text((0, 0)).as_deref(), Some("@[notes.md]"));
            } else {
                assert_eq!(result, Err("project read cancelled".into()));
            }
        }
        Ok(())
    }

    #[test]
    fn templates_and_deferred_reads_share_calculated_rows_across_nodes()
    -> Result<(), Box<dyn std::error::Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  review:
    properties:
      count:
        type: integer
        formula: >-
          children.size() == 0 ? 1 : {'items':children}.items[0].properties['co' + 'unt'] + 1
    computed:
      system.node.label: {template: 'Count ${count}'}
"#,
        )?
        .tag_definitions;
        let child = ScannedNode {
            kind: "heading".into(),
            declared_name: true,
            label: "Child".into(),
            range: 0..1,
            label_ranges: vec![],
            children: vec![],
        };
        let mut outline = Outline::build("test", "notes", b"x", &[child]);
        for node in &mut outline.nodes {
            node.type_tag = "system.node".into();
        }
        let tags = (0..2).map(|i| (i, vec!["review".into()])).collect();
        let mut file = ResolvedFile::new(outline, defs, tags);
        for i in 0..2 {
            file.bind((i, 0), LABEL.into(), None, None);
            file.bind((i, 1), "review.count".into(), None, None);
        }
        Rules::default().resolve(&mut file, &mut ReceiverInputs::default())?;
        assert_eq!(
            file.text((0, 0)).as_deref(),
            Some("Count 2"),
            "{:?}",
            file.diagnostics
        );
        assert_eq!(
            file.text((1, 0)).as_deref(),
            Some("Count 1"),
            "{:?}",
            file.diagnostics
        );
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
        let mut rules = Rules::default();
        let key = Scopes::new(&TagDefinitions::default())
            .tag("test")
            .formula("node.label", ValueType::String);
        let plan = Plan {
            expressions: [(key.clone(), 2)].into(),
            ..Plan::default()
        };
        let mut limited = rules.prepare_formulas(&plan);
        limited.remaining = 500_000;
        let evaluate = |fuel: &mut Fuel<'_>, rules: &mut Rules, index| {
            let mut inputs = Inputs {
                properties: &source,
                source_error: None,
                stored: &stored,
            }
            .for_outline(&outline);
            inputs.select(index);
            let formula = rules
                .programs
                .get_mut(&key)
                .expect("compiled label")
                .as_mut()
                .expect("valid label");
            fuel.run(
                formula,
                FormulaField {
                    definition: None,
                    key: LABEL,
                    expected: Some(ValueType::String),
                },
                |limit| inputs.encode(limit),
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
mod corpus;

#[cfg(test)]
mod requirements_tests {
    use super::*;
    use ardent_core::config::Config;

    #[test]
    fn catalog_and_entries_share_compilation_but_recheck_each_scope()
    -> Result<(), Box<dyn std::error::Error>> {
        use crate::Environment;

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
            "schema: 1\nentries:\n- anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}\n  properties: {due: {type: integer, formula: 'node.properties.start + 1'}, start: integer}\n  requires: ['self.due', 'self.start']\n  fields: {}\n"
        )?.entries.remove(0);
        for base in ["scheduled", "task"] {
            assert!(validator.local_errors(&defs, &env, base, &entry).is_empty());
        }
        assert_eq!(
            env.1.get(),
            1,
            "the plan reuses the catalog's compiled formula"
        );
        entry.requires.pop();
        assert!(
            validator
                .local_errors(&defs, &env, "task", &entry)
                .is_empty()
        );
        assert_eq!(env.1.get(), 1);
        Ok(())
    }

    #[test]
    fn required_formula_depends_only_on_successful_selections()
    -> Result<(), Box<dyn std::error::Error>> {
        let yaml = r#"schema: 1
tag-definitions:
  review:
    properties:
      count: {type: integer, formula: '4'}
      other: {type: integer, formula: '8'}
      ok: {type: boolean, formula: "(node.properties[KEY] == 4) || true"}
    requires: [review.count, review.ok]
"#;
        for key in [
            "{1:'count'}[node.in_section?1:0]",
            "['count'][node.in_section?0:1]",
            "{true:node.in_section}[node.in_section]?'count':'other'",
            "[1].all(x,x==1)?'count':'other'",
            "[1,2].exists(x,x==1)?'count':'other'",
            "[1,2].exists_one(x,x==1)?'count':'other'",
            "([true][1] && true)?'other':'count'",
            "([true][1] || false)?'count':'other'",
            "([node.in_section?'count':'other']+{'a':0}.map(x,{true:'v'}[node.in_section]))[0]",
            "([node.in_section?'count':'other']+(children+[node]).map(x,{true:'v'}[node.in_section]))[0]",
            "[node.in_section?'count':'other',{true:1}[node.in_section]][0]",
            "[0,1].map(i,i==0?(node.in_section?'count':'other'):{true:'v'}[node.in_section])[0]",
            "[0,1].filter(i,i==0?true:{true:true}[node.in_section]).map(i,node.in_section?'count':'other')[0]",
            "{'key':(node.in_section?'count':'other'),'v':{true:1}[node.in_section]}.key",
        ] {
            let defs = Config::from_yaml(&yaml.replace("KEY", key))?.tag_definitions;
            validate_requirements(&defs, &defs)?;
        }
        for key in [
            "node.name",
            "node.in_section?'count':'other'",
            "[1].all(x,node.in_section)?'count':'other'",
            "([node.in_section?'count':'other']+children.map(x,{true:'v'}[node.in_section]))[0]",
        ] {
            let defs = Config::from_yaml(&yaml.replace("KEY", key))?.tag_definitions;
            validate_requirements(&defs, &defs)?;
        }
        Ok(())
    }

    #[test]
    fn validation_keeps_checked_types_without_retaining_guest_instances()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::fmt::Write;
        let mut yaml = String::from("schema: 1\ntag-definitions:\n");
        for n in 0..12 {
            writeln!(yaml, "  tag{n}:")?;
            writeln!(
                yaml,
                "    properties: {{total: {{type: integer, formula: 'node.properties.count + 1'}}, count: integer}}"
            )?;
        }
        let defs = Config::from_yaml(&yaml)?.tag_definitions;
        let mut validator = RequirementValidator::new(&defs);
        validator.catalog(&defs, &defs)?;
        assert_eq!(validator.rules.programs.len(), 12);
        for program in validator.rules.programs.values() {
            let formula = program.as_ref().map_err(Clone::clone)?;
            assert!(formula.needs_recovery());
            assert_eq!(
                formula.checked().ok_or("missing type")?.type_name,
                "Integer"
            );
        }
        Ok(())
    }

    #[test]
    fn validating_entries_retains_one_local_program() -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::view::ViewFile;
        let defs = Config::from_yaml("schema: 1")?.tag_definitions;
        let mut validator = RequirementValidator::new(&defs);
        let mut entry = ViewFile::from_yaml(
            r#"schema: 1
entries:
- anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
  properties: {count: {type: integer, formula: '7'}}
  requires: ['self.count']
  fields: {}
"#,
        )?
        .entries
        .remove(0);
        for n in 0..12 {
            entry.id = Some(format!("4k2m9q{n:04}"));
            assert!(
                validator
                    .local_errors(&defs, &defs, ROOT, &entry)
                    .is_empty()
            );
            assert!(
                validator
                    .local_errors(&defs, &defs, ROOT, &entry)
                    .is_empty()
            );
            assert_eq!(validator.rules.programs.len(), 1);
        }
        Ok(())
    }

    #[test]
    fn indexed_local_reads_defer_the_result_check_until_execution()
    -> Result<(), Box<dyn std::error::Error>> {
        use ardent_core::view::ViewFile;
        let defs = Config::from_yaml("schema: 1")?.tag_definitions;
        let mut validator = RequirementValidator::new(&defs);
        let yaml = r#"schema: 1
entries:
- id: 4k2m9qx7tb
  anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
  properties:
    state: string
    count: {type: integer, formula: 'node.properties["self:4k2m9qx7tb.state"]'}
  requires: ['self.count', 'self.state']
  fields: {}
"#;
        let entry = ViewFile::from_yaml(yaml)?.entries.remove(0);
        assert!(
            validator
                .local_errors(&defs, &defs, ROOT, &entry)
                .is_empty()
        );
        let mut entry = ViewFile::from_yaml(&yaml.replace("state: string", "state: integer"))?
            .entries
            .remove(0);
        assert!(
            validator
                .local_errors(&defs, &defs, ROOT, &entry)
                .is_empty()
        );
        entry.requires.pop();
        assert!(
            validator
                .local_errors(&defs, &defs, ROOT, &entry)
                .is_empty()
        );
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
        validate_requirements(&defs, &TagDefinitions::default())?;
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
    fn required_outputs_follow_executed_reads_in_the_declaring_scope() -> Result<(), String> {
        for expression in [
            r#"node.properties["st" + "art"]"#,
            r#"node.properties["task." + "start"]"#,
            r#"node.properties["task." + string("start")]"#,
        ] {
            validate(expression, "task.due,task.start")?;
            validate(expression, "task.due")?;
        }
        let formula = "true ? 1 : node.properties.start";
        validate(formula, "")?;
        validate(formula, "task.alarm,task.due,task.start")?;
        validate(formula, "task.alarm,task.due")?;
        for expression in [
            "node.properties[node.name]",
            "children[0].properties.start",
            "node.properties.alarm",
            "null",
            "true ? null : 1",
        ] {
            validate(expression, "task.alarm,task.due,task.start")?;
        }
        validate("[1][0]", "task.due")?;
        validate("[1].map(x,x==1 ? 2 : null).only()", "task.due")?;
        validate("node.in_section ? null : 1", "task.due")?;
        validate("this.value", "task.due")?;
        Ok(())
    }
}
