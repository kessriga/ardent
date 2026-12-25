use super::{Formula, Guest, integer_formula};
use crate::ResultType;
use proptest::test_runner::{Config, RngSeed, TestCaseError, TestCaseResult, TestRunner};
use proptest::{collection, prop_assert, prop_assert_eq, sample};
use serde_json::json;

use std::error::Error;

// The transformations preserve a required Boolean. Independent predicates must still allow all four keys.
#[test]
fn generated_selectors_use_only_the_executed_inputs() -> Result<(), Box<dyn Error>> {
    let wrappers = collection::vec(
        sample::select(vec![
            "!!(@)",
            "[@].only()",
            "(@ ? true : false)",
            "(@ == true)",
            "(@ != false)",
            "(@ && true)",
            "{true:true,false:false}[@]",
        ]),
        0..6,
    );
    let mut runner = TestRunner::new(Config {
        cases: 128,
        rng_seed: RngSeed::Fixed(68),
        failure_persistence: None,
        ..Config::default()
    });
    let guards = sample::select(vec![
        "@ || {false:true}[#]",
        "{true:true}[@] || true",
        "!(@ && {true:false}[#])",
        "!({true:false}[@] && false)",
    ]);
    let lookups = sample::select(vec![
        "[true,false].filter(x,@)[0]",
        "[false,true].filter(x,@).only()",
        "[true,false].map(x,@,x)[1]",
        "{((@)?1:0):(node.name=='A'?true:(#))}[1]",
        "{((@)?'y':'n'):(node.name=='A'?false:(#))}.y",
    ]);
    runner.run(
        &(wrappers.clone(), wrappers, guards, lookups),
        |(left, right, guard, lookup)| {
            let wrap = |base: &str, steps: &[&str]| {
                steps
                    .iter()
                    .fold(base.to_owned(), |expr, step| step.replace('@', &expr))
            };
            let a = wrap("node.in_section", &left);
            let b = wrap("node.in_section", &right);
            let keys = &["count", "other"];
            let values = [Some("4"), Some("4"), Some("8"), Some("8")];
            let selection =
                |second: &str| format!("node.properties[({a}?'co':'ot')+({second}?'unt':'her')]");
            check_inputs(&selection(&b), keys, values)?;
            check_inputs(
                &selection(&wrap("(node.name=='A')", &right)),
                &["coher", "count", "other", "otunt"],
                [Some("4"), Some("5"), Some("6"), Some("8")],
            )?;
            let test = format!("{{true:{b}}}[{a}]");
            let key = format!("({b}?'count':'other')");
            for selector in [
                format!("{test}?'count':'other'"),
                format!("[{key},{test}][0]"),
                format!("[0,1].map(i,i==0?{key}:{test})[0]"),
                format!("[0,1].filter(i,i==0?true:{test}).map(i,{key})[0]"),
                format!("{{'key':{key},'test':{test}}}.key"),
            ] {
                let expr = format!("node.properties[{selector}]");
                check_inputs(&expr, &["count"], [Some("4"), Some("4"), None, None])?;
            }
            for list in [
                format!("[true,{test}]"),
                format!("[0,1].map(i,i==0?true:{test})"),
            ] {
                let recovered = format!("node.properties[{{true:{key}}}[{list}[0] || true]]");
                check_inputs(&recovered, keys, values)?;
            }
            let lookup = lookup.replace('@', &a).replace('#', &b);
            for condition in [
                guard.replace('@', &a).replace('#', &b),
                format!("{lookup} || true"),
                format!("!({lookup} && false)"),
            ] {
                let expr = format!(
                    "node.properties[{{true:(node.in_section?'count':'other')}}[{condition}]]"
                );
                check_inputs(&expr, keys, values)?;
                let expr = format!("{{true:1}}[{a}] + {expr}");
                check_inputs(&expr, keys, [Some("5"), Some("5"), None, None])?;
            }
            Ok(())
        },
    )?;
    Ok(())
}

fn check_inputs(expr: &str, expected: &[&str], values: [Option<&str>; 4]) -> TestCaseResult {
    integer_formula(expr).map_err(TestCaseError::fail)?;
    let cases = [(true, "A"), (true, "B"), (false, "A"), (false, "B")];
    for ((section, name), value) in cases.into_iter().zip(values) {
        let mut properties = json!({"count":4,"other":8,"coher":5,"otunt":6});
        if let Some(map) = properties.as_object_mut() {
            map.retain(|name, _| expected.contains(&name.as_str()));
        }
        let node = json!({"in_section": section, "name": name, "properties":properties});
        let input = json!({"node":node,"children":[]}).to_string();
        let actual = Formula::evaluate(input, ResultType::Integer);
        match value {
            Some(expected) => prop_assert_eq!(
                actual.value.as_ref().ok().and_then(|v| v.as_deref()),
                Some(expected),
                "{}",
                expr
            ),
            None => prop_assert!(actual.value.is_err(), "{}: {:?}", expr, actual.value),
        }
    }
    Ok(())
}
