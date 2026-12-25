//! Exercise the declaration validator's own programs with the TASK-66 inputs.
use super::RequirementValidator;
use crate::{DOCUMENT_FUEL, Environment};
use ardent_core::config::{Config, ConfigError};
use ardent_core::properties::DeclarationField;
use ardent_core::tags::{PropertyExpression, TagDefinitions, ValueType};
use ardent_format::{
    CelError, CelInput, CelMapKind, CelMapRequest, CelMaps, FormatPlugin, InstalledPackages,
    NodeFunctions, ValuePlugins,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

struct Providers {
    defs: TagDefinitions,
    markdown: FormatPlugin,
    values: ValuePlugins,
}

impl Environment for Providers {
    fn definitions(&self) -> &TagDefinitions {
        &self.defs
    }

    fn formats(&self) -> &[FormatPlugin] {
        std::slice::from_ref(&self.markdown)
    }

    fn values(&self) -> ValuePlugins {
        self.values.clone()
    }
}

fn declaration(category: &str, source: &str) -> Result<TagDefinitions, String> {
    let formula = json!(source);
    let entry = format!("{{name: probe, message: Check, formula: {formula}}}");
    let mut yaml = "schema: 1
tag-definitions:
  task:
    properties:
      count: integer
      frequency: integer
      active: boolean
      scores: {type: list<integer>}
"
    .to_owned();
    yaml.push_str(&match category {
        "inv" => format!("    invariants: [{entry}]"),
        "pre" => format!("    preconditions:\n      set-property: [{entry}]"),
        "required" => format!("      result: {{type: integer, formula: {formula}}}\n    requires: [task.count, task.result]"),
        "text" => format!("      result: {{type: string, formula: {formula}}}"),
        _ => format!("      result: {{type: integer, formula: {formula}}}"),
    });
    Config::from_yaml(&yaml)
        .map(|config| config.tag_definitions)
        .map_err(|error| match error {
            ConfigError::InvalidTags(reason) => reason.to_string(),
            other => other.to_string(),
        })
}

fn edit(category: &str, text: &str) -> Result<TagDefinitions, String> {
    let (key, field, initial, draft) = match category {
        "inv" | "pre" => {
            let mut rule = json!({"name":"probe","message":"Check","formula":text});
            if category == "pre" {
                rule["action"] = json!("set-property");
            }
            (
                "task",
                DeclarationField::TagRules,
                "true",
                json!([rule.to_string()]).to_string(),
            )
        }
        _ => (
            "task.result",
            DeclarationField::PropertyFormula,
            if category == "text" { "'ok'" } else { "1" },
            text.to_owned(),
        ),
    };
    let mut defs = declaration(category, initial)?;
    let row = defs
        .declaration_edit(key, field)
        .ok_or("missing declaration editor")?;
    defs.set_declaration_field(row.section, key, field, &draft)
        .map_err(|error| error.to_string())?;
    Ok(defs)
}

fn expected(id: &str) -> Result<[Option<&'static str>; 2], String> {
    let pair = match id {
        "qualified-result" | "prop-full-name" | "required-cycle" => ["error", "error"],
        "required-optional" | "required-dynamic" => ["0", "2"],
        "required-child" => ["error", "2"],
        "required-absent" => return Ok([None, None]),
        "selector" | "selector-split" | "dynamic" => ["false", "true"],
        "false-rule" => ["false", "false"],
        "valid-multi-3" => ["true", "false"],
        "selector-index"
        | "overload"
        | "clock"
        | "guard"
        | "nested-valid"
        | "regex-valid"
        | "shadow"
        | "list-valid"
        | "mapped"
        | "nested-reads"
        | "provider"
        | "scalar-only"
        | "only-number"
        | "map-size"
        | "arg-size"
        | "function-size"
        | "arg-comprehension"
        | "prop-comprehension"
        | "valid-multi"
        | "valid-multi-2"
        | "mixed"
        | "map-index"
        | "logical-only"
        | "read-range"
        | "optional-lookup"
        | "has-prop"
        | "valid-list"
        | "name-alias"
        | "multiline-invariant" => ["true", "true"],
        "view" | "plugin-count" | "plugin-checked" => ["0", "1"],
        "local" => ["3", "8"],
        "absent" => return Ok([None, None]),
        "required" | "multiline-required" => ["1", "3"],
        "required-local" => ["1", "4"],
        "range" => ["15", "15"],
        "plugin-index" => ["2", "2"],
        "missing" | "node-count" => ["error", "true"],
        "divide" => ["error", "5"],
        "date" => ["error", "2028-02-29"],
        "child-size" => ["error", "3"],
        "plugin-key" => ["error", "api"],
        _ => return Err(format!("missing expected outputs for {id}")),
    };
    Ok(pair.map(Some))
}

enum Sample {
    Empty,
    Populated,
}

fn input(sample: Sample) -> String {
    let populated = matches!(sample, Sample::Populated);
    let child = json!({"name":"name", "node_id":2, "kind":"item",
        "properties":{"content":"api", "count":2, "utils.checkbox.is-checked":"true"}});
    let children = if populated { vec![child] } else { vec![] };
    let mut properties = json!({"key-name":"name", "name":"count", "system.root.name":"count",
        "count":0, "task.count":0, "active":true, "scores":[]});
    if populated {
        properties["scores"] = json!([1, 2]);
        properties["frequency"] = json!(3);
        properties["count"] = json!(2);
        properties["task.count"] = json!(2);
        properties["markdown.task.deadline"] = json!({"\u{0}ardent-value":["markdown.task.deadline","datetime.DateTime","2028-02-28"]});
    }
    let node = json!({"kind":"heading", "name":"count", "node_id":1, "list_position":2,
        "source_range":{"start":12,"end":27}, "properties":properties,
        "views":{"markdown-task":if populated {json!([{"deadline":"2028-02-28"}])} else {json!([])}}});
    json!({"node":node, "children":children, "descendants":children,
        "today":"2026-12-19", "now":"2026-12-19T12:00:00+03:00",
        "arguments":{"property":"task.count","value":if populated {2} else {-1}},
        "this":{"value":if populated {Some(4)} else {None}, "replace":3}})
    .to_string()
}

struct SampleMaps(BTreeMap<usize, Value>);

impl SampleMaps {
    fn split(input: &str) -> Result<(String, Self), serde_json::Error> {
        let mut data: Value = serde_json::from_str(input)?;
        let mut maps = BTreeMap::new();
        for field in ["node", "children", "descendants"] {
            let nodes = match &mut data[field] {
                Value::Array(nodes) => nodes.as_mut_slice(),
                node => std::slice::from_mut(node),
            };
            for node in nodes {
                let id: usize = serde_json::from_value(node["node_id"].take())?;
                node.as_object_mut().expect("sample node").remove("node_id");
                let mut fields = json!({});
                for key in ["properties", "views"] {
                    if node.get(key).is_some() {
                        fields[key] = node[key].take();
                        node[key] = json!([id, field == "children"]);
                    }
                }
                maps.insert(id, fields);
            }
        }
        Ok((data.to_string(), Self(maps)))
    }
}

impl CelMaps for SampleMaps {
    fn read(
        &self,
        node: usize,
        kind: CelMapKind,
        request: &CelMapRequest,
    ) -> Result<String, CelError> {
        let field = if kind == CelMapKind::Views {
            "views"
        } else {
            "properties"
        };
        let map = &self.0[&node][field];
        let mut reply = map.clone();
        if let Some(fields) = reply.as_object_mut() {
            fields.retain(|name, _| request.includes(name));
        }
        Ok(reply.to_string())
    }
}

#[test]
fn conditional_call_errors_match_when_loading_and_editing_a_rule()
-> Result<(), Box<dyn std::error::Error>> {
    let text = "children.all(c, c.name.matches(true ? 3 : 'F'))";
    for category in ["inv", "pre"] {
        let defs = declaration(category, text)?;
        let draft = edit(category, text)?;
        let mut validator = RequirementValidator::new(&defs);
        validator.catalog(&defs, &defs)?;
        validator.catalog(&draft, &declaration(category, "true")?)?;
        let program = validator
            .rules
            .programs
            .iter_mut()
            .find(|(p, _)| p.text == text)
            .ok_or("missing program")?
            .1
            .as_mut()
            .map_err(|e| e.clone())?;
        assert_eq!(program.evaluate(&input(Sample::Empty))?, "true");
        assert!(matches!(
            program.evaluate(&input(Sample::Populated)),
            Err(CelError::Evaluation(_))
        ));
    }
    Ok(())
}

#[test]
fn property_aliases_agree_on_load_and_edit() -> Result<(), String> {
    let original = declaration("int", "1")?;
    let mut validator = RequirementValidator::new(&original);
    for expr in [
        "{node.properties.count:1,node.properties['task.count']:2}.size()",
        "{has(node.properties.count):1,'task.count' in node.properties:2}.size()",
    ] {
        validator.catalog(&declaration("int", expr)?, &original)?;
        validator.catalog(&edit("int", expr)?, &original)?;
    }
    let expr = "string((node.properties.count==4?1:'a')+(node.properties['task.count']==4?2:'b'))";
    validator.catalog(&declaration("text", expr)?, &original)?;
    validator.catalog(&edit("text", expr)?, &declaration("text", "'ok'")?)
}

#[test]
fn runtime_errors_are_reported_when_the_rule_runs() -> Result<(), String> {
    for text in [
        "1/0 > 0",
        "type(1)==int && 1/0 > 0",
        "type(1)==.int && 1/0 > 0",
        "string == string && 's'.matches('[')",
    ] {
        for category in ["inv", "pre"] {
            let defs = declaration(category, text)?;
            let draft = edit(category, text)?;
            let original = declaration(category, "true")?;
            let mut validator = RequirementValidator::new(&original);
            validator.catalog(&defs, &original)?;
            validator.catalog(&draft, &original)?;
            let program = validator
                .rules
                .programs
                .iter_mut()
                .find(|(p, _)| p.text == text)
                .ok_or("missing rule")?
                .1
                .as_mut()
                .map_err(|e| e.to_string())?;
            assert!(
                matches!(program.evaluate("{}"), Err(CelError::Evaluation(_))),
                "{text}"
            );
        }
    }
    Ok(())
}

#[test]
fn forbidden_references_keep_their_source_location_on_load_and_edit() -> Result<(), String> {
    for (category, text, location) in [
        ("inv", "true &&\n    now == 'x'", "line 2, column 5"),
        ("inv", "'ß' == 'ß' && today == 'x'", "line 1, column 15"),
        (
            "inv",
            "[1].all(arguments, arguments == 1 &&\n    .arguments.value == 1)",
            "line 2, column 5",
        ),
        (
            "pre",
            "true &&\n    setProperty(arguments)",
            "line 2, column 5",
        ),
        (
            "int",
            "true ? 1 :\n    .setProperty (node)",
            "line 2, column 5",
        ),
        (
            "inv",
            "[0].map(x, {'a':\n    setProperty(x)})[0].a",
            "line 2, column 5",
        ),
        (
            "inv",
            "node.setProperty // setProperty\n (node)",
            "line 1, column 1",
        ),
    ] {
        let diagnostic = |parsed: Result<TagDefinitions, String>| {
            parsed
                .and_then(|defs| RequirementValidator::new(&defs).catalog(&defs, &defs))
                .expect_err(text)
        };
        let error = diagnostic(declaration(category, text));
        assert_eq!(error, diagnostic(edit(category, text)), "{text}");
        assert!(error.contains(location), "{text}: {error}");
    }
    declaration("inv", "[1].all(now, now == 1)")?;
    Ok(())
}

#[test]
fn declarations_edits_and_invocations_agree_on_the_shared_corpus()
-> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packages = InstalledPackages::discover(&root)?;
    let mut markdown = packages
        .load_standalone_format("markdown")?
        .ok_or("markdown")?;
    let source = b"# Hello\n## name\n";
    let outline = markdown.outline("test.md", source)?;
    let functions =
        Arc::new(NodeFunctions::for_document(&markdown, source, &outline)?.ok_or("provider")?);
    let mut values = ValuePlugins::default();
    values.insert(packages.load_value("datetime")?.ok_or("datetime")?);
    let mut metadata = packages
        .view_tag_catalog("markdown-task")?
        .ok_or("view")?
        .definitions;
    TagDefinitions::load_list_tags(&mut metadata)?;
    let mut defs = TagDefinitions::default();
    defs.extend_format_metadata(metadata);
    let environment = Providers {
        defs,
        markdown,
        values,
    };

    let cases: Vec<(String, String, bool, String)> =
        serde_json::from_str(include_str!("../../../../spikes/task-66/cases.json"))?;
    let inputs = [input(Sample::Empty), input(Sample::Populated)];
    assert_eq!(cases.len(), 88);
    assert_eq!(cases.iter().filter(|case| case.2).count(), 50);
    let mut rejected = 0;
    let mut invoked = 0;
    let mut inline_fuel = 0;
    let mut deferred_fuel = 0;
    let deferred = inputs
        .iter()
        .map(|input| SampleMaps::split(input))
        .collect::<Result<Vec<_>, _>>()?;
    let mut unexpected = Vec::new();
    for (id, category, valid, mut text) in cases {
        match id.as_str() {
            "selector" | "selector-index" => {
                text = text.replace("'task.count'", "property(task.count)")
            }
            "selector-split" => {
                text = text.replace("'task.' + 'count'", "property('task.' + 'count')")
            }
            "overload" => {
                text = text.replace("arguments.property", "arguments.property.qualified_name")
            }
            _ => {}
        }
        let valid = valid
            || matches!(
                id.as_str(),
                "qualified-result"
                    | "prop-full-name"
                    | "required-optional"
                    | "required-dynamic"
                    | "required-child"
                    | "required-cycle"
                    | "required-absent"
            );
        let (mut defs, mut edited) = if id.starts_with("plugin-") {
            let (_, _, PropertyExpression::Formula(formula)) = environment
                .defs
                .authored_expressions()
                .find(|(_, key, _)| **key == text)
                .ok_or("missing plugin key")?
            else {
                return Err(format!("{id}: missing formula").into());
            };
            text = formula.clone();
            (environment.defs.clone(), environment.defs.clone())
        } else {
            let loaded = declaration(&category, &text);
            let draft = edit(&category, &text);
            assert_eq!(loaded.as_ref().err(), draft.as_ref().err(), "{id}");
            if let Err(error) = &loaded {
                let reason = match id.as_str() {
                    "invariant-clock" | "invariant-args" => {
                        "invariants cannot read arguments or time"
                    }
                    "effect" => "Action call setProperty",
                    "syntax" => "line 1, column 13: Syntax error",
                    _ => {
                        return Err(format!("{id}: unexpected configuration error: {error}").into());
                    }
                };
                assert!(
                    !valid && error.contains("probe") && error.contains(reason),
                    "{id}: {error}"
                );
                rejected += 1;
                continue;
            }
            (loaded?, draft?)
        };
        defs.use_format_metadata(&environment.defs);
        edited.use_format_metadata(&environment.defs);
        let mut validator = RequirementValidator::new(&environment);
        let declaration_error = validator.catalog(&defs, &environment).err();
        let edit_error = validator.catalog(&edited, &environment).err();
        assert_eq!(declaration_error, edit_error, "{id}");
        if valid != declaration_error.is_none() {
            unexpected.push((id, declaration_error));
            continue;
        }
        if !valid {
            rejected += 1;
            continue;
        }
        let kind = match category.as_str() {
            "pre" | "inv" => ValueType::Boolean,
            "text" => ValueType::String,
            _ => ValueType::Integer,
        };
        let (_, compiled) = validator
            .rules
            .programs
            .iter_mut()
            .find(|(program, _)| program.text == text)
            .ok_or_else(|| format!("{id}: validator did not compile the declaration"))?;
        let program = compiled.as_mut().map_err(|error| error.clone())?;
        for ((input, (json, maps)), outcome) in inputs.iter().zip(&deferred).zip(expected(&id)?) {
            let mut fuel = DOCUMENT_FUEL;
            if program.needs_recovery() {
                let _ = program.evaluate_with_functions(
                    input,
                    &mut fuel,
                    Some(Arc::clone(&functions)),
                    kind,
                );
                fuel = DOCUMENT_FUEL;
            }
            let value = program.evaluate_with_functions(
                input,
                &mut fuel,
                Some(Arc::clone(&functions)),
                kind,
            );
            inline_fuel += DOCUMENT_FUEL - fuel;
            let mut fuel = DOCUMENT_FUEL;
            let lazy = program
                .evaluate_property(
                    CelInput {
                        json,
                        maps: Some(maps),
                    },
                    &mut fuel,
                    Some(Arc::clone(&functions)),
                    Some(kind),
                )
                .map(|(value, _)| value);
            deferred_fuel += DOCUMENT_FUEL - fuel;
            assert_eq!(
                lazy.as_ref().map_err(ToString::to_string),
                value.as_ref().map_err(ToString::to_string),
                "{id}"
            );
            invoked += 1;
            if outcome == Some("error") {
                assert!(
                    matches!(
                        value,
                        Err(CelError::Evaluation(_) | CelError::UnsupportedResult)
                    ),
                    "{id}: {value:?}"
                );
            } else {
                assert_eq!(
                    value.map_err(|e| format!("{id} {e}"))?.as_deref(),
                    outcome,
                    "{id}"
                );
            }
        }
    }
    assert!(unexpected.is_empty(), "{unexpected:?}");
    assert_eq!(rejected, 31);
    assert_eq!(invoked, 114);
    eprintln!(
        "TASK-66 corpus fuel for {invoked} evaluations with inline maps {inline_fuel}, deferred maps {deferred_fuel}"
    );
    Ok(())
}
