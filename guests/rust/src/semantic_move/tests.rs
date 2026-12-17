use super::*;

fn document(file: &str, text: &str) -> Document {
    Document {
        file: file.into(),
        text: text.into(),
    }
}

fn library(text: &str) -> Vec<Document> {
    vec![
        document("Cargo.toml", "[package]\nname='app'\n[lib]\npath='a.rs'\n"),
        document("a.rs", text),
    ]
}

fn occurrence(file: &str, text: &str, needle: &str) -> Span {
    let start = text.find(needle).expect("fixture site") as u32;
    Span {
        file: file.into(),
        start,
        end: start + needle.len() as u32,
    }
}

fn project(source: &str, item: &str, dest: &str, body: &str) -> Result<Project, String> {
    let at = if dest == "a.rs" {
        source.find("/*here*/").expect("inline destination")
    } else {
        body.len()
    };
    Project::new(
        vec![
            document("Cargo.toml", "[package]\nname='app'\n[lib]\npath='a.rs'\n"),
            document("a.rs", source),
            document("src/main.rs", ""),
            document("control.rs", body),
        ],
        Request {
            selected: occurrence("a.rs", source, item),
            destination: Span {
                file: dest.into(),
                start: 0,
                end: at as u32,
            },
            insertion: at as u32,
        },
    )
}

#[test]
fn related_queries_validate_each_destination_and_keep_request_order() -> Result<(), String> {
    let src =
        "trait A {fn reset(&self);} trait B {} impl A for M {fn reset(&self){}} impl B for M {}";
    let request = |item, owner| {
        let destination = occurrence("a.rs", src, owner);
        Request {
            selected: occurrence("a.rs", src, item),
            insertion: destination.end - 1,
            destination,
        }
    };
    let declaration = request("fn reset(&self);", "trait B {}");
    let definition = request("fn reset(&self){}", "impl B for M {}");
    let groups = query_batch(library(src), vec![declaration.clone(), definition.clone()])?;
    assert_eq!(groups.len(), 2);
    for (group, movement) in groups.iter().zip([&declaration, &definition]) {
        assert!(!group.needs_repairs);
        assert_eq!(group.questions[0].kind, QueryKind::References);
        assert!(
            group
                .questions
                .iter()
                .all(|q| inside(&movement.selected, &q.site))
        );
    }
    let mut wrong = definition;
    wrong.insertion -= 1;
    assert!(query_batch(library(src), vec![declaration, wrong]).is_err());
    Ok(())
}

#[test]
fn batch_queries_skip_other_items_and_check_attached_attributes() -> Result<(), String> {
    let source = "trait A {#[inline] fn f(&self){self.g()} fn g(&self){}}
        trait B {} fn other(){unrelated!()}";
    let destination = occurrence("a.rs", source, "trait B {}");
    let request = Request {
        selected: occurrence("a.rs", source, "#[inline] fn f(&self){self.g()}"),
        insertion: destination.end - 1,
        destination,
    };
    let groups = query_batch(library(source), vec![request.clone()])?;
    assert!(!groups[0].needs_repairs);
    assert!(
        groups[0]
            .questions
            .iter()
            .any(|q| q.kind == QueryKind::Declaration
                && &source[q.site.start as usize..q.site.end as usize] == "g")
    );
    assert!(query_batch(library(&source.replace("inline", "derive")), vec![request]).is_err());
    Ok(())
}

#[test]
fn batch_repairs_keep_cross_module_answers_in_request_order() -> Result<(), String> {
    let source = "trait A { fn reset(&self){first()} } impl A for M { fn reset(&self){second()} }
        trait Local {} mod other {pub trait B {} impl B for crate::M {}}
        pub fn first(){} pub fn second(){} struct M;";
    let movement = |item: &str, owner: &str| {
        let destination = occurrence("a.rs", source, owner);
        Request {
            selected: occurrence("a.rs", source, item),
            insertion: destination.end - 1,
            destination,
        }
    };
    let item = "fn reset(&self){first()}";
    let moves = vec![
        movement(item, "pub trait B {}"),
        movement(item, "trait Local {}"),
        movement("fn reset(&self){second()}", "impl B for crate::M {}"),
    ];
    let groups = query_batch(library(source), moves.clone())?;
    assert_eq!(
        groups.iter().map(|g| g.needs_repairs).collect::<Vec<_>>(),
        [true, false, true]
    );
    let mut requests = Vec::new();
    for (movement, group) in moves.into_iter().zip(groups) {
        if !group.needs_repairs {
            continue;
        }
        let answers = group
            .questions
            .into_iter()
            .map(|question| {
                let name = &source[question.site.start as usize..question.site.end as usize];
                let start = source.rfind(name).expect("definition") as u32;
                let locations = vec![Span {
                    file: "a.rs".into(),
                    start,
                    end: start + name.len() as u32,
                }];
                Fact {
                    question,
                    locations,
                }
            })
            .collect();
        requests.push(RepairRequest { movement, answers });
    }
    let plans = prepare_batch(library(source), requests.clone())?;
    assert_eq!(plans.len(), 2);
    for (plan, expected) in plans.iter().zip(["crate::first", "crate::second"]) {
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(plan.changes[0].text, expected);
    }
    requests[1].movement.insertion -= 1;
    assert!(prepare_batch(library(source), requests).is_err());
    Ok(())
}

#[test]
fn trait_transfers_repair_dependencies_but_leave_callers_to_the_worker() -> Result<(), String> {
    let item = "fn reset(&self)->u8 { helper() }";
    for (from, to) in [
        ("trait A", "trait B"),
        ("impl A for M", "impl B for crate::M"),
    ] {
        let source =
            format!("{from} {{ {item} }} mod other {{ {to} {{}} }} pub fn helper()->u8{{4}}");
        let destination = occurrence("a.rs", &source, &format!("{to} {{}}"));
        let request = Request {
            selected: occurrence("a.rs", &source, item),
            insertion: destination.end - 1,
            destination,
        };
        let mut helper = occurrence("a.rs", &source, "helper()->u8");
        helper.end = helper.start + 6;
        let facts = Component::queries(library(&source), request.clone())?
            .into_iter()
            .map(|question| Fact {
                question,
                locations: vec![helper.clone()],
            })
            .collect();
        let plan = Component::prepare(library(&source), request, facts)?;
        assert_eq!(plan.changes.len(), 1);
        assert_eq!(plan.changes[0].text, "crate::helper");
    }
    Ok(())
}

#[test]
fn inherent_moves_keep_call_paths_and_both_blocks() -> Result<(), String> {
    let item = "pub fn reset(&mut self){}";
    for source in [
        format!("struct E; impl E {{ {item} }} impl E {{}}"),
        format!("struct E; impl E {{}} impl E {{ {item} }}"),
    ] {
        let start = source.find("impl E {}").expect("empty");
        let text = format!("{source} fn caller(e:&mut E){{ e.reset(); E::reset(e); }}");
        let mut request = Request {
            selected: occurrence("a.rs", &text, item),
            destination: occurrence("a.rs", &text, "impl E {}"),
            insertion: (start + 8) as u32,
        };
        let files = || library(&text);
        let p = Project::new(files(), request.clone())?;
        let facts = vec![Fact {
            question: p.questions()?.remove(0),
            locations: text
                .match_indices("reset")
                .map(|(i, _)| Span {
                    file: "a.rs".into(),
                    start: i as u32,
                    end: i as u32 + 5,
                })
                .collect(),
        }];
        let plan = p.repairs(&facts)?;
        assert!(plan.changes.is_empty() && plan.warnings.is_empty());
        request.insertion = text.len() as u32;
        assert!(Project::new(files(), request).is_err());
    }
    Ok(())
}

#[test]
fn enclosing_parameters_do_not_require_access_to_the_source_module() -> Result<(), String> {
    let item = "pub fn moved(_: T) {}";
    let dest = "impl<U> E<U> {}";
    let text = format!(
        "struct E<T>(T); mod outer {{ mod hidden {{ impl<T> crate::E<T> {{ {item} }} }} }} {dest}"
    );
    let request = Request {
        selected: occurrence("a.rs", &text, item),
        destination: occurrence("a.rs", &text, dest),
        insertion: (text.len() - 1) as u32,
    };
    let files = library(&text);
    let mut binding = occurrence("a.rs", &text, "impl<T>");
    binding.start += 5;
    binding.end -= 1;
    let facts = Component::queries(files.clone(), request.clone())?
        .into_iter()
        .map(|question| {
            let locations = if question.kind == QueryKind::Definition {
                vec![binding.clone()]
            } else {
                vec![question.site.clone()]
            };
            Fact {
                question,
                locations,
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(facts.len(), 2);
    assert!(
        Component::prepare(files, request, facts)?
            .changes
            .is_empty()
    );
    Ok(())
}

#[test]
fn only_cross_module_moves_look_up_private_imports_in_the_selected_module() -> Result<(), String> {
    let item = "fn moved() { call(); other(); public(); outer(); }";
    let text = format!(
        "use tools::outer; mod inner {{ use crate::tools::{{helper as r#call, other}};
         pub use crate::tools::public; trait A {{ {item} }} trait B {{}} }} mod dest {{ trait C {{}} }}"
    );
    let request = |owner| {
        let destination = occurrence("a.rs", &text, owner);
        Request {
            selected: occurrence("a.rs", &text, item),
            insertion: destination.end - 1,
            destination,
        }
    };
    let mut project = Project::load(library(&text), request("trait B {}"))?;
    project.questions()?;
    assert!(project.files["a.rs"].imports.borrow().is_empty());
    project.movement = request("trait C {}");
    let questions = project.questions()?;
    let dependencies = questions
        .iter()
        .filter(|q| q.kind == QueryKind::DependencyReferences)
        .map(|q| &text[q.site.start as usize..q.site.end as usize])
        .collect::<Vec<_>>();
    assert_eq!(dependencies, ["call", "other"]);
    Ok(())
}

#[test]
fn same_module_keeps_simple_and_grouped_imports() -> Result<(), String> {
    let item = "fn moved() { helper() }";
    for import in ["helper", "{helper, other}"] {
        let text = format!(
            "mod tools {{ pub fn helper(){{}} pub fn other(){{}} }} use crate::tools::{import}; struct E; impl E {{ {item} }} impl E {{}}"
        );
        let files = library(&text);
        let request = Request {
            selected: occurrence("a.rs", &text, item),
            destination: occurrence("a.rs", &text, "impl E {}"),
            insertion: (text.len() - 1) as u32,
        };
        let questions = Component::queries(files.clone(), request.clone())?;
        assert!(
            questions
                .iter()
                .all(|q| q.kind != QueryKind::DependencyReferences)
        );
        let facts = questions
            .into_iter()
            .map(|question| {
                let locations = match question.kind {
                    QueryKind::References => vec![question.site.clone()],
                    QueryKind::Definition => vec![occurrence("a.rs", &text, "helper")],
                    _ => vec![],
                };
                Fact {
                    question,
                    locations,
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(facts.len(), 2);
        let plan = Component::prepare(files, request, facts)?;
        assert!(plan.changes.is_empty() && plan.warnings.is_empty());
    }
    Ok(())
}

#[test]
fn rejects_mixed_parents_and_duplicate_members() {
    let src = "struct E; fn free(){} impl E { fn moved(){} fn other(){} } mod other { /*here*/ }";
    assert!(project(src, "fn moved(){}", "a.rs", "").is_err());
    for (item, block) in [
        ("fn free(){}", "impl E {}"),
        ("fn moved(){}", "impl E { fn moved(){} }"),
        ("fn moved(){}", "impl Trait for E {}"),
        ("fn moved(){}", "impl E { const moved: u8 = 0; }"),
    ] {
        let text = format!("{src} {block}");
        let request = Request {
            selected: occurrence("a.rs", &text, item),
            destination: occurrence("a.rs", &text, block),
            insertion: (text.len() - 1) as u32,
        };
        let files = library(&text);
        assert!(Project::new(files, request).is_err());
    }
}

#[test]
fn crate_membership_comes_from_declared_targets_and_modules() -> Result<(), String> {
    let src = "mod engine { fn f(){} } mod control; mod inline { /*here*/ }";
    let p = project(src, "fn f(){}", "control.rs", "")?;
    assert_eq!(p.destination()?, ["control"]);
    assert_eq!(p.module(&p.movement.selected)?, ["engine"]);
    assert_eq!(
        project(src, "fn f(){}", "a.rs", "")?.destination()?,
        ["inline"]
    );
    assert!(project(src, "fn f(){}", "src/main.rs", "").is_err());
    assert!(project(src, "fn f(){}", "control.rs", "fn f() {}").is_err());
    assert!(project("fn f(){}", "fn f(){}", "control.rs", "").is_err());
    Ok(())
}

#[test]
fn repair_relative_paths_and_trait_imports_together() -> Result<(), String> {
    let item = "fn run(x: Model){self::help(); x.draw();}";
    let src = format!(
        "mod engine {{ pub struct Model; pub trait Draw {{ fn draw(&self); }} fn help(){{}} {item} }} mod control;"
    );
    let p = project(&src, item, "control.rs", "")?;
    let answers = p
        .questions()?
        .into_iter()
        .map(|question| {
            let text = &src[question.site.start as usize..question.site.end as usize];
            let binding = match text {
                "Model" | "help" | "draw" | "x" => occurrence("a.rs", &src, text),
                _ => question.site.clone(),
            };
            Fact {
                question,
                locations: vec![binding],
            }
        })
        .collect::<Vec<_>>();
    let plan = p.repairs(&answers)?;
    let import = plan
        .changes
        .iter()
        .find(|c| c.text.starts_with("use "))
        .expect("local trait import");
    assert_eq!(
        import.site.start as usize,
        src.find("{self::help").expect("body") + 1
    );
    for expected in [
        "crate::engine::Model",
        "crate::engine::help",
        "use crate::engine::Draw as _;\n",
        "pub(crate) ",
    ] {
        assert!(
            plan.changes.iter().any(|c| c.text == expected),
            "{expected}"
        );
    }
    Ok(())
}

#[test]
fn field_access_follows_the_implementation_that_stays_behind() -> Result<(), String> {
    let item = "pub struct Engine { state: bool }";
    let src = format!(
        "mod engine {{ {item} impl Engine {{fn value(&self)->bool{{self.state}}}} trait T {{}} impl T for Engine {{}} }} mod control;"
    );
    let p = project(&src, item, "control.rs", "")?;
    let answers = p
        .questions()?
        .into_iter()
        .map(|question| {
            let text = &src[question.site.start as usize..question.site.end as usize];
            let locations = src
                .match_indices(text)
                .map(|(i, _)| Span {
                    file: "a.rs".into(),
                    start: i as u32,
                    end: (i + text.len()) as u32,
                })
                .collect();
            Fact {
                question,
                locations,
            }
        })
        .collect::<Vec<_>>();
    let plan = p.repairs(&answers)?;
    assert_eq!(
        plan.changes
            .iter()
            .filter(|c| c.text == "crate::control::Engine")
            .count(),
        2
    );
    assert!(
        plan.changes
            .iter()
            .any(|c| c.text == "pub(crate) " && c.reason.contains("state"))
    );
    assert_eq!(plan.warnings.len(), 1);
    Ok(())
}

#[test]
fn private_ancestor_blocks_the_move_even_for_a_public_item() -> Result<(), String> {
    let src = "mod engine { pub fn f(){} } mod outer { mod inner { /*here*/ } }";
    let p = project(src, "pub fn f(){}", "a.rs", "")?;
    assert!(
        p.check_access(&p.destination()?, &["engine".into()])
            .is_err()
    );
    Ok(())
}

#[test]
fn constants_in_patterns_are_binding_queries() -> Result<(), String> {
    let item = "fn moved() -> bool { if let ZERO = 7 { true } else { false } }";
    let src = format!("mod engine {{ {item} const ZERO: u32 = 0; }} mod control;");
    let p = project(&src, item, "control.rs", "")?;
    assert!(
        p.questions()?
            .iter()
            .any(|q| q.kind == QueryKind::Definition
                && q.site.start == occurrence("a.rs", &src, "ZERO").start)
    );
    Ok(())
}

#[test]
fn destination_checks_imported_names_and_aliases() -> Result<(), String> {
    let src = "mod engine { fn moved(){} } mod control;";
    for text in [
        "use crate::other::moved;",
        "use crate::other::{a, moved};",
        "use crate::other::f as moved;",
        "use crate::moved::{self, Other};",
    ] {
        assert!(
            project(src, "fn moved(){}", "control.rs", text).is_err(),
            "{text}"
        );
    }
    project(
        src,
        "fn moved(){}",
        "control.rs",
        "use crate::other::moved as other;",
    )?;
    Ok(())
}

#[test]
fn tuple_fields_need_verifiable_access() -> Result<(), String> {
    for visibility in ["", "pub(super) ", "pub(crate) ", "pub "] {
        let item = format!("pub struct Token({visibility}u32);");
        let src = format!(
            "mod engine {{ {item} impl Token {{ fn number(&self)->u32 {{self.0}} }} }} mod control;"
        );
        let result = project(&src, &item, "control.rs", "");
        assert_eq!(result.is_ok(), !visibility.is_empty(), "{visibility}");
    }
    Ok(())
}

#[test]
fn rejects_unverifiable_field_uses() -> Result<(), String> {
    for item in [
        "fn f(){make().0;}",
        "fn f(m:M){let _= M {a:1,..m};}",
        "fn f(m: M){let M { state } = m;}",
        "fn f(m: M){let M(x) = m;}",
    ] {
        let src = format!("mod engine {{ {item} }} mod control;");
        let p = project(&src, item, "control.rs", "")?;
        assert!(p.questions().is_err(), "{item}");
    }
    Ok(())
}

#[test]
fn check_module_attributes_and_normalized_names() -> Result<(), String> {
    let item = "fn café(){}";
    for src in [
        "mod engine { fn café(){} } #[cfg(test)] mod control;",
        "#[cfg(feature=\"f\")] mod engine { fn café(){} } mod control;",
        "mod engine { fn café(){} } #[cfg(test)] mod outer { mod inner { /*here*/ } }",
    ] {
        let file = if src.contains("/*here*/") {
            "a.rs"
        } else {
            "control.rs"
        };
        assert!(project(src, item, file, "").is_err(), "{src}");
    }
    let src = "mod engine { fn café(){} } mod control;";
    for body in [
        "fn cafe\u{301}() {}",
        "use crate::other::cafe\u{301};",
        "#![cfg(test)]",
    ] {
        assert!(project(src, item, "control.rs", body).is_err(), "{body}");
    }
    project(
        "mod engine { fn café(){} } #[cfg(test)] mod tests {} mod control;",
        item,
        "control.rs",
        "",
    )?;
    Ok(())
}

#[test]
fn repairs_the_call_without_widening_its_result_type() -> Result<(), String> {
    let item = "fn moved() {let _ = make();}";
    for visibility in ["", "pub(crate)"] {
        let src = format!(
            "mod engine {{ {visibility} struct Token; fn make()->Token {{Token}} {item} }} mod control;"
        );
        let p = project(&src, item, "control.rs", "")?;
        let answers = p
            .questions()?
            .into_iter()
            .map(|question| {
                let locations = vec![if question.kind == QueryKind::Definition {
                    occurrence("a.rs", &src, "make")
                } else {
                    question.site.clone()
                }];
                Fact {
                    question,
                    locations,
                }
            })
            .collect::<Vec<_>>();
        let plan = p.repairs(&answers)?;
        assert_eq!(plan.changes.len(), 2);
        assert!(
            plan.changes
                .iter()
                .any(|edit| edit.text == "crate::engine::make")
        );
        assert!(plan.changes.iter().any(|edit| {
            edit.site.start == occurrence("a.rs", &src, "fn make").start
                && edit.text == "pub(crate) "
        }));
    }
    Ok(())
}

#[test]
fn discovery_checks_each_destination_against_the_same_project() -> Result<(), String> {
    let source =
        r#"mod engine { #[doc = "cfg"] pub fn moved(){} } #[doc = "path"] mod control; mod busy;"#;
    let docs = vec![
        document("Cargo.toml", "[package]\nname='app'\n[lib]\npath='a.rs'\n"),
        document("a.rs", source),
        document("control.rs", ""),
        document("busy.rs", "fn moved(){}"),
    ];
    let requests = docs[2..]
        .iter()
        .map(|doc| Request {
            selected: occurrence("a.rs", source, r#"#[doc = "cfg"] pub fn moved(){}"#),
            destination: occurrence(&doc.file, &doc.text, &doc.text),
            insertion: doc.text.len() as u32,
        })
        .collect();
    assert_eq!(Component::eligible(docs, requests)?, [true, false]);
    Ok(())
}

#[test]
fn attributes_that_can_resolve_macros_block_move() -> Result<(), String> {
    for attr in [
        "#[derive(Print)]",
        "#[my::decorator]",
        "#[cfg_attr(test, my::decorator)]",
    ] {
        let item = format!("{attr} pub struct Item;");
        let src = format!("mod engine {{ {item} }} mod control;");
        assert!(project(&src, &item, "control.rs", "")?.questions().is_err());
    }
    Ok(())
}

#[test]
fn binary_targets_keep_their_entry_points() -> Result<(), String> {
    let source = "fn main(){} mod engine { fn f(){} } mod control { /*here*/ }";
    for (path, extra) in [
        ("src/main.rs", ""),
        ("src/bin/tool.rs", ""),
        ("src/bin/tool/main.rs", ""),
        ("app.rs", "[[bin]]\nname='app'\npath='app.rs'\n"),
    ] {
        let files = vec![
            document("Cargo.toml", &format!("[package]\nname='app'\n{extra}")),
            document(path, source),
        ];
        let request = |item: &str| Request {
            selected: occurrence(path, source, item),
            destination: occurrence(path, source, "mod control { /*here*/ }"),
            insertion: source.find("/*here*/").expect("inline module") as u32,
        };
        let main = request("fn main(){}");
        let other = request("fn f(){}");
        assert_eq!(
            Component::eligible(files.clone(), vec![main.clone()])?,
            [false]
        );
        assert!(
            Component::queries(files.clone(), main)
                .expect_err("entry point")
                .contains("entry point")
        );
        assert_eq!(Component::eligible(files, vec![other.clone()])?, [true]);
        if extra.is_empty() {
            let files = vec![
                document("Cargo.toml", "[package]\nname='app'\nautobins=false\n"),
                document(path, source),
            ];
            assert!(Project::new(files, other).is_err());
        }
    }
    project(source, "fn main(){}", "a.rs", "")?;
    Ok(())
}

#[test]
fn rejects_a_shared_target_root() {
    for manifest in [
        "[package]\nname='app'\nbuild='./tool.rs'\n[lib]\npath='a.rs'",
        "[package]\nname='app'\n[[example]]\nname='demo'\npath='./tool.rs'\n[lib]\npath='a.rs'",
        "bin=[{name='tool',path='tool.rs'}]\n[package]\nname='app'\n[lib]\npath='a.rs'",
    ] {
        let docs = vec![
            document("Cargo.toml", manifest),
            document("a.rs", "mod tool; mod control;"),
            document("tool.rs", "fn main() {}"),
            document("control.rs", ""),
        ];
        let request = Request {
            selected: occurrence("tool.rs", "fn main() {}", "fn main() {}"),
            destination: occurrence("control.rs", "", ""),
            insertion: 0,
        };
        let err = Component::eligible(docs, vec![request]).expect_err("ambiguous owner");
        assert!(err.contains("Ambiguous Rust module ownership"), "{err}");
    }
}

#[test]
fn nested_imports_check_the_leaf_without_recursive_calls() -> Result<(), String> {
    let depth = 300;
    let import = format!(
        "use {}moved as renamed{};",
        "a::{".repeat(depth),
        "}".repeat(depth)
    );
    let src = "mod engine {pub fn moved(){}} mod control;";
    let p = project(src, "pub fn moved(){}", "control.rs", &import)?;
    let file = &p.files["control.rs"];
    let tree = file
        .tree
        .root_node()
        .named_child(0)
        .and_then(|n| n.child_by_field_name("argument"))
        .ok_or("missing import")?;
    assert!(modules::imports(file, tree, "renamed"));
    assert!(!modules::imports(file, tree, "moved"));
    Ok(())
}

#[test]
fn an_unrelated_crates_path_override_does_not_hide_destinations() -> Result<(), String> {
    let source = "fn moved(){} mod control;";
    let docs = vec![
        document("Cargo.toml", "[package]\nname='app'\n[lib]\npath='a.rs'"),
        document("a.rs", source),
        document("control.rs", ""),
        document("other/Cargo.toml", "[package]\nname='other'"),
        document("other/src/lib.rs", r#"#[path="extra.rs"] mod companion;"#),
        document("other/src/extra.rs", ""),
    ];
    let request = Request {
        selected: occurrence("a.rs", source, "fn moved(){}"),
        destination: occurrence("control.rs", "", ""),
        insertion: 0,
    };
    assert_eq!(Component::eligible(docs, vec![request])?, [true]);
    assert!(
        project(
            r#"fn moved(){} mod control; #[path="other.rs"] mod extra;"#,
            "fn moved(){}",
            "control.rs",
            ""
        )
        .is_err()
    );
    Ok(())
}
