use super::*;

fn document(file: &str, text: &str) -> Document {
    Document {
        file: file.into(),
        text: text.into(),
    }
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
fn discarded_result_still_requires_access() -> Result<(), String> {
    let item = "fn moved() {let _ = make();}";
    for (visibility, allowed) in [("", false), ("pub(crate)", true)] {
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
        let result = p.repairs(&answers);
        assert_eq!(result.is_ok(), allowed, "{visibility} {result:?}");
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
