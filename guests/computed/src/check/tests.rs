use super::*;
use crate::{Formula, Guest, ResultType, ScalarType};

mod equivalence;

fn scalar(item: Atom) -> DeclaredType {
    DeclaredType {
        item,
        is_list: false,
    }
}

fn property(item: Atom) -> Usage {
    Usage::Property(scalar(item))
}

fn precondition() -> Usage {
    Usage::Precondition(vec![
        ("num".into(), scalar(Atom::Number)),
        ("property".into(), scalar(Atom::Text)),
    ])
}

fn validate(text: &str, purpose: Usage) -> Result<(), String> {
    compile(text, purpose).map(drop)
}

fn compile(text: &str, purpose: Usage) -> Result<Option<CheckedResult>, String> {
    let scope = Scope {
        declarations: vec![],
        purpose,
        properties: vec![
            (
                "count".into(),
                DeclaredType {
                    item: Atom::Integer,
                    is_list: false,
                },
            ),
            (
                "flags".into(),
                DeclaredType {
                    item: Atom::Boolean,
                    is_list: true,
                },
            ),
            (
                "num".into(),
                DeclaredType {
                    item: Atom::Number,
                    is_list: false,
                },
            ),
            (
                "nums".into(),
                DeclaredType {
                    item: Atom::Number,
                    is_list: true,
                },
            ),
            (
                "scores".into(),
                DeclaredType {
                    item: Atom::Integer,
                    is_list: true,
                },
            ),
        ],
        bindings: vec![("count".into(), "review.count".into())],
        providers: vec![("date.Date".into(), vec!["day".into()])],
    };
    Formula::compile(
        text.into(),
        vec![PluginSignature {
            name: "format.level".into(),
            returns: ScalarType::Integer,
        }],
        vec![("nextDate".into(), "date.Date".into())],
        vec!["setProperty".into()],
        Some(scope),
    )
}

#[test]
fn dynamic_lookups_keep_node_and_contribution_identity() -> Result<(), String> {
    let input = r#"{"node":{"kind":"item","list_position":2,"source_range":{"start":4,"end":9},
        "properties":{"kind":"file","list_position":42,"replace":42,"union":[42]}},
        "this":{"value":null,"replace":7,"union":[7]}}"#;
    for (name, purpose, kind, expected) in [
        (
            "listPosition",
            property(Atom::Integer),
            ResultType::Integer,
            "2",
        ),
        (
            "sourceRange",
            property(Atom::Range),
            ResultType::Range,
            "4..9",
        ),
        ("replace", property(Atom::Integer), ResultType::Integer, "7"),
        (
            "union",
            Usage::Property(DeclaredType {
                item: Atom::Integer,
                is_list: true,
            }),
            ResultType::Items,
            "[7]",
        ),
    ] {
        let invalid = format!("{name}(node['properties'])");
        validate(&invalid, purpose.clone())?;
        let result = Formula::evaluate(input.into(), kind.clone());
        assert!(result.value.is_err(), "{invalid}: {:?}", result.value);

        let receiver = if matches!(name, "replace" | "union") {
            "this"
        } else {
            "node"
        };
        let valid = format!("{name}([{receiver}].only())");
        validate(&valid, purpose)?;
        let result = Formula::evaluate(input.into(), kind);
        assert_eq!(
            result.value.ok().flatten().as_deref(),
            Some(expected),
            "{valid}"
        );
    }
    Ok(())
}

#[test]
fn rule_receivers_keep_declared_field_types() -> Result<(), String> {
    for usage in [Usage::Invariant, precondition()] {
        validate(
            "type(entity) == ardent.Tag ? entity.qualified_name == 'review' : sourceRange(entity).start >= 0",
            usage.clone(),
        )?;
        assert!(validate("entity.properties.count.matches('x')", usage.clone()).is_err());
        assert!(validate("entity.missing == 1", usage).is_err());
    }
    Ok(())
}

#[test]
fn rule_purposes_always_require_boolean_results() -> Result<(), String> {
    for purpose in [Usage::Guard, Usage::Invariant, precondition()] {
        let error = validate("7", purpose.clone()).expect_err("integer rule");
        assert!(error.contains("expected Boolean, got Integer"), "{error}");
        validate("7 == 7", purpose)?;
    }
    Ok(())
}

fn integer_formula(text: &str) -> Result<Option<CheckedResult>, String> {
    compile(
        text,
        Usage::Property(DeclaredType {
            item: Atom::Integer,
            is_list: false,
        }),
    )
}

#[test]
fn dynamic_destinations_store_only_scalars() -> Result<(), String> {
    for expr in [
        "true",
        "1",
        "1u",
        "2.5",
        "'text'",
        "null",
        "node.properties.num",
        "node.properties[node.name]",
    ] {
        validate(expr, property(Atom::Dynamic))?;
    }
    for expr in ["[1]", "{'x': 1}", "node", "b'abc'"] {
        validate(expr, property(Atom::Dynamic)).expect_err(expr);
    }
    validate("true ? 1 : [1]", property(Atom::Dynamic))?;
    assert_eq!(
        Formula::evaluate("{}".into(), ResultType::JsonScalar)
            .value
            .ok()
            .flatten()
            .as_deref(),
        Some("1")
    );
    let list = DeclaredType {
        item: Atom::Dynamic,
        is_list: true,
    };
    validate("[true, 1, 'text']", Usage::Property(list.clone()))?;
    validate("[true, [1]]", Usage::Property(list))?;
    assert!(
        Formula::evaluate("{}".into(), ResultType::Items)
            .value
            .is_err()
    );
    Ok(())
}

#[test]
fn runtime_rejects_disabled_optional_syntax() -> Result<(), String> {
    for expr in [
        "node.properties.?count == {}.?missing ? 0 : 4",
        "node.properties[?'count'] == {}[?'missing'] ? 0 : 4",
        "[?node.properties.?count].size()",
        "{?'v':node.properties.?count}.size()",
        "true ? 1 : [node.properties][?0].size()",
    ] {
        let error = integer_formula(expr).expect_err(expr);
        assert!(!error.is_empty(), "{expr}");
    }
    integer_formula("has(node.properties.count) ? node.properties.count : 0")?;
    integer_formula("'.?[?'.size()")?;
    Ok(())
}

#[test]
fn rules_cannot_recover_from_a_failed_typed_plugin_read() -> Result<(), String> {
    for (marker, reason) in [
        (r#"["task.due","invalid date"]"#, "invalid date"),
        (r#"["task.due"]"#, "ambiguous property"),
    ] {
        let input = r#"{"node":{"properties":{"due":{"\u0000ardent-value":MARKER}}}}"#
            .replace("MARKER", marker);
        for purpose in [Usage::Invariant, precondition()] {
            for expr in [
                "has(node.properties.due) || true",
                "node.properties.due.date != '' || true",
                "node.properties == {'due': null} || true",
            ] {
                validate(expr, purpose.clone())?;
                let result = Formula::evaluate(input.clone(), ResultType::Boolean).value;
                assert!(
                    matches!(&result, Err(crate::EvaluationError::Dependency((cause, path))) if path == &["task.due"] && cause.contains(reason)),
                    "{expr}: {result:?}"
                );
            }
            for expr in [
                "true || has(node.properties.due)",
                "'due' in node.properties",
            ] {
                validate(expr, purpose.clone())?;
                let result = Formula::evaluate(input.clone(), ResultType::Boolean).value;
                assert_eq!(result.ok().flatten().as_deref(), Some("true"), "{expr}");
            }
        }
    }
    Ok(())
}

#[test]
fn rules_report_failed_calculations_only_when_read() -> Result<(), String> {
    use crate::ResultType;
    let input =
        r#"{"node":{"properties":{"count":{"\u0000ardent-value":"count failed"},"good":4}}}"#;
    for purpose in [Usage::Invariant, precondition()] {
        for expr in [
            "!node.properties.exists(k,k=='count')",
            "node.properties.all(k,k!='count')",
            "node.properties.filter(k,k=='count').size()==0",
            "node.properties.size()==1",
            "node.properties=={'good':4}",
            "!has(node.properties.count) || node.properties.good==4",
            "!('count' in node.properties) || node.properties.good==4",
            "node.properties.count==1 || true",
            "!(has(node.properties.count) && false)",
        ] {
            validate(expr, purpose.clone())?;
            let result = Formula::evaluate(input.into(), ResultType::Boolean);
            assert!(
                matches!(result.value, Err(crate::EvaluationError::Failure(ref e)) if e.contains("count failed")),
                "{expr}: {:?}",
                result.value
            );
        }
        for expr in [
            "node.properties.good==4",
            "true || node.properties.size()==1",
            "true || !has(node.properties.count)",
            "!(false && node.properties.count==1)",
            "[true,true].only() || node.properties.good==4",
            "!has(node.properties.missing)",
        ] {
            validate(expr, purpose.clone())?;
            let result = Formula::evaluate(input.into(), ResultType::Boolean);
            assert_eq!(
                result.value.ok().flatten().as_deref(),
                Some("true"),
                "{expr}"
            );
        }
    }
    Ok(())
}

#[test]
fn unsupported_forms_fail_only_when_cel_executes_them() -> Result<(), String> {
    let input = r#"{"node":{"name":"x"},"children":[]}"#;
    for expr in [
        "cel.bind(x,node.name,x==node.name)",
        "Node{name:'bad'}.name == node.name",
        "Range{start:0,end:1}.end == 1",
    ] {
        validate(expr, Usage::Invariant)?;
        let result = Formula::evaluate(input.into(), ResultType::Boolean);
        assert!(result.value.is_err(), "{expr}: {:?}", result.value);
        validate(&format!("true || {expr}"), Usage::Invariant)?;
        let result = Formula::evaluate(input.into(), ResultType::Boolean);
        assert_eq!(
            result.value.ok().flatten().as_deref(),
            Some("true"),
            "{expr}"
        );
    }
    Ok(())
}

#[test]
fn type_constants_are_available_without_host_inputs() -> Result<(), String> {
    for expr in [
        "type(1)==int",
        "type(1)==.int",
        "string==string",
        "[1].all(int, int == 1 && type(int) == .int)",
    ] {
        validate(expr, Usage::Invariant)?;
        let result = Formula::evaluate("{}".into(), ResultType::Boolean);
        assert_eq!(
            result.value.ok().flatten().as_deref(),
            Some("true"),
            "{expr}"
        );
    }
    Ok(())
}

#[test]
fn unsigned_negation_checks_and_runs_at_the_signed_limit() -> Result<(), String> {
    for (n, expected) in [
        (0u64, Some("0")),
        (1, Some("-1")),
        (i64::MAX as u64, Some("-9223372036854775807")),
        (1 << 63, Some("-9223372036854775808")),
        ((1 << 63) + 1, None),
        (u64::MAX, None),
    ] {
        for expr in [
            format!("-{n}u"),
            format!("-dyn({n}u)"),
            format!("-uint('{n}')"),
        ] {
            validate(&expr, property(Atom::Integer))?;
            let value = Formula::evaluate("{}".into(), ResultType::Integer).value;
            match expected {
                Some(text) => assert_eq!(
                    value.map_err(|e| format!("{expr}: {e:?}"))?.as_deref(),
                    Some(text),
                    "{expr}"
                ),
                None => assert!(
                    matches!(&value, Err(crate::EvaluationError::Failure(e)) if e.contains("integer overflow")),
                    "{expr}: {value:?}"
                ),
            }
        }
    }
    assert!(validate("-1u", property(Atom::Text)).is_err());
    validate("true || -18446744073709551615u < 0", precondition())?;
    let value = Formula::evaluate("{}".into(), ResultType::Boolean).value;
    assert_eq!(value.ok().flatten().as_deref(), Some("true"));
    Ok(())
}

#[test]
fn mixed_integer_operators_keep_their_result_types_and_precision() -> Result<(), String> {
    let input = r#"{"node":{"properties":{"count":5}}}"#;
    for (text, kind, expected) in [
        ("node.properties.count / 2.0", Atom::Number, "2.5"),
        ("2.0 * node.properties.count", Atom::Number, "10.0"),
        ("node.properties.count + 1u", Atom::Integer, "6"),
        ("1u - node.properties.count", Atom::Integer, "-4"),
        ("node.properties.count % 2u", Atom::Integer, "1"),
        ("node.properties.count < 6.0", Atom::Boolean, "true"),
        ("4u < node.properties.count", Atom::Boolean, "true"),
    ] {
        let result = match kind {
            Atom::Number => ResultType::Number,
            Atom::Boolean => ResultType::Boolean,
            _ => ResultType::Integer,
        };
        for expr in [text.to_owned(), text.replace(".count", "['count']")] {
            validate(&expr, property(kind.clone()))?;
            let value = Formula::evaluate(input.into(), result.clone()).value;
            assert_eq!(
                value.map_err(|e| format!("{expr}: {e:?}"))?.as_deref(),
                Some(expected),
                "{expr}"
            );
        }
    }
    for text in ["node.properties.count % 2.0", "2.0 % node.properties.count"] {
        assert!(validate(text, property(Atom::Number)).is_err(), "{text}");
    }
    assert!(validate("node.properties.count / 2.0", property(Atom::Integer)).is_err());
    validate("node.properties.count + 1.0", property(Atom::Number))?;
    let large = r#"{"node":{"properties":{"count":9007199254740993}}}"#;
    let result = Formula::evaluate(large.into(), ResultType::Number).value;
    assert!(
        matches!(result, Err(crate::EvaluationError::Failure(e)) if e.contains("loses precision"))
    );
    Ok(())
}

#[test]
fn declared_integer_arithmetic_crosses_the_signed_boundary() -> Result<(), String> {
    use crate::ResultType;
    for n in [i64::MAX as u64, i64::MAX as u64 + 1, u64::MAX] {
        let input = format!(r#"{{"node":{{"properties":{{"count":{n},"scores":[{n}]}}}}}}"#);
        for (text, expected) in [
            ("node.properties.count - 1", n - 1),
            (
                "true ? node.properties.count - 1 : node.properties[node.name] - 1",
                n - 1,
            ),
            ("1 * node.properties.count", n),
            ("node.properties.scores[0] % 2", n % 2),
            ("node.properties.scores.only() / 2", n / 2),
            ("0 + node.properties.count", n),
        ] {
            integer_formula(text)?;
            let value = Formula::evaluate(input.clone(), ResultType::Integer).value;
            assert_eq!(
                value.as_ref().ok(),
                Some(&Some(expected.to_string())),
                "{text}, {n}: {value:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn local_names_take_precedence_in_unsorted_scopes() -> Result<(), String> {
    let integer = DeclaredType {
        item: Atom::Integer,
        is_list: false,
    };
    let text = DeclaredType {
        item: Atom::Text,
        is_list: false,
    };
    let scope = Scope {
        declarations: vec![],
        purpose: Usage::Precondition(vec![
            ("z".into(), integer.clone()),
            ("a".into(), text.clone()),
        ]),
        properties: vec![
            ("z".into(), integer.clone()),
            ("a".into(), text.clone()),
            ("z".into(), text.clone()),
        ],
        bindings: vec![],
        providers: vec![],
    };
    for text in [
        "node.properties.z + arguments.z > 1",
        "node.properties[['z','b','c','d','e','f','g','h','i'][node.name.size()] + ['','r','s','t','u','v','w','x'][node.kind.size()]] + arguments.z > 1",
    ] {
        Formula::compile(text.into(), vec![], vec![], vec![], Some(scope.clone()))?;
    }
    Ok(())
}

#[test]
fn unrelated_number_does_not_change_dynamic_arithmetic() -> Result<(), String> {
    use crate::ResultType;
    for expr in [
        "node.properties.num + 1 > 0",
        "1 + .entity['properties']['num'] > 0",
        "node['prop' + 'erties']['n' + 'um'] + 1 > 0",
        "1 + node['prop' + 'erties'].num > 0 && node['prop' + 'erties'].num * 2 > 0",
        "string(-node['prop' + 'erties'].num) != ''",
        "[node.properties].all(p, 1 + p.num > 0)",
        "children.all(c, c.properties.nums[0] + 1 > 0)",
        "1 + [arguments][0]['num'] > 0",
        ".arguments['num'] * 2 > 0",
    ] {
        validate(expr, precondition()).map_err(|e| format!("{expr}: {e}"))?;
    }
    for (text, expected) in [
        ("node.properties[node.name] + 1", "3"),
        ("-node.properties[node.name]", "-2"),
        (
            "node.properties[node.name] + node.properties[node.name]",
            "4",
        ),
        (
            "node.properties[node.name] * node.properties[node.name]",
            "4",
        ),
    ] {
        let number = DeclaredType {
            item: Atom::Number,
            is_list: false,
        };
        for properties in [vec![], vec![("other.price".into(), number)]] {
            let scope = Scope {
                declarations: vec![],
                purpose: property(Atom::Integer),
                properties,
                bindings: vec![],
                providers: Vec::new(),
            };
            Formula::compile(text.into(), vec![], vec![], vec![], Some(scope))?;
            let result = Formula::evaluate(
                r#"{"node":{"name":"x","properties":{"x":2}}}"#.into(),
                ResultType::Integer,
            );
            assert_eq!(
                result.value.as_ref().ok().and_then(|v| v.as_deref()),
                Some(expected),
                "{text}"
            );
        }
    }
    for text in [
        "1 + node.properties[node.name]",
        "node.properties.missing * 2 - 1",
        "-node.properties.missing",
        "node.properties.missing / 2",
        "node.properties.missing % 2",
    ] {
        validate(text, property(Atom::Integer)).map_err(|e| format!("{text}: {e}"))?;
    }
    assert!(validate("node.properties.num + 1", property(Atom::Integer)).is_err());
    integer_formula("node['prop'+'erties'].num + 'x'").expect_err("String is not an Integer");
    {
        let expr = "node['prop'+'erties'].num + 1";
        integer_formula(expr)?;
        assert!(
            Formula::evaluate(
                r#"{"node":{"properties":{"num":1.5}}}"#.into(),
                ResultType::Integer
            )
            .value
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn dynamic_arithmetic_is_independent_of_other_branches() -> Result<(), String> {
    use crate::ResultType;
    for (operation, expected) in [
        ("node.properties[node.name] + 1", "3.5"),
        ("1 + node.properties[node.name]", "3.5"),
        ("node.properties[node.name] - 1", "1.5"),
        ("node.properties[node.name] * 2", "5.0"),
        ("node.properties[node.name] / 2", "1.25"),
        ("[node.properties.num, 1].map(x, x + 1)[0]", "3.5"),
        (
            "node['prop'+'erties'].num + node['prop'+'erties'][node.name]",
            "5.0",
        ),
    ] {
        let typed = operation.replace("[node.name]", ".num");
        for text in [
            operation.to_owned(),
            format!("true ? {operation} : {typed}"),
        ] {
            validate(&text, property(Atom::Number))?;
            let result = Formula::evaluate(
                r#"{"node":{"name":"num","properties":{"num":2.5}}}"#.into(),
                ResultType::Number,
            );
            assert_eq!(
                result
                    .value
                    .map_err(|e| format!("{text}: {e:?}"))?
                    .as_deref(),
                Some(expected),
                "{text}"
            );
        }
    }
    Ok(())
}

#[test]
fn comparisons_keep_exact_integers_on_either_side_of_a_double() -> Result<(), String> {
    for (number, limit, relation) in [
        ("9007199254740991", "9007199254740992.0", "<"),
        ("9007199254740992", "9007199254740992.0", "=="),
        ("9007199254740993", "9007199254740992.0", ">"),
        ("-9007199254740993", "-9007199254740992.0", "<"),
        ("18446744073709551615", "18446744073709551616.0", "<"),
        ("-1", "-1.25", ">"),
        ("0", "0.125", "<"),
    ] {
        let input = format!(r#"{{"node":{{"properties":{{"num":{number}}}}}}}"#);
        for (op, reverse, expected) in [
            ("<", ">", relation == "<"),
            ("<=", ">=", relation != ">"),
            ("==", "==", relation == "=="),
            ("!=", "!=", relation != "=="),
            (">=", "<=", relation != "<"),
            (">", "<", relation == ">"),
        ] {
            let expr = format!(
                "(node.properties.num {op} {limit}) == {expected} && ({limit} {reverse} node.properties.num) == {expected}"
            );
            validate(&expr, Usage::Invariant)?;
            let result = Formula::evaluate(input.clone(), ResultType::Boolean);
            assert_eq!(
                result.value.map_err(|e| format!("{e:?}"))?.as_deref(),
                Some("true"),
                "{expr} on {number}"
            );
        }
    }
    for expr in [
        "!(node.properties.num in [9007199254740992.0])",
        "[node.properties.num] != [9007199254740992.0]",
        "{'n':node.properties.num} != {'n':9007199254740992.0}",
    ] {
        validate(expr, Usage::Invariant)?;
        let result = Formula::evaluate(
            r#"{"node":{"properties":{"num":9007199254740993}}}"#.into(),
            ResultType::Boolean,
        );
        assert_eq!(
            result.value.map_err(|e| format!("{e:?}"))?.as_deref(),
            Some("true"),
            "{expr}"
        );
    }
    Ok(())
}

#[test]
fn number_operations_preserve_integer_inputs() -> Result<(), String> {
    use crate::ResultType;
    for (text, number, expected) in [
        ("node.properties.num + 1", "2", "3"),
        ("node.properties.num + 1.0", "2", "3.0"),
        ("node.properties['nums'].only() + 1.0", "2", "3.0"),
        (
            "node.properties['nums'].filter(n,n>0).only() + 1.0",
            "2",
            "3.0",
        ),
        ("(node.properties.num + 1.0) * 2", "2", "6.0"),
        ("int(node.properties.num + 1.0) % 2", "2", "1"),
        ("node.properties.num % 2", "2", "0"),
        ("1 + node.properties.num", "2.5", "3.5"),
        ("node.properties.num + 1u", "2", "3"),
        ("node.properties.num / 2", "5", "2"),
        (
            "node.properties.num + 1",
            "18446744073709551614",
            "18446744073709551615",
        ),
        (
            "node.properties.num + 1",
            "9007199254740993",
            "9007199254740994",
        ),
        (
            "node.properties.num + 1u",
            "18446744073709551614",
            "18446744073709551615",
        ),
    ] {
        validate(text, property(Atom::Number))?;
        let input = format!(r#"{{"node":{{"properties":{{"num":{number},"nums":[{number}]}}}}}}"#);
        let value = Formula::evaluate(input, ResultType::Number).value;
        assert_eq!(
            value.as_ref().ok().and_then(|v| v.as_deref()),
            Some(expected),
            "{text}: {value:?}"
        );
    }
    validate("node.properties.num + 1.0", property(Atom::Number))?;
    let result = Formula::evaluate(
        r#"{"node":{"properties":{"num":9007199254740993}}}"#.into(),
        ResultType::Number,
    );
    assert!(
        matches!(result.value,Err(crate::EvaluationError::Failure(reason)) if reason.contains("precision"))
    );
    assert!(
        validate(
            "[null]",
            Usage::Property(DeclaredType {
                item: Atom::Number,
                is_list: true
            })
        )
        .is_err()
    );
    validate("this.value * 2", property(Atom::Number))?;
    validate("arguments.num + 1 > 0", precondition())?;
    assert!(validate("node.properties.num + 'a'", property(Atom::Number)).is_err());
    for text in [
        "(node.properties.num + 1.0) % 2",
        "2 % (1.0 + node.properties.num)",
        "((node.properties.num / 2.0) * 2) % 3",
        "-(node.properties.num * double(2)) % 3",
    ] {
        validate(text, property(Atom::Number))?;
        assert!(
            Formula::evaluate(
                r#"{"node":{"properties":{"num":3}}}"#.into(),
                ResultType::Number
            )
            .value
            .is_err(),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn mixed_addition_uses_the_range_of_the_sum() -> Result<(), String> {
    use crate::ResultType;
    for text in ["node.properties.num + 1u", "1u + node.properties.num"] {
        validate(text, property(Atom::Number))?;
        for n in [
            i64::MAX as u64 - 1,
            i64::MAX as u64,
            i64::MAX as u64 + 1,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let input = format!(r#"{{"node":{{"properties":{{"num":{n}}}}}}}"#);
            let result = Formula::evaluate(input, ResultType::Number).value;
            match n.checked_add(1) {
                Some(sum) => assert_eq!(
                    result.as_ref().ok(),
                    Some(&Some(sum.to_string())),
                    "{text}, {n}: {result:?}"
                ),
                None => assert!(
                    matches!(result, Err(crate::EvaluationError::Failure(reason)) if reason.to_lowercase().contains("overflow"))
                ),
            }
        }
    }
    validate(
        "node.properties.num + 18446744073709551615u",
        property(Atom::Number),
    )?;
    for (n, expected) in [(-1, Some("18446744073709551614")), (1, None)] {
        let input = format!(r#"{{"node":{{"properties":{{"num":{n}}}}}}}"#);
        let result = Formula::evaluate(input, ResultType::Number).value;
        if let Some(sum) = expected {
            assert_eq!(result.as_ref().ok().and_then(|v| v.as_deref()), Some(sum));
        } else {
            assert!(
                matches!(result, Err(crate::EvaluationError::Failure(reason)) if reason.contains("overflow"))
            );
        }
    }
    Ok(())
}

#[test]
fn mixed_integer_operations_check_the_result_range() -> Result<(), String> {
    use crate::ResultType;
    for (text, number, expected) in [
        (
            "node.properties.num / -2",
            "9223372036854775807",
            Ok("-4611686018427387903"),
        ),
        (
            "node.properties.num / -2",
            "9223372036854775808",
            Ok("-4611686018427387904"),
        ),
        (
            "node.properties.num / -2",
            "9223372036854775809",
            Ok("-4611686018427387904"),
        ),
        ("node.properties.num % -2", "9223372036854775808", Ok("0")),
        ("node.properties.num % -2", "9223372036854775809", Ok("1")),
        (
            "node.properties.num * -1",
            "9223372036854775808",
            Ok("-9223372036854775808"),
        ),
        (
            "-1 * node.properties.num",
            "9223372036854775808",
            Ok("-9223372036854775808"),
        ),
        (
            "node.properties.num - -1",
            "9223372036854775808",
            Ok("9223372036854775809"),
        ),
        (
            "-1 - node.properties.num",
            "9223372036854775808",
            Err("overflow"),
        ),
        (
            "node.properties.num - -1",
            "18446744073709551615",
            Err("overflow"),
        ),
        (
            "node.properties.num * -1",
            "9223372036854775809",
            Err("overflow"),
        ),
        (
            "node.properties.num * 2",
            "9223372036854775808",
            Err("overflow"),
        ),
        (
            "node.properties.num / 0",
            "9223372036854775808",
            Err("zero"),
        ),
        (
            "node.properties.num % 0",
            "9223372036854775808",
            Err("zero"),
        ),
        ("-2 / node.properties.num", "9223372036854775808", Ok("0")),
        ("-2 % node.properties.num", "9223372036854775808", Ok("-2")),
    ] {
        validate(text, property(Atom::Number))?;
        let input = format!(r#"{{"node":{{"properties":{{"num":{number}}}}}}}"#);
        let value = Formula::evaluate(input, ResultType::Number).value;
        match expected {
            Ok(n) => assert_eq!(
                value.as_ref().ok().and_then(|v| v.as_deref()),
                Some(n),
                "{text}, {number}: {value:?}"
            ),
            Err(message) => assert!(
                matches!(&value, Err(crate::EvaluationError::Failure(reason)) if reason.contains(message)),
                "{text}, {number}: {value:?}"
            ),
        }
    }
    Ok(())
}

#[test]
fn checks_unsigned_and_range_results() -> Result<(), String> {
    for text in [
        "1u",
        "9223372036854775807u",
        "9223372036854775808u",
        "18446744073709551615u",
    ] {
        validate(text, property(Atom::Integer))?;
        validate(text, property(Atom::Number))?;
    }
    validate(
        "[1u,2u]",
        Usage::Property(DeclaredType {
            item: Atom::Integer,
            is_list: true,
        }),
    )?;
    for text in [
        "{'start':0,'end':1}",
        "{'start':-2,'end':-1}",
        "{'start':-1,'end':-1}",
        "{'start':-1,'end':0}",
        "{'start':node.in_section ? 3 : 0,'end':node.in_section ? 4 : 1}",
        "{'start':node.in_section ? 3 : 0,'end':!node.in_section ? 1 : 4}",
        "{'start':true ? 0 : 3,'end':1}",
        "{'start':children[0].list_position,'end':children.map(c,c.list_position)[0]}",
    ] {
        validate(text, property(Atom::Range))?;
    }
    validate("{'end':node.name.size(),'start':0}", property(Atom::Range))?;
    for text in [
        "{'start':2,'end':1}",
        "{'start':0,'end':-1}",
        "{'start':-1,'end':-2}",
        "{'start':node.in_section ? 3 : 4,'end':2}",
        "{'start':node.in_section ? 3 : 0,'end':2}",
        "{'start':2,'end':node.in_section ? 3 : 1}",
        "{'start':node.in_section ? 3 : 0,'end':node.name == 'a' ? 4 : 1}",
        "{'start':0,'end':1u}",
        "{'start':0,'end':true}",
        "{'start':1}",
        "{'start':0,'end':1,'other':2}",
    ] {
        validate(text, property(Atom::Range))?;
        assert!(
            [true, false].into_iter().any(|section| {
                let input =
                    serde_json::json!({"node":{"in_section":section,"name":"b"}}).to_string();
                Formula::evaluate(input, ResultType::Range).value.is_err()
            }),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn only_legacy_scalars_convert_to_text() -> Result<(), String> {
    for text in ["1", "1u", "2.5", "true", "node.name.size()"] {
        validate(text, Usage::Legacy(scalar(Atom::Text)))?;
        assert!(validate(text, property(Atom::Text)).is_err(), "{text}");
    }
    validate("'23'", Usage::Legacy(scalar(Atom::Integer)))?;
    assert!(validate("'true'", Usage::Guard).is_err());
    assert!(
        validate(
            "[1]",
            Usage::Legacy(DeclaredType {
                item: Atom::Text,
                is_list: true
            })
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn union_requires_a_list_even_when_the_result_is_an_integer() {
    for text in ["union(this)", "union(this).size()"] {
        let error = validate(text, property(Atom::Integer)).expect_err("scalar union");
        assert!(error.contains("union requires a list"), "{error}");
    }
}

#[test]
fn node_index_is_private_to_format_functions() -> Result<(), String> {
    for text in ["node.node_id", "node.node_id + format.level(node)"] {
        let error = validate(text, property(Atom::Integer)).expect_err("private field");
        assert!(error.contains("node_id"), "{error}");
    }
    validate("node['node_id']", property(Atom::Integer))?;
    assert!(
        Formula::evaluate(r#"{"node":{"node_id":12}}"#.into(), ResultType::Integer)
            .value
            .is_err()
    );
    validate("format.level(node)", property(Atom::Integer))
}

#[test]
fn absolute_calls_check_the_same_signatures_as_unqualified_calls() -> Result<(), String> {
    for expr in [
        "children.all(c,.int('2'))",
        "children.all(c,.string(c.name))",
        ".format.level(node.name) > 0",
        "children.all(c,.format.level(c.name)>0)",
        ".size(1)>0",
    ] {
        validate(expr, Usage::Invariant).expect_err(expr);
    }
    validate("[1,'x'].all(v,.size(v)>0)", Usage::Invariant)?;
    assert!(
        Formula::evaluate("{}".into(), ResultType::Boolean)
            .value
            .is_err()
    );
    for expr in [
        ".size(node.name)>0",
        ".format.level(node)>0",
        "[1].all(format, .format.level(.node)>format)",
        "children.all(node,.size(.node.name) == node.name.size())",
        "[1].all(int,.int('1')==int)",
    ] {
        validate(expr, Usage::Invariant).map_err(|error| format!("{expr}: {error}"))?;
    }
    Ok(())
}

#[test]
fn absolute_names_keep_their_global_binding_inside_loops() -> Result<(), String> {
    use crate::ResultType;
    let selector = "[1].all(node, arguments[['property','num'].filter(k,type(.node)==map||k=='num')[0]]!='review.state')";
    validate(selector, precondition())?;
    for expr in [
        "[1].map(node,.node.properties.count)[0]",
        "[1].map(node,[2].map(node,.node.properties.count+node-2)[0])[0]",
        "node.properties[['x'].map(node,['other','count'].filter(k,type(.node)==string||k=='count')[0])[0]]",
        "[1].map(int,type(int)==.int ? .node.properties.count : 0)[0]",
    ] {
        integer_formula(expr)?;
        let result = Formula::evaluate(
            r#"{"node":{"properties":{"count":4}}}"#.into(),
            ResultType::Integer,
        );
        assert_eq!(result.value.ok().flatten().as_deref(), Some("4"), "{expr}");
    }
    for expr in [
        "[1].map(node,.node)[0]",
        "[1].map(x,.x)[0]",
        "[1].map(arguments,.arguments)[0]",
    ] {
        integer_formula(expr).expect_err(expr);
    }
    Ok(())
}

#[test]
fn upstream_checker_reports_invalid_calls_at_the_source() {
    for call in ["bogus(node)", "node.name.startsWith('a','b')"] {
        let expr = format!("true &&\n    {call}");
        let error = validate(&expr, Usage::Invariant).expect_err(&expr);
        assert!(error.contains("line 2, column 5"), "{error}");
    }
}

#[test]
fn unknown_arguments_report_the_access_in_the_original_expression() {
    for access in ["arguments.missing == 'x'", "has(arguments.missing)"] {
        let text = format!("true &&\n    {access}");
        let error = validate(&text, precondition()).expect_err(access);
        assert!(error.contains("unknown argument missing"), "{error}");
    }
}

#[test]
fn errors_identify_the_original_source() {
    let syntax = validate("1 +\n (3 + )", property(Atom::Integer)).expect_err("syntax");
    assert!(
        syntax.contains("line 2, column 7: Syntax error"),
        "{syntax}"
    );
    let error = validate("true &&\nnode.name", Usage::Guard).expect_err("predicate");
    assert!(
        error.contains("node.name") && error.contains("no matching overload"),
        "{error}"
    );
    let error =
        validate("true &&\nchildren.all(c, c.name.matches(1))", Usage::Guard).expect_err("pattern");
    assert!(
        error.contains("line 2") && error.contains("matches"),
        "{error}"
    );
    let error = validate("node.name", property(Atom::Integer)).expect_err("type");
    assert!(
        error.contains("node.name") && error.contains("Integer") && error.contains("String"),
        "{error}"
    );
}
