use ardent_core::actions::{PropertyBinding, ReviewedMove};

use super::*;

#[test]
fn live_rust_rename_updates_qualified_module_paths_and_record_shorthand() -> io::Result<()> {
    run_live_rust_case(module_path!(), "rename_named_rust_declarations")
}

#[test]
#[ignore = "runs in a child process with isolated user settings"]
fn rename_named_rust_declarations() -> io::Result<()> {
    let source = "pub mod garden { pub const SUN: u8 = 5; }\n\
                  pub const LIGHT: u8 = garden::SUN;\n\
                  pub struct Petal { pub shade: u8 }\n\
                  pub fn make(shade: u8) -> Petal { Petal { shade } }\n\
                  pub fn from_revised(revised: u8) -> Petal { Petal { shade: revised } }\n";

    for (node, expected) in [
        ("mod garden", source.replace("garden", "revised")),
        (
            "struct Petal/shade",
            source
                .replace("pub shade:", "pub revised:")
                .replace("Petal { shade }", "Petal { revised: shade }")
                .replace("Petal { shade: revised }", "Petal { revised }"),
        ),
        (
            "fn make/params/shade",
            source
                .replace("make(shade:", "make(revised:")
                .replace("Petal { shade }", "Petal { shade: revised }"),
        ),
    ] {
        let (dir, project) = library(source)?;
        let root = dir.path();
        let target = format!("a.rs#{node}");
        let plan: Plan = serde_json::from_value(json!({"steps":[rename_step(&target)]}))?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
        let reviewed = plan
            .review(&project, &mut revisions, &|| true)
            .map_err(|error| io::Error::other(format!("{target}: {error}")))?;
        assert_eq!(fs::read_to_string(root.join("a.rs"))?, source, "{target}");
        reviewed.execute(&project, revisions, &|| true, &|_, _| {})?;
        assert_eq!(fs::read_to_string(root.join("a.rs"))?, expected, "{target}");
    }
    Ok(())
}

fn library(source: &str) -> io::Result<(tempfile::TempDir, Project)> {
    let (dir, project) = rust_project(source.as_bytes())?;
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname='petals'\nversion='0.1.0'\nedition='2024'\n[lib]\npath='a.rs'\n",
    )?;
    Ok((dir, project))
}

fn rename_step(target: &str) -> Value {
    json!({
        "reason":"Rename the selected symbol", "verb":"rust.rename",
        "target":{"node_path":target}, "arguments":["revised"]
    })
}

#[test]
fn live_rust_external_module_rename_previews_and_applies_moves() -> io::Result<()> {
    run_live_rust_case(module_path!(), "rename_external_module")
}

#[test]
#[ignore = "runs in a child process with isolated user settings"]
fn rename_external_module() -> io::Result<()> {
    let source = "pub mod garden;\npub const LIGHT: u8 = garden::SUN;\n";
    let target = "a.rs#mod garden";
    for (from, to, suffix) in [
        ("garden.rs", "revised.rs", ""),
        ("garden", "revised", "/mod.rs"),
    ] {
        let (dir, project) = library(source)?;
        let root = dir.path();
        let contents = if suffix.is_empty() {
            "pub const SUN: u8 = 5;\n"
        } else {
            fs::create_dir(root.join(from))?;
            fs::write(root.join("garden/sky.rs"), "pub const BLUE: u8 = 3;\n")?;
            "pub mod sky;\npub const SUN: u8 = sky::BLUE;\n"
        };
        fs::write(root.join(format!("{from}{suffix}")), contents)?;
        let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
        if suffix.is_empty() {
            let dependent: Plan = serde_json::from_value(json!({"steps":[rename_step(target), {
                "reason":"Edit the old source path", "verb":"set-property",
                "target":{"node_path":"garden.rs#const SUN"}, "arguments":["name","light"]
            }]}))?;
            let error = dependent
                .review(&project, &mut revisions, &|| true)
                .expect_err("old source path");
            assert!(error.to_string().contains("preceding file move"), "{error}");
            let transfer: Plan = serde_json::from_value(json!({"steps":[rename_step(target), {
                "reason":"Move a heading", "verb":"move-node",
                "target":{"node_path":"notes.md#A/One"}, "arguments":["into","other.md#B"]
            }]}))?;
            let error = transfer
                .review(&project, &mut revisions, &|| true)
                .expect_err("transfer cannot project the renamed file inventory");
            assert!(error.to_string().contains("preceding file move"), "{error}");
        }
        let plan: Plan = serde_json::from_value(json!({"steps":[rename_step(target)]}))?;
        let reviewed = plan.review(&project, &mut revisions, &|| true)?;
        let steps = reviewed.review_steps();
        let [step] = steps.as_slice() else {
            return Err(io::Error::other("expected one step"));
        };
        assert_eq!(step.summary, "@rust.rename");
        assert_eq!(
            step.details,
            [format!("target: {target}"), "action: @rust.rename".into()]
        );
        assert_eq!(
            step.moves,
            [ReviewedMove {
                from: from.into(),
                to: to.into()
            }]
        );
        assert_eq!(step.replacements.len(), 2);
        for edit in &step.replacements {
            assert_eq!(edit.file, "a.rs");
            assert_eq!(edit.old.as_bytes(), b"garden");
            assert_eq!(edit.new.as_bytes(), b"revised");
        }
        assert_eq!(fs::read_to_string(root.join("a.rs"))?, source);
        assert_eq!(
            fs::read_to_string(root.join(format!("{from}{suffix}")))?,
            contents
        );
        assert!(!root.join(to).try_exists()?);
        reviewed.execute(&project, revisions, &|| true, &|_, _| {})?;
        assert_eq!(
            fs::read_to_string(root.join("a.rs"))?,
            source.replace("garden", "revised")
        );
        assert!(!root.join(from).try_exists()?);
        assert_eq!(
            fs::read_to_string(root.join(format!("{to}{suffix}")))?,
            contents
        );
        if !suffix.is_empty() {
            assert_eq!(
                fs::read_to_string(root.join("revised/sky.rs"))?,
                "pub const BLUE: u8 = 3;\n"
            );
        }
    }
    Ok(())
}

#[test]
fn review_after_a_directory_move_checks_targets_siblings_and_reference_arguments() -> io::Result<()>
{
    let moves = [ReviewedMove {
        from: "old".into(),
        to: "new".into(),
    }];
    let step = |verb: &str, args: &[&str]| {
        serde_json::from_value::<Step>(json!({
            "reason":"Check projected paths", "verb":verb, "target":{"node_path":"a.rs"}, "arguments":args
        }))
    };
    let independent = step("set-property", &["name", "next"])?;
    for directory in ["old", "new"] {
        let path = format!("{directory}/child.rs#fn sample");
        assert!(independent.check_moved_paths(&path, &moves).is_err());
        let sibling = step("move-node", &["before", &path])?;
        assert!(sibling.check_moved_paths("a.rs", &moves).is_err());
        let reference = format!("@[{path}]");
        let mut create = step("create-node", &["rust.field"])?;
        create.initialization.push(PropertyBinding {
            owner: ".".into(),
            declaration: "review.source".into(),
            value: reference,
        });
        assert!(create.check_moved_paths("a.rs", &moves).is_err());
    }
    independent.check_moved_paths("older/child.rs#fn sample", &moves)?;
    assert!(
        step("rust.rename", &["next"])?
            .check_moved_paths("a.rs", &moves)
            .is_err()
    );
    Ok(())
}

#[test]
fn live_rust_sync_recovers_between_a_module_file_and_directory_move() -> io::Result<()> {
    run_live_rust_case(module_path!(), "resume_between_module_moves")
}

#[test]
#[ignore = "runs in a child process with isolated user settings"]
fn resume_between_module_moves() -> io::Result<()> {
    let source = "pub mod garden;\npub use garden::child::SUN;\n";
    let module = "pub mod child;\npub fn sun() -> u8 { crate::garden::child::SUN }\n";
    let child = "pub const SUN: u8 = 5;\npub fn sample() -> u8 { crate::garden::sun() }\n";
    let (dir, project) = library(source)?;
    let root = dir.path();
    fs::create_dir(root.join("garden"))?;
    fs::write(root.join("garden.rs"), module)?;
    fs::write(root.join("garden/child.rs"), child)?;

    let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
    let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
    let plan: Plan = serde_json::from_value(json!({"steps":[rename_step("a.rs#mod garden")]}))?;
    let reviewed = plan.review(&project, &mut revisions, &|| true)?;
    let steps = reviewed.review_steps();
    let [first, second] = steps[0].moves.as_slice() else {
        return Err(io::Error::other(format!(
            "expected two module moves, got {:?}",
            steps[0].moves
        )));
    };
    let expected = [("garden.rs", "revised.rs"), ("garden", "revised")];
    for m in [first, second] {
        assert!(
            expected.contains(&(m.from.as_str(), m.to.as_str())),
            "{m:?}"
        );
    }
    let first_destination = root.join(&first.to);
    reviewed
        .execute(
            &project,
            revisions,
            &|| !first_destination.exists(),
            &|_, _| {},
        )
        .expect_err("interrupt as soon as the first move reaches disk");
    assert!(!root.join(&first.from).try_exists()?);
    assert!(first_destination.try_exists()?);
    assert!(root.join(&second.from).try_exists()?);
    assert!(!root.join(&second.to).try_exists()?);
    assert!(root.join(RECEIPT).is_file());
    let declaration = root.join("a.rs");
    assert_eq!(
        fs::read_to_string(&declaration)?,
        source.replace("garden", "revised")
    );
    let written = fs::metadata(&declaration)?.modified()?;
    drop(project);

    let restarted = Project::new(root);
    run_sync(&restarted)?;
    assert!(!root.join(RECEIPT).exists());
    for (from, to) in expected {
        assert!(!root.join(from).try_exists()?);
        assert!(root.join(to).try_exists()?);
    }
    for (path, before) in [
        ("a.rs", source),
        ("revised.rs", module),
        ("revised/child.rs", child),
    ] {
        assert_eq!(
            fs::read_to_string(root.join(path))?,
            before.replace("garden", "revised"),
            "{path}"
        );
    }
    assert_eq!(fs::metadata(declaration)?.modified()?, written);
    Ok(())
}

#[test]
fn live_rust_checks_parameter_bindings_and_raw_identifier_spellings() -> io::Result<()> {
    run_live_rust_case(module_path!(), "rename_rust_bindings")
}

#[test]
#[ignore = "runs in a child process with isolated user settings"]
fn rename_rust_bindings() -> io::Result<()> {
    let source = r#"pub struct P;
pub trait Tick { fn r#tick(&self); }
impl Tick for P { fn tick(&self) {} }
pub fn invoke() { P.tick(); }
pub fn sum(x: i32) -> i32 { let n = 1; x + n }
pub fn captured(n: i32) -> i32 { macro_rules! read_n { () => { n } } read_n!() }
pub fn bulletin(n: usize) -> String { macro_rules! msg { () => { std::format!("{:>n$}", 2) } } msg!() }
pub fn clean(n: i32) -> i32 { macro_rules! add { ($n:expr) => { $n + 1 } } add!(n) }
pub fn consume(x: i32) -> i32 { let _ = { let n = 0; n }; x }
pub fn display(x: usize) -> String { format!("{x}") }
"#;
    let (dir, project) = library(source)?;
    let path = dir.path().join("a.rs");
    let (_, revision) = project.agent_outline("a.rs", source.as_bytes(), &|| true)?;
    for (node, name, reason) in [
        ("fn sum/params/x", "n", "which binding"),
        ("fn captured/params/n", "v", "local macro"),
        ("fn bulletin/params/n", "v", "local macro"),
    ] {
        let target = format!("a.rs#{node}");
        let mut step = rename_step(&target);
        step["arguments"] = json!([name]);
        let plan: Plan = serde_json::from_value(json!({"steps":[step]}))?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision.clone())]);
        let error = plan
            .review(&project, &mut revisions, &|| true)
            .expect_err("unsafe parameter rename");
        assert!(error.to_string().contains(reason), "{error}");
        assert_eq!(fs::read_to_string(&path)?, source);
    }
    let mut before = source.to_owned();
    for (node, name, expected) in [
        (
            "fn clean/params/n",
            "number",
            vec![("clean(n:", "clean(number:"), ("add!(n)", "add!(number)")],
        ),
        (
            "fn consume/params/x",
            "n",
            vec![("consume(x:", "consume(n:"), ("n }; x", "n }; n")],
        ),
        (
            "fn display/params/x",
            "r#fresh",
            vec![("display(x:", "display(r#fresh:"), ("{x}", "{fresh}")],
        ),
        (
            "impl Tick for P/fn tick",
            "r#fresh",
            vec![("r#tick(", "tick("), ("tick(", "r#fresh(")],
        ),
    ] {
        let (_, revision) = project.agent_outline("a.rs", before.as_bytes(), &|| true)?;
        let mut revisions = BTreeMap::from([("a.rs".into(), revision)]);
        let mut step = rename_step(&format!("a.rs#{node}"));
        step["arguments"] = json!([name]);
        let plan: Plan = serde_json::from_value(json!({"steps":[step]}))?;
        let reviewed = plan
            .review(&project, &mut revisions, &|| true)
            .map_err(|error| io::Error::other(format!("{node}: {error}")))?;
        reviewed.execute(&project, revisions, &|| true, &|_, _| {})?;
        for (old, new) in expected {
            before = before.replace(old, new);
        }
        assert_eq!(fs::read_to_string(&path)?, before, "{node}");
    }
    Ok(())
}
