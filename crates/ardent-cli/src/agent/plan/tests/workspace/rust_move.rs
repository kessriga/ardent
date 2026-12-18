use super::*;
use ardent_core::view::FieldValue;
use std::{mem, str};

fn only_destination<'a>(
    offers: &'a [WorkspaceActionOffer],
    parent: &str,
) -> &'a WorkspaceActionOffer {
    let offer = offers
        .iter()
        .find(|o| o.id.as_str() == "rust.move" && o.enabled)
        .expect("enabled Rust Move");
    assert_eq!(offer.arguments.len(), 1);
    assert_eq!(
        offer.arguments[0].allowed_values,
        Some(vec![FieldValue::Text(parent.into())])
    );
    offer
}

#[test]
fn live_rust_move_transfers_trait_members() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_trait_members")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_trait_members() -> io::Result<()> {
    let source = br#"pub trait Engine {
    fn start(&self) {}
    /// Keep the default
    fn reset(&self) -> u8 { 1 }
}
pub struct Motor;
pub struct Pump;
impl Engine for Motor {
    /// Keep the override
    fn reset(&self) -> u8 { 2 }
}
impl Engine for Pump {}
mod extra;
mod recipients;
mod control;
mod calls {
    use crate::{Engine,Motor};
    fn run(m:&Motor) { m.start(); m.reset(); Engine::reset(m); <Motor as Engine>::reset(m); }
}
mod spare { trait Other {fn reset(&self);} struct Spare; impl Other for Spare { fn reset(&self){} } fn call(s:Spare){ s.reset(); } }
"#;
    let (dir, mut project) = crate_project(source)?;
    let root = dir.path();
    fs::write(
        root.join(".ardent/config.yaml"),
        "schema: 1\nformats: {rust: {}}\nexclude: [excluded.rs]\n",
    )?;
    let companion =
        b"pub struct Third; impl crate::Engine for Third { #[inline] fn reset(&self)->u8 { 3 } }";
    fs::write(root.join("extra.rs"), companion)?;
    let recipients = root.join("recipients.rs");
    let later = "struct Later; impl crate::control::Control for Later {}";
    fs::write(&recipients, "")?;
    let dest = "pub trait Control {}\nimpl Control for crate::Motor {}\nimpl Control for crate::Pump {}\nimpl Control for crate::extra::Third {}\nstruct Extra; impl Control for Extra {}\n";
    fs::write(root.join("control.rs"), dest)?;
    let target = "a.rs#trait Engine/fn reset";
    let parent = "control.rs#trait Control";
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let (choices, _) = project.action_choices(target, &revision, &|| true)?;
    let offer = only_destination(&choices.workspace, parent);
    let (agent, _) = project.agent_action_choices(target, &|| true)?;
    assert!(agent.workspace.contains(offer));
    let effects = &offer.destination_effects[parent];
    for label in ["Motor", "Pump", "Extra", "Third", "Run the build and tests"] {
        assert!(
            effects.iter().any(|note| note.contains(label)),
            "{effects:?}"
        );
    }
    for expected in [
        "Inherit default: a.rs#impl Engine for Pump → control.rs#impl Control for crate::Pump",
        "Gain default: control.rs#impl Control for Extra",
    ] {
        assert!(effects.iter().any(|note| note == expected), "{effects:?}");
    }
    let signatures = action_signatures(target, agent, vec![]);
    assert!(
        signatures
            .iter()
            .any(|s| s["destination-effects"][parent] == json!(effects))
    );
    let def = outline
        .nodes
        .iter()
        .find(|n| n.path == "a.rs#impl Engine for Motor/fn reset")
        .expect("override");
    let views = root.join(".ardent/views/a.rs");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    fs::write(
        &tags,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['move-node']}}\n",
            def.path, def.fingerprint
        ),
    )?;
    let (_, denied) = project.agent_outline("a.rs", source, &|| true)?;
    let err = project
        .review_workspace_action(target, &denied, "rust.move", &[parent.into()], &|| true)
        .expect_err("denied override");
    assert!(err.to_string().contains("Motor"), "{err}");
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
    fs::remove_file(&tags)?;
    fs::write(root.join(".gitignore"), "extra.rs\n")?;
    let (_, current) = project.agent_outline("a.rs", source, &|| true)?;
    project
        .review_workspace_action(target, &current, "rust.move", &[parent.into()], &|| true)
        .expect_err("excluded definition");
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read(root.join("extra.rs"))?, companion);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
    fs::write(root.join(".gitignore"), "")?;
    let note = views.join("note.yaml");
    fs::write(
        &note,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{note: 'Keep'}}\n",
            def.path, def.fingerprint
        ),
    )?;
    let (others, _) = project.agent_outline("extra.rs", companion, &|| true)?;
    let other = others
        .nodes
        .iter()
        .find(|n| n.path.ends_with("/fn reset"))
        .expect("third override");
    let other_note = root.join(".ardent/views/extra.rs/note.yaml");
    fs::create_dir_all(root.join(".ardent/views/extra.rs"))?;
    fs::write(
        &other_note,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{note: 'Third override @[{target}]'}}\n",
            other.path, other.fingerprint
        ),
    )?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let preview = project.review_workspace_action(
        target,
        &revision,
        "rust.move",
        &[parent.into()],
        &|| true,
    )?;
    let ActionPreview::Complete {
        notes,
        node_path,
        replacements,
        ..
    } = preview
    else {
        return Err(io::Error::other("missing trait preview"));
    };
    for label in ["Motor", "Pump", "Extra", "Third", "Run the build and tests"] {
        assert!(notes.iter().any(|note| note.contains(label)), "{notes:?}");
    }
    assert_eq!(node_path, format!("{parent}/fn reset"));
    let plan = || {
        serde_json::from_value::<Plan>(
            json!({"steps":[{"reason":"Share reset","verb":"rust.move","target":{"node_path":target},"arguments":[parent]}]}),
        )
    };
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    assert_eq!(review.steps[0].replacements, replacements);
    assert!(
        review
            .execute(&project, revisions.clone(), &|| false, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    fs::write(&recipients, later)?;
    assert!(
        review
            .execute(&project, revisions.clone(), &|| true, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    fs::write(&recipients, "")?;
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    let (receiving, _) = project.agent_outline("control.rs", dest.as_bytes(), &|| true)?;
    let block = receiving
        .nodes
        .iter()
        .find(|n| n.type_tag == "rust.trait-impl" && n.path.contains("Motor"))
        .expect("receiving impl");
    let receiving_tags = root.join(".ardent/views/control.rs/@tags.yaml");
    fs::create_dir_all(root.join(".ardent/views/control.rs"))?;
    fs::write(
        &receiving_tags,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['move-node']}}\n",
            block.path, block.fingerprint
        ),
    )?;
    assert!(
        review
            .execute(&project, revisions, &|| true, &|_, _| {})
            .is_err()
    );
    let (_, current) = project.agent_outline("a.rs", source, &|| true)?;
    project
        .review_workspace_action(target, &current, "rust.move", &[parent.into()], &|| true)
        .expect_err("denied receipt");
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read(root.join("extra.rs"))?, companion);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
    let allowed = fs::read_to_string(&receiving_tags)?.replace("move-node", "rust.rename");
    fs::write(&receiving_tags, &allowed)?;
    fs::write(
        &tags,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['rust.rename']}}\n",
            def.path, def.fingerprint
        ),
    )?;
    let mut selected = project.select(target, None, Some(&|| true))?;
    let review = selected.prepare_workspace(
        &project,
        target,
        "rust.move",
        &[parent.into()],
        &Default::default(),
        &|| true,
    )?;
    let receiver = root.join(".ardent/views/control.rs/note.yaml");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let original = fs::read(&note)?;
        let other_original = fs::read(&other_note)?;
        fs::set_permissions(&note, fs::Permissions::from_mode(0o600))?;
        fs::set_permissions(&other_note, fs::Permissions::from_mode(0o644))?;
        let denied =
            selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true);
        let err = denied.expect_err("incompatible view permissions");
        assert!(
            err.to_string().contains("Incompatible view permissions"),
            "{err}"
        );
        assert_eq!(fs::read(root.join("a.rs"))?, source);
        assert_eq!(fs::read(root.join("extra.rs"))?, companion);
        assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
        assert_eq!(fs::read(&note)?, original);
        assert_eq!(fs::read(&other_note)?, other_original);
        assert_eq!(fs::read_to_string(&receiving_tags)?, allowed);
        assert!(!receiver.exists());
        fs::set_permissions(&other_note, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(unix)]
    let selected = project.select(target, None, Some(&|| true))?;
    let active =
        || !receiver.exists() || fs::read_to_string(&receiving_tags).is_ok_and(|s| s == allowed);
    let (result, _, _) =
        selected.commit_workspace(&project, &review.request, &mut Default::default(), &active)?;
    assert!(result.refresh_error.is_some());
    assert!(note.exists() && other_note.exists());
    let updated_tags = fs::read_to_string(&receiving_tags)?;
    assert_ne!(updated_tags, allowed);
    assert!(updated_tags.contains("rust.rename") && updated_tags.contains("/fn reset"));
    let saved = fs::read(&receiver)?;
    let excluded = root.join("excluded.rs");
    fs::write(&excluded, "fn extra(m:&crate::Motor){m.reset();}")?;
    assert!(sync::run(root).is_err());
    assert!(note.exists() && other_note.exists());
    fs::remove_file(excluded)?;
    let manifest = root.join(".ardent/plugins/rust/plugin.yaml");
    let original = fs::read_to_string(&manifest)?;
    fs::write(
        &manifest,
        format!("{original}\n# changed after source publication\n"),
    )?;
    assert!(sync::run(root).is_err());
    assert!(note.exists() && other_note.exists());
    fs::write(&manifest, original)?;
    fs::write(&recipients, later)?;
    assert!(sync::run(root).is_err());
    assert!(note.exists() && other_note.exists());
    fs::write(&recipients, "")?;
    fs::write(&receiver, "schema: 1\nentries: []\n")?;
    assert!(sync::run(root).is_err());
    assert!(note.exists() && other_note.exists());
    fs::write(&receiver, saved)?;
    run_sync(&project)?;
    run_sync(&project)?;
    let entries = fs::read_to_string(&receiver)?;
    assert_eq!(entries.matches("Third override").count(), 1);
    assert_eq!(
        entries
            .matches("@[control.rs#trait Control/fn reset]")
            .count(),
        1
    );
    assert_eq!(entries.matches("Keep").count(), 1);
    assert!(!note.exists() && !other_note.exists());
    let old = fs::read_to_string(root.join("a.rs"))?;
    let new = fs::read_to_string(root.join("control.rs"))?;
    assert!(
        new.contains("Keep the override")
            && new.contains("Keep the default")
            && new.contains("#[inline]")
            && new.matches("fn reset").count() == 3,
        "{new}"
    );
    assert!(
        old.contains("use crate::{Engine,Motor};")
            && old.contains("use crate::control::Control as _;")
            && old.contains("<Motor as crate::control::Control>::reset")
            && old.contains("fn call(s:Spare){ s.reset(); }"),
        "{old}"
    );
    assert!(
        fs::read_to_string(root.join(".ardent/views/control.rs/note.yaml"))?.contains("fn reset")
    );
    check_crate(root, "a.rs")?;
    notes_follow_entries_across_opposing_source_moves()
}

fn notes_follow_entries_across_opposing_source_moves() -> io::Result<()> {
    let source = b"pub trait Engine {fn reset(&self);}
pub struct Motor; pub struct Pump;
mod b; mod d;
impl b::Control for Motor {}
impl b::Control for Pump {}";
    let (dir, project) = crate_project(source)?;
    let root = dir.path();
    fs::write(
        root.join("b.rs"),
        "use crate::{Engine,Motor}; pub trait Control {} impl Engine for Motor {fn reset(&self){}}",
    )?;
    fs::write(
        root.join("d.rs"),
        "use crate::{Engine,Pump}; impl Engine for Pump {fn reset(&self){}}",
    )?;
    let views = root.join(".ardent/views");
    let target = "a.rs#trait Engine/fn reset";
    for (file, path, note) in [
        ("a.rs", target, "Declaration"),
        ("b.rs", "b.rs#impl Engine for Motor/fn reset", "Opposing"),
        ("d.rs", "d.rs#impl Engine for Pump/fn reset", "Override"),
    ] {
        fs::create_dir_all(views.join(file))?;
        fs::write(
            views.join(file).join("note.yaml"),
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{path}', fingerprint: '0000000000000000', status: confirmed}}\n  fields: {{note: '{note}'}}\n"
            ),
        )?;
    }
    run_sync(&project)?;
    let mut selected = project.select(target, None, Some(&|| true))?;
    let mut preview = || {
        selected.prepare_workspace(
            &project,
            target,
            "rust.move",
            &["b.rs#trait Control".into()],
            &Default::default(),
            &|| true,
        )
    };
    let err = preview().expect_err("cyclic notes must fail before approval");
    assert!(err.to_string().contains("cycle of view transfers"), "{err}");
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    let opposing = views.join("b.rs/note.yaml");
    assert!(fs::read_to_string(&opposing)?.contains("Opposing"));
    fs::remove_file(opposing)?;
    let review = preview()?;
    let (result, _, _) =
        selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true)?;
    assert_eq!(result.refresh_error, None);
    run_sync(&project)?;
    assert!(fs::read_to_string(views.join("b.rs/note.yaml"))?.contains("Declaration"));
    assert!(fs::read_to_string(views.join("a.rs/note.yaml"))?.contains("Override"));
    assert!(!views.join("d.rs/note.yaml").exists());
    Ok(())
}

fn execute_trait_move(text: &str, path: &str, parent: &str) -> io::Result<String> {
    let (dir, project) = crate_project(text.as_bytes())?;
    let (_, rev) = project.agent_outline("a.rs", text.as_bytes(), &|| true)?;
    let plan = serde_json::from_value::<Plan>(
        json!({"steps":[{"reason":"Move","verb":"rust.move","target":{"node_path":path},"arguments":[parent]}]}),
    )?;
    let mut revisions = BTreeMap::from([("a.rs".into(), rev)]);
    let review = plan.review(&project, &mut revisions, &|| true)?;
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    check_crate(dir.path(), "a.rs")?;
    fs::read_to_string(dir.path().join("a.rs"))
}

#[test]
fn live_rust_move_preserves_trait_signatures_and_imports() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_trait_signatures")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_trait_signatures() -> io::Result<()> {
    let candidates = b"trait Engine {fn reset(&self) {}} struct Motor; impl Engine for Motor {}
        struct Pump; impl Engine for Pump {fn reset(&self) {}}
        trait First {} impl First for Motor {} impl First for Pump {}
        trait Missing {}
        mod other;";
    let (dir, mut project) = crate_project(candidates)?;
    fs::write(
        dir.path().join("other.rs"),
        "pub trait Second {} impl Second for crate::Motor {} impl Second for crate::Pump {}",
    )?;
    let (_, revision) = project.agent_outline("a.rs", candidates, &|| true)?;
    let (choices, _) = project.action_choices("a.rs#trait Engine/fn reset", &revision, &|| true)?;
    let offer = choices
        .workspace
        .iter()
        .find(|o| o.id.as_str() == "rust.move")
        .expect("trait destinations");
    assert_eq!(
        offer.arguments[0].allowed_values,
        Some(vec![
            FieldValue::Text("a.rs#trait First".into()),
            FieldValue::Text("other.rs#trait Second".into())
        ])
    );
    for name in ["First", "Second"] {
        let (_, effects) = offer
            .destination_effects
            .iter()
            .find(|(path, _)| path.ends_with(name))
            .expect("destination notes");
        assert!(
            effects
                .iter()
                .any(|note| note.contains(name) && note.contains("Motor"))
                && effects
                    .iter()
                    .any(|note| note.contains(name) && note.contains("Pump")),
            "{effects:?}"
        );
    }
    for (decl, body, kind, name, usage) in [
        (
            "type Output;",
            "type Output=u8;",
            "type",
            "Output",
            "type Out = <Motor as Engine>::Output;",
        ),
        (
            "const LIMIT:u8;",
            "const LIMIT:u8=10;",
            "const",
            "LIMIT",
            "const N:u8 = <Motor as Engine>::LIMIT;",
        ),
        (
            "fn run(&self);",
            "fn run(&self){}",
            "fn",
            "run",
            "fn f(m:Motor){m.run();}",
        ),
    ] {
        let text = format!(
            "trait Engine {{ {decl} }} trait Control {{}} struct Motor; impl Engine for Motor {{ {body} }} impl Control for Motor {{}} {usage}"
        );
        let path = format!("a.rs#trait Engine/{kind} {name}");
        let changed = execute_trait_move(&text, &path, "a.rs#trait Control")?;
        assert!(
            changed.contains(&format!("trait Control {{\n{decl}"))
                && changed.contains(&format!("impl Control for Motor {{\n{body}")),
            "{changed}"
        );
    }
    let wrapped = "trait Engine {fn reset(&self,x:&Outer<Wrapper<Self>>);} trait Control {} struct Wrapper<T:?Sized>(*const T); struct Outer<T>(T);";
    let changed = execute_trait_move(wrapped, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;
    assert!(
        changed.contains("trait Control {\nfn reset(&self,x:&Outer<Wrapper<Self>>);"),
        "{changed}"
    );
    let generic = "trait Source {type Item;} trait Dest {} struct Wrap<T>(T); impl<T> Source for Wrap<T> {type Item=T;} impl<Value> Dest for Wrap<Value> {}";
    let after = execute_trait_move(generic, "a.rs#trait Source/type Item", "a.rs#trait Dest")?;
    assert!(after.contains("type Item=Value;"), "{after}");
    let source = "trait Source<T> {fn take(x:T);} trait Dest<Value> {} struct Motor; impl Source<u8> for Motor {fn take(x:u8){}} impl Dest<u8> for Motor {}";
    let after = execute_trait_move(source, "a.rs#trait Source/fn take", "a.rs#trait Dest")?;
    assert!(after.contains("fn take(x:Value);"), "{after}");
    let nested = "trait Engine<T> {fn reset(&self,x:T){read(Wrapper(x))}}
        trait Control<Value> {} struct Wrapper<U>(U); fn read<K>(_:K){}
        struct Motor; impl Engine<u8> for Motor {} impl Control<u8> for Motor {}
        fn main(){Motor.reset(1)}";
    let after = execute_trait_move(nested, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;
    assert!(
        after.contains("fn reset(&self,x:Value){read(Wrapper(x))}"),
        "{after}"
    );
    let existing = b"trait Engine {fn reset(&self)->u8{1}} trait Control {} struct Motor; impl Engine for Motor {} impl Control for Motor {} fn main(){let _:bool=Engine::reset(&Motor);}";
    let (_dir, project) = crate_project(existing)?;
    let (_, rev) = project.agent_outline("a.rs", existing, &|| true)?;
    project.review_workspace_action(
        "a.rs#trait Engine/fn reset",
        &rev,
        "rust.move",
        &["a.rs#trait Control".into()],
        &|| true,
    )?;

    let dependencies = "trait Engine {fn reset(&self)->u8 {helper()}}
        mod other {pub trait Control {} impl Control for crate::Motor {}}
        pub fn helper()->u8{4} struct Motor;
        impl Engine for Motor {fn reset(&self)->u8 {helper()}}
        fn main(){let _ = Motor.reset();}";
    let after = execute_trait_move(
        dependencies,
        "a.rs#trait Engine/fn reset",
        "a.rs#mod other/trait Control",
    )?;
    assert_eq!(after.matches("{crate::helper()}").count(), 2, "{after}");

    let private = "mod engine {pub trait Engine {fn reset(&self)->u8 {helper()}}
        fn helper()->u8{4} impl Engine for crate::Motor {fn reset(&self)->u8{helper()}}}
        mod other {pub trait Control {} impl Control for crate::Motor {}}
        struct Motor; fn main(){}";
    let after = execute_trait_move(
        private,
        "a.rs#mod engine/trait Engine/fn reset",
        "a.rs#mod other/trait Control",
    )?;
    assert_eq!(
        after.matches("crate::engine::helper()").count(),
        2,
        "{after}"
    );
    assert!(after.contains("pub(crate) fn helper"), "{after}");

    let reexport = "trait Engine { fn reset(&self) {} }
        mod api { mod hidden { pub trait Control {} } pub use hidden::Control; }
        struct Motor; impl Engine for Motor {} impl api::Control for Motor {}
        mod calls { use crate::Engine; pub fn run() {crate::Motor.reset();} }
        fn main(){calls::run()}";
    let after = execute_trait_move(
        reexport,
        "a.rs#trait Engine/fn reset",
        "a.rs#mod api/mod hidden/trait Control",
    )?;
    assert!(after.contains("use crate::api::Control as _;"), "{after}");

    let source = "trait Engine {fn reset(&self)->&Self {self} fn start(&self){}} trait Control {fn stop(&self){}} struct Motor; impl Engine for Motor {} impl Control for Motor {}";
    for calls in [
        "fn f(m:crate::Motor){Engine::reset(&m);}",
        "use crate::Control; fn f(m:crate::Motor){m.reset(); m.stop();}",
    ] {
        let input = format!("{source} mod calls {{use crate::Engine; {calls}}}");
        let after = execute_trait_move(&input, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;
        assert!(
            !after.contains("use crate::Engine;") && !after.contains("as _;"),
            "{after}"
        );
    }
    for calls in [
        "fn f(m:crate::Motor){m.reset(); Engine::reset(&m);}",
        "fn f(m:crate::Motor){m.reset(); crate::Engine::start(&m);}",
        "fn f(m:crate::Motor){m.reset();} mod inner {use crate::Engine; fn g(m:crate::Motor){m.start();}}",
        "fn f(m:crate::Motor){Engine::reset(&m); m.reset();}",
        "fn f(m:crate::Motor){Engine::reset(&m); m.reset(); m.start();}",
        "#[cfg(test)] fn check(m:crate::Motor){m.reset();} fn f(m:crate::Motor){m.reset();}",
        "fn f(m:crate::Motor){m.reset();} #[cfg(test)] fn check(m:crate::Motor){m.reset();}",
        "#[cfg(test)] fn check(m:crate::Motor){m.reset();} fn f(m:crate::Motor){m.reset();m.start();}",
    ] {
        let input = format!("{source} mod calls {{use crate::Engine; {calls}}}");
        let after = execute_trait_move(&input, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;
        assert!(
            after.matches("use crate::Control as _;").count() == 1
                && after.matches("use crate::Engine;").count()
                    == usize::from(calls.contains("m.start()")),
            "{after}"
        );
    }
    Ok(())
}

#[test]
fn live_rust_move_uses_the_callers_dependency_name() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_trait_consumer")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_trait_consumer() -> io::Result<()> {
    let source = b"pub trait Engine {fn keep(&self) {} fn reset(&self) {}} pub trait Control {}";
    let (dir, project) = crate_project(source)?;
    let root = dir.path();
    let package = fs::read_to_string(root.join("Cargo.toml"))?;
    fs::write(
        root.join("Cargo.toml"),
        format!("{package}[workspace]\nmembers=['other']\n"),
    )?;
    fs::create_dir_all(root.join("other/src"))?;
    fs::write(
        root.join("other/Cargo.toml"),
        "[package]\nname='other'\nversion='0.1.0'\nedition='2024'\n[dependencies]\napp={package='movement',path='..'}\n",
    )?;
    fs::write(
        root.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"movement\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"other\"\nversion = \"0.1.0\"\ndependencies = [\"movement\"]\n",
    )?;
    let caller = "use app::Engine; struct Local; impl Engine for Local {} impl app::Control for Local {} fn run(m:&Local){m.keep(); m.reset(); <Local as app::Engine>::reset(m);}";
    fs::write(root.join("other/src/lib.rs"), caller)?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let preview = project.review_workspace_action(
        "a.rs#trait Engine/fn reset",
        &revision,
        "rust.move",
        &["a.rs#trait Control".into()],
        &|| true,
    )?;
    let ActionPreview::Complete { replacements, .. } = preview else {
        return Err(io::Error::other("missing consumer preview"));
    };
    for text in ["use app::Control as _;\n", "app::Control"] {
        assert!(
            replacements
                .iter()
                .any(|r| r.file == "other/src/lib.rs" && r.new.as_bytes() == text.as_bytes()),
            "{replacements:?}"
        );
    }
    Ok(())
}

#[test]
fn live_rust_move_checks_defaults_and_contracts() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_trait_defaults")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_trait_defaults() -> io::Result<()> {
    let source = br#"trait Shape { fn area(&self) -> u8 { 1 } }
trait Circle: Shape { fn is_empty(&self) -> bool { self.area() == 0 } }
struct Disc;
struct Ring;
struct Rectangle;
impl Shape for Disc {}
impl Shape for Ring {}
impl Shape for Rectangle {}
impl Circle for Ring {}
impl Circle for Disc { fn is_empty(&self) -> bool { false } }
fn test(c: &impl Circle) -> bool { c.is_empty() }
"#;
    let (dir, project) = crate_project(source)?;
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Change the area","verb":"set-property","target":{"node_path":"a.rs#trait Shape/fn area/body"},"arguments":["system.node.content","2"]},
        {"reason":"Share is_empty","verb":"rust.move","target":{"node_path":"a.rs#trait Circle/fn is_empty"},"arguments":["a.rs#trait Shape"]},
        {"reason":"Write the full type","verb":"set-property","target":{"step":2},"arguments":["return-type","(bool)"]}
    ]}))?;
    let mut revisions = BTreeMap::from([("a.rs".into(), structure::content_hash(source))]);
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(review.steps[2].target_path, "a.rs#trait Shape/fn is_empty");
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    let after = fs::read_to_string(dir.path().join("a.rs"))?;
    assert_eq!(after.matches("fn is_empty").count(), 2);
    assert!(after.contains("self.area() == 0") && after.contains("trait Circle: Shape"));
    check_crate(dir.path(), "a.rs")?;

    let generic = b"trait Engine<T> {fn reset(&self)->u8;} trait Control<T> {}
struct Motor;
impl Engine<u8> for Motor {fn reset(&self)->u8{1}} impl Control<u8> for Motor {}
impl Engine<u16> for Motor {fn reset(&self)->u8{2}} impl Control<u16> for Motor {}
fn call<T: Engine<u8> + Control<u16>>(m:&T) -> u8 {m.reset()}";
    let (dir, project) = crate_project(generic)?;
    let (_, rev) = project.agent_outline("a.rs", generic, &|| true)?;
    let err = project
        .review_workspace_action(
            "a.rs#trait Engine/fn reset",
            &rev,
            "rust.move",
            &["a.rs#trait Control".into()],
            &|| true,
        )
        .expect_err("the call would switch from the u8 to the u16 implementation");
    assert!(err.to_string().contains("trait arguments"), "{err}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, generic);
    let same = std::str::from_utf8(generic)
        .expect("fixture")
        .replace("+ Control<u16>", "+ Control<u8>");
    execute_trait_move(&same, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;

    let indirect = b"trait Engine: Base<u8> { fn reset(&self)->u8 { read(self) } }
trait Control: Base<u16> {}
trait Base<N> {fn value(&self)->u8;}
fn read<N,T:Base<N>+?Sized>(v:&T)->u8{v.value()}
struct Motor;
impl Engine for Motor {}
impl Control for Motor {}
impl Base<u8> for Motor {fn value(&self)->u8{1}}
impl Base<u16> for Motor {fn value(&self)->u8{2}}
fn main(){let _ = Motor.reset();}";
    let (dir, project) = crate_project(indirect)?;
    let (_, rev) = project.agent_outline("a.rs", indirect, &|| true)?;
    let err = project
        .review_workspace_action(
            "a.rs#trait Engine/fn reset",
            &rev,
            "rust.move",
            &["a.rs#trait Control".into()],
            &|| true,
        )
        .expect_err("read(self) would switch from Base<u8> to Base<u16>");
    assert!(err.to_string().contains("arguments"), "{err}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, indirect);
    let same = str::from_utf8(indirect)
        .expect("fixture")
        .replace("Control: Base<u16>", "Control: Base<u8>");
    execute_trait_move(&same, "a.rs#trait Engine/fn reset", "a.rs#trait Control")?;

    let distinct = b"trait Engine: Base<Key> {fn reset(&self)->u8 {crate::read(self)}}
struct Key;
mod other {pub struct Key; pub trait Control: crate::Base<Key> {}}
trait Base<N> {fn value(&self)->u8;}
fn read<N,T: Base<N> + ?Sized>(v:&T)->u8 {v.value()}
struct Motor;
impl Engine for Motor {}
impl other::Control for Motor {}
impl Base<Key> for Motor {fn value(&self)->u8{1}}
impl Base<other::Key> for Motor {fn value(&self)->u8{2}}
fn main(){let _ = Motor.reset();}";
    let (dir, project) = crate_project(distinct)?;
    let (_, rev) = project.agent_outline("a.rs", distinct, &|| true)?;
    let dest = "a.rs#mod other/trait Control";
    let err = project
        .review_workspace_action(
            "a.rs#trait Engine/fn reset",
            &rev,
            "rust.move",
            &[dest.into()],
            &|| true,
        )
        .expect_err("Key and other::Key select different implementations");
    assert!(err.to_string().contains("arguments"), "{err}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, distinct);
    let same = str::from_utf8(distinct)
        .expect("fixture")
        .replace("crate::Base<Key>", "crate::Base<crate::Key>");
    execute_trait_move(&same, "a.rs#trait Engine/fn reset", dest)?;

    let ambiguous = b"trait Source { fn keep(&self) {} fn start(&self) {} fn moved(&self) {} } trait Dest {fn start(&self) {}} struct Motor; impl Source for Motor {} impl Dest for Motor {} mod calls {use crate::Source; fn f(m:crate::Motor){m.keep();m.start();m.moved();}}";
    let (dir, project) = crate_project(ambiguous)?;
    let (_, rev) = project.agent_outline("a.rs", ambiguous, &|| true)?;
    let path = "a.rs#trait Source/fn moved";
    let err = project
        .review_workspace_action(
            path,
            &rev,
            "rust.move",
            &["a.rs#trait Dest".into()],
            &|| true,
        )
        .expect_err("ambiguous start");
    assert!(err.to_string().contains("start"), "{err}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, ambiguous);

    for (member, tail) in [
        (
            "fn moved(&self) {}",
            "fn call<T:Source>(x:&T){ x.moved(); }",
        ),
        (
            "fn moved(&self) {}",
            "fn run<T:Source>() -> fn(&T){Source::moved}",
        ),
        (
            "fn moved(&self, x:&Needs<Self>);",
            "struct Needs<T:Source + ?Sized>(*const T);",
        ),
        ("fn moved(&self){ self.only(); }", ""),
        (
            "fn moved(&self){ helper(self); }",
            "fn helper<T:Source + ?Sized>(_:&T) {} struct Motor; impl Source for Motor {} impl Dest for Motor {}",
        ),
        (
            "fn moved<U>();",
            "struct Wrap<T>(T); impl<T> Source for Wrap<T> {fn moved<U>(){}} impl<U> Dest for Wrap<U> {}",
        ),
        ("const moved:u8=0;", "fn object(_: &dyn Dest) {}"),
        (
            "fn moved(&self) {}",
            "trait Other {fn moved(&self){}} struct Extra; impl Other for Extra {} impl Dest for Extra {} fn call(x:Extra){x.moved();}",
        ),
        (
            "fn moved(&self) {}",
            "struct Missing; impl Source for Missing {}",
        ),
        ("fn moved(&self);", "struct Extra; impl Dest for Extra {}"),
    ] {
        let src = format!("trait Source {{fn only(&self){{}} {member}}} trait Dest {{}} {tail}");
        let (dir, project) = crate_project(src.as_bytes())?;
        let (_, rev) = project.agent_outline("a.rs", src.as_bytes(), &|| true)?;
        let kind = if member.starts_with("fn") {
            "fn"
        } else {
            "const"
        };
        let path = format!("a.rs#trait Source/{kind} moved");
        let (choices, _) = project.agent_action_choices(&path, &|| true)?;
        assert!(
            !choices
                .workspace
                .iter()
                .any(|o| o.id.as_str() == "rust.move"
                    && o.arguments
                        .iter()
                        .any(|a| a.allowed_values.as_ref().is_some_and(
                            |v| v.contains(&FieldValue::Text("a.rs#trait Dest".into()))
                        ))),
            "{src}"
        );
        project
            .review_workspace_action(
                &path,
                &rev,
                "rust.move",
                &["a.rs#trait Dest".into()],
                &|| true,
            )
            .expect_err(&src);
        assert_eq!(fs::read_to_string(dir.path().join("a.rs"))?, src);
    }
    Ok(())
}

#[test]
fn live_rust_move_preserves_inherent_calls() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_inherent_method")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_inherent_method() -> io::Result<()> {
    let source = br#"mod engine {
pub struct Engine { state: bool }
/// Keep this block
impl Engine {
    /// Clear state
    #[inline]
    pub fn reset(&mut self) { self.state = false; }
}
}
use engine::Engine;
struct Other;
impl Other { fn reset(&mut self) {} }
mod control;
fn calls(e:&mut Engine,o:&mut Other){ e.reset(); Engine::reset(e); o.reset(); }
"#;
    let (dir, mut project) = crate_project(source)?;
    let root = dir.path();
    let dest = "impl crate::engine::Engine {}\n";
    fs::write(root.join("control.rs"), dest)?;
    let target = "a.rs#mod engine/impl Engine/fn reset";
    let parent = "control.rs#impl crate::engine::Engine";
    let (outline, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let owner = outline
        .nodes
        .iter()
        .find(|n| n.path == "a.rs#mod engine/impl Engine")
        .expect("owner");
    let views = root.join(".ardent/views/a.rs");
    fs::create_dir_all(&views)?;
    let note = views.join("note.yaml");
    fs::write(
        &note,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{note: 'Keep'}}\n",
            owner.path, owner.fingerprint
        ),
    )?;
    let (outline_actions, _) = project.action_choices(target, &revision, &|| true)?;
    let offer = only_destination(&outline_actions.workspace, parent);
    let (agent, _) = project.agent_action_choices(target, &|| true)?;
    assert!(agent.workspace.contains(offer));
    for invalid in [
        "a.rs#impl Other",
        "control.rs",
        "a.rs#mod engine/impl Engine",
    ] {
        assert!(
            project
                .review_workspace_action(target, &revision, "rust.move", &[invalid.into()], &|| {
                    true
                })
                .is_err()
        );
    }
    let field = outline
        .nodes
        .iter()
        .find(|n| n.kind == "field")
        .expect("state field");
    let tags = views.join("@tags.yaml");
    fs::write(
        &tags,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['set-property rust.vis-item.visibility']}}\n",
            field.path, field.fingerprint
        ),
    )?;
    let (_, denied_revision) = project.agent_outline("a.rs", source, &|| true)?;
    let denied = project
        .review_workspace_action(
            target,
            &denied_revision,
            "rust.move",
            &[parent.into()],
            &|| true,
        )
        .expect_err("missing field grant");
    assert!(denied.to_string().contains("state"), "{denied}");
    fs::remove_file(tags)?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let preview = project.review_workspace_action(
        target,
        &revision,
        "rust.move",
        &[parent.into()],
        &|| true,
    )?;
    let response = serde_json::to_value(&preview)?;
    assert!(!response["notes"].to_string().contains("Public path"));
    let ActionPreview::Complete {
        node_path,
        replacements,
        ..
    } = preview
    else {
        return Err(io::Error::other("missing method preview"));
    };
    assert_eq!(node_path, format!("{parent}/fn reset"));
    let plan = || {
        serde_json::from_value::<Plan>(
            json!({"steps":[{"reason":"Regroup","verb":"rust.move","target":{"node_path":target},"arguments":[parent]}]}),
        )
    };
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    assert_eq!(review.steps[0].replacements, replacements);
    assert_eq!(review.steps[0].path, node_path);
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
    let saved = fs::read(&note)?;
    assert!(
        review
            .execute(&project, revisions.clone(), &|| false, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(&note)?, saved);
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, dest);
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    let changed = "impl crate::Other {}\n";
    fs::write(root.join("control.rs"), changed)?;
    assert!(
        review
            .execute(&project, revisions.clone(), &|| true, &|_, _| {})
            .is_err()
    );
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    assert_eq!(fs::read_to_string(root.join("control.rs"))?, changed);
    fs::write(root.join("control.rs"), dest)?;
    let review = plan()?.review(&project, &mut revisions, &|| true)?;
    let result = RefCell::new(None);
    review.execute(&project, revisions, &|| true, &|_, path| {
        if let Some(path) = path {
            *result.borrow_mut() = Some(path.to_owned());
        }
    })?;
    assert_eq!(result.into_inner(), Some(node_path));
    let old = fs::read_to_string(root.join("a.rs"))?;
    assert!(
        old.contains("/// Keep this block\nimpl Engine {")
            && old.contains("pub(crate) state: bool"),
        "{old}"
    );
    assert!(old.contains("e.reset(); Engine::reset(e); o.reset();"));
    assert_eq!(old.matches("fn reset").count(), 1);
    let new = fs::read_to_string(root.join("control.rs"))?;
    assert!(
        new.contains("/// Clear state")
            && new.contains("#[inline]")
            && new.contains("pub fn reset(&mut self) { self.state = false; }"),
        "{new}"
    );
    assert!(fs::read_to_string(note)?.contains("a.rs#mod engine/impl Engine"));
    check_crate(root, "a.rs")
}

#[test]
fn live_rust_move_rebinds_only_enclosing_parameters() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_inherent_constructor")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_inherent_constructor() -> io::Result<()> {
    let source = br#"trait Bound {}
struct Engine<T>(T);
impl<T: Clone + Bound> Engine<T> {
    /// Keep T
    fn new(value:T)->Self where T: Clone + Bound { let x:T=value; Self(x) }
    fn again(value:T)->Self { Self::new(value) }
}
impl<Item> Engine<Item> where Item: Clone + Bound {}
impl<U> Engine<U> {}
fn make<T:Clone + Bound>(v:T)->Engine<T>{ Engine::new(v) }
"#;
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#impl Engine<T>/fn new";
    let parent = "a.rs#impl Engine<Item>";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let (actions, _) = project.action_choices(target, &revision, &|| true)?;
    only_destination(&actions.workspace, parent);
    assert!(
        project
            .review_workspace_action(
                target,
                &revision,
                "rust.move",
                &["a.rs#impl Engine<U>".into()],
                &|| true
            )
            .is_err()
    );
    let mut selected = project.select(target, Some(&revision), Some(&|| true))?;
    let mut review = selected.prepare_workspace(
        &project,
        target,
        "rust.move",
        &[parent.into()],
        &Default::default(),
        &|| true,
    )?;
    let substitutions = mem::take(&mut review.request.edit.transfer.substitutions);
    let rejected =
        selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true);
    assert!(rejected.is_err_and(|e| e.to_string().contains("without changing the outline")));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    review.request.edit.transfer.substitutions = substitutions;
    let selected = project.select(target, Some(&revision), Some(&|| true))?;
    selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true)?;
    let text = fs::read_to_string(dir.path().join("a.rs"))?;
    assert!(
        text.contains(
            "fn new(value:Item)->Self where Item: Clone + Bound { let x:Item=value; Self(x) }"
        ),
        "{text}"
    );
    assert!(
        text.contains("/// Keep T")
            && text.contains("fn again(value:T)->Self { Self::new(value) }")
    );
    check_crate(dir.path(), "a.rs")
}

#[test]
fn live_rust_move_rebinds_raw_uses_from_a_private_module() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_private_generic")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_private_generic() -> io::Result<()> {
    let source = br#"struct E<T>(T);
mod outer { mod hidden { impl<T> crate::E<T> { pub fn moved(x:r#T)->T {x} } } }
impl<Item> E<Item> {}
"#;
    let text = move_generic_method(
        source,
        "a.rs#mod outer/mod hidden/impl crate::E<T>/fn moved",
        "a.rs#impl E<Item>",
    )?;
    assert!(text.contains("pub fn moved(x:Item)->Item {x}"), "{text}");
    assert!(text.contains("mod outer { mod hidden {"));
    Ok(())
}

#[test]
fn live_rust_move_verifies_combined_predicate_repairs() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_combined_repairs")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_combined_repairs() -> io::Result<()> {
    let source = br#"pub trait Bound {}
pub struct E<T>(T);
impl<T> E<T> { pub fn moved(_: T) where T: Bound {} }
mod child { impl<Item> crate::E<Item> {} }
"#;
    let text = move_generic_method(
        source,
        "a.rs#impl E<T>/fn moved",
        "a.rs#mod child/impl crate::E<Item>",
    )?;
    assert!(
        text.contains("pub fn moved(_: Item) where Item: crate::Bound {}"),
        "{text}"
    );
    Ok(())
}

#[test]
fn live_rust_move_keeps_labels_when_renaming_a_lifetime() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_lifetime_with_label")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_lifetime_with_label() -> io::Result<()> {
    let source = br#"struct E<'a>(&'a u8);
impl<'a> E<'a> {
    fn moved(x: &'a u8, y: &'r#a u8) { 'a: loop { break 'a; } }
}
impl<'b> E<'b> {}
"#;
    let text = move_generic_method(source, "a.rs#impl E<'a>/fn moved", "a.rs#impl E<'b>")?;
    assert!(
        text.contains("fn moved(x: &'b u8, y: &'b u8) { 'a: loop { break 'a; } }"),
        "{text}"
    );
    Ok(())
}

fn move_generic_method(source: &[u8], target: &str, parent: &str) -> io::Result<String> {
    let (dir, mut project) = crate_project(source)?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let (actions, _) = project.action_choices(target, &revision, &|| true)?;
    only_destination(&actions.workspace, parent);
    let mut selected = project.select(target, Some(&revision), Some(&|| true))?;
    let review = selected.prepare_workspace(
        &project,
        target,
        "rust.move",
        &[parent.into()],
        &Default::default(),
        &|| true,
    )?;
    selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true)?;
    check_crate(dir.path(), "a.rs")?;
    fs::read_to_string(dir.path().join("a.rs"))
}

#[test]
fn live_rust_move_rejects_const_capture_before_approval() -> io::Result<()> {
    run_live_rust_case(module_path!(), "reject_const_capture")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn reject_const_capture() -> io::Result<()> {
    let source = b"struct E<const N:usize>; impl<const N:usize> E<N> {fn moved(){let M=1;}} impl<const M:usize> E<M> {}";
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#impl E<N>/fn moved";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let (outline, _) = project.action_choices(target, &revision, &|| true)?;
    let (agent, _) = project.agent_action_choices(target, &|| true)?;
    for choices in [&outline, &agent] {
        assert!(
            !choices
                .workspace
                .iter()
                .any(|o| o.id.as_str() == "rust.move" && o.enabled)
        );
    }
    assert!(
        project
            .review_workspace_action(
                target,
                &revision,
                "rust.move",
                &["a.rs#impl E<M>".into()],
                &|| true
            )
            .is_err()
    );
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    check_crate(dir.path(), "a.rs")
}

#[test]
fn live_rust_move_checks_recursive_calls_after_a_staged_edit() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_recursive_method")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_recursive_method() -> io::Result<()> {
    let source = b"mod tools { pub fn helper(){} pub fn other(){} }\nuse crate::tools::{helper, other};\nstruct Engine;\nimpl Engine { fn reset(&self, again:bool){ helper(); if again { self.reset(false); } } }\nimpl Engine {}\nfn run() {}\n";
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#impl Engine.1/fn reset";
    let parent = "a.rs#impl Engine.2";
    let (outline, _) = project.agent_outline("a.rs", source, &|| true)?;
    let dest = outline
        .nodes
        .iter()
        .find(|n| n.path == parent)
        .expect("second impl");
    let views = dir.path().join(".ardent/views/a.rs");
    fs::create_dir_all(&views)?;
    let tags = views.join("@tags.yaml");
    fs::write(
        &tags,
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{parent}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['move-node']}}\n",
            dest.fingerprint
        ),
    )?;
    let (_, disabled) = project.agent_outline("a.rs", source, &|| true)?;
    let (choices, _) = project.action_choices(target, &disabled, &|| true)?;
    assert!(
        !choices
            .workspace
            .iter()
            .any(|o| o.id.as_str() == "rust.move" && o.enabled)
    );
    assert!(
        project
            .review_workspace_action(target, &disabled, "rust.move", &[parent.into()], &|| true)
            .is_err()
    );
    fs::remove_file(tags)?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let (choices, _) = project.action_choices(target, &revision, &|| true)?;
    only_destination(&choices.workspace, parent);
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Call reset","verb":"set-property","target":{"node_path":"a.rs#fn run/body"},"arguments":["system.node.content","Engine.reset(true);"]},
        {"reason":"Regroup","verb":"rust.move","target":{"node_path":target},"arguments":[parent]}
    ]}))?;
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(review.steps[1].path, "a.rs#impl Engine.2/fn reset");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    let text = fs::read_to_string(dir.path().join("a.rs"))?;
    assert!(
        text.contains("Engine.reset(true);")
            && text.contains("self.reset(false);")
            && text.contains("use crate::tools::{helper, other};")
            && text.contains("helper(); if again"),
        "{text}"
    );
    check_crate(dir.path(), "a.rs")
}

#[test]
fn live_rust_move_updates_callers_and_leaves_the_helper_in_place() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_rust_function")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_rust_function() -> io::Result<()> {
    let source = "pub mod engine { fn helper() {} pub fn reset() { helper(); } }\npub mod control;\nmod calls;\nmod imported { use crate::engine::reset; fn run() { reset(); } }\n";
    let (dir, project) = rust_project(source.as_bytes())?;
    let root = dir.path();
    fs::create_dir(root.join("src"))?;
    fs::rename(root.join("a.rs"), root.join("src/lib.rs"))?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname='movement'\nversion='0.1.0'\nedition='2024'\n",
    )?;
    fs::write(
        root.join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"movement\"\nversion = \"0.1.0\"\n",
    )?;
    fs::write(root.join("src/control.rs"), "")?;
    let caller =
        "mod spare { pub fn reset() {} }\nfn run(){ crate::engine::reset(); spare::reset(); }\n";
    fs::write(root.join("src/calls.rs"), caller)?;
    let target = "src/lib.rs#mod engine/fn reset";
    let (_, revision) = project.agent_outline("src/lib.rs", source.as_bytes(), &|| true)?;
    let args = ["src/control.rs".to_string()];
    let preview =
        project.review_workspace_action(target, &revision, "rust.move", &args, &|| true)?;
    let response = serde_json::to_value(&preview)?;
    let notes = response["notes"].as_array().expect("hosted move notes");
    assert!(
        notes
            .iter()
            .any(|n| n.as_str().is_some_and(|s| s.contains("Public path")))
    );
    assert!(notes.iter().any(|n| {
        n.as_str()
            .is_some_and(|s| s.contains("helper") && s.contains("pub(crate)"))
    }));
    let ActionPreview::Complete {
        node_path,
        replacements,
        ..
    } = preview
    else {
        return Err(io::Error::other("Missing browser preview"));
    };
    assert_eq!(node_path, "src/control.rs#fn reset");
    let mut revisions = BTreeMap::from([("src/lib.rs".into(), revision)]);
    let plan: Plan = serde_json::from_value(
        json!({"steps":[{"reason":"Move reset","verb":"rust.move","target":{"node_path":target},"arguments":["src/control.rs"]}]}),
    )?;
    let reviewed = plan.review(&project, &mut revisions, &|| true)?;
    assert_eq!(reviewed.steps[0].replacements, replacements);
    assert_eq!(reviewed.steps[0].path, node_path);
    let review = reviewed.review_steps();
    assert!(review[0].details.iter().any(|d| d.contains("Public path")));
    assert!(
        review[0]
            .details
            .iter()
            .any(|d| d.contains("helper") && d.contains("pub(crate)"))
    );
    assert_eq!(fs::read_to_string(root.join("src/lib.rs"))?, source);
    let reported = RefCell::new(None);
    reviewed.execute(&project, revisions, &|| true, &|message, path| {
        if let Some(path) = path {
            *reported.borrow_mut() = Some((message, path.to_owned()));
        }
    })?;
    let (message, path) = reported.into_inner().expect("semantic move selection");
    assert_eq!(path, node_path);
    assert!(message.contains("revision"));
    let original = fs::read_to_string(root.join("src/lib.rs"))?;
    assert!(original.contains("pub(crate) fn helper"));
    assert!(!original.contains("fn reset"));
    assert!(original.contains("use crate::control::reset; fn run() { reset(); }"));
    assert!(
        fs::read_to_string(root.join("src/control.rs"))?
            .contains("pub fn reset() { crate::engine::helper(); }")
    );
    assert_eq!(
        fs::read_to_string(root.join("src/calls.rs"))?,
        caller.replace("engine", "control")
    );
    check_crate(root, "src/lib.rs")
}

fn crate_project(source: &[u8]) -> io::Result<(tempfile::TempDir, Project)> {
    let (dir, project) = rust_project(source)?;
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname='movement'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='a.rs'\n",
    )?;
    fs::write(
        dir.path().join("Cargo.lock"),
        "version = 4\n\n[[package]]\nname = \"movement\"\nversion = \"0.1.0\"\n",
    )?;
    fs::write(dir.path().join("control.rs"), "")?;
    Ok((dir, project))
}

#[test]
fn live_rust_move_uses_projected_callers_and_returns_a_step_target() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_projected_function")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_projected_function() -> io::Result<()> {
    let source = b"mod engine { pub(crate) fn reset(){} }\nmod control;\nmod calls;\n";
    let (dir, project) = crate_project(source)?;
    let root = dir.path();
    let caller = b"fn run() {}\n";
    fs::write(root.join("calls.rs"), caller)?;
    let notes = root.join(".ardent/views/calls.rs");
    fs::create_dir_all(&notes)?;
    let note = notes.join("note.yaml");
    fs::write(
        &note,
        "schema: 1\nentries:\n- anchor: {path: 'calls.rs#fn run', fingerprint: '0000000000000000', status: confirmed}\n  fields: {note: 'Keep'}\n",
    )?;
    run_sync(&project)?;
    let original = fs::read_to_string(&note)?;
    let mut revisions = BTreeMap::from([
        ("a.rs".into(), structure::content_hash(source)),
        ("calls.rs".into(), structure::content_hash(caller)),
    ]);
    let plan: Plan = serde_json::from_value(json!({"steps":[
        {"reason":"Introduce another use","verb":"set-property","target":{"node_path":"calls.rs#fn run/body"},"arguments":["system.node.content","crate::engine::reset();"]},
        {"reason":"Move reset","verb":"rust.move","target":{"node_path":"a.rs#mod engine/fn reset"},"arguments":["control.rs"]},
        {"reason":"Expose the moved function","verb":"set-property","target":{"step":2},"arguments":["visibility","pub"]}
    ]}))?;
    let review = plan.review(&project, &mut revisions, &|| true)?;
    assert!(
        review.steps[1]
            .replacements
            .iter()
            .any(|r| r.file == "calls.rs" && r.new.as_bytes() == b"crate::control::reset")
    );
    assert_eq!(review.steps[2].target_path, "control.rs#fn reset");
    assert_eq!(fs::read(root.join("calls.rs"))?, caller);
    assert_eq!(fs::read_to_string(&note)?, original);
    review.execute(&project, revisions, &|| true, &|_, _| {})?;
    let saved = fs::read_to_string(&note)?;
    assert!(saved.contains("Keep") && saved != original);
    assert!(fs::read_to_string(root.join("control.rs"))?.contains("pub fn reset"));
    assert!(fs::read_to_string(root.join("calls.rs"))?.contains("crate::control::reset();"));
    check_crate(root, "a.rs")
}

#[test]
fn live_rust_move_requires_the_fields_own_visibility_grant() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_implemented_type")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_implemented_type() -> io::Result<()> {
    let source=b"mod engine { pub struct Engine { state: bool } impl Engine { fn read(&self)->bool { self.state } fn new()->Self { Self {state:true} } } trait T {} impl T for Engine {} }\nmod control;\n";
    let (dir, project) = crate_project(source)?;
    let root = dir.path();
    let target = "a.rs#mod engine/struct Engine";
    let (outline, _) = project.agent_outline("a.rs", source, &|| true)?;
    let field = outline
        .nodes
        .iter()
        .find(|n| n.kind == "field")
        .expect("state field");
    let views = root.join(".ardent/views/a.rs");
    fs::create_dir_all(&views)?;
    fs::write(
        views.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['set-property rust.vis-item.visibility']}}\n",
            field.path, field.fingerprint
        ),
    )?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let args = ["control.rs".into()];
    let error = project
        .review_workspace_action(target, &revision, "rust.move", &args, &|| true)
        .expect_err("denied field access");
    assert!(error.to_string().contains("state"), "{error}");
    assert_eq!(fs::read(root.join("a.rs"))?, source);
    fs::remove_file(views.join("@tags.yaml"))?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let mut selected = project.select(target, Some(&revision), Some(&|| true))?;
    let review = selected.prepare_workspace(
        &project,
        target,
        "rust.move",
        &args,
        &Default::default(),
        &|| true,
    )?;
    selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true)?;
    let old = fs::read_to_string(root.join("a.rs"))?;
    assert!(old.contains("impl crate::control::Engine"), "{old}");
    assert!(old.contains("impl T for crate::control::Engine"), "{old}");
    assert!(old.contains("fn new()->Self { Self {state:true} }"));
    assert!(fs::read_to_string(root.join("control.rs"))?.contains("pub(crate) state: bool"));
    check_crate(root, "a.rs")
}

#[test]
fn live_rust_move_blocks_stale_or_unverifiable_bindings() -> io::Result<()> {
    run_live_rust_case(module_path!(), "check_rust_move_refusals")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn check_rust_move_refusals() -> io::Result<()> {
    let source = b"mod engine { pub fn reset(){} }\nmod control;\nmod calls;\n";
    let (dir, mut project) = crate_project(source)?;
    let root = dir.path();
    let caller = root.join("calls.rs");
    fs::write(&caller, "")?;
    let target = "a.rs#mod engine/fn reset";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let request = PreviewRequest {
        verb: ActionId::Workspace("rust.move".into()),
        arguments: vec!["control.rs".into()],
        initialization: vec![],
        scope: None,
    };
    let ActionPreview::Complete { digest, .. } =
        project.preview(target, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("missing preview"));
    };
    let fresh = "fn run(){ crate::engine::reset(); }";
    fs::write(&caller, fresh)?;
    assert!(
        project
            .execute_preview(target, &revision, &request, &digest)
            .is_err()
    );
    fs::write(root.join(".gitignore"), "calls.rs\n")?;
    assert!(
        project
            .preview(target, &revision, &request, &|| true)
            .is_err()
    );
    fs::write(root.join(".gitignore"), "")?;
    fs::write(root.join("control.rs"), "fn reset(){}")?;
    assert!(
        project
            .preview(target, &revision, &request, &|| true)
            .is_err()
    );
    fs::write(root.join("control.rs"), "")?;
    let missing = b"mod engine { pub fn reset(){ unknown(); } }\nmod control;\nmod calls;\n";
    fs::write(root.join("a.rs"), missing)?;
    let (_, revision) = project.agent_outline("a.rs", missing, &|| true)?;
    assert!(
        project
            .preview(target, &revision, &request, &|| true)
            .is_err()
    );
    assert_eq!(fs::read_to_string(caller)?, fresh);
    assert_eq!(fs::read(root.join("a.rs"))?, missing);
    assert_eq!(fs::read(root.join("control.rs"))?, b"");
    assert!(!root.join(RECEIPT).exists());
    Ok(())
}

#[test]
fn live_rust_move_keeps_the_trait_method_and_its_implementation_bound() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_trait_user")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_trait_user() -> io::Result<()> {
    let source=b"mod engine { pub struct Model; pub trait Draw { fn draw(&self); } impl Draw for Model { fn draw(&self) {} } impl Draw for crate::control::B { fn draw(&self) {} } fn help() {} pub fn render(x: Model){self::help(); x.draw();} }\nmod control;\n";
    let (dir, project) = crate_project(source)?;
    let unrelated = "pub struct B; trait Other { fn draw(&self); } impl Other for B { fn draw(&self) {} } fn unrelated(b: B) { b.draw(); }\n";
    fs::write(dir.path().join("control.rs"), unrelated)?;
    let target = "a.rs#mod engine/fn render";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let ActionPreview::Complete {
        replacements,
        digest,
        ..
    } = project.review_workspace_action(
        target,
        &revision,
        "rust.move",
        &["control.rs".into()],
        &|| true,
    )?
    else {
        return Err(io::Error::other("missing preview"));
    };
    let inserted = replacements
        .iter()
        .find(|r| r.file == "control.rs")
        .expect("receiving module");
    let text = str::from_utf8(inserted.new.as_bytes()).map_err(io::Error::other)?;
    for expected in [
        "use crate::engine::Draw as _;",
        "x: crate::engine::Model",
        "crate::engine::help(); x.draw();",
    ] {
        assert!(text.contains(expected), "{text}");
    }
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    let mut project = project;
    let request = PreviewRequest {
        verb: ActionId::Workspace("rust.move".into()),
        arguments: vec!["control.rs".into()],
        initialization: vec![],
        scope: None,
    };
    project.execute_preview(target, &revision, &request, &digest)?;
    let after = fs::read_to_string(dir.path().join("control.rs"))?;
    assert!(
        after.starts_with(unrelated) && after.contains("{use crate::engine::Draw as _;"),
        "{after}"
    );
    check_crate(dir.path(), "a.rs")
}

fn check_crate(root: &Path, entry: &str) -> io::Result<()> {
    let output = Command::new("rustc")
        .current_dir(root)
        .args([
            "--edition=2024",
            "--crate-type=lib",
            "--emit=metadata",
            entry,
        ])
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(())
}

#[test]
fn live_rust_move_requires_inherent_method_access() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_private_method_user")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_private_method_user() -> io::Result<()> {
    let source=b"mod engine { pub fn moved(x: Model){ x.hidden(); } pub struct Model; impl Model { fn hidden(&self) {} } }\nmod control;\n";
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#mod engine/fn moved";
    let (outline, _) = project.agent_outline("a.rs", source, &|| true)?;
    let method = outline
        .nodes
        .iter()
        .find(|n| n.path.ends_with("/fn hidden"))
        .expect("private method");
    let tags = dir.path().join(".ardent/views/a.rs");
    fs::create_dir_all(&tags)?;
    fs::write(
        tags.join("@tags.yaml"),
        format!(
            "schema: 1\nentries:\n- anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n  fields: {{disabled-actions: ['set-property rust.vis-item.visibility']}}\n",
            method.path, method.fingerprint
        ),
    )?;
    let request = PreviewRequest {
        verb: ActionId::Workspace("rust.move".into()),
        arguments: vec!["control.rs".into()],
        initialization: vec![],
        scope: None,
    };
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let error = project
        .preview(target, &revision, &request, &|| true)
        .expect_err("method grant denied");
    assert!(error.to_string().contains("hidden"), "{error}");
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    fs::remove_file(tags.join("@tags.yaml"))?;
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let ActionPreview::Complete { digest, notes, .. } =
        project.preview(target, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("missing preview"));
    };
    assert!(
        notes
            .iter()
            .any(|s| s.contains("hidden") && s.contains("pub(crate)"))
    );
    project.execute_preview(target, &revision, &request, &digest)?;
    assert!(fs::read_to_string(dir.path().join("a.rs"))?.contains("pub(crate) fn hidden"));
    check_crate(dir.path(), "a.rs")
}

#[test]
fn live_rust_move_requires_consumer_coverage() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_with_conditional_consumers")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_with_conditional_consumers() -> io::Result<()> {
    for (module, manifest, file, caller, expected) in [
        (
            "mod caller { use crate::*; #[cfg(test)] mod engine { pub fn moved(){} } pub fn f(){ engine::moved(); } }",
            "",
            "control.rs",
            "",
            "loses a caller",
        ),
        (
            "#[deny(unused_imports)] mod client { use crate::engine as old; fn f(){old::moved();} #[cfg(test)] fn check(){old::keep();} }",
            "",
            "control.rs",
            "",
            "unused import",
        ),
        (
            "#[cfg(feature=\"extra\")] mod caller;",
            "[features]\nextra=[]",
            "caller.rs",
            "pub fn f(){crate::engine::moved();}",
            "Incomplete Rust coverage",
        ),
        (
            "",
            "[workspace]\nmembers=['other']",
            "other/src/lib.rs",
            "#[cfg(test)] mod tests {pub use app::engine::*;}",
            "glob import",
        ),
    ] {
        let source = format!(
            "pub mod engine {{pub fn moved(){{}} pub fn keep(){{}}}}\npub mod control;\n{module}\n"
        );
        let (dir, project) = crate_project(source.as_bytes())?;
        let root = dir.path();
        let package = fs::read_to_string(root.join("Cargo.toml"))?;
        fs::write(root.join("Cargo.toml"), format!("{package}{manifest}\n"))?;
        if file.starts_with("other/") {
            fs::create_dir_all(root.join("other/src"))?;
            fs::write(
                root.join("other/Cargo.toml"),
                "[package]\nname='other'\nversion='0.1.0'\nedition='2024'\n[dev-dependencies]\napp={package='movement',path='..'}\n",
            )?;
        }
        fs::write(root.join(file), caller)?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let err = project
            .review_workspace_action(
                "a.rs#mod engine/fn moved",
                &revision,
                "rust.move",
                &["control.rs".into()],
                &|| true,
            )
            .expect_err("unverified consumer");
        assert!(err.to_string().contains(expected), "{err}");
        assert_eq!(fs::read_to_string(root.join("a.rs"))?, source);
        assert_eq!(fs::read_to_string(root.join(file))?, caller);
        assert_eq!(fs::read_to_string(root.join("control.rs"))?, "");
    }
    Ok(())
}

#[test]
fn live_rust_move_requires_complete_type_access_evidence() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_type_consumers")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_type_consumers() -> io::Result<()> {
    for (source, destination, selected, reason) in [
        (
            "struct Secret;\nmod control;\nfn consume(){ let _=control::get(); }\n",
            "pub fn get()->super::Secret { super::Secret }\n",
            "struct Secret",
            "inferred Rust type Secret",
        ),
        (
            "mod engine {pub fn moved(){let _=make();} struct Token; type Alias=Token; fn make()->Alias{Token}}\nmod control;\n",
            "",
            "mod engine/fn moved",
            "return type Token",
        ),
        (
            "mod engine {pub struct Model {b:u8} pub type Alias=Model; mod child;}\nmod control;\n",
            "",
            "mod engine/struct Model",
            "child",
        ),
    ] {
        let (dir, project) = crate_project(source.as_bytes())?;
        let root = dir.path();
        fs::write(root.join("control.rs"), destination)?;
        if source.contains("mod child;") {
            fs::create_dir(root.join("engine"))?;
            fs::write(
                root.join("engine/child.rs"),
                "fn make(x:super::Alias) -> super::Alias { super::Alias { ..x } }",
            )?;
            fs::write(root.join(".gitignore"), "engine/child.rs\n")?;
        }
        check_crate(root, "a.rs")?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let error = project
            .review_workspace_action(
                &format!("a.rs#{selected}"),
                &revision,
                "rust.move",
                &["control.rs".into()],
                &|| true,
            )
            .expect_err("lost type access");
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fs::read_to_string(root.join("a.rs"))?, source);
        assert_eq!(fs::read_to_string(root.join("control.rs"))?, destination);
    }
    let source = b"mod engine {pub fn moved(){let _=make();} type Alias=crate::Token; fn make()->Alias{crate::Token}}\npub struct Token;\nmod control;\n";
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#mod engine/fn moved";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let request = PreviewRequest {
        verb: ActionId::Workspace("rust.move".into()),
        arguments: vec!["control.rs".into()],
        initialization: vec![],
        scope: None,
    };
    let ActionPreview::Complete { digest, .. } =
        project.preview(target, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("missing alias preview"));
    };
    project.execute_preview(target, &revision, &request, &digest)?;
    let engine = fs::read_to_string(dir.path().join("a.rs"))?;
    assert!(
        engine.contains("type Alias=crate::Token; pub(crate) fn make"),
        "{engine}"
    );
    assert!(fs::read_to_string(dir.path().join("control.rs"))?.contains("crate::engine::make()"));
    check_crate(dir.path(), "a.rs")
}

#[test]
fn live_rust_move_preserves_patterns_and_rejects_unverified_fields_and_imports() -> io::Result<()> {
    run_live_rust_case(module_path!(), "move_pattern_or_conflict")
}

#[test]
#[ignore = "runs in an isolated child process"]
fn move_pattern_or_conflict() -> io::Result<()> {
    for (source, destination, path, reason) in [
        (
            "mod engine {pub static count:u8=0;}\nmod control;\n",
            "pub fn caller(count:u8)->u8 {count}\n",
            "static count",
            "shadow a static",
        ),
        (
            "#![deny(unused_imports)]\nmod engine {pub fn moved(){}}\nmod control;\nmod client {use crate::engine as old; fn caller(){old::moved();}}\n",
            "",
            "fn moved",
            "unused import",
        ),
        (
            "#![deny(unused_imports)]\nmod engine {pub fn moved(m:Model){m.method();} pub struct Model; use crate::traits::Value as _;}\nmod control;\nmod traits { pub trait Value {fn method(&self);} impl Value for crate::engine::Model {fn method(&self){}} }\n",
            "",
            "fn moved",
            "unused import",
        ),
        (
            "mod engine { pub fn moved(x:Model)->u8 { x.value() } pub struct Model; impl Model { fn value(&self)->u8 { 1 } } }\nmod control;\nmod client { use crate::engine::Model; trait Value { fn value(&self)->u8; } impl Value for Model { fn value(&self)->u8 { 2 } } pub fn run() -> u8 { Model.value() } }\npub fn observed() -> u8 { client::run() }\n",
            "",
            "fn moved",
            "visibility change",
        ),
        (
            "mod engine {pub fn moved(){ let _ = make(); } trait Hidden {} impl Hidden for u8 {} fn make()-> &'static dyn Hidden { &1u8 }}\nmod control;\n",
            "",
            "fn moved",
            "trait Hidden",
        ),
        (
            "mod engine { pub fn moved(){ helper(); } fn helper() {} }\nmod control;\nmod other { pub fn helper() {} }\nmod client { use crate::other::*; use crate::engine::*; pub fn run() { helper(); } }\n",
            "",
            "fn moved",
            "glob import",
        ),
        (
            "mod engine {pub fn moved(){} }\nmod control;\nmod other {pub fn moved(){} }\nmod client { use crate::other::*; use crate::control::*; pub fn run() { moved(); } }\n",
            "",
            "fn moved",
            "glob import",
        ),
        (
            "#![deny(unused_imports)]\nmod engine {pub fn moved(){} }\nmod control;\n",
            "use crate::engine::*; fn run(){ moved(); }\n",
            "fn moved",
            "glob import",
        ),
        (
            "mod engine {pub fn moved(){let _ = Token(7);} pub struct Token(u8);}\nmod control;\n",
            "",
            "fn moved",
            "tuple constructor",
        ),
        (
            "mod engine {pub struct Model {pub a:u32,b:u32} pub fn update(x:Model)->Model { Model{a:1,..x} }}\nmod control;\n",
            "",
            "struct Model",
            "struct update access",
        ),
        (
            "mod engine {pub struct Model {pub a:u32,b:u32} type Alias=Model; pub fn update(x:Alias)->Alias { Alias{a:1,..x} }}\nmod control;\n",
            "",
            "struct Model",
            "struct update access",
        ),
        (
            "#![deny(unused_imports)]\nmod engine {pub fn moved(){helper();} use crate::*;} fn helper(){}\nmod control;\n",
            "",
            "fn moved",
            "glob import",
        ),
        (
            "mod engine {pub fn moved(){ accept(&[]); } struct Token; fn accept(_: &[Token]){} }\nmod control;\n",
            "",
            "fn moved",
            "parameter type Token",
        ),
        (
            "mod engine {pub fn moved(){let _ = SECRET;} struct Token; const SECRET: Token = Token; }\nmod control;\n",
            "",
            "fn moved",
            "dependency type Token",
        ),
        (
            "mod engine {pub fn moved(x: Model) -> Model { Model{a:1,..x} } pub struct Model {pub a:u32,b:u32} }\nmod control;\n",
            "",
            "fn moved",
            "field access",
        ),
        (
            "mod engine { #[derive(Print)] pub struct Item; use std::fmt::Debug as Print; }\nmod control;\n",
            "",
            "struct Item",
            "macro",
        ),
        (
            "mod engine { pub fn moved() -> u32 { make().0 } pub struct Token(u32); pub fn make() -> Token { Token(7) } }\nmod control;\n",
            "",
            "fn moved",
            "field access",
        ),
        (
            "mod engine { pub fn moved(x: Model) -> u32 { let Model { state } = x; state } pub struct Model {state:u32} }\nmod control;\n",
            "",
            "fn moved",
            "field access",
        ),
        (
            "mod engine { pub fn moved() { let _ = make(); } struct Token; fn make() -> Token { Token } }\nmod control;\n",
            "",
            "fn moved",
            "return type Token",
        ),
        (
            "mod engine { pub fn moved() {} } pub fn caller() { engine::moved(); }\n#[cfg(test)] mod control;\n",
            "",
            "fn moved",
            "conditional",
        ),
        (
            "mod engine { pub fn café() {} }\nmod control;\n",
            "pub fn cafe\u{301}() {}\n",
            "fn café",
            "café",
        ),
        (
            "mod engine { pub struct Token(u32); impl Token { pub fn number(&self) -> u32 { self.0 } } }\nmod control;\n",
            "",
            "struct Token",
            "tuple field",
        ),
        (
            "mod engine { pub fn moved() {} } mod other { pub fn moved() {} }\nmod control;\n",
            "use crate::other::moved;\n",
            "fn moved",
            "moved",
        ),
    ] {
        let (dir, project) = crate_project(source.as_bytes())?;
        fs::write(dir.path().join("control.rs"), destination)?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let error = project
            .review_workspace_action(
                &format!("a.rs#mod engine/{path}"),
                &revision,
                "rust.move",
                &["control.rs".into()],
                &|| true,
            )
            .expect_err("unsafe move");
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fs::read_to_string(dir.path().join("a.rs"))?, source);
        assert_eq!(
            fs::read_to_string(dir.path().join("control.rs"))?,
            destination
        );
    }
    let simple = |remaining: &str| {
        format!(
            "#![deny(unused_imports)]\nmod engine {{pub fn moved(){{ helper(); }} use crate::helper; {remaining} }} fn helper(){{}}\nmod control;\n"
        )
    };
    for (source, target, import, retained, call) in [
        (simple(""), "a.rs#mod engine/fn moved", "use crate::helper;", false, "crate::helper();"),
        (simple("fn keep(){ helper(); }"), "a.rs#mod engine/fn moved", "use crate::helper;", true, "crate::helper();"),
        (
            "#![deny(unused_imports)]\nmod engine {pub mod sub {pub fn moved(){helper();} use super::helper;} fn helper(){}}\nmod control;\n".into(),
            "a.rs#mod engine/mod sub/fn moved",
            "use super::helper;",
            false,
            "crate::engine::helper();",
        ),
    ] {
        let (dir, mut project) = crate_project(source.as_bytes())?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let request = PreviewRequest {
            verb: ActionId::Workspace("rust.move".into()),
            arguments: vec!["control.rs".into()],
            initialization: vec![],
            scope: None,
        };
        let ActionPreview::Complete { digest, .. } =
            project.preview(target, &revision, &request, &|| true)?
        else {
            return Err(io::Error::other("missing import preview"));
        };
        project.execute_preview(target, &revision, &request, &digest)?;
        assert_eq!(
            fs::read_to_string(dir.path().join("a.rs"))?.contains(import),
            retained
        );
        assert!(fs::read_to_string(dir.path().join("control.rs"))?.contains(call));
        check_crate(dir.path(), "a.rs")?;
    }
    let source = b"mod engine { pub fn moved() -> bool { if let ZERO = 7 { true } else { false } } const ZERO: u32 = 0; }\nmod control;\n";
    let (dir, mut project) = crate_project(source)?;
    let target = "a.rs#mod engine/fn moved";
    let (_, revision) = project.agent_outline("a.rs", source, &|| true)?;
    let request = PreviewRequest {
        verb: ActionId::Workspace("rust.move".into()),
        arguments: vec!["control.rs".into()],
        initialization: vec![],
        scope: None,
    };
    let ActionPreview::Complete { digest, .. } =
        project.preview(target, &revision, &request, &|| true)?
    else {
        return Err(io::Error::other("missing pattern preview"));
    };
    project.execute_preview(target, &revision, &request, &digest)?;
    let moved = fs::read_to_string(dir.path().join("control.rs"))?;
    assert!(moved.contains("if let crate::engine::ZERO = 7"), "{moved}");
    check_crate(dir.path(), "a.rs")
}
