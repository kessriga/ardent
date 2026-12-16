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
    let selected = project.select(target, Some(&revision), Some(&|| true))?;
    let mut review = selected.prepare_workspace(
        &project,
        target,
        "rust.move",
        &[parent.into()],
        &Default::default(),
        &|| true,
    )?;
    let substitutions = mem::take(&mut review.request.edit.substitutions);
    let rejected =
        selected.commit_workspace(&project, &review.request, &mut Default::default(), &|| true);
    assert!(rejected.is_err_and(|e| e.to_string().contains("without changing the outline")));
    assert_eq!(fs::read(dir.path().join("a.rs"))?, source);
    review.request.edit.substitutions = substitutions;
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
    let selected = project.select(target, Some(&revision), Some(&|| true))?;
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
    let selected = project.select(target, Some(&revision), Some(&|| true))?;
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
