//! Evaluate predicates against the same typed facts used by property formulas.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::sync::Arc;

use ardent_core::project_tags::TagResults;
use ardent_core::properties::{EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::{ResolvedRule, TagDefinitions, TagSource, ValueType};
use ardent_format::{CelEngine, Formula, FormulaInputs, FunctionResult, NodeFunctions};
use ardent_tui::Document;
use jiff::ZonedDateTime;
use serde_json::{Value, json};

use super::{DOCUMENT_FUEL, Inputs, Rules, inherited, inputs};
use crate::sync::{
    Report,
    views::{SourceInputs, StoredInputs},
};

#[derive(Default)]
pub(in crate::browse) struct ReceiverInputs {
    pub(in crate::browse) source: SourceInputs,
    pub(in crate::browse) source_error: Option<String>,
    pub(in crate::browse) stored: StoredInputs,
    pub(in crate::browse) positions: BTreeMap<usize, usize>,
    pub(in crate::browse) children: inputs::ChildIndex,
    pub(in crate::browse) scopes: BTreeMap<String, Arc<BTreeMap<String, String>>>,
    pub(in crate::browse) functions: Option<Arc<NodeFunctions>>,
    pub(in crate::browse) failed: BTreeMap<(usize, usize), String>,
}

impl ReceiverInputs {
    pub(super) fn inputs(&self) -> Inputs<'_> {
        Inputs {
            properties: &self.source,
            resolved: None,
            source_error: self.source_error.as_deref(),
            stored: &self.stored,
        }
    }
}

#[derive(Default)]
pub(crate) struct ActionContext {
    pub(in crate::browse) inputs: ReceiverInputs,
    pub(in crate::browse) programs: Rules,
}

pub(crate) type Failures = BTreeMap<(String, String), (String, String)>;

pub(crate) fn validate_change(
    before: &Failures,
    after: &Failures,
    edited: Option<&str>,
) -> io::Result<()> {
    for (key, failure) in after {
        if edited == Some(key.0.as_str()) || before.get(key).is_none_or(|old| old.0 != failure.0) {
            return Err(io::Error::other(failure.1.clone()));
        }
    }
    Ok(())
}

impl Rules {
    fn program(&mut self, rule: ResolvedRule<'_>) -> Result<&mut Formula, String> {
        let text = &rule.rule.formula;
        let result = self.programs.entry(text.clone()).or_insert_with(|| {
            let engine = self.engine.get_or_insert_with(|| {
                CelEngine::new(self.cache_dir.as_deref()).map_err(|e| e.to_string())
            });
            engine
                .as_ref()
                .map_err(Clone::clone)?
                .with_values(self.values.clone())
                .compile_with_functions(text, &self.signatures)
                .map_err(|e| e.to_string())
        });
        let program = result.as_mut().map_err(|e| e.clone())?;
        if let Some(error) = &program.inputs().call_error {
            return Err(error.clone());
        }
        for name in &program.inputs().variables {
            match name.as_str() {
                "entity" | "node" | "children" | "descendants" => {}
                "arguments" | "today" | "now" if rule.action.is_some() => {}
                _ => return Err(format!("unknown input {name}")),
            }
        }
        Ok(program)
    }

    fn from_report(report: &Report) -> Self {
        Self {
            values: report.values.clone(),
            cache_dir: report.compilation_dir.clone(),
            ..Default::default()
        }
    }
}

pub(crate) fn check_property_rename(report: &Report, key: &str) -> io::Result<()> {
    let defs = &report.tag_definitions;
    let mut programs = Rules::from_report(report);
    let mut loaded = BTreeSet::new();
    let short = key.rsplit('.').next().unwrap_or(key);
    for rule in defs.declared_rules() {
        programs
            .load_signatures(report, &rule.rule.formula, &mut loaded)
            .map_err(io::Error::other)?;
        let needs = programs.program(rule).map_err(io::Error::other)?.inputs();
        let scope = std::cell::LazyCell::new(|| inherited::scope_keys(defs, rule.owner, &[]));
        let reads = [&needs.node, &needs.children, &needs.descendants]
            .into_iter()
            .flatten()
            .any(|facts| {
                facts.properties.as_ref().is_none_or(|names| {
                    names.iter().any(|name| {
                        name == key || scope.get(name).map_or(name == short, |id| id == key)
                    })
                })
            });
        let selects = (needs.all_arguments || needs.arguments.iter().any(|arg| arg == "property"))
            && ['"', '\'']
                .iter()
                .any(|quote| rule.rule.formula.contains(&format!("{quote}{key}{quote}")));
        if reads || selects {
            return Err(io::Error::other(format!(
                "Update rule {} before renaming {key}. Its property reads may change.",
                rule.id()
            )));
        }
    }
    Ok(())
}

pub(crate) fn validate_declarations(defs: &TagDefinitions, report: &Report) -> Result<(), String> {
    if !defs.has_invariants() && !defs.has_preconditions() {
        return Ok(());
    }
    let mut programs = Rules::from_report(report);
    let mut loaded = BTreeSet::new();
    for rule in defs.declared_rules() {
        programs
            .load_signatures(report, &rule.rule.formula, &mut loaded)
            .map_err(|e| rule.failure(rule.owner, e))?;
        let scope = std::cell::LazyCell::new(|| inherited::scope_keys(defs, rule.owner, &[]));
        rule.validate_types(
            |name| {
                let key = scope.get(name).map_or(name, String::as_str);
                defs.declared_property_definition(key)?.kind()
            },
            |name| {
                let signature = programs.signatures.iter().find(|f| f.name == name)?;
                Some(match signature.returns {
                    FunctionResult::Boolean => ValueType::Boolean,
                    FunctionResult::Integer => ValueType::Integer,
                    FunctionResult::Text => ValueType::String,
                })
            },
        )
        .map_err(|e| rule.failure(rule.owner, e))?;
        let program = programs
            .program(rule)
            .map_err(|e| rule.failure(rule.owner, e))?;
        let needs = program.inputs();
        if let Some(action) = rule.action {
            let parameters = defs
                .parameters(action, "system.action.arguments")
                .unwrap_or_default();
            for name in &needs.arguments {
                let allowed = match action {
                    "set-property" => matches!(name.as_str(), "property" | "value"),
                    "create-node" => name == "child-type",
                    "move-node" => matches!(name.as_str(), "direction" | "sibling" | "destination"),
                    "add-property" | "unset-value" | "restore-value" | "delete-property"
                    | "append-list-item" => name == "property",
                    _ => parameters.iter().any(|arg| arg.name == *name),
                };
                if !allowed {
                    return Err(rule.failure(rule.owner, format!("unknown argument {name}")));
                }
            }
        }
        if needs.variables.is_empty() {
            let mut fuel = DOCUMENT_FUEL;
            let value = program
                .evaluate_with_functions("{}", &mut fuel, None, ValueType::Boolean)
                .map_err(|e| rule.failure(rule.owner, e))?;
            if value.is_none() {
                return Err(rule.failure(rule.owner, "missing result"));
            }
        }
    }
    Ok(())
}

fn evaluate(
    program: &mut Formula,
    input: &str,
    fuel: &mut u64,
    functions: Option<Arc<NodeFunctions>>,
) -> Result<(), String> {
    match program
        .evaluate_with_functions(input, fuel, functions, ValueType::Boolean)
        .map_err(|e| e.to_string())?
        .as_deref()
    {
        Some("true") => Ok(()),
        Some(_) => Err("condition is false".into()),
        None => Err("missing result".into()),
    }
}

fn facts(
    doc: &Document,
    receiver: &mut ReceiverInputs,
    index: usize,
    rule: ResolvedRule<'_>,
    needs: &FormulaInputs,
    fuel: &mut u64,
) -> Result<Value, String> {
    let scope = receiver
        .scopes
        .entry(rule.owner.to_owned())
        .or_insert_with(|| Arc::new(inherited::scope_keys(&doc.tag_definitions, rule.owner, &[])))
        .clone();
    let mut context = receiver.inputs().for_outline(&doc.outline);
    context.children = Cow::Borrowed(&receiver.children);
    let supplied = |i: usize, row: usize| {
        let value = &doc.properties[&i][row].value;
        !value.is_empty() || doc.empty_strings.contains(&(i, row))
    };
    context.projected = Some(inputs::Projected {
        tags: &doc.tag_definitions,
        assigned_tags: &doc.tags,
        typed_scalars: true,
        definitions: &doc.property_definitions,
        list_positions: &receiver.positions,
        failed: Some(&receiver.failed),
        rows: &doc.properties,
        declarations: &doc.declarations,
        view_declarations: &doc.view_declarations,
        supplied_scalar: &supplied,
    });
    context.scope = Some(scope);
    let encoded = context.encode(index, needs, inputs::byte_limit(*fuel));
    let mut data: Value = serde_json::from_str(encoded.read(fuel)?).map_err(|e| e.to_string())?;
    if needs.variables.iter().any(|v| v == "entity") {
        data["entity"] = data["node"].clone();
        if !needs.variables.iter().any(|v| v == "node") {
            data["node"].take();
        }
    }
    Ok(data)
}

fn record(
    failures: &mut Failures,
    target: &str,
    rule: ResolvedRule<'_>,
    program: Result<&mut Formula, String>,
    input: impl FnOnce(&FormulaInputs, &mut u64) -> Result<Value, String>,
    fuel: &mut u64,
    functions: Option<Arc<NodeFunctions>>,
) {
    let mut digest = blake3::Hasher::new();
    digest.update(rule.rule.formula.as_bytes());
    let result = program.and_then(|program| {
        let mut data = input(program.inputs(), fuel)?;
        let result = evaluate(program, &data.to_string(), fuel, functions);
        if result.is_err() {
            // The format uses transient node indices only to look up its results.
            for (_, value) in data.as_object_mut().into_iter().flatten() {
                let nodes = match value {
                    Value::Array(nodes) => nodes.as_mut_slice(),
                    node => std::slice::from_mut(node),
                };
                for node in nodes.iter_mut().filter_map(Value::as_object_mut) {
                    node.remove("node_id");
                }
            }
            digest.update(data.to_string().as_bytes());
            digest.update(&program.format_result_hash().to_le_bytes());
        }
        result
    });
    if let Err(cause) = result {
        // A surviving sibling can inherit a different path after deletion.
        digest.update(rule.failure("", &cause).as_bytes());
        failures.insert(
            (target.into(), rule.id()),
            (digest.finalize().to_string(), rule.failure(target, cause)),
        );
    }
}

pub(in crate::browse::computed) fn invariants(
    doc: &Document,
    programs: &mut Rules,
    receiver: &mut ReceiverInputs,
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
            let functions = receiver.functions.clone();
            record(
                &mut failures,
                &node.path,
                rule,
                programs.program(rule),
                |needs, fuel| facts(doc, receiver, i, rule, needs, fuel),
                &mut remaining,
                functions,
            );
        }
    }
    Ok(failures)
}

fn tag_input(
    defs: &TagDefinitions,
    results: &TagResults,
    id: &str,
    owner: &str,
    needs: &FormulaInputs,
) -> Result<Value, String> {
    let scope = inherited::scope_keys(defs, owner, &[]);
    let mut props = json!({});
    if let Some(node) = &needs.node {
        let metadata = std::cell::LazyCell::new(|| defs.inspect_tag(id));
        for key in defs.property_keys(id, &[]).map_err(|e| e.to_string())? {
            let short = key.rsplit('.').next().unwrap_or(&key);
            let alias = scope.get(short) == Some(&key);
            if node.properties.as_ref().is_some_and(|names| {
                !names
                    .iter()
                    .any(|name| name == &key || alias && name == short)
            }) {
                continue;
            }
            let value = match key.as_str() {
                "system.root.name" => json!(id),
                "system.root.tags" => json!(metadata.as_ref().ok_or("missing tag metadata")?.tags),
                "system.root.base" => {
                    let Some(base) = metadata.as_ref().and_then(|m| m.type_tag.as_ref()) else {
                        continue;
                    };
                    json!(base)
                }
                "system.root.description" => {
                    let Some(description) = defs.tag_description(id) else {
                        continue;
                    };
                    json!(description)
                }
                _ => {
                    let text = match results.get(id).and_then(|values| values.get(&key)) {
                        Some(Ok(value)) => value.clone(),
                        Some(Err(error)) => return Err(format!("{key}: {error}")),
                        None => defs.tag_property_value(id, &key),
                    };
                    let Some(text) = text else { continue };
                    let kind = defs
                        .property_definition(&key)
                        .and_then(|d| d.kind())
                        .unwrap_or(ValueType::String);
                    typed(kind, &key, &text)?
                }
            };
            if alias {
                props[short] = value.clone();
            }
            props[&key] = value;
        }
    }
    Ok(json!({"entity":{"properties":props},"children":[],"descendants":[]}))
}

pub(crate) fn tag_failures(defs: &TagDefinitions, report: &Report) -> io::Result<Failures> {
    let mut failures = Failures::new();
    if !defs.has_invariants() {
        return Ok(failures);
    }
    let results = inherited::tag_results(defs, report);
    let mut programs = Rules::from_report(report);
    let mut remaining = DOCUMENT_FUEL;
    for id in defs
        .tag_names()
        .filter(|id| matches!(defs.tag_source(id), Some(TagSource::Project)))
    {
        for rule in defs.rules(id, &[], None).map_err(io::Error::other)? {
            record(
                &mut failures,
                id,
                rule,
                programs.program(rule),
                |needs, _| tag_input(defs, &results, id, rule.owner, needs),
                &mut remaining,
                None,
            );
        }
    }
    Ok(failures)
}

fn typed(kind: ValueType, key: &str, text: &str) -> Result<Value, String> {
    let parsed = kind
        .parse(text)
        .ok_or_else(|| format!("{key}: expected {}", kind.type_name()))?;
    Ok(inputs::encode_value(kind, key, Some(&parsed)))
}

pub(crate) struct Invocation<'a> {
    pub id: &'a str,
    pub arguments: &'a [String],
}

impl Invocation<'_> {
    fn bind(
        &self,
        defs: &TagDefinitions,
        local: Option<ValueType>,
        phase: Phase,
    ) -> Result<(Value, Phase), String> {
        let mut args = json!({});
        let names: Vec<_> = match self.id {
            "set-property" => vec![
                ("property".into(), ValueType::Property),
                (
                    "value".into(),
                    local
                        .or_else(|| {
                            self.arguments
                                .first()
                                .and_then(|k| defs.property_definition(k))
                                .and_then(|d| d.kind())
                        })
                        .unwrap_or(ValueType::String),
                ),
            ],
            "create-node" => vec![("child-type".into(), ValueType::Tag)],
            "move-node" => vec![
                ("direction".into(), ValueType::String),
                (
                    if self.arguments.first().is_some_and(|arg| arg == "into") {
                        "destination"
                    } else {
                        "sibling"
                    }
                    .into(),
                    ValueType::NodePath,
                ),
            ],
            "unset-value" | "restore-value" | "delete-property" | "add-property"
            | "append-list-item" => vec![("property".into(), ValueType::String)],
            _ => defs
                .parameters(self.id, "system.action.arguments")
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.name, p.value_type))
                .collect(),
        };
        let phase = if self.arguments.len() >= names.len() {
            Phase::Execution
        } else {
            phase
        };
        for ((key, kind), text) in names.into_iter().zip(self.arguments) {
            args[&key] = typed(kind, &key, text)?;
        }
        Ok((args, phase))
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Phase {
    Discovery,
    Execution,
}

#[cfg(test)]
thread_local! {
    pub(crate) static TEST_CLOCK: std::cell::RefCell<Option<ZonedDateTime>> = const { std::cell::RefCell::new(None) };
}

pub(crate) fn check(
    doc: &Document,
    context: &mut ActionContext,
    path: &str,
    call: Invocation<'_>,
    phase: Phase,
) -> io::Result<()> {
    check_at(doc, context, path, call, phase, &action_clock())
}

fn action_clock() -> ZonedDateTime {
    #[cfg(test)]
    if let Some(clock) = TEST_CLOCK.with_borrow(Clone::clone) {
        return clock;
    }
    ZonedDateTime::now()
}

pub(in crate::browse) fn check_at(
    doc: &Document,
    context: &mut ActionContext,
    path: &str,
    call: Invocation<'_>,
    phase: Phase,
    clock: &ZonedDateTime,
) -> io::Result<()> {
    if !doc.tag_definitions.has_preconditions() {
        return Ok(());
    }
    let (index, rules) = receiver_rules(doc, path, call.id)?;
    if rules.is_empty() {
        return Ok(());
    }
    let local = call.arguments.first().and_then(|key| {
        let name = key.strip_prefix("@self.")?;
        let (_, id) = doc
            .declarations
            .range((index, 0)..=(index, usize::MAX))
            .find(|(_, id)| {
                id.starts_with("@self:")
                    && id.split_once('.').is_some_and(|(_, field)| field == name)
            })?;
        doc.property_definitions.get(id)?.kind()
    });
    let (args, phase) = call
        .bind(&doc.tag_definitions, local, phase)
        .map_err(io::Error::other)?;
    check_node(doc, context, index, &rules, &args, phase, clock)
}

fn receiver_rules<'a>(
    doc: &'a Document,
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
    doc: &Document,
    context: &mut ActionContext,
    index: usize,
    rules: &[ResolvedRule<'_>],
    args: &Value,
    phase: Phase,
    clock: &ZonedDateTime,
) -> io::Result<()> {
    let path = &doc.outline.nodes[index].path;
    let ActionContext { inputs, programs } = context;
    check_rules(
        path,
        rules,
        args,
        phase,
        clock,
        programs,
        |rule, needs, fuel| {
            let data = facts(doc, inputs, index, rule, needs, fuel)?;
            Ok((data, inputs.functions.clone()))
        },
    )
}

pub(crate) fn move_checks<'a>(
    doc: &'a Document,
    context: &'a mut ActionContext,
    path: &str,
) -> io::Result<impl FnMut(&str, &str) -> io::Result<()> + use<'a>> {
    let (index, rules) = receiver_rules(doc, path, "move-node")?;
    let clock = action_clock();
    let (fixed, placements): (Vec<_>, Vec<_>) = rules.into_iter().partition(|&rule| {
        context.programs.program(rule).is_ok_and(|program| {
            let needs = program.inputs();
            !needs.all_arguments && needs.arguments.is_empty()
        })
    });
    check_node(
        doc,
        context,
        index,
        &fixed,
        &json!({}),
        Phase::Discovery,
        &clock,
    )?;
    Ok(move |direction: &str, target: &str| {
        if placements.is_empty() {
            return Ok(());
        }
        let call = Invocation {
            id: "move-node",
            arguments: &[direction.into(), target.into()],
        };
        let (args, phase) = call
            .bind(&doc.tag_definitions, None, Phase::Execution)
            .map_err(io::Error::other)?;
        check_node(doc, context, index, &placements, &args, phase, &clock)
    })
}

pub(crate) fn edit_actions(target: &EditTarget, draft: &str) -> impl Iterator<Item = &'static str> {
    let action = match target.kind.writer() {
        EditKind::AddProperty { .. } => "add-property",
        EditKind::DeleteProperty { .. } => "delete-property",
        EditKind::AppendDeclaredTag { .. } => "append-list-item",
        _ if target.kind.restoring() => "restore-value",
        _ if target.kind.unset_declaration().is_some() => "unset-value",
        _ => "set-property",
    };
    let appended = match target.kind.writer() {
        EditKind::AssignedTags { original, tags, .. } => tags.len() > original.len(),
        EditKind::TagField { declaration, .. }
        | EditKind::Tag { declaration, .. }
        | EditKind::UnsetTag { declaration, .. }
            if declaration.item_type().is_some() =>
        {
            let count = |text| serde_json::from_str::<Vec<Value>>(text).map_or(0, |v| v.len());
            count(draft) > count(&target.original)
        }
        _ => false,
    };
    std::iter::once(action).chain(appended.then_some("append-list-item"))
}

pub(crate) fn check_tag_edit(report: &Report, target: &EditTarget, draft: &str) -> io::Result<()> {
    let defs = &report.tag_definitions;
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
    let mut programs = Rules::from_report(report);
    let results = std::cell::LazyCell::new(|| inherited::tag_results(defs, report));
    let clock = ZonedDateTime::now();
    for id in edit_actions(target, draft) {
        let rules = defs.rules(owner, &[], Some(id)).map_err(io::Error::other)?;
        if rules.is_empty() {
            continue;
        }
        let call = Invocation {
            id,
            arguments: &[target.field.clone(), draft.to_owned()],
        };
        let (args, phase) = call
            .bind(defs, None, Phase::Execution)
            .map_err(io::Error::other)?;
        check_rules(
            owner,
            &rules,
            &args,
            phase,
            &clock,
            &mut programs,
            |rule, needs, _| Ok((tag_input(defs, &results, owner, rule.owner, needs)?, None)),
        )?;
    }
    Ok(())
}

fn check_rules(
    path: &str,
    rules: &[ResolvedRule<'_>],
    args: &Value,
    phase: Phase,
    clock: &ZonedDateTime,
    programs: &mut Rules,
    mut input: impl FnMut(
        ResolvedRule<'_>,
        &FormulaInputs,
        &mut u64,
    ) -> Result<(Value, Option<Arc<NodeFunctions>>), String>,
) -> io::Result<()> {
    let mut remaining = DOCUMENT_FUEL;
    for &rule in rules {
        let mut run = || -> Result<(), String> {
            let program = programs.program(rule)?;
            let needs = program.inputs();
            if phase == Phase::Discovery
                && (needs.all_arguments || needs.arguments.iter().any(|n| args.get(n).is_none()))
            {
                return Ok(());
            }
            let (mut context, functions) = input(rule, needs, &mut remaining)?;
            context["arguments"] = args.clone();
            context["today"] = json!(clock.date().to_string());
            context["now"] = json!(clock.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string());
            evaluate(program, &context.to_string(), &mut remaining, functions)
        };
        run().map_err(|e| io::Error::other(rule.failure(path, e)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn only_a_boolean_true_within_budget_passes() -> Result<(), Box<dyn Error>> {
        let engine = CelEngine::new(None)?;
        let mut program = engine.compile("entity.properties.ok")?;
        let valid = r#"{"entity":{"properties":{"ok":true}}}"#;
        for value in ["false", r#""true""#, "null", "1"] {
            let mut fuel = DOCUMENT_FUEL;
            let input = valid.replace("true", value);
            assert!(
                evaluate(&mut program, &input, &mut fuel, None).is_err(),
                "{value}"
            );
        }
        let mut exhausted = 0;
        assert!(
            evaluate(&mut program, valid, &mut exhausted, None)
                .expect_err("no budget")
                .contains("limit")
        );
        let mut fuel = DOCUMENT_FUEL;
        evaluate(&mut program, valid, &mut fuel, None)?;
        Ok(())
    }
}
