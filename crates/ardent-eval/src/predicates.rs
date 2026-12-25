//! Evaluate predicates against the same typed facts used by property formulas.
use std::borrow::Cow;
use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use crate::ResolvedFile;
use crate::program::{Program, Scopes};
use ardent_core::actions::AuthorizedWorkspaceAction;
use ardent_core::project_tags::TagResults;
use ardent_core::properties::{EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::{
    RequiredValueError, ResolvedRule, SOURCE_RANGE, TagDefinitions, TagSource, ValueType, local,
};
use ardent_core::view::FieldValue;
use ardent_format::{
    CelAtom, CelEntityKind, CelError, CelInput, CelMapKind, CelMapRequest, CelMaps, FormatPlugin,
    Formula, NodeFunctions,
};
use jiff::ZonedDateTime;
use serde_json::{Value, json};

use super::{DOCUMENT_FUEL, Inputs, Rules, inherited, inputs};
use crate::{CompilationError, Environment, SourceInputs, StoredInputs, requirements};

#[derive(Default)]
pub struct ReceiverInputs {
    pub source: SourceInputs,
    pub source_error: Option<String>,
    pub stored: StoredInputs,
    pub positions: BTreeMap<usize, usize>,
    pub children: inputs::ChildIndex,
    pub functions: Option<Arc<NodeFunctions>>,
}

impl ReceiverInputs {
    pub(super) fn property_error(
        &self,
        file: &ResolvedFile,
        node: usize,
        key: &str,
    ) -> Option<String> {
        let defs = &file.tag_definitions;
        if let Some(view) = defs.property_view(key) {
            return self.stored.error_at(view, node);
        }
        let error = self.source_error.as_ref()?;
        // The outline and tag assignments remain available when the format cannot supply its fields.
        if matches!(
            key,
            "system.root.name" | "system.root.base" | "system.root.tags" | SOURCE_RANGE
        ) {
            return None;
        }
        let base = &file.outline.nodes.get(node)?.type_tag;
        defs.is_format_member(base, key)
            .then(|| format!("source properties unavailable: {error}"))
    }

    pub(super) fn inputs(&self) -> Inputs<'_> {
        Inputs {
            properties: &self.source,
            source_error: self.source_error.as_deref(),
            stored: &self.stored,
        }
    }
}

#[derive(Default)]
pub struct ActionContext {
    pub inputs: ReceiverInputs,
    pub programs: Rules,
}

pub type Failures = BTreeMap<(String, String), String>;

impl Rules {
    pub fn from_environment(environment: &impl Environment) -> Self {
        Self {
            pending_formats: environment.formats().to_vec(),
            ..Self::without_formats(environment)
        }
    }

    pub(super) fn without_formats(environment: &impl Environment) -> Self {
        Self {
            values: environment.values(),
            reference_targets: environment.reference_targets(),
            cache_dir: environment.compilation_dir().map(std::path::Path::to_owned),
            ..Default::default()
        }
    }
}

pub fn validate_declarations(
    defs: &TagDefinitions,
    environment: &impl Environment,
) -> Result<(), String> {
    if !defs.has_invariants() && !defs.has_preconditions() {
        return Ok(());
    }
    declaration_result(rule_errors(
        &mut Scopes::new(defs),
        &mut Rules::from_environment(environment),
    ))
}

pub(super) fn declaration_result(errors: Failures) -> Result<(), String> {
    if errors.is_empty() {
        return Ok(());
    }
    Err(errors.into_values().collect::<Vec<_>>().join("\n"))
}

pub(super) fn rule_errors(scopes: &mut Scopes<'_>, programs: &mut Rules) -> Failures {
    let mut failures = Failures::new();
    scopes.for_each_rule(|scopes, rule, scanner| {
        if let Err(cause) = programs.check_declaration(&scopes.rule(rule)) {
            let key = scanner.map_or_else(
                || rule.id(),
                |root| format!("{} ({})", rule.id(), root.package),
            );
            failures.insert(
                (rule.owner.to_owned(), key),
                rule.failure(rule.owner, cause),
            );
        }
    });
    failures
}

fn evaluate(
    program: &mut Formula,
    input: CelInput<'_>,
    fuel: &mut u64,
    functions: Option<Arc<NodeFunctions>>,
) -> Result<(), CelError> {
    match program
        .evaluate_property(input, fuel, functions, Some(ValueType::Boolean))?
        .0
        .as_deref()
    {
        Some("true") => Ok(()),
        Some(_) => Err(CelError::Evaluation("condition is false".into())),
        None => Err(CelError::Evaluation("missing result".into())),
    }
}

struct RuleInput<'a> {
    data: Value,
    maps: Box<dyn CelMaps + 'a>,
    functions: Option<Arc<NodeFunctions>>,
}

// Compare facts across revisions only for invariant checks. Outline handles are revision-local.
impl RuleInput<'_> {
    fn evaluate(
        &self,
        program: &mut Formula,
        fuel: &mut u64,
        maps: &dyn CelMaps,
    ) -> Result<(), CelError> {
        let input = CelInput {
            json: &self.data.to_string(),
            maps: Some(maps),
        };
        evaluate(program, input, fuel, self.functions.clone())
    }
}

fn facts<'a>(
    doc: &'a ResolvedFile,
    receiver: &'a ReceiverInputs,
    observer: Option<inputs::Observer<'a>>,
    index: usize,
    program: &Program,
    fuel: &mut u64,
) -> Result<RuleInput<'a>, String> {
    let scope = Arc::clone(&program.scope.bindings);
    let mut context = receiver.inputs().for_outline(&doc.outline);
    context.children = Cow::Borrowed(&receiver.children);

    context.projected = Some(inputs::Projected {
        observer,
        file: doc,
        current: None,
        typed_scalars: true,
        list_positions: &receiver.positions,
        computes: &|_, _| false,
    });
    context.scope = Some(doc.receiver_scope(index, scope));
    context.select(index);
    let encoded = context.encode(inputs::byte_limit(*fuel));
    let data = serde_json::from_str(encoded.read(fuel)?.json).map_err(|e| e.to_string())?;
    Ok(RuleInput {
        data,
        maps: Box::new(context),
        functions: receiver.functions.clone(),
    })
}

fn record<'a>(
    failures: &mut Failures,
    target: &str,
    rule: ResolvedRule<'_>,
    program: Result<&mut Formula, CompilationError>,
    input: impl FnOnce(&mut u64) -> Result<RuleInput<'a>, String>,
    fuel: &mut u64,
) {
    let result = program.map_err(|e| e.to_string()).and_then(|program| {
        let input = input(fuel)?;
        input
            .evaluate(program, fuel, input.maps.as_ref())
            .map_err(|e| e.to_string())
    });
    if let Err(cause) = result {
        failures.insert((target.into(), rule.id()), rule.failure(target, cause));
    }
}

pub(super) fn invariants(
    doc: &ResolvedFile,
    programs: &mut Rules,
    receiver: &mut ReceiverInputs,
    scopes: &mut Scopes<'_>,
) -> Result<Failures, String> {
    let mut failures = Failures::new();
    let mut remaining = DOCUMENT_FUEL;
    for (i, node) in doc.outline.nodes.iter().enumerate() {
        let tags = doc.tags.get(&i).map_or(&[][..], Vec::as_slice);
        for rule in doc
            .tag_definitions
            .rules(&node.type_tag, tags, None)
            .map_err(|e| e.to_string())?
        {
            let binding = scopes.rule(rule);
            record(
                &mut failures,
                &node.path,
                rule,
                programs.compiled(&binding),
                |fuel| facts(doc, receiver, None, i, &binding, fuel),
                &mut remaining,
            );
        }
    }
    Ok(failures)
}

struct TagMaps<'a> {
    defs: &'a TagDefinitions,
    results: &'a TagResults,
    id: &'a str,
    scope: Arc<BTreeMap<String, String>>,
    bindings: OnceCell<Result<BTreeMap<String, String>, String>>,
}

fn tag_input<'a>(
    defs: &'a TagDefinitions,
    results: &'a TagResults,
    id: &'a str,
    program: &Program,
) -> RuleInput<'a> {
    RuleInput {
        data: json!({"entity":{"qualified_name":id,"properties":[0,false]},"children":[],"descendants":[]}),
        maps: Box::new(TagMaps {
            defs,
            results,
            id,
            scope: Arc::clone(&program.scope.bindings),
            bindings: OnceCell::new(),
        }),
        functions: None,
    }
}

impl TagMaps<'_> {
    fn bindings(&self) -> Result<&BTreeMap<String, String>, CelError> {
        self.bindings
            .get_or_init(|| {
                let keys = self
                    .defs
                    .property_keys(self.id, &[])
                    .map_err(|e| e.to_string())?;
                let aliases = inputs::unique_names(keys.iter().map(String::as_str));
                let mut bindings = BTreeMap::new();
                for key in &keys {
                    let short = key.rsplit('.').next().unwrap_or(key);
                    let display = if aliases.get(short) == Some(&"") {
                        key
                    } else {
                        short
                    };
                    let names = inputs::requested_keys(None, Some(&self.scope), display, key);
                    for name in names.into_iter().flatten() {
                        bindings.insert(name.into_owned(), key.clone());
                    }
                }
                Ok(bindings)
            })
            .as_ref()
            .map_err(|reason| CelError::Evaluation(reason.clone()))
    }

    fn value(&self, key: &str, request: &CelMapRequest) -> Option<Value> {
        let property = self.defs.resolve_tag_property(self.results, self.id, key);
        Some(match property.effective {
            Ok(value) => {
                let value = value?;
                inputs::requested_value(request, || {
                    let kind = self
                        .defs
                        .declared_property_definition(key)
                        .and_then(|d| d.kind())
                        .unwrap_or(ValueType::String);
                    inputs::encode_value(kind, key, Some(&value))
                })
            }
            Err(error) => inputs::dependency_failure(key, &error),
        })
    }
}

impl CelMaps for TagMaps<'_> {
    fn read(&self, _: usize, _: CelMapKind, request: &CelMapRequest) -> Result<String, CelError> {
        let mut props = json!({});
        let bindings = self.bindings()?;
        if let Some(name) = request.key() {
            if let Some(value) = bindings.get(name).and_then(|key| self.value(key, request)) {
                props[name] = value;
            }
        } else {
            // Resolve one value for all remaining spellings of a declaration.
            let mut grouped = BTreeMap::<_, Vec<_>>::new();
            for (name, key) in bindings {
                if request.includes(name) {
                    grouped.entry(key).or_default().push(name);
                }
            }
            for (key, mut names) in grouped {
                if let Some(value) = self.value(key, request)
                    && let Some(first) = names.pop()
                {
                    for alias in names {
                        props[alias] = value.clone();
                    }
                    props[first] = value;
                }
            }
        }
        inputs::map_json(&props)
    }
}

impl Rules {
    /// Check project declarations with every enabled format, regardless of which file is open.
    pub fn inspect_tags(
        &mut self,
        defs: &TagDefinitions,
        formats: &[FormatPlugin],
    ) -> (TagResults, io::Result<Failures>) {
        let mut catalog = Self {
            reference_targets: self.reference_targets.clone(),
            values: self.values.clone(),
            pending_formats: formats.to_vec(),
            engine: self.engine.clone(),
            cache_dir: self.cache_dir.clone(),
            ..Self::default()
        };
        // A document can reuse its programs only in the same function environment.
        let programs = if self.pending_formats.is_empty()
            && catalog.load_signatures().is_ok()
            && catalog.signatures == self.signatures
        {
            self
        } else {
            &mut catalog
        };
        let values = programs.resolve_tags(defs);
        let failures = check_tags(defs, &values, programs).map(|mut failures| {
            // Keep the declaration's original cause if a calculation also reported it.
            failures.extend(programs.catalog_errors(defs));
            failures
        });
        (values, failures)
    }
}

/// Sync checks declarations separately before looking for failures on tag receivers.
pub fn tag_failures(defs: &TagDefinitions, environment: &impl Environment) -> io::Result<Failures> {
    let mut programs = Rules::from_environment(environment);
    let results = programs.resolve_tags(defs);
    check_tags(defs, &results, &mut programs)
}

/// Check runtime failures on tag receivers without repeating catalog validation.
pub(crate) fn check_tags(
    defs: &TagDefinitions,
    results: &TagResults,
    programs: &mut Rules,
) -> io::Result<Failures> {
    if results.is_empty() && !defs.has_invariants() && !defs.has_project_requirements() {
        return Ok(Failures::new());
    }
    let mut failures = tag_invariants(defs, results, programs)?;
    for id in defs
        .tag_names()
        .filter(|id| matches!(defs.tag_source(id), Some(TagSource::Project)))
    {
        let required = defs.requirements(id, &[]).map_err(io::Error::other)?;
        for key in required.keys() {
            let property = defs.resolve_tag_property(results, id, key);
            if let Some(error) = requirements::tag_failure(&property) {
                failures.insert(
                    (id.to_owned(), key.clone()),
                    format!("#{id}: {key}: {error}"),
                );
            }
        }
        for (key, property) in results.get(id).into_iter().flatten() {
            if !required.contains_key(key)
                && let Err(error) = &property.effective
                && !matches!(
                    error,
                    RequiredValueError::MissingNodeInput(_) | RequiredValueError::MissingInput
                )
            {
                failures.insert(
                    (id.to_owned(), key.clone()),
                    format!("#{id}: {key}: {error}"),
                );
            }
        }
    }
    Ok(failures)
}

fn tag_invariants(
    defs: &TagDefinitions,
    results: &TagResults,
    programs: &mut Rules,
) -> io::Result<Failures> {
    let mut failures = Failures::new();
    let mut remaining = DOCUMENT_FUEL;
    let mut scopes = Scopes::new(defs);
    for id in defs
        .tag_names()
        .filter(|id| matches!(defs.tag_source(id), Some(TagSource::Project)))
    {
        for rule in defs.rules(id, &[], None).map_err(io::Error::other)? {
            let binding = scopes.rule(rule);
            record(
                &mut failures,
                id,
                rule,
                programs.compiled(&binding),
                |_| Ok(tag_input(defs, results, id, &binding)),
                &mut remaining,
            );
        }
    }
    Ok(failures)
}

/// Arguments encoded from the action's accepted values. Only discovery can leave inputs pending.
pub struct Invocation<'a> {
    id: &'a str,
    arguments: Value,
    phase: Phase,
}

pub(super) fn parameters(defs: &TagDefinitions, action: &str) -> Vec<(String, ValueType)> {
    match action {
        "set-property" => vec![
            ("property".into(), ValueType::Property),
            ("value".into(), ValueType::Dyn),
        ],
        "create-node" => vec![("child-type".into(), ValueType::Tag)],
        "move-node" => vec![
            ("direction".into(), ValueType::String),
            ("sibling".into(), ValueType::NodePath),
            ("destination".into(), ValueType::NodePath),
        ],
        "unset-value" | "restore-value" | "delete-property" | "add-property"
        | "append-list-item" => vec![("property".into(), ValueType::Property)],
        _ => defs
            .parameters(action, "system.action.arguments")
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.name, p.value_type))
            .collect(),
    }
}

impl<'a> Invocation<'a> {
    pub fn action(&self) -> &str {
        self.id
    }

    fn complete(id: &'a str, arguments: Value) -> Self {
        Self {
            id,
            arguments,
            phase: Phase::Execution,
        }
    }

    pub fn discover(defs: &TagDefinitions, id: &'a str, selector: Option<&str>) -> Self {
        let mut call = Self::complete(id, json!({}));
        let mut selector = selector;
        for (name, _) in parameters(defs, id) {
            call.arguments[name] = match selector.take() {
                Some(key) => json!(key),
                None => {
                    call.phase = Phase::Discovery;
                    inputs::pending_argument()
                }
            };
        }
        call
    }

    pub fn workspace(call: &AuthorizedWorkspaceAction<'a>) -> Self {
        let offer = call.offer();
        let mut args = json!({});
        for (parameter, value) in offer.arguments.iter().zip(call.values()) {
            args[&parameter.name] =
                inputs::encode_value(parameter.value_type, &parameter.name, Some(value));
        }
        Self::complete(offer.id.as_str(), args)
    }

    pub fn create(child: &str) -> Self {
        Self::complete("create-node", json!({"child-type": child}))
    }

    pub fn delete() -> Self {
        Self::complete("delete-node", json!({}))
    }

    pub fn placement(direction: &str, target: &str) -> Self {
        let key = if direction == "into" {
            "destination"
        } else {
            "sibling"
        };
        Self::complete("move-node", json!({"direction": direction, (key): target}))
    }

    pub fn unset(key: &str) -> Self {
        Self::complete("unset-value", json!({"property": key}))
    }

    pub fn set_property(key: &str, kind: ValueType, value: &FieldValue) -> Self {
        let value = match crate::program::argument(kind).item {
            CelAtom::Entity(entity) => {
                let name = match entity {
                    CelEntityKind::Tag => "tag",
                    CelEntityKind::Action => "action",
                    CelEntityKind::Property => "property",
                };
                json!({"\0ardent-entity": name, "value": value})
            }
            _ => inputs::encode_value(kind, key, Some(value)),
        };
        Self::complete("set-property", json!({"property": key, "value": value}))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Discovery,
    Execution,
}

#[cfg(feature = "test-clock")]
thread_local! {
    pub static TEST_CLOCK: std::cell::RefCell<Option<ZonedDateTime>> = const { std::cell::RefCell::new(None) };
}

/// Return only the cross-file targets that contributed to this invocation.
pub fn check(
    doc: &ResolvedFile,
    context: &mut ActionContext,
    path: &str,
    call: Invocation<'_>,
) -> io::Result<BTreeSet<Arc<str>>> {
    check_at(doc, context, path, call, &action_clock())
}

fn action_clock() -> ZonedDateTime {
    #[cfg(feature = "test-clock")]
    if let Some(clock) = TEST_CLOCK.with_borrow(Clone::clone) {
        return clock;
    }
    ZonedDateTime::now()
}

pub fn check_at(
    doc: &ResolvedFile,
    context: &mut ActionContext,
    path: &str,
    call: Invocation<'_>,
    clock: &ZonedDateTime,
) -> io::Result<BTreeSet<Arc<str>>> {
    if !doc.tag_definitions.has_preconditions() {
        return Ok(BTreeSet::new());
    }
    let (index, rules) = receiver_rules(doc, path, call.id)?;
    if rules.is_empty() {
        return Ok(BTreeSet::new());
    }
    check_node(doc, context, index, &rules, call, clock)
}

fn receiver_rules<'a>(
    doc: &'a ResolvedFile,
    path: &str,
    action: &'a str,
) -> io::Result<(usize, Vec<ResolvedRule<'a>>)> {
    let index = doc
        .outline
        .nodes
        .iter()
        .position(|node| node.path == path)
        .ok_or_else(|| io::Error::other(format!("Missing receiver {path}")))?;
    let tags = doc.tags.get(&index).map_or(&[][..], Vec::as_slice);
    let rules = doc
        .tag_definitions
        .rules(&doc.outline.nodes[index].type_tag, tags, Some(action))
        .map_err(io::Error::other)?;
    Ok((index, rules))
}

fn check_node(
    doc: &ResolvedFile,
    context: &mut ActionContext,
    index: usize,
    rules: &[ResolvedRule<'_>],
    call: Invocation<'_>,
    clock: &ZonedDateTime,
) -> io::Result<BTreeSet<Arc<str>>> {
    let reads = RefCell::default();
    let observer = (!doc.reference_reads.is_empty()).then_some(inputs::Observer::Rule(&reads));
    let path = &doc.outline.nodes[index].path;
    let ActionContext { inputs, programs } = context;
    let mut scopes = Scopes::new(&doc.tag_definitions);
    check_rules(
        (path, |rule| scopes.rule(rule)),
        rules,
        &call.arguments,
        call.phase,
        clock,
        programs,
        |binding, fuel| facts(doc, inputs, observer, index, binding, fuel),
    )?;
    Ok(reads.into_inner())
}

pub fn move_checks<'a>(
    doc: &'a ResolvedFile,
    context: &'a mut ActionContext,
    path: &str,
) -> io::Result<impl FnMut(&str, &str) -> io::Result<()> + use<'a>> {
    let (index, rules) = receiver_rules(doc, path, "move-node")?;
    let clock = action_clock();
    Ok(move |direction: &str, target: &str| {
        if rules.is_empty() {
            return Ok(());
        }
        let call = Invocation::placement(direction, target);
        check_node(doc, context, index, &rules, call, &clock).map(drop)
    })
}

/// Use the new contribution for the argument and the unmodified receiver for the rule.
pub fn edit_calls(
    target: &EditTarget,
    declaration: &str,
    value: Option<(ValueType, &FieldValue)>,
) -> io::Result<impl Iterator<Item = Invocation<'static>> + use<>> {
    let key = match target.kind.writer() {
        EditKind::LocalDeclaration { .. } => target.row_name.clone(),
        EditKind::AddProperty { owner, .. } => match owner {
            PropertyOwner::Tag(owner) => format!("{owner}.{}", target.field),
            PropertyOwner::Node { .. } => local::key(&target.field),
        },
        _ => declaration.to_owned(),
    };
    let property = |id| Invocation::complete(id, json!({"property": key}));
    let call = match target.kind.writer() {
        EditKind::AddProperty { .. } => property("add-property"),
        EditKind::DeleteProperty { .. } => property("delete-property"),
        EditKind::AppendDeclaredTag { .. } => property("append-list-item"),
        _ if target.kind.restoring() => property("restore-value"),
        _ if target.kind.unset_declaration().is_some() => Invocation::unset(&key),
        _ => {
            let (kind, value) = value
                .ok_or_else(|| io::Error::other(format!("Missing proposed value for {key}")))?;
            Invocation::set_property(&key, kind, value)
        }
    };
    let count = |value: &FieldValue| match value {
        FieldValue::Values(items) => items.len(),
        FieldValue::Texts(items) => items.len(),
        _ => 0,
    };
    let appended = match target.kind.writer() {
        EditKind::AssignedTags { original, tags, .. } => tags.len() > original.len(),
        writer @ (EditKind::Tag { .. } | EditKind::TagField { .. } | EditKind::UnsetTag { .. }) => {
            value.is_some_and(|(kind, v)| {
                kind.item_type().is_some()
                    && count(v) > writer.local_input().as_ref().map_or(0, count)
            })
        }
        _ => false,
    };
    Ok(std::iter::once(call).chain(appended.then(|| property("append-list-item"))))
}

pub fn check_tag_edit(
    environment: &impl Environment,
    target: &EditTarget,
    value: Option<(ValueType, &FieldValue)>,
) -> io::Result<()> {
    let defs = environment.definitions();
    if !defs.has_preconditions() {
        return Ok(());
    }
    let owner = match target.kind.writer() {
        EditKind::TagField { owner, .. }
        | EditKind::AppendDeclaredTag { owner, .. }
        | EditKind::AddProperty {
            owner: PropertyOwner::Tag(owner),
            ..
        } => owner.as_str(),
        EditKind::DeleteProperty { .. } if target.plugin.is_empty() => {
            target
                .field
                .rsplit_once('.')
                .ok_or_else(|| io::Error::other("Missing property owner"))?
                .0
        }
        _ => return Ok(()),
    };
    let mut programs = Rules::from_environment(environment);
    let results = std::cell::LazyCell::new(|| inherited::tag_results(defs, environment));
    let clock = ZonedDateTime::now();
    let mut scopes = Scopes::new(defs);
    for call in edit_calls(target, &target.field, value)? {
        let rules = defs
            .rules(owner, &[], Some(call.id))
            .map_err(io::Error::other)?;
        if rules.is_empty() {
            continue;
        }
        check_rules(
            (owner, |rule| scopes.rule(rule)),
            &rules,
            &call.arguments,
            call.phase,
            &clock,
            &mut programs,
            |binding, _| Ok(tag_input(defs, &results, owner, binding)),
        )?;
    }
    Ok(())
}

fn check_rules<'a>(
    (path, mut bind): (&str, impl FnMut(ResolvedRule<'_>) -> Program),
    rules: &[ResolvedRule<'_>],
    args: &Value,
    phase: Phase,
    clock: &ZonedDateTime,
    programs: &mut Rules,
    mut input: impl FnMut(&Program, &mut u64) -> Result<RuleInput<'a>, String>,
) -> io::Result<()> {
    let mut remaining = DOCUMENT_FUEL;
    for &rule in rules {
        let mut run = || -> Result<(), String> {
            let binding = bind(rule);
            let program = programs.compiled(&binding).map_err(|e| e.to_string())?;
            let mut input = input(&binding, &mut remaining)?;
            let context = &mut input.data;
            // The proposed declaration is visible to the guard. The receiver still has its old values.
            if rule.action == Some("add-property")
                && let Some(key) = args["property"].as_str()
            {
                context[inputs::DECLARATIONS][key] = json!(key);
            }
            context["arguments"] = args.clone();
            context["today"] = json!(clock.date().to_string());
            context["now"] = json!(clock.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string());
            match input.evaluate(program, &mut remaining, input.maps.as_ref()) {
                Err(CelError::MissingInput) if phase == Phase::Discovery => Ok(()),
                result => result.map_err(|e| e.to_string()),
            }
        };
        run().map_err(|e| io::Error::other(rule.failure(path, e)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_format::CelEngine;
    use std::error::Error;

    #[test]
    fn identity_checks_allow_large_unrelated_values() -> Result<(), Box<dyn Error>> {
        let defs = Config::from_yaml(&format!(
            r#"schema: 1
tag-definitions:
  review:
    properties: {{note: string}}
    fields: {{review.note: {}}}
    invariants:
      - name: valid
        message: Wrong tag
        formula: >-
          type(entity) == ardent.Node ||
          (entity == tag('review') && entity in [tag('review')] &&
           tag('review') in [entity].filter(t, t.name == 'review') &&
           entity in [tag('review'), action('delete-node')] &&
           'x' in {{'x':entity}} && has({{'x':entity}}.x) &&
           tag('review') in {{'tags':[entity], 'extra':true}}.tags &&
           entity in {{'tags':[tag('review'),action('delete-node')], 'extra':true}}.tags)
"#,
            "x".repeat(530_000)
        ))?
        .tag_definitions;
        let failures = tag_failures(&defs, &defs)?;
        assert!(failures.is_empty(), "{failures:?}");
        Ok(())
    }

    #[test]
    fn tag_maps_fetch_only_executed_keys_and_charge_their_combined_size()
    -> Result<(), Box<dyn Error>> {
        let config = |expr: &str| {
            Config::from_yaml(&format!(
                r#"schema: 1
tag-definitions:
  review:
    properties: {{note: string}}
    fields: {{review.note: {}}}
    invariants:
      - name: valid
        message: Wrong tag
        formula: >-
          type(entity) == ardent.Node || ({expr})
"#,
                "x".repeat(530_000)
            ))
        };
        for (expr, oversized) in [
            ("entity.properties['no'+'te'].size() == 530000", false),
            ("entity.properties.note == entity.properties.note", false),
            (
                "'note' in entity.properties && entity.properties['review.note'].size() == 530000",
                false,
            ),
            (
                "entity.name == 'review' || size(entity.properties) > 0",
                false,
            ),
            (
                "entity.properties.note == entity.properties['review.note']",
                true,
            ),
            ("size(entity.properties) > 0", true),
        ] {
            let defs = config(expr)?.tag_definitions;
            let failures = tag_failures(&defs, &defs)?;
            if oversized {
                assert!(
                    failures.values().any(|message| message.contains("1 MiB")),
                    "{expr}: {failures:?}"
                );
            } else {
                assert!(failures.is_empty(), "{expr}: {failures:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn tag_bindings_are_lazy_and_scoped_to_the_rule_author() -> Result<(), Box<dyn Error>> {
        let defs = Config::from_yaml(
            r#"schema: 1
tag-definitions:
  left: {properties: {score: integer}, fields: {left.score: 3}}
  right: {properties: {score: integer}, fields: {right.score: 5}}
  review: {tags: [left, right]}
"#,
        )?
        .tag_definitions;
        let results = Rules::default().resolve_tags(&defs);
        for (author, expected) in [("left", 3), ("right", 5)] {
            let maps = TagMaps {
                defs: &defs,
                results: &results,
                id: "review",
                scope: Arc::new(inherited::scope_keys(&defs, author, &[])),
                bindings: OnceCell::new(),
            };
            assert!(maps.bindings.get().is_none());
            let read = |request| maps.read(0, CelMapKind::Properties, &request);
            let one: Value = serde_json::from_str(&read(CelMapRequest::Key("score".into()))?)?;
            assert_eq!(one, json!({"score":expected}));
            let bindings = maps.bindings()?;
            let rest: Value =
                serde_json::from_str(&read(CelMapRequest::Remaining(vec!["score".into()]))?)?;
            assert!(rest.get("score").is_none());
            assert_eq!(rest["left.score"], 3);
            assert_eq!(rest["right.score"], 5);
            assert!(std::ptr::eq(bindings, maps.bindings()?));
        }
        Ok(())
    }

    #[test]
    fn only_a_boolean_true_within_budget_passes() -> Result<(), Box<dyn Error>> {
        let engine = CelEngine::new(None)?;
        let mut program = engine.compile("entity.properties.ok")?;
        let valid = r#"{"entity":{"qualified_name":"review","properties":{"ok":true}}}"#;
        for value in ["false", r#""true""#, "null", "1"] {
            let mut fuel = DOCUMENT_FUEL;
            let input = valid.replace("true", value);
            assert!(
                evaluate(&mut program, input.as_str().into(), &mut fuel, None).is_err(),
                "{value}"
            );
        }
        let mut exhausted = 0;
        assert!(
            evaluate(&mut program, valid.into(), &mut exhausted, None)
                .expect_err("no budget")
                .to_string()
                .contains("limit")
        );
        let mut fuel = DOCUMENT_FUEL;
        evaluate(&mut program, valid.into(), &mut fuel, None)?;
        Ok(())
    }

    #[test]
    fn rejects_non_boolean_rules_after_binding_the_action() -> Result<(), Box<dyn Error>> {
        let yaml = "schema: 1\ntag-definitions:\n  policy:\n    preconditions:\n      set-property:\n        - {name: ready, message: Wait, formula: 'TEXT'}";
        let mut programs = Rules::default();
        for text in [
            "arguments.property",
            r#"arguments["property"]"#,
            "node.name",
            r#"node["name"]"#,
            "children[0].name",
            "children.only().name",
            r#"descendants[0]["label"]"#,
            "entity.label",
            "children.size()",
            r#"node.name != "" ? 0 : true"#,
            "42",
            "null",
        ] {
            let defs = Config::from_yaml(&yaml.replace("TEXT", text))?.tag_definitions;
            let rule = defs.declared_rules().next().ok_or("missing rule")?;
            if let Ok(program) = programs.compiled(&Scopes::new(&defs).rule(rule)) {
                let input = r#"{"arguments":{"property":"system.root.name"},"node":{"name":"N","label":"L"},"children":[{"name":"C"}],"descendants":[{"label":"L"}]}"#;
                let mut fuel = DOCUMENT_FUEL;
                assert!(
                    evaluate(program, input.into(), &mut fuel, None).is_err(),
                    "{text}"
                );
            }
        }
        let defs = Config::from_yaml(
            &yaml
                .replace("set-property", "create-node")
                .replace("TEXT", "arguments.property + arguments.value"),
        )?
        .tag_definitions;
        assert!(validate_declarations(&defs, &defs).is_err());
        Ok(())
    }
}
