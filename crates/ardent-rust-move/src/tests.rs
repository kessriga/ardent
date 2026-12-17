use super::{CallerAction, Engine, Owner, Site, Snapshot};
use std::collections::BTreeMap;

fn input(text: &str, name: &str) -> Snapshot {
    let start = text.find(name).expect("fixture identifier") as u32;
    Snapshot {
        visibility: Vec::new(),
        changed: Vec::new(),
        related_uses: Default::default(),
        previous: Some(Default::default()),
        identifier: Site {
            file: "src/lib.rs".into(),
            start,
            end: start + name.len() as u32,
        },
        files: BTreeMap::from([
            (
                "Cargo.toml".into(),
                "[package]\nname='app'\nedition='2024'\n".into(),
            ),
            ("src/lib.rs".into(), text.into()),
        ]),
    }
}

fn trait_case(src: &str, member: &str) -> Result<super::TraitMove, String> {
    let id = input(src, member);
    use syntax::{
        AstNode, Edition, SourceFile,
        ast::{self, HasName},
    };
    let start = SourceFile::parse(src, Edition::Edition2024)
        .syntax_node()
        .descendants()
        .filter_map(ast::Trait::cast)
        .find(|t| t.name().is_some_and(|n| n.text() == "Dest"))
        .and_then(|t| t.assoc_item_list()?.r_curly_token())
        .expect("destination")
        .text_range()
        .start()
        .into();
    let loc = Site {
        file: id.identifier.file.clone(),
        start,
        end: start + 1,
    };
    Engine::default()
        .trait_moves(id, &[loc])
        .map_err(|e| e.to_string())?
        .candidates
        .remove(0)
        .map_err(|e| e.to_string())
}

#[test]
fn ignores_only_the_moving_member_in_inherited_conflicts() {
    let source = "trait Source { fn moved(&self) {} } trait Dest: Source {}
        struct A; impl Source for A {} impl Dest for A {}";
    trait_case(source, "moved").expect("inherited member leaves Source");
    let conflict = source.replace("Dest: Source", "Dest: Source + Other")
        + "trait Other {fn moved(&self) {}} impl Other for A {}";
    assert!(
        trait_case(&conflict, "moved")
            .expect_err("other inherited member")
            .contains("Conflicting Rust trait destination")
    );
}

#[test]
fn matches_trait_implementations_and_defaults() {
    let src = "trait Source { fn moved(&self) {} } trait Dest {} struct A; struct B; struct C; impl Source for A { fn moved(&self){} } impl Source for B {} impl Dest for A {} impl Dest for B {} impl Dest for C {}";
    let p = trait_case(src, "moved").expect("extra default");
    let calls = format!("{src} fn run(a:&A){{Source::moved(a); <A as Source>::moved(a);}}");
    let plan = trait_case(&calls, "moved").expect("both qualifiers");
    assert_eq!(plan.callers.len(), 2);
    for caller in plan.callers {
        assert_eq!(caller.action, CallerAction::Qualifier);
        let site = caller.site;
        assert_eq!(&calls[site.start as usize..site.end as usize], "Source");
    }
    assert_eq!(p.pairs.len(), 3);
    assert!(p.pairs[0].0.as_ref().is_some_and(|s| s.member.is_some()));
    assert!(p.pairs[1].0.as_ref().is_some_and(|s| s.member.is_none()));
    assert!(p.pairs[2].0.is_none());
    assert!(trait_case(&src.replace("impl Dest for B {}", ""), "moved").is_err());
    assert!(
        trait_case(
            &src.replace("trait Dest {}", "trait Dest {fn moved();}"),
            "moved"
        )
        .is_err()
    );
}

#[test]
fn caller_repairs_use_a_visible_reexport() {
    let source = "trait Source { fn moved(&self) {} }
        mod api { mod hidden { pub trait Dest {} } pub use hidden::Dest as Public; }
        struct Motor; impl Source for Motor {} impl api::Public for Motor {}
        mod calls { use crate::Source; fn run(m:crate::Motor) {
            m.moved(); <crate::Motor as Source>::moved(&m);
        }}";
    let plan = trait_case(source, "moved").expect("public re-export");
    assert_eq!(plan.callers.len(), 2);
    assert!(
        plan.callers
            .iter()
            .any(|c| c.action == CallerAction::Qualifier)
    );
    assert!(
        plan.callers
            .iter()
            .any(|c| matches!(c.action, CallerAction::ReplaceImport(_)))
    );
    assert!(plan.callers.iter().all(|c| c.path == "crate::api::Public"));
}

#[test]
fn resolves_a_qualified_constant_in_a_constant_initializer() {
    let source = "trait Engine { const LIMIT:u8; } trait Dest {} struct Motor; impl Engine for Motor { const LIMIT:u8=10; } impl Dest for Motor {} const N:u8 = <Motor as Engine>::LIMIT;";
    let plan = trait_case(source, "LIMIT").expect("qualified constant");
    assert_eq!(plan.callers.len(), 1);
    let at = &plan.callers.first().expect("trait name").site;
    assert_eq!(&source[at.start as usize..at.end as usize], "Engine");
}

#[test]
fn matches_required_members_by_resolved_type() {
    for (decl, body) in [
        ("type Item;", "type Item=u8;"),
        ("const Item:u8;", "const Item:u8=1;"),
        ("fn Item(&self);", "fn Item(&self){}"),
    ] {
        let src = format!(
            "trait Bound {{}} trait Source {{ {decl} }} trait Dest {{}} struct A<T>(T); use A as Alias; impl<T: Bound> Source for A<T> {{ {body} }} impl<U> Dest for Alias<U> where U: Bound {{}}"
        );
        assert_eq!(trait_case(&src, "Item").expect("paired").pairs.len(), 1);
        for bad in [
            src.replace("where U: Bound", ""),
            format!("{src} struct B; impl Dest for B {{}}"),
            src.replace("impl<U>", "#[cfg(feature=\"other\")] impl<U>"),
        ] {
            assert!(trait_case(&bad, "Item").is_err(), "{bad}");
        }
    }
}

#[test]
fn receiver_arguments_are_separate_from_trait_arguments() {
    let source = "trait Source<T=u16> { fn moved(&self); }
        trait Dest<T=u16> {}
        struct Motor<T=u16>(T);
        impl Source for Motor<u8> { fn moved(&self) {} }
        impl Dest<u8> for Motor {}";
    assert!(trait_case(source, "moved").is_err());
    let matching = source.replace("Dest<u8> for Motor", "Dest for Motor<u8>");
    assert_eq!(
        trait_case(&matching, "moved")
            .expect("same type")
            .pairs
            .len(),
        1
    );
}

#[test]
fn lifetimes_do_not_hide_distinct_trait_arguments() {
    let source = "trait Source<'a, T> { fn moved(&self); }
        trait Dest<'a, T> {} struct Motor;
        impl Source<'static, u8> for Motor {fn moved(&self) {}}
        impl Source<'static, u16> for Motor {fn moved(&self) {}}
        impl Dest<'static, u8> for Motor {}
        impl Dest<'static, u16> for Motor {}";
    let plan = trait_case(source, "moved").expect("u8 and u16 are distinct");
    assert_eq!(plan.pairs.len(), 2);
    let same = source.replace("u16", "u8");
    let error = trait_case(&same, "moved").expect_err("duplicate implementation");
    assert!(error.contains("Overlapping"), "{error}");
}

#[test]
fn conditional_modules_cannot_hide_trait_implementations_behind_aliases() {
    for name in ["Source", "Dest", "Other"] {
        let src = format!(
            r#"trait Source {{ fn moved(&self) {{}} }} trait Other {{}}
            use crate::{name} as Alias;
            use Alias as r#type;
            #[cfg(feature="more")] mod extra;
            trait Dest {{}}"#
        );
        let mut snapshot = input(&src, "moved");
        snapshot.files.insert(
            "src/extra.rs".into(),
            "struct Motor; impl crate::r#type for Motor {}".into(),
        );
        let start = src.len() as u32 - 1;
        let loc = Site {
            file: snapshot.identifier.file.clone(),
            start,
            end: start + 1,
        };
        let result = Engine::default()
            .trait_moves(snapshot, &[loc])
            .expect("ordinary and test builds");
        assert_eq!(
            result.candidates[0].is_ok(),
            name == "Other",
            "{name}: {:?}",
            result.candidates
        );
    }
}

#[test]
fn unrelated_external_implementations_do_not_hide_local_moves() {
    let source = "trait Source { fn moved(&self) {} } trait Dest {} struct A;
        impl Source for A {} impl Dest for A {}";
    for path in [
        "::core::convert::From",
        "std::convert::From",
        "::std::convert::From",
    ] {
        let src = format!(
            "{source} mod other {{struct B; impl {path}<u8> for B {{fn from(_:u8)->Self {{Self}}}}}}"
        );
        trait_case(&src, "moved").expect("unrelated external trait");
    }
    for tail in [
        "impl missing::Unknown for A {}",
        "impl Unknown for A {}",
        "mod std {} impl std::Unknown for A {}",
        "mod core {pub use super::Source as Local;} struct B; impl core::Local for B {}",
    ] {
        assert!(
            trait_case(&format!("{source} {tail}"), "moved").is_err(),
            "{tail}"
        );
    }
}

#[test]
fn trait_move_checks_local_consumers_and_overlapping_impls() {
    let source = "pub trait Source {fn moved(&self){}} pub trait Dest {}";
    let path = "other/src/lib.rs";
    let site = Site {
        file: "src/lib.rs".into(),
        start: source.len() as u32 - 1,
        end: source.len() as u32,
    };
    let mut engine = Engine::default();
    for (tail, allowed) in [("", false), ("impl app::Dest for Local {}", true)] {
        let mut snapshot = input(source, "moved");
        snapshot.files.insert(
            "other/Cargo.toml".into(),
            "[package]\nname='other'\nedition='2024'\n[dependencies]\napp={path='..'}".into(),
        );
        snapshot.files.insert(
            path.into(),
            format!("struct Local; impl app::Source for Local {{}} {tail}"),
        );
        let evidence = engine
            .trait_moves(snapshot, std::slice::from_ref(&site))
            .expect("consumer");
        assert_eq!(evidence.candidates[0].is_ok(), allowed);
    }
    let mut snapshot = input(source, "moved");
    snapshot.files.insert("other/Cargo.toml".into(), "[package]\nname='other'\nedition='2024'\n[dependencies]\nrenamed={package='app', path='..'}".into());
    snapshot.files.insert(path.into(), "struct Local; impl renamed::Source for Local {} impl renamed::Dest for Local {} fn f(x:&Local){ <Local as renamed::Source>::moved(x); }".into());
    let plan = engine
        .trait_moves(snapshot, &[site])
        .expect("local crate")
        .candidates
        .remove(0)
        .expect("paired");
    assert_eq!(
        plan.callers.first().expect("consumer path").path,
        "renamed::Dest"
    );
    for tail in [
        "struct A; impl Dest for A {} impl<T> Dest for T {}",
        "struct A; impl Dest for A {} impl Dest for A {}",
        "struct A; impl Source for A {} mod other {pub struct A;} impl Dest for other::A {}",
        "make_impls!();",
        "fn f<T:Source>(x:&T){ <T as Source>::moved(x); }",
        "fn f<T:Source>(x:&T){ Source::moved(x); }",
    ] {
        assert!(
            trait_case(&format!("{source} {tail}"), "moved").is_err(),
            "{tail}"
        );
    }
}

// Project a default across adjacent traits, retaining offsets outside the two traits.
fn verify_default(member: &str, dest: &str, tail: &str) -> Result<(), String> {
    verify_default_on(
        member,
        "Bound<Value=u8> + Copy",
        dest,
        &format!("trait Bound {{type Value;}} {tail}"),
    )
}

fn verify_default_on(member: &str, bound: &str, dest: &str, tail: &str) -> Result<(), String> {
    let source = format!("trait Source:{bound} {{{member}}} trait Dest{dest} {{}} {tail}");
    let target = format!("trait Source:{bound} {{}} trait Dest{dest} {{{member}}} {tail}");
    let mut engine = Engine::default();
    let before = input(&source, "moved");
    let start = source.find(member).expect("member") as u32;
    let end = start + member.len() as u32;
    let dst = target.find(member).expect("moved member") as u32;
    let loc = dst + member.len() as u32;
    let location = Site {
        file: before.identifier.file.clone(),
        start: loc,
        end: loc + 1,
    };
    let mut original = engine
        .trait_moves(before, &[location])
        .map_err(|e| e.to_string())?;
    let plan = original.candidates.remove(0).map_err(|e| e.to_string())?;
    let after = engine
        .trait_moves(input(&target, "moved"), &[])
        .map_err(|e| e.to_string())?;
    original
        .verify(after, &plan, [], |mut site| {
            if (start..end).contains(&site.start) {
                site.start += dst - start;
                site.end += dst - start;
            } else if (end..loc).contains(&site.start) {
                site.start -= end - start;
                site.end -= end - start;
            }
            Ok(site)
        })
        .map_err(|e| e.to_string())
}

#[test]
fn default_calls_must_keep_their_receiver() {
    let member = "fn moved(&self)->u8 {self.value()}";
    let tail = "trait Base {fn value(&self)->u8;}
        struct Motor;
        impl Source for Motor {}
        impl Dest for Motor {}
        impl Dest for &Motor {}
        impl Base for Motor {fn value(&self)->u8 {1}}
        impl Base for &Motor {fn value(&self)->u8 {2}}
        fn call()->u8 {(&&Motor).moved()}";
    let error = verify_default_on(member, "Base", ":Base", tail)
        .expect_err("the same default would run on &Motor instead of Motor");
    assert!(error.contains("trait arguments"), "{error}");
    verify_default_on(member, "Base", ":Base", &tail.replace("&&Motor", "&Motor"))
        .expect("the call still selects Motor");
}

#[test]
fn rejects_new_rust_analyzer_errors_in_the_projected_build() {
    let method = "fn moved(&self){helper(self);}";
    let tail = "fn helper<T:Bound + ?Sized>(_:&T) {}";
    let error = verify_default(method, "", tail).expect_err("missing Self: Bound");
    assert!(error.contains("obligation"), "{error}");
    verify_default(method, ": Bound", tail).expect("existing supertrait");
    let unrelated = "fn existing()->u8 {false}";
    verify_default("fn moved(&self) {}", "", unrelated).expect("unrelated existing error");
    verify_default("fn moved(&self)->u8 {false}", "", "")
        .expect("existing error moves with method");
    let body = "fn moved(&self)->u8 { read(self) }";
    let tail = "fn read<T:Bound+?Sized>(_:&T)->T::Value { loop {} }";
    let err = verify_default(body, ": Bound<Value=u16>", tail).expect_err("changed inferred type");
    assert!(err.contains("type mismatch"), "{err}");
    verify_default(body, ": Bound<Value=u8>", tail).expect("same inferred type");

    let tail = "#[cfg(test)] fn helper<T:Bound+?Sized>(_:&T) {} #[cfg(not(test))] fn helper<T:?Sized>(_:&T) {}";
    let err = verify_default(method, "", tail).expect_err("test-only obligation");
    assert!(
        err.contains("obligation") && err.contains("Test build"),
        "{err}"
    );
}

#[test]
fn generic_helper_arguments_follow_the_enclosing_trait() {
    for (call, helper) in [
        ("read(self)", "fn read<N,T:Base<N>+?Sized>(_:&T) {}"),
        (
            "Reader::read(self)",
            "struct Reader<N>(N); impl<N> Reader<N> {fn read<T:Base<N>+?Sized>(_:&T) {}}",
        ),
    ] {
        let method = format!("fn moved(&self) {{ {call}; }}");
        let tail = format!("trait Base<N> {{}} {helper}");
        let changed = verify_default_on(&method, "Base<u8>", ":Base<u16>", &tail)
            .expect_err("changed helper argument");
        assert!(changed.contains("arguments"), "{changed}");
        verify_default_on(&method, "Base<u8>", ":Base<u8>", &tail).expect("same helper arguments");
    }
}

#[test]
fn helper_const_arguments_must_be_accounted_for() {
    let source = "trait Source: Get + Base<1> {fn moved(&self)->u8 {self.read()}}
        trait Dest: Get + Base<2> {}
        trait Base<const N:u8> {}
        trait Get {fn read<const N:u8>(&self)->u8 where Self:Base<N>{N}}
        struct Motor;
        impl Source for Motor {} impl Dest for Motor {} impl Get for Motor {}
        impl Base<1> for Motor {} impl Base<2> for Motor {}
        fn run()->u8 {Motor.moved()}";
    let error = trait_case(source, "moved").expect_err("read would infer 2 instead of 1");
    assert!(error.contains("const arguments"), "{error}");
    let ordinary = source.replace(
        "read<const N:u8>(&self)->u8 where Self:Base<N>{N}",
        "read(&self)->u8 {1}",
    );
    trait_case(&ordinary, "moved").expect("no inferred constant");
}

#[test]
fn trait_import_checks_only_names_in_affected_modules() {
    let source = "trait Source { fn moved(&self) {} } trait Dest {fn start(&self) {}}
        struct Motor; impl Source for Motor {} impl Dest for Motor {}
        struct Log; impl Log {fn ping(&self){} fn start(&self){}}
        fn outside(l:Log){l.start();}
        mod other {use crate::Dest as start;}
        mod calls {use crate::Source;
            fn run(m:crate::Motor, l:crate::Log){m.moved(); l.ping(); l.start();}
            mod nested {use super::*; fn run(l:crate::Log){l.start();}}
        }";
    let plan = trait_case(source, "moved").expect("import change");
    let starts = plan
        .related_uses
        .iter()
        .map(|s| s.start as usize)
        .collect::<Vec<_>>();
    let expected = source
        .match_indices("start();")
        .skip(1)
        .map(|(i, _)| i)
        .collect::<Vec<_>>();
    assert_eq!(starts, expected);
}

#[test]
fn unrelated_method_calls_do_not_exhaust_the_trait_use_limit() {
    let mut source = String::from(
        "trait Source {fn moved(&self){}} trait Dest {}
        struct Motor; impl Source for Motor {} impl Dest for Motor {}
        struct Log; impl Log {fn ping(&self){}}",
    );
    for i in 0..=256 {
        source.push_str(&format!("fn f{i}(l:&Log){{{}}}", "l.ping();".repeat(64)));
    }
    let plan = trait_case(&source, "moved").expect("no affected callers");
    assert!(plan.related_uses.is_empty());
}

#[test]
fn rejects_ambiguous_imports() {
    let ambiguous = "trait Engine {fn keep(&self) {} fn start(&self) {}} trait Control {fn start(&self) {} fn reset(&self) {}} struct Motor; impl Engine for Motor {} impl Control for Motor {} mod calls {use crate::Engine; use crate::Control as _; fn f(m:crate::Motor){m.keep();m.start();m.reset();}}";
    let mut projected = input(ambiguous, "reset");
    let start = ambiguous.find("start();").expect("ambiguous call") as u32;
    projected.related_uses.insert(Site {
        file: "src/lib.rs".into(),
        start,
        end: start + 5,
    });
    let error = Engine::default()
        .trait_moves(projected, &[])
        .expect_err("start is ambiguous");
    assert!(error.to_string().contains("start"), "{error}");
}

#[test]
fn trait_move_checks_function_values_and_signatures() {
    let source = "trait Source { fn moved(&self) {} } trait Dest {} struct A; impl Source for A {} impl Dest for A {}";
    for body in [
        "fn run<T:Source>() -> fn(&T){Source::moved}",
        "fn run<T:Source>(x:&T){let r=Source::moved; r(x);}",
    ] {
        let src = format!("{source} {body}");
        assert!(trait_case(&src, "moved").is_err(), "{body}");
        trait_case(&src.replace("T:Source", "T:Source+Dest"), "moved").expect("existing bound");
    }
    let method = "fn moved(&self){ let f: fn(&Self) = require; f(self); }";
    let tail = "fn require<T:Bound + ?Sized>(_:&T) {}";
    assert!(verify_default(method, "", tail).is_err());
    verify_default(method, ": Bound", tail).expect("existing receiver obligation");
    let sig = "trait Bound {} struct Needs<T: Bound + ?Sized>(*const T); trait Source: Bound {fn moved(&self, x:&Needs<Self>);} trait Dest {}";
    assert!(trait_case(sig, "moved").is_err());
    trait_case(&sig.replace("Dest {}", "Dest: Bound {}"), "moved").expect("shared bound");
    let evidence = Engine::default()
        .trait_moves(
            input("trait Source { fn moved(&self)->&Self { self } }", "moved"),
            &[],
        )
        .expect("Self");
    assert_eq!(evidence.declaration.self_uses.len(), 1);
}

#[test]
fn trait_move_leaves_implicit_sizing_and_ownership_to_the_compiler() {
    for sig in [
        "fn moved(&self) -> (Self, u8)",
        "fn moved(&self, x: &[Self])",
        "fn moved(&self) -> [Self; 2]",
        "fn moved(&self, x: &Needs<Self>)",
    ] {
        let src =
            format!("struct Needs<T>(*const T); trait Source: Sized {{ {sig}; }} trait Dest {{}}");
        trait_case(&src, "moved").expect("no synthetic size check");
        trait_case(&src.replace("Dest {}", "Dest: Sized {}"), "moved").expect("sized destination");
        trait_case(
            &src.replace("Dest {}", "Base: Sized {} trait Dest: Base {}"),
            "moved",
        )
        .expect("inherited Sized");
        trait_case(
            &src.replace(&format!("{sig};"), &format!("{sig} where Self: Sized;")),
            "moved",
        )
        .expect("sized method");
    }
    let method = "fn moved(&self, x:&Outer<Wrapper<Self>>);";
    verify_default(
        method,
        "",
        "struct Wrapper<T:?Sized>(*const T); struct Outer<T>(*const T);",
    )
    .expect("a pointer wrapper is sized");
    verify_default("fn moved(&self) -> Self { *self }", ": Sized", "")
        .expect("rust-analyzer reports no ownership error");
    let src = "trait Bound {} struct Needs<T: Bound + ?Sized>(*const T); trait Source {fn moved(&self, x:&Needs<Self>) where Self: Bound;} trait Dest {}";
    trait_case(src, "moved").expect("local bound moves with the method");
    verify_default("fn moved(&self) where Self:Send + Sync;", "", "")
        .expect("prelude bounds travel with the method");
    assert!(verify_default("fn moved(&self) where Self:Missing;", "", "").is_err());
}

#[test]
fn trait_signature_preserves_resolved_associated_equalities() {
    let equality = "trait Source: Bound<Item=u8> {fn moved(&self, x:&Needs<Self>);} trait Dest: Bound {} trait Bound {type Item;} struct Needs<T: Bound<Item=u8> + ?Sized>(*const T);";
    assert!(trait_case(equality, "moved").is_err());
    assert!(
        trait_case(
            &equality.replace("Dest: Bound", "Dest: Bound<Item=u16>"),
            "moved"
        )
        .is_err()
    );
    trait_case(
        &equality.replace("Dest: Bound", "Dest: Bound<Item=u8>"),
        "moved",
    )
    .expect("same associated type");
}

#[test]
fn trait_signature_checks_the_applied_type() {
    let projected = "trait Source: Base {} trait Dest: Bound {fn moved(&self,x:&Needs<&Self>);} trait Base {} trait Bound {} impl<T: Base + ?Sized> Bound for &T {} struct Needs<T: Bound>(*const T);";
    let mut engine = Engine::default();
    engine
        .trait_moves(input(projected, "moved"), &[])
        .expect_err("Self: Bound cannot prove &Self: Bound");
    let valid = projected
        .replace("T: Base + ?Sized", "T: ?Sized")
        .replace("Dest: Bound", "Dest");
    engine
        .trait_moves(input(&valid, "moved"), &[])
        .expect("reference implements the bound");
}

#[test]
fn trait_import_checks_hidden_method_uses() {
    let source = "trait Source {fn keep(&self)->bool {true} fn start(&self)->bool {true} fn moved(&self) {}} trait Dest {fn start(&self)->bool {true}} struct A; impl Source for A {} impl Dest for A {}";
    for extra in [
        "fn g(m:crate::A){assert!(m.start());}",
        "#[cfg(feature=\"abc\")] fn g(m:crate::A){m.start();}",
    ] {
        let src = format!(
            "{source} mod calls {{use crate::Source; fn f(m:crate::A){{m.keep();m.moved();}} {extra}}}"
        );
        assert!(trait_case(&src, "moved").is_err(), "{extra}");
        trait_case(&src.replace("m.start()", "m.keep()"), "moved").expect("unaffected method");
    }
}

#[test]
fn trait_import_checks_expanded_calls_only_in_the_changed_module() {
    let source = "trait Source {fn keep(&self) {} fn start(&self) {} fn moved(&self) {}} trait Dest {fn start(&self) {}} struct A; impl Source for A {} impl Dest for A {}";
    let src = format!(
        "{source} mod calls {{ use crate::Source; macro_rules! invoke {{ ($obj:expr) => {{ $obj.start() }} }} fn f(m:crate::A){{m.keep();invoke!(m);m.moved();}} }} mod other {{fn g(start:bool){{assert!(start);}}}}"
    );
    assert!(trait_case(&src, "moved").is_err());
    trait_case(&src.replace("$obj.start()", "$obj.keep()"), "moved")
        .expect("unaffected expansion and sibling");
}

#[test]
fn trait_import_reaches_macros_through_wildcard_imports() {
    let source = "trait Source { fn keep(&self) {} fn start(&self)->bool {true} fn moved(&self) {} } trait Dest {fn start(&self)->bool {true}} struct A; impl Source for A {} impl Dest for A {}";
    let parent = "use crate::Source; fn f(m:crate::A){m.keep();m.moved();}";
    for child in [
        "fn g(m:crate::A){assert!(m.start());}",
        "macro_rules! invoke { ($obj:expr) => { $obj.start() } } fn g(m:crate::A){invoke!(m);}",
        "mod nested {use super::*; fn g(m:crate::A){assert!(m.start());}}",
    ] {
        let src =
            format!("{source} mod calls {{ {parent} mod child {{ use super::*; {child} }} }}");
        assert!(trait_case(&src, "moved").is_err(), "{child}");
        trait_case(
            &src.replace(".start()", ".keep()")
                .replace("keep(&self) {}", "keep(&self)->bool {true}"),
            "moved",
        )
        .expect("unaffected through glob");
    }
    for expr in ["flag", "!flag", "flag != false"] {
        let src = format!("{source} mod calls {{ {parent} fn g(flag:bool){{assert!({expr});}} }}");
        trait_case(&src, "moved").expect("plain assertion");
    }
}

#[test]
fn default_recipients_cannot_capture_nested_macro_calls() {
    let source = "trait Source {fn moved(&self)->bool {true}} trait Dest {} struct A; impl Source for A {} impl Dest for A {} struct B; impl Dest for B {} trait Other {fn moved(&self) -> bool {false}} impl Other for B {} macro_rules! invoke { ($obj:expr) => { $obj.moved() } } fn f(m:B){assert!(invoke!(m));}";
    assert!(trait_case(source, "moved").is_err());
    let generic = source.replace(
        "fn f(m:B){assert!(invoke!(m));}",
        "mod calls {fn f<T:crate::Dest + crate::Other>(m:T) {assert!(invoke!(m));}}",
    );
    assert!(trait_case(&generic, "moved").is_err());
    trait_case(&generic.replace("invoke!(m)", "!false"), "moved").expect("visible assertion");
    trait_case(&source.replace("invoke!(m)", "!false"), "moved")
        .expect("plain assertion with no hidden call");
}

#[test]
fn preserve_generic_dispatch_even_when_method_and_return_type_match() {
    for (param, before, after) in [("T", "u8", "u16"), ("const N:usize", "1", "2")] {
        let src = format!(
            "trait Base<{param}> {{fn val(&self)->u16;}} trait Source: Base<{before}> {{fn moved(&self)->u16 {{self.val()}}}} trait Dest: Base<{after}> {{}} struct Motor; impl Base<{before}> for Motor {{fn val(&self)->u16{{1}}}} impl Base<{after}> for Motor {{fn val(&self)->u16{{2}}}} impl Source for Motor {{}} impl Dest for Motor {{}}"
        );
        let err = trait_case(&src, "moved").expect_err("changed trait argument");
        assert!(err.contains("supertrait"), "{err}");
        trait_case(
            &src.replace(
                &format!("Dest: Base<{after}>"),
                &format!("Dest: Base<{before}>"),
            ),
            "moved",
        )
        .expect("same dispatch");
    }
    let src = "trait Base<T> {fn val(&self)->u16;} trait Source<T>:Base<T> {fn moved(&self)->u16 {self.val()}} trait Dest<U>:Base<U> {}";
    trait_case(src, "moved").expect("corresponding trait parameters");
    for method in [
        "fn moved(&self,m:&Motor)->u8{ m.val() }",
        "fn moved<A:Base<u8>>(&self, x:&A)->u8{x.val()}",
    ] {
        let src = format!(
            "trait Source: Base<u8> {{ {method} }} trait Dest: Base<u16> {{}} struct Motor; trait Base<T>{{fn val(&self)->T;}} impl Base<u8> for Motor{{fn val(&self)->u8{{1}}}}"
        );
        trait_case(&src, "moved").expect("a different receiver keeps its binding");
    }
    let src = "trait Source: Base<u8> {fn moved(&self)->u8 where Self:Base<u8> {self.val()}} trait Dest {} trait Base<T> {fn val(&self)->T;}";
    trait_case(src, "moved").expect("the method carries the bound");
    let src = "trait Source: Left {fn moved(&self)->u16 {self.val()}} trait Dest: Right {} trait Left: Base<u16> {} trait Right:Base<u8> {} trait Base<T> {fn val(&self)->u16;}";
    assert!(
        trait_case(src, "moved").is_err(),
        "different inherited arguments"
    );
}

#[test]
fn preserve_comments_in_qualified_trait_uses() {
    let src = "trait Source {fn moved(&self) {}} trait Dest {} struct A; impl Source for A {} impl Dest for A {} fn run(a:&A){crate:: /*keep*/ Source::moved(a);}";
    assert!(
        trait_case(src, "moved")
            .expect_err("comment")
            .contains("comment")
    );
    trait_case(&src.replace("/*keep*/", ""), "moved").expect("uncommented path");
}

#[test]
fn nested_modules_use_their_own_trait_imports() {
    let source = "trait Source { fn moved(&self) {} fn keep(&self) {} } trait Dest {}
        struct A; impl Source for A {} impl Dest for A {}
        mod calls {
            use crate::Source;
            fn run(x:crate::A) {x.moved();}
            mod inner {use crate::Source; fn run(x:crate::A) {x.keep();}}
        }";
    let import = trait_case(source, "moved")
        .expect("independent imports")
        .callers
        .pop_first()
        .expect("outer import");
    assert_eq!(
        import.original_import().expect("replace outer use").start as usize,
        source.find("Source;").expect("source import")
    );
    let shared = source.replace("x.moved();", "x.moved(); {x.keep();}");
    let import = trait_case(&shared, "moved")
        .expect("shared parent import")
        .callers
        .pop_first()
        .expect("new import");
    assert!(import.original_import().is_none());
}

#[test]
fn remove_only_an_import_that_loses_its_last_use() {
    let source = "trait Source { fn moved(&self) {} fn keep(&self) {} }
        trait Dest {fn stop(&self) {}} struct A; impl Source for A {} impl Dest for A {}";
    for (usage, remove) in [
        ("Source::moved(&x);", true),
        ("use crate::Dest; x.moved(); x.stop();", true),
        ("Source::moved(&x); x.keep();", false),
        ("crate::Source::moved(&x);", false),
    ] {
        let src =
            format!("{source} mod calls {{ use crate::Source; fn f(x:crate::A){{ {usage} }} }}");
        let plan = trait_case(&src, "moved").expect("caller plan");
        assert_eq!(
            plan.callers
                .iter()
                .any(|c| matches!(c.action, CallerAction::RemoveImport(_))),
            remove,
            "{usage}"
        );
    }
}

#[test]
fn replace_only_dedicated_trait_imports() {
    let source = "trait Source { fn moved(&self) {} fn keep(&self)->bool {true} } trait Dest {} struct A; impl Source for A {} impl Dest for A {}";
    for (usage, replace) in [
        ("", true),
        ("Source::moved(&x);", true),
        ("crate::Source::keep(&x);", true),
        ("<crate::A as crate::Source>::keep(&x);", true),
        ("Source::keep(&x);", false),
        ("<crate::A as Source>::keep(&x);", false),
        ("crate::A::keep(&x);", false),
        ("crate::Source::moved(&x);", true),
        ("<crate::A as Source>::moved(&x);", true),
        ("Source::moved(&x); fn bound<T:Source>() {}", false),
        ("x.keep();", false),
        ("fn bound<T:Source>() {}", false),
    ] {
        let src = format!(
            "{source} mod calls {{ use crate::Source; fn f(x:crate::A){{ x.moved(); {usage} }} }}"
        );
        let plan = trait_case(&src, "moved").expect("method import");
        let caller = plan
            .callers
            .iter()
            .find(|c| c.action != CallerAction::Qualifier)
            .expect("import");
        assert_eq!(caller.original_import().is_some(), replace, "{usage}");
        if replace {
            assert_eq!(
                &src[caller.site.start as usize..caller.site.end as usize],
                "use crate::Source;"
            );
        }
    }
    for usage in [
        "assert!(x.keep());",
        "#[cfg(feature=\"abc\")] fn g(x:crate::A) {x.keep();}",
    ] {
        let src = format!(
            "{source} mod calls {{ use crate::Source; fn f(x:crate::A){{ x.moved(); {usage} }} }}"
        );
        assert!(trait_case(&src, "moved").is_err());
    }
}

#[test]
fn additional_default_recipients_can_have_different_receiver_shapes() {
    let source = "trait Source { fn moved(&self) {} } trait Dest {} struct Motor;
        impl Source for Motor {} impl Dest for Motor {}";
    for ty in ["&Motor", "(Motor,)", "*const Motor", "[Motor]", "()"] {
        let input = format!("{source} impl Dest for {ty} {{}}");
        let plan = trait_case(&input, "moved").expect(ty);
        assert_eq!(plan.pairs.len(), 2);
        assert_eq!(
            plan.pairs.iter().filter(|(from, _)| from.is_none()).count(),
            1
        );
    }
    let blanket = format!("{source} impl<T> Dest for T {{}}");
    assert!(
        trait_case(&blanket, "moved")
            .expect_err("blanket covers Motor")
            .contains("Overlapping")
    );
}

#[test]
fn trait_parameters_and_disjoint_default_recipients() {
    let generic = "trait Source<T> { fn moved(x:T); } trait Dest<U> {} struct Motor; impl Source<u8> for Motor {fn moved(x:u8){}} impl Dest<u8> for Motor {}";
    trait_case(generic, "moved").expect("equivalent parameters");
    assert!(trait_case(&generic.replace("Dest<u8>", "Dest<u16>"), "moved").is_err());
    assert!(
        trait_case(
            &generic.replace("fn moved(x:T)", "fn moved<U>(x:T)"),
            "moved"
        )
        .is_err()
    );
    let capture = "trait Source { fn moved<U>(); } trait Dest {} struct Wrap<T>(T); impl<T> Source for Wrap<T> { fn moved<U>(){} } impl<U> Dest for Wrap<U> {}";
    assert!(trait_case(capture, "moved").is_err());
    let disjoint = "trait Source {fn moved(&self){}} trait Dest {} struct Motor<T>(T); struct Boxed<T>(T); impl<T> Source for Motor<Boxed<T>> {} impl<T> Dest for Motor<Boxed<T>> {} impl Dest for Motor<u8> {}";
    assert_eq!(
        trait_case(disjoint, "moved").expect("disjoint").pairs.len(),
        2
    );
    assert!(trait_case(&disjoint.replace("Motor<u8>", "Motor<Boxed<u8>>"), "moved").is_err());
}

#[test]
fn distinguishes_implicit_fields_without_a_reference_token() {
    let mut engine = Engine::default();
    let source = "mod a { pub struct Model { pub x: u8, y: u8 } } mod b { use crate::a::Model; fn f(m: Model) -> Model { Model { x: 1, ..m } } }";
    let error = engine
        .analyze(input(source, "Model"))
        .expect_err("private y");
    assert!(error.to_string().contains("field y"), "{error}");
    let accessible = source.replace("y: u8", "pub(crate) y: u8");
    engine
        .analyze(input(&accessible, "Model"))
        .expect("legal update");
    assert!(engine.analyze(input(source, "Model")).is_err());
}

#[test]
fn checks_self_constructor_fields_across_modules() {
    let source =
        "mod a { pub struct E(u8); } mod b { impl crate::a::E { fn moved()->Self { Self(0) } } }";
    let err = Engine::default()
        .analyze(input(source, "moved"))
        .expect_err("private field");
    assert!(err.to_string().contains("tuple constructor"), "{err}");
}

#[test]
fn distinguishes_constructor_use_from_type_use() {
    let mut engine = Engine::default();
    let source =
        "mod a { pub struct Token(u8); } mod b { pub fn moved() { let _ = crate::a::Token(7); } }";
    let error = engine
        .analyze(input(source, "moved"))
        .expect_err("private constructor");
    assert!(error.to_string().contains("tuple constructor"), "{error}");
    engine
        .analyze(input(
            &source.replace("Token(u8)", "Token(pub u8)"),
            "moved",
        ))
        .expect("public constructor");
    engine
        .analyze(input(
            &source.replace("let _ = crate::a::Token(7);", "let _: crate::a::Token;"),
            "moved",
        ))
        .expect("type use");
}

#[test]
fn recognizes_all_move_declarations() {
    let mut engine = Engine::default();
    for item in [
        "fn selected() {}",
        "struct selected;",
        "enum selected { A }",
        "type selected = u8;",
        "const selected: u8 = 0;",
        "static selected: u8 = 0;",
    ] {
        engine.analyze(input(item, "selected")).expect(item);
    }
}

fn binary_main(source: &str) -> Snapshot {
    let mut snapshot = input(source, "main");
    snapshot.files.insert(
        "Cargo.toml".into(),
        "[package]\nname='app'\nautolib=false\n[[bin]]\nname='app'\npath='src/lib.rs'".into(),
    );
    snapshot
}

#[test]
fn manifest_changes_invalidate_ownership() {
    let mut engine = Engine::default();
    let source = "fn main() {}";
    engine.analyze(input(source, "main")).expect("library");
    let error = engine
        .analyze(binary_main(source))
        .expect_err("binary entry point");
    assert!(error.to_string().contains("entry point"), "{error}");
}

#[test]
fn distinguishes_inherent_main_from_the_binary_entry_point() {
    let mut engine = Engine::default();
    for (receiver, call) in [("&self", "E.main()"), ("", "E::main()")] {
        let source = format!(
            "struct E; impl E {{ fn main({receiver}) {{}} }} impl E {{}} fn main() {{ {call}; }}"
        );
        let at = source.rfind("{}").expect("destination") as u32 + 1;
        let destination = Site {
            file: "src/lib.rs".into(),
            start: at,
            end: at + 1,
        };
        let candidates = engine
            .candidates(binary_main(&source), &[destination])
            .expect("binary")
            .expect("inherent");
        assert!(candidates.destinations[0].is_some());
        assert!(
            engine
                .analyze(binary_main(&source))
                .expect("method")
                .owner
                .is_some()
        );
    }
}

#[test]
fn checks_implicit_fields_through_type_aliases_and_self() {
    let mut engine = Engine::default();
    for caller in [
        "type Alias = crate::a::Model; fn f(x:Alias) -> Alias { Alias { a: 1, ..x } }",
        "impl crate::a::Model { fn f(self) -> Self { Self { a: 1, ..self } } }",
    ] {
        let src = format!("mod a {{ pub struct Model {{ pub a:u8, b:u8 }} }} mod b {{ {caller} }}");
        let err = engine
            .analyze(input(&src, "Model"))
            .expect_err("private implicit field");
        assert!(err.to_string().contains("field b"), "{err}");
        engine
            .analyze(input(&src.replace("b:u8", "pub(crate) b:u8"), "Model"))
            .expect("legal update");
    }
}

#[test]
fn accepts_inherent_functions_with_or_without_a_receiver() {
    for text in [
        "struct T; impl T { fn moved() {} }",
        "struct T; impl T { fn moved(&self) {} }",
    ] {
        Engine::default().analyze(input(text, "moved")).expect(text);
    }
}

#[test]
fn rejects_trait_members_and_nested_functions() {
    for text in [
        "trait T { fn moved(); }",
        "trait T {} struct S; impl T for S { fn moved() {} }",
        "fn outer() { struct T; impl T { fn moved() {} } }",
        "fn outer() { fn moved() {} }",
    ] {
        let error = Engine::default()
            .analyze(input(text, "moved"))
            .expect_err("not a module item");
        assert!(error.to_string().contains("module-level"), "{error}");
    }
}

fn candidate(source: &str) -> Option<Owner> {
    let at = source.rfind("{}").expect("empty destination") as u32 + 1;
    Engine::default()
        .candidates(
            input(source, "moved"),
            &[Site {
                file: "src/lib.rs".into(),
                start: at,
                end: at + 1,
            }],
        )
        .expect("source")
        .expect("inherent function")
        .destinations
        .pop()
        .expect("destination")
}

#[test]
fn compares_resolved_owners_and_constraints_even_without_callers() {
    let clone = "struct E<T>(T); impl<T: Clone> E<T> { fn moved(){} }";
    assert!(
        candidate(&format!(
            "{clone} impl<Item> E<Item> where Item: Clone {{}}"
        ))
        .is_some()
    );
    assert!(candidate(&format!("{clone} impl<Item: Copy> E<Item> {{}}")).is_none());
    assert!(
        candidate(&format!(
            "{clone} mod child {{ impl<Item: Clone> super::E<Item> {{}} }}"
        ))
        .is_none()
    );
    let source = "trait Bound {} struct Engine<T>(T); impl<T: Bound> Engine<T> { fn moved(value:T)->T {value} }";
    assert!(candidate(&format!("{source} impl<U> Engine<U> where U: Bound {{}}")).is_some());
    for block in [
        "impl<U> Engine<U> {}",
        "impl Engine<u8> {}",
        "impl<U:Bound> Engine<U> where U:Copy {}",
    ] {
        assert!(candidate(&format!("{source} {block}")).is_none(), "{block}");
    }
    assert!(candidate("struct E<T>(T); impl<T> E<T> {fn moved(){}} impl<A,B> E<B> {}").is_none());
    assert!(candidate("struct E; impl E {fn moved(){}} mod other {struct E; impl E {}}").is_none());
    assert!(candidate("struct E<T>(T); impl<T> E<T> {fn moved<U>(){}} impl<U> E<U> {}").is_none());
}

#[test]
fn accepts_only_repeated_prelude_predicates_on_the_same_parameter() {
    let source = "struct E<T,U>(T,U); impl<T: Clone,U> E<T,U> {fn moved(x:T) where T: Clone {}}";
    let mut engine = Engine::default();
    let owner = engine
        .analyze(input(source, "moved"))
        .expect("same bound")
        .owner
        .expect("inherent");
    assert_eq!(owner.repeated_bounds.len(), 1);
    for bound in ["U: Clone", "T: Missing", "T: Copy"] {
        let changed = source.replace("where T: Clone", &format!("where {bound}"));
        assert!(engine.analyze(input(&changed, "moved")).is_err(), "{bound}");
    }
}

#[test]
fn ignores_trailing_commas_only_in_generic_arguments() {
    let source = "struct E<T>(T); impl<T> E<T> {fn moved(){}}";
    assert!(candidate(&format!("{source} impl<U> E<U,> {{}}")).is_some());
    assert!(candidate(&format!("{source} impl<U> E<(U,)> {{}}")).is_none());
    assert!(
        candidate("struct E<T>(T); impl<T> E<E<T>> {fn moved(){}} impl<U> E<E<U, /* keep */>,> {}")
            .is_some()
    );
}

#[test]
fn rejects_capture_across_equivalent_identifier_spellings() {
    for source in [
        "struct E<'a>(&'a u8); impl<'a> E<'a> {fn moved<'r#b>(){}} impl<'b> E<'b> {}",
        "struct E<'a>(&'a u8); impl<'a> E<'a> {fn moved<'b>(){}} impl<'r#b> E<'r#b> {}",
        "struct E<T>(T); impl<T> E<T> {fn moved<Cafe\u{301}>(){}} impl<Café> E<Café> {}",
        "struct E<const N:usize>; impl<const N:usize> E<N> {fn moved(){let Cafe\u{301}=1;}} impl<const Café:usize> E<Café> {}",
    ] {
        assert!(candidate(source).is_none(), "{source}");
    }
    assert!(candidate("struct E<T>(T); impl<T> E<T> {fn moved<'b>(){}} impl<b> E<b> {}").is_some());
}

#[test]
fn rejects_const_parameter_capture_in_binding_patterns() {
    for method in [
        "fn moved() {let M=1;}",
        "fn moved(M: usize) {}",
        "fn moved(){let (r#M, _)=(1,2);}",
        "fn moved() {let f=|M:usize| M;}",
    ] {
        let text = format!(
            "struct E<const N: usize>; impl<const N: usize> E<N> {{ {method} }} impl<const M: usize> E<M> {{}}"
        );
        assert!(candidate(&text).is_none(), "{method}");
    }
    assert!(candidate("struct E<const N:usize>; impl<const N:usize> E<N>{fn moved(){fn inner(M:usize){}}} impl<const M:usize> E<M> {}").is_some());
    assert!(
        candidate("struct E<T>(T); impl<T> E<T>{fn moved(){let M=1;}} impl<M> E<M> {}").is_some()
    );
}

#[test]
fn rejects_a_different_bound_in_the_test_build() {
    let source = "trait A {} trait B {} #[cfg(test)] use A as Bound; #[cfg(not(test))] use B as Bound; struct E<T>(T); impl<T: Bound> E<T> {fn moved(){}} impl<T:B> E<T> {}";
    assert!(Engine::default().analyze(input(source, "moved")).is_err());
}

#[test]
fn matches_enclosing_parameters_by_use_in_the_receiver() {
    let text = "struct E<'a,T,const N:usize>(&'a [T;N]); impl<'a,T,const N:usize> E<'a,T,N> { fn moved(x:&'a [T;N])->&'a [T;N] { x } } impl<'b,const M:usize,Item> E<'b,Item,M> {}";
    let dest = candidate(text).expect("compatible");
    assert_eq!(
        dest.parameters
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["'b", "Item", "M"]
    );
    let owner = Engine::default()
        .analyze(input(text, "moved"))
        .expect("evidence")
        .owner
        .expect("owner");
    assert!(
        owner.parameters.iter().all(|p| p.uses.len() == 2),
        "{owner:?}"
    );
}

#[test]
fn lifetime_uses_exclude_labels_and_local_parameters() {
    for (decl, usage) in [
        ("'a", "'a"),
        ("'r#a", "'a"),
        ("'a", "'r#a"),
        ("'é", "'e\u{301}"),
    ] {
        let source = format!(
            "struct E<'a>(&'a u8); impl<{decl}> E<{decl}> {{
                fn moved(x:&{usage} u8) {{
                    'a: loop {{ if false {{ continue 'a; }} break 'a; }}
                    'a: {{ break 'a; }}
                    fn nested<'a>(_: &'a u8) {{}}
                }}
            }}"
        );
        let owner = Engine::default()
            .analyze(input(&source, "moved"))
            .expect("method")
            .owner
            .expect("inherent");
        let start = source.find("x:&").expect("parameter") + 3;
        assert_eq!(
            owner.parameters[0].uses,
            [Site {
                file: "src/lib.rs".into(),
                start: start as u32,
                end: (start + usage.len()) as u32,
            }],
            "{source}"
        );
    }
}

#[test]
fn inherits_the_edition_from_the_reviewed_workspace_only() {
    let mut snapshot = input("pub async fn moved() {}", "moved");
    snapshot.identifier.file = "member/src/lib.rs".into();
    snapshot.files = snapshot
        .files
        .into_iter()
        .map(|(path, text)| {
            (
                format!("member/{path}"),
                text.replace("edition='2024'", "edition.workspace=true"),
            )
        })
        .collect();
    let mut engine = Engine::default();
    let workspace = "Cargo.toml".to_string();
    snapshot.files.insert(
        workspace.clone(),
        "[workspace.package]\nedition='2024'".into(),
    );
    engine
        .analyze(Snapshot {
            visibility: Vec::new(),
            changed: Vec::new(),
            related_uses: Default::default(),
            previous: None,
            files: snapshot.files.clone(),
            identifier: snapshot.identifier.clone(),
        })
        .expect("workspace edition");
    snapshot.files.remove(&workspace);
    assert!(engine.analyze(snapshot).is_err());
}

#[test]
fn trait_controls_method_access_without_erasing_the_implementation() {
    let source = "mod a { pub struct S; pub trait T { fn f(&self); } impl T for S { fn f(&self) {} } } mod b { use crate::a::T as _; fn moved(s:crate::a::S) { s.f(); } }";
    let mut engine = Engine::default();
    let evidence = engine
        .analyze(input(source, "moved"))
        .expect("public trait");
    let implementation = source.rfind("f(&self)").expect("implementation") as u32;
    assert!(
        evidence
            .production
            .dependencies
            .iter()
            .any(|dependency| dependency.target.start == implementation)
    );
    let private = source.replace("pub trait", "trait");
    assert!(engine.analyze(input(&private, "moved")).is_err());
}

#[test]
fn rejects_missing_implicit_access_evidence_only_when_needed() {
    for caller in [
        "#[cfg(test)] fn f(x: Model)->Model { Model { ..x } }",
        "type Alias=<Option<Model> as IntoIterator>::Item; fn f(x:Alias)->Alias { Alias { ..x } }",
        "type Alias=Model; macro_rules! copy { ($x:expr) => { Alias { ..$x } }; } fn f(x:Alias)->Alias { copy!(x) }",
    ] {
        let source =
            format!("mod dest {{ pub struct Model {{ hidden:u8 }} }} use dest::Model; {caller}");
        let mut engine = Engine::default();
        engine.analyze(input(&source, "Model")).expect_err(caller);
        let accessible = source.replace("hidden:u8", "pub(crate) hidden:u8");
        engine.analyze(input(&accessible, "Model")).expect(caller);
    }
}

#[test]
fn incomplete_module_graph_cannot_hide_alias_constructions() {
    let text = "mod dest { pub struct Model { hidden:u8 } } mod engine { pub type Alias=crate::dest::Model; mod child; }";
    let mut engine = Engine::default();
    let error = engine
        .analyze(input(text, "Model"))
        .expect_err("missing module");
    assert!(error.to_string().contains("child"), "{error}");
    for (body, allowed) in [
        (
            "fn f(x:super::Alias) -> super::Alias { super::Alias { ..x } }",
            false,
        ),
        ("fn unrelated() {}", true),
    ] {
        let mut snapshot = input(text, "Model");
        snapshot
            .files
            .insert("src/engine/child.rs".into(), body.into());
        let result = engine.analyze(snapshot);
        assert_eq!(result.is_ok(), allowed, "{result:?}");
    }
}

#[test]
fn checks_inferred_consumers_of_restricted_types() {
    for (item, value) in [
        ("struct Secret;", "Secret"),
        ("enum Secret { A }", "Secret::A"),
    ] {
        for (result, expression) in [
            ("Secret", value.to_owned()),
            ("(Secret,)", format!("({value},)")),
        ] {
            let code = format!(
                "mod dest {{ {item} pub fn get()->{result} {{ {expression} }} }} fn consume() {{ let _ = dest::get(); }}"
            );
            let mut engine = Engine::default();
            let error = engine
                .analyze(input(&code, "Secret"))
                .expect_err("private inferred type");
            assert!(
                error.to_string().contains("inferred Rust type Secret"),
                "{error}"
            );
            engine
                .analyze(input(
                    &code.replace(item, &format!("pub(crate) {item}")),
                    "Secret",
                ))
                .expect("accessible result");
        }
    }
    Engine::default().analyze(input("mod dest { struct Secret; pub fn get() -> u8 { 1 } } fn consume() { let _=dest::get(); }", "Secret")).expect("unrelated result");
}

#[test]
fn rejects_function_values_with_private_results_or_arguments() {
    for (f, role) in [
        ("fn get() -> (Secret,) { (Secret,) }", "return type Secret"),
        ("fn get(_: Secret) {}", "parameter type Secret"),
    ] {
        let source =
            format!("mod dest {{ struct Secret; pub {f} }} fn consume() {{ let f = dest::get; }}");
        for (name, reason) in [("Secret", "inferred Rust type Secret"), ("consume", role)] {
            let mut engine = Engine::default();
            let error = engine
                .analyze(input(&source, name))
                .expect_err("private signature");
            assert!(error.to_string().contains(reason), "{error}");
            assert_eq!(
                error.to_string().matches("in src/lib.rs at byte").count(),
                1
            );
            assert_eq!(error.to_string().matches("at byte").count(), 1);
            engine
                .analyze(input(
                    &source.replace("struct Secret", "pub(crate) struct Secret"),
                    name,
                ))
                .expect("visible signature");
        }
    }
}

#[test]
fn checks_only_modules_losing_access_to_a_field() {
    for (consumer, allowed) in [
        ("fn f(x:Alias) { let _=x.hidden; }", false),
        ("fn f(x:Alias) { let Alias { hidden } = x; }", false),
        (
            "#[cfg(feature=\"a\")] fn f(x:Alias) { let _=x.hidden; }",
            false,
        ),
        (
            "#[cfg(test)] fn f(x:Alias) { let Alias { hidden } = x; }",
            false,
        ),
        ("mod child { fn f() { opaque!(); } }", false),
        (
            "struct Other { hidden:u8 } fn f(x:Other) { let _=x.hidden; }",
            true,
        ),
        ("fn f() {}", true),
    ] {
        let item = "pub struct Model { hidden:u8 }";
        let sibling = "mod engine2 { fn log() { println!(\"done\"); unknown(); } }";
        let original = format!(
            "mod engine {{ {item} type Alias=Model; {consumer} }} mod control {{}} {sibling}"
        );
        let projected = format!(
            "mod control {{ {item} }} mod engine {{ type Alias=crate::control::Model; {consumer} }} {sibling}"
        );
        let mut engine = Engine::default();
        let mut before = input(&original, "Model");
        before.previous = None;
        let mut after = input(&projected, "Model");
        after.previous = Some(engine.analyze(before).expect("original").access);
        let result = engine.analyze(after);
        assert_eq!(result.is_ok(), allowed, "{consumer}: {result:?}");
    }
}

#[test]
fn explicit_binary_can_also_be_a_library_module() {
    let mut snapshot = input("fn main() {}", "main");
    snapshot.identifier.file = "tool.rs".into();
    snapshot.files = BTreeMap::from([
        ("Cargo.toml".into(), "[package]\nname='app'\nedition='2024'\n[lib]\npath='a.rs'\n[[bin]]\nname='tool'\npath='./tool.rs'".into()),
        ("a.rs".into(), "mod tool;".into()),
        ("tool.rs".into(), "fn main() {}".into()),
    ]);
    let error = Engine::default().analyze(snapshot).expect_err("two owners");
    assert!(
        error.to_string().contains("Ambiguous Rust crate ownership"),
        "{error}"
    );
}

#[test]
fn discarded_result_still_requires_access() {
    for result in ["Token", "Alias", "self::Token"] {
        let code = format!(
            "mod engine {{struct Token; type Alias=Token; pub(crate) fn make()->{result} {{Token}}}}
             mod control {{ fn moved() {{let _ = crate::engine::make();}} }}"
        );
        let mut engine = Engine::default();
        let err = engine
            .analyze(input(&code, "moved"))
            .expect_err("inaccessible result");
        assert!(err.to_string().contains("return type Token"), "{err}");
        let accessible = code.replace("struct Token", "pub(crate) struct Token");
        engine.analyze(input(&accessible, "moved")).expect(result);
    }
}

#[test]
fn checks_resolved_types_even_without_a_call_expression() {
    for (dependency, usage, role) in [
        (
            "pub type Exposed = Alias;",
            "fn moved(_: crate::engine::Exposed) {}",
            "dependency",
        ),
        (
            "pub static VALUE: Alias = Token;",
            "fn moved() { let _ = crate::engine::VALUE; }",
            "dependency",
        ),
        (
            "pub const VALUE: Alias = Token;",
            "fn moved() { let _ = crate::engine::VALUE; }",
            "dependency",
        ),
        (
            "pub struct Data { pub field: Alias }",
            "fn moved(d: crate::engine::Data) { let _ = d.field; }",
            "dependency",
        ),
        (
            "pub struct Data; impl Data { pub fn take(&self, _: &[Alias]) {} }",
            "fn moved(d: crate::engine::Data) { d.take(&[]); }",
            "parameter",
        ),
    ] {
        let code = format!(
            "mod engine {{struct Token; type Alias=Token; {dependency}}} mod control {{ {usage} }}"
        );
        let mut engine = Engine::default();
        let err = engine.analyze(input(&code, "moved")).expect_err(dependency);
        assert!(
            err.to_string().contains(&format!("{role} type Token")),
            "{dependency}: {err}"
        );
        let accessible = code.replace("struct Token", "pub(crate) struct Token");
        engine
            .analyze(input(&accessible, "moved"))
            .expect(dependency);
    }
}

#[test]
fn an_unknown_argument_needs_a_resolved_parameter_type() {
    let source = "fn moved() { let _ = []; }";
    let err = Engine::default()
        .analyze(input(source, "moved"))
        .expect_err("no element type");
    assert!(err.to_string().contains("Cannot verify Rust type"), "{err}");
}

#[test]
fn rejects_private_traits_in_resolved_signatures() {
    for signature in [
        "fn make() -> &'static dyn Hidden { &1u8 }",
        "fn make(_: &dyn Hidden) {}",
    ] {
        let source = format!(
            "mod engine {{ trait Hidden {{}} impl Hidden for u8 {{}} pub {signature} }} fn moved() {{let f=engine::make;}}"
        );
        let mut engine = Engine::default();
        let err = engine
            .analyze(input(&source, "moved"))
            .expect_err("private trait");
        assert!(err.to_string().contains("trait Hidden"), "{err}");
        engine
            .analyze(input(
                &source.replace("trait Hidden", "pub(crate) trait Hidden"),
                "moved",
            ))
            .expect("accessible trait");
    }
}

#[test]
fn rejects_a_new_caller_of_a_widened_inherent_method() {
    let source = "mod engine {pub struct Model; impl Model {           fn value(&self)->u8 {1}} pub fn moved(m:Model)->u8 {m.value()} }
        mod client { use crate::engine::Model; trait Value {fn value(&self)->u8;} impl Value for Model {fn value(&self)->u8 {2}} fn run()->u8 {Model.value()} }";
    let mut engine = Engine::default();
    let mut analyze = |src: &str| {
        let mut request = input(src, "moved");
        request.visibility.push(input(src, "value").identifier);
        engine.analyze(request).expect("well-formed methods")
    };
    let before = analyze(source);
    let after = analyze(&source.replace("           fn value", "pub(crate) fn value"));
    let error = before
        .verify(after, [], Ok)
        .expect_err("inherent method shadows trait method");
    assert!(error.to_string().contains("visibility change"), "{error}");
    let independent = source.replace("Model.value()", "Value::value(&Model)");
    analyze(&independent)
        .verify(
            analyze(&independent.replace("           fn value", "pub(crate) fn value")),
            [],
            Ok,
        )
        .expect("qualified trait call");
}

#[test]
fn checks_glob_membership_in_both_directions() {
    let mut engine = Engine::default();
    for (import, changes) in [
        ("use crate::engine::*;", true),
        ("use crate::control::*;", true),
        ("use crate::{control::*};", true),
        ("use crate::control:: /* * */ *;", true),
        (
            "// use crate::control::*;\nfn multiply(x:i32)->i32{x * 3}",
            false,
        ),
        ("use crate::spare::*;", false),
    ] {
        let mut analyze = |src: &str| {
            let code = format!("mod spare {{pub fn other(){{}}}} mod client {{{import}}} {src}");
            engine.analyze(input(&code, "moved")).expect("crate")
        };
        let before = analyze("mod engine {pub fn moved(){}} mod control {}");
        let after = analyze("mod engine {} mod control {pub fn moved(){}}");
        let result = before.verify(after, [], Ok);
        assert_eq!(result.is_err(), changes, "{import}: {result:?}");
    }
}

#[test]
fn preserves_the_kind_of_cargo_discovery_errors() {
    use super::{Conflict, DiscoveryError};
    let mut snapshot = input("fn moved(){}", "moved");
    snapshot.files.insert(
        "Cargo.toml".into(),
        "[package]\nname='app'\n[lib]\npath='../lib.rs'".into(),
    );
    assert!(matches!(
        Engine::default().analyze(snapshot),
        Err(Conflict::Discovery(DiscoveryError::OutsideProject(_)))
    ));
}

#[test]
fn shared_examples_and_build_scripts_have_multiple_owners() {
    for manifest in [
        "build='tool.rs'",
        "[[example]]\nname='demo'\npath='./tool.rs'",
    ] {
        let mut snapshot = input("fn main() {}", "main");
        snapshot.identifier.file = "tool.rs".into();
        snapshot.files = BTreeMap::from([
            (
                "Cargo.toml".into(),
                format!("[package]\nname='app'\nedition='2024'\n{manifest}\n[lib]\npath='a.rs'"),
            ),
            ("a.rs".into(), "mod tool;".into()),
            ("tool.rs".into(), "fn main() {}".into()),
        ]);
        let err = Engine::default()
            .analyze(snapshot)
            .expect_err("shared entry point");
        assert!(
            err.to_string().contains("Ambiguous Rust crate ownership"),
            "{err}"
        );
    }
}

#[test]
fn detects_glob_changes_in_tracked_dependents() {
    let mut engine = Engine::default();
    for (name, file) in [("app", "src/main.rs"), ("alias", "member/src/lib.rs")] {
        for (module, changed) in [("engine", true), ("control", true), ("other", false)] {
            let mut analyze = |body: &str| {
                let mut snapshot = input(&format!("pub mod other {{}} {body}"), "moved");
                snapshot.files.insert("member/Cargo.toml".into(),"[package]\nname='member'\nedition='2024'\n[dependencies]\nalias={package='app',path='..'}".into());
                snapshot.files.insert(
                    file.into(),
                    format!("pub use {name}::{module}::*; fn main(){{}}"),
                );
                engine.analyze(snapshot).expect("dependent crate")
            };
            let before = analyze("pub mod engine {pub fn moved(){}} pub mod control {}");
            let after = analyze("pub mod engine {} pub mod control {pub fn moved(){}}");
            let result = before.verify(after, [], Ok);
            if changed {
                assert!(
                    result
                        .expect_err("changed glob")
                        .to_string()
                        .contains("glob import"),
                    "{file} {module}"
                );
            } else {
                result.expect("unchanged glob");
            }
        }
    }
}

#[test]
fn projects_static_shadowing_for_patterns_and_parameters() {
    let mut engine = Engine::default();
    for local in [
        "fn f(count:u8){}",
        "fn f(){let count=1;}",
        "fn f(){let (count,_)=(1,2);}",
    ] {
        let code = format!("mod engine {{pub static count:u8=0;}} mod control {{{local}}}");
        let before = input(&code, "count");
        let after = input(
            &format!("mod control {{pub static count:u8=0; {local}}} mod engine {{}}"),
            "count",
        );
        let original = engine.analyze(before).expect("separate scopes");
        let projected = engine.analyze(after).expect("shadowed binding");
        assert!(
            original
                .verify(projected, [], Ok)
                .expect_err("static shadow")
                .to_string()
                .contains("shadow a static")
        );
    }
}

#[test]
fn checks_import_use_by_resolved_module_and_trait() {
    let mut engine = Engine::default();
    for (import, usage) in [
        ("use crate::engine;", "engine::f();"),
        ("use crate::engine as old;", "old::f();"),
        ("pub(crate) use crate::engine as old;", "old::f();"),
        ("use crate::engine::{Value, f};", "1u8.value();"),
        ("use crate::engine::Value as _;", "1u8.value();"),
        ("use crate::engine::Value as Alias;", "1u8.value();"),
    ] {
        let mut analyze = |body: &str| {
            let src = format!(
                "mod engine {{ pub fn f(){{}} pub trait Value {{fn value(self);}} impl Value for u8 {{fn value(self){{}}}} }} mod client {{ {import} fn user(){{{body}}} }} fn moved(){{}}"
            );
            engine
                .analyze(input(&src, "moved"))
                .expect("import fixture")
        };
        let used = analyze(usage);
        let unused = analyze("crate::engine::f();");
        let err = used.verify(unused, [], Ok).expect_err("lost import use");
        assert!(err.to_string().contains("unused import"), "{import}: {err}");
        analyze(usage)
            .verify(analyze(usage), [], Ok)
            .expect("still used");
        analyze("")
            .verify(analyze(""), [], Ok)
            .expect("preexisting unused import");
    }
}

#[test]
fn matching_partial_reference_sets_never_authorize_a_move() {
    let mut engine = Engine::default();
    for consumer in [
        "#[cfg(feature=\"extra\")] mod caller;",
        "#[cfg(feature=\"extra\")] fn caller() { crate::engine::moved(); }",
        "#[cfg_attr(feature=\"extra\", path=\"alt.rs\")] mod caller;",
        "#[cfg(feature=\"extra\")] use crate::engine as old; fn caller(){old::moved();}",
        "mod missing;",
        "include!(\"caller.rs\");",
    ] {
        let analyze = |engine: &mut Engine, extra: &str| {
            let mut snapshot = input(
                &format!("pub mod engine {{pub fn moved(){{}}}} {extra}"),
                "moved",
            );
            snapshot.files.insert(
                "src/caller.rs".into(),
                "fn f(){crate::engine::moved();}".into(),
            );
            engine.analyze(snapshot).expect("analyze graph")
        };
        let before = analyze(&mut engine, consumer);
        let after = analyze(&mut engine, consumer);
        let err = before.verify(after, [], Ok).expect_err(consumer);
        assert!(matches!(err, super::Conflict::Incomplete(_)), "{err}");
        assert!(err.to_string().contains("src/lib.rs"), "{err}");
        let before = analyze(&mut engine, "mod caller;");
        assert_eq!(before.production.callers.len(), 1);
        let after = analyze(&mut engine, consumer);
        assert!(matches!(
            before.verify(after, [], Ok),
            Err(super::Conflict::Incomplete(_))
        ));
    }
}

#[test]
fn unit_tests_are_consumers_of_local_development_dependencies() {
    for file in ["member/src/lib.rs", "member/src/main.rs"] {
        let mut engine = Engine::default();
        let mut analyze = |body: &str, module: &str| {
            let mut snapshot = input(body, "moved");
            snapshot.files.insert("member/Cargo.toml".into(),
                "[package]\nname='member'\nedition='2024'\n[dev-dependencies]\nalias={package='app',path='..'}".into());
            snapshot.files.insert(
                file.into(),
                format!("#[cfg(test)] mod tests {{ pub use alias::{module}::*; }} fn main(){{}}"),
            );
            engine.analyze(snapshot).expect("unit test graph")
        };
        for module in ["engine", "control", "other"] {
            let before = analyze(
                "pub mod engine {pub fn moved(){}} pub mod control {} pub mod other {}",
                module,
            );
            let after = analyze(
                "pub mod engine {} pub mod control {pub fn moved(){}} pub mod other {}",
                module,
            );
            let result = before.verify(after, [], Ok);
            if module == "other" {
                result.expect("unaffected import");
            } else {
                assert!(
                    result
                        .expect_err("changed glob")
                        .to_string()
                        .contains("glob import")
                );
            }
        }
    }
}

#[test]
fn a_test_only_module_cannot_hide_a_lost_production_caller() {
    let mut engine = Engine::default();
    let mut analyze = |body: &str| {
        let source = format!(
            "{body} mod caller {{ use crate::*; #[cfg(test)] mod engine {{pub fn moved(){{}}}} fn f(){{engine::moved();}} }}"
        );
        engine.analyze(input(&source, "moved")).expect("builds")
    };
    let before = analyze("pub mod engine {pub fn moved(){}} pub mod control {}");
    assert_eq!(before.production.callers.len(), 1);
    assert!(before.tests.callers.is_empty());
    let after = analyze("pub mod engine {} pub mod control {pub fn moved(){}}");
    let err = before.verify(after, [], Ok).expect_err("production caller");
    assert!(err.to_string().contains("loses a caller"), "{err}");
}

#[test]
fn test_uses_do_not_keep_an_ordinary_import_alive() {
    for attr in ["#[cfg(test)]", "#[test]"] {
        let mut engine = Engine::default();
        let mut analyze = |call: &str| {
            let source = format!(
                "mod engine {{pub fn moved(){{}} pub fn keep(){{}}}} mod client {{use crate::engine as old; fn f(){{{call}}} {attr} fn check(){{old::keep();}}}}"
            );
            engine.analyze(input(&source, "moved")).expect("builds")
        };
        let before = analyze("old::moved();");
        let after = analyze("crate::engine::moved();");
        assert_eq!(
            before.tests.diagnostics.used_imports,
            after.tests.diagnostics.used_imports
        );
        let err = before.verify(after, [], Ok).expect_err("lost import");
        assert!(err.to_string().contains("unused import"), "{err}");
    }
}

#[test]
fn a_test_helper_can_depend_on_the_ordinary_library() {
    let mut snapshot = input(
        "pub fn moved(){} #[cfg(test)] fn check(){helper::run();}",
        "moved",
    );
    snapshot.files.insert(
        "Cargo.toml".into(),
        "[package]\nname='app'\nedition='2024'\n[dev-dependencies]\nhelper={path='helper'}".into(),
    );
    snapshot.files.insert(
        "helper/Cargo.toml".into(),
        "[package]\nname='helper'\nedition='2024'\n[dependencies]\napp={path='..'}".into(),
    );
    snapshot.files.insert(
        "helper/src/lib.rs".into(),
        "pub fn run(){app::moved();}".into(),
    );
    let evidence = Engine::default()
        .analyze(snapshot)
        .expect("acyclic build graph");
    evidence.require_complete().expect("complete");
    assert_eq!(evidence.production.callers.len(), 1);
    assert_eq!(evidence.tests.callers.len(), 1);
}

#[test]
fn a_local_patch_keeps_version_consumers_in_the_graph() {
    let mut engine = Engine::default();
    let mut analyze = |body: &str| {
        let mut snapshot = input(body, "moved");
        snapshot.files.insert("Cargo.toml".into(), "[package]\nname='app'\nedition='2024'\n[workspace]\nmembers=['other']\n[patch.crates-io]\nlocal={package='app',path='.'}".into());
        snapshot.files.insert("other/Cargo.toml".into(), "[package]\nname='other'\nedition='2024'\n[dependencies]\nalias={package='app',version='0.1'}".into());
        snapshot.files.insert(
            "other/src/lib.rs".into(),
            "pub use alias::engine::*;".into(),
        );
        engine.analyze(snapshot).expect("patched consumer")
    };
    let before = analyze("pub mod engine {pub fn moved(){}} pub mod control {}");
    let after = analyze("pub mod engine {} pub mod control {pub fn moved(){}}");
    let err = before.verify(after, [], Ok).expect_err("lost glob");
    assert!(err.to_string().contains("glob import"), "{err}");
}

#[test]
fn unrelated_conditionals_and_external_globs_do_not_block_moves() {
    for other in [
        "#[cfg(windows)] fn platform() {}",
        "use std::fmt::*;",
        "use std::fmt::Error; fn log() { use Error::*; }",
        "#[cfg(not(test))] fn f() { moved(); }",
    ] {
        let evidence = Engine::default()
            .analyze(input(&format!("fn moved(){{}} {other}"), "moved"))
            .expect(other);
        evidence.require_complete().expect(other);
    }
    let unknown = Engine::default()
        .analyze(input("fn moved(){} use unknown::*;", "moved"))
        .expect("unknown");
    unknown
        .require_complete()
        .expect_err("unresolved local glob");
}

#[test]
fn check_inactive_module_trees_and_shared_overrides() {
    let mut engine = Engine::default();
    for (child, complete) in [
        ("fn log() {}", true),
        ("fn f(){crate::moved();}", false),
        ("mod missing;", false),
        ("pub use crate::*;", false),
        ("use super::*;", true),
    ] {
        let mut snapshot = input("pub fn moved(){} #[cfg(windows)] mod platform;", "moved");
        snapshot
            .files
            .insert("src/platform.rs".into(), "mod child;".into());
        snapshot
            .files
            .insert("src/platform/child.rs".into(), child.into());
        let evidence = engine.analyze(snapshot).expect("configuration");
        assert_eq!(evidence.require_complete().is_ok(), complete, "{child}");
    }
    let mut snapshot = input("pub fn moved(){} #[cfg(windows)] mod platform;", "moved");
    snapshot
        .files
        .insert("src/platform.rs".into(), "use super::*;".into());
    engine
        .analyze(snapshot)
        .expect("configuration")
        .require_complete()
        .expect_err("parent glob");
    for (child, complete) in [
        ("pub fn other(){}", true),
        ("pub fn f(){crate::moved();}", false),
    ] {
        let mut snapshot = input(
            r#"pub fn moved(){} #[cfg(unix)] #[path="a/extra.rs"] mod platform;"#,
            "moved",
        );
        snapshot.files.insert(
            "src/a/extra.rs".into(),
            r#"#[path="../second.rs"] mod nested;"#.into(),
        );
        snapshot.files.insert("src/second.rs".into(), child.into());
        let evidence = engine.analyze(snapshot).expect("nested paths");
        assert_eq!(evidence.require_complete().is_ok(), complete, "{child}");
    }
    let mut snapshot = input("pub fn moved(){} mod control;", "moved");
    snapshot.changed = vec!["src/control.rs".into()];
    snapshot.files.insert("src/control.rs".into(), "".into());
    snapshot.files.insert(
        "other/Cargo.toml".into(),
        "[package]\nname='other'\nedition='2024'".into(),
    );
    snapshot.files.insert(
        "other/src/lib.rs".into(),
        r#"#[path="../../src/control.rs"] mod shared;"#.into(),
    );
    let err = engine.analyze(snapshot).expect_err("shared override");
    assert!(err.to_string().contains("Ambiguous"), "{err}");
}
