//! Inserted in the CLI test module of a scratch checkout by measure.py.
use super::{TestResult, install};
use crate::browse::computed::{inherited, predicates};
use crate::sync::Report;
use ardent_core::config::Config;
use ardent_core::tags::ValueType;
use ardent_format::{
    CelEngine, CelError, FactInputs, FormulaInputs, FunctionSignature, InstalledPackages,
    NodeFunctions,
};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;
use std::{env, fs};

fn declaration(report: &mut Report, category: &str, source: &str) -> Result<(), String> {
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
    report.tag_definitions = Config::from_yaml(&yaml)
        .map_err(|e| e.to_string())?
        .tag_definitions;
    inherited::validate_requirements(&report.tag_definitions, report)
}

enum Sample {
    Empty,
    Populated,
}

fn input(sample: Sample) -> String {
    let populated = matches!(sample, Sample::Populated);
    let child = json!({"name":"name", "node_id":1, "kind":"item",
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
    json!({"node":node, "entity":node, "children":children, "descendants":children,
        "today":"2026-12-19", "now":"2026-12-19T12:00:00+03:00",
        "arguments":{"property":"task.count","value":if populated {2} else {-1}},
        "this":{"value":if populated {Some(4)} else {None}, "replace":3}})
    .to_string()
}

fn reads(inputs: &FormulaInputs) -> Value {
    fn facts(f: &FactInputs) -> Value {
        json!({"properties":f.properties, "views":f.views, "name":f.name, "label":f.label,
            "node_id":f.node_id, "range":f.source_range, "position":f.list_position})
    }
    json!({"variables":inputs.variables, "arguments":inputs.arguments, "all":inputs.all_arguments,
        "node":inputs.node.as_ref().map(facts), "children":inputs.children.as_ref().map(facts),
        "descendants":inputs.descendants.as_ref().map(facts)})
}

fn limits(engine: &CelEngine, signatures: &[FunctionSignature]) -> TestResult {
    engine.compile(&format!("{:16384}", "true"))?;
    assert!(matches!(
        engine.compile(&"x".repeat(16 * 1024 + 1)),
        Err(CelError::ExpressionTooLarge)
    ));
    let mut simple = engine.compile("true")?;
    assert!(matches!(
        simple.evaluate(&" ".repeat(1024 * 1024 + 1)),
        Err(CelError::InputTooLarge)
    ));
    assert!(matches!(
        simple.evaluate_metered("{}", &mut 1),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(simple.evaluate("{}")?, "true");
    let mut costly = engine.compile_with_functions(
        "children.all(c, children.all(d, c.name == d.name))",
        signatures,
    )?;
    let input = json!({"children":vec![json!({"name":"a"}); 500]}).to_string();
    assert!(matches!(
        costly.evaluate(&input),
        Err(CelError::ExecutionLimit)
    ));
    assert_eq!(costly.evaluate(r#"{"children":[]}"#)?, "true");
    Ok(())
}

#[test]
fn compare() -> TestResult {
    let mode = env::var("PROBE_MODE")?;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    install(root, "markdown", "format.wasm")?;
    install(root, "datetime", "value.wasm")?;
    let packages = InstalledPackages::discover(root)?;
    let mut plugin = packages.load_format("markdown")?.ok_or("markdown")?;
    let source = b"# Hello\n";
    let outline = plugin.outline("test.md", source)?;
    let functions =
        Arc::new(NodeFunctions::for_document(&plugin, source, &outline)?.ok_or("provider")?);
    let signatures = functions.signatures();
    let mut report = Report::default();
    report.compilation_dir = Some(root.join("cache"));
    report
        .values
        .insert(packages.load_value("datetime")?.ok_or("datetime")?);
    report.browse_formats.push(plugin);
    let engine =
        CelEngine::new(report.compilation_dir.as_deref())?.with_values(report.values.clone());
    limits(&engine, &signatures)?;
    let cases: Vec<(String, String, bool, String)> =
        serde_json::from_str(&fs::read_to_string(env::var("PROBE_CASES")?)?)?;
    let shared: Value =
        serde_json::from_str(include_str!("../../../../../guests/shared/list-tags.json"))?;
    let inputs = [input(Sample::Empty), input(Sample::Populated)];
    let mut rows = Vec::new();
    for (id, category, valid, mut text) in cases {
        if id.starts_with("plugin-") {
            let (owner, _) = text.rsplit_once('.').ok_or("plugin key")?;
            text = shared[owner]["computed"][&text]["formula"]
                .as_str()
                .ok_or("plugin formula")?
                .to_owned();
        }
        let start = Instant::now();
        let declaration_error = declaration(&mut report, &category, &text).err();
        let declaration_ns = start.elapsed().as_nanos();
        let rename = if id.starts_with("selector") && declaration_error.is_none() {
            Some(predicates::check_property_rename(&report, "task.count").is_err())
        } else {
            None
        };
        let kind = match category.as_str() {
            "pre" | "inv" => ValueType::Boolean,
            "text" => ValueType::String,
            _ => ValueType::Integer,
        };
        let compile = || engine.compile_for_probe(&category, &text, &signatures);
        let mut row = json!({"id":id, "expression":text, "valid":valid, "rename_blocked":rename,
            "declaration_ns":declaration_ns, "declaration_error":declaration_error,
            "compile_error":null, "call_error":null});
        match compile() {
            Err(CelError::Compile(reason)) => row["compile_error"] = json!(reason),
            Err(e) => return Err(e.into()),
            Ok(mut program) => {
                row["reads"] = reads(program.inputs());
                row["call_error"] = json!(program.inputs().call_error);
                for (name, input) in ["empty", "full"].into_iter().zip(&inputs) {
                    let mut fuel = 240_000_000;
                    let value = program.evaluate_with_functions(
                        input,
                        &mut fuel,
                        Some(Arc::clone(&functions)),
                        kind,
                    );
                    row[name] = match value {
                        Ok(value) => json!({"value":value}),
                        Err(e @ (CelError::Evaluation(_) | CelError::UnsupportedResult)) => {
                            json!({"error":e.to_string()})
                        }
                        Err(e) => return Err(e.into()),
                    };
                    row[name]["fuel"] = json!(240_000_000 - fuel);
                }
                if valid {
                    let mut times = Vec::new();
                    for _ in 0..11 {
                        let start = Instant::now();
                        let compiled = compile()?;
                        let compile_ns = start.elapsed().as_nanos();
                        drop(compiled);
                        let start = Instant::now();
                        let result = program.evaluate_with_functions(
                            &inputs[1],
                            &mut 240_000_000,
                            Some(Arc::clone(&functions)),
                            kind,
                        )?;
                        let evaluate_ns = start.elapsed().as_nanos();
                        assert_eq!(row["full"].get("value"), Some(&json!(result)), "{id}");
                        times.push((compile_ns, evaluate_ns));
                    }
                    times.sort_unstable();
                    row["compile_ns"] = json!(times[5].0);
                    times.sort_unstable_by_key(|t| t.1);
                    row["evaluate_ns"] = json!(times[5].1);
                }
            }
        }
        rows.push(row);
    }
    fs::write(
        PathBuf::from(env::var("PROBE_OUT")?).join(format!("{mode}.json")),
        serde_json::to_string_pretty(&rows)?,
    )?;
    Ok(())
}
