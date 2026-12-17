use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ardent_core::outline;
use ardent_core::tags::ValueType;

use super::*;

struct RenameResolver(Arc<RenameProvider>);

pub(crate) fn rename_registration(provider: Arc<RenameProvider>) -> WorkspaceRegistration {
    WorkspaceRegistration {
        id: "fixture.rename".into(),
        resolver: Arc::new(RenameResolver(provider.clone())),
        provider,
    }
}

pub(crate) struct RenameProvider {
    pub(crate) verify: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    extra: Option<SourceReplacement>,
    calls: AtomicUsize,
    withdrawn: AtomicBool,
    projected: bool,
}

impl Default for RenameProvider {
    fn default() -> Self {
        Self {
            verify: Default::default(),
            calls: AtomicUsize::new(0),
            withdrawn: AtomicBool::new(false),
            projected: true,
            extra: None,
        }
    }
}

impl RenameProvider {
    pub(crate) fn with_extra(extra: SourceReplacement) -> Self {
        Self {
            extra: Some(extra),
            ..Self::default()
        }
    }

    pub(crate) fn disk_only() -> Self {
        Self {
            projected: false,
            ..Default::default()
        }
    }

    pub(crate) fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    pub(crate) fn withdraw(&self) {
        self.withdrawn.store(true, Ordering::Relaxed);
    }
}

impl WorkspaceProvider for RenameProvider {
    fn parameters(&self) -> Vec<ActionParameter> {
        vec![ActionParameter {
            name: "new-name".into(),
            required: true,
            description: None,
            value_type: ValueType::String,
            allowed_values: None,
            constraint: None,
        }]
    }

    fn result(&self) -> &str {
        "Renamed declaration"
    }

    fn supports(&self, node: &Node, _active: &dyn Fn() -> bool) -> bool {
        !self.withdrawn.load(Ordering::Relaxed)
            && node.type_tag == "rust.fn"
            && node.path.ends_with("#impl Engine/fn reset")
    }

    fn supports_projection(&self) -> bool {
        self.projected
    }

    fn prepare(
        &self,
        _snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        scope: &WorkspaceScope,
        _active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        let [FieldValue::Text(name)] = arguments else {
            return Err(io::Error::other("expected a string new-name"));
        };
        let parent =
            outline::parent_path(&node.path).ok_or_else(|| io::Error::other("missing impl"))?;
        let mut replacements = scope.replacements.clone();
        replacements.extend(self.extra.clone());
        Ok(ProviderEdit {
            moves: vec![],
            result_path: format!("{parent}/fn {name}"),
            replacements,
        })
    }
}

impl WorkspaceResolver for RenameResolver {
    fn fresh_reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<WorkspaceScope>> {
        let Some(verify) = self.0.verify.get() else {
            return Ok(None);
        };
        let scope = self.resolve_write_scope(snapshot, node, arguments, active)?;
        verify();
        Ok(Some(scope))
    }

    fn revision(&self, _: &BTreeMap<String, String>, _: &dyn Fn() -> bool) -> io::Result<String> {
        Ok("fixture-1".into())
    }

    fn supports_projection(&self) -> bool {
        true
    }

    fn resolve_write_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceScope> {
        let [FieldValue::Text(name)] = arguments else {
            return Err(io::Error::other("expected a string new-name"));
        };
        let file = super::super::source_file(&node.path);
        let source = snapshot.source(&file)?;
        let declaration = source
            .get(node.range.clone())
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .and_then(|method| method.find("fn reset"))
            .ok_or_else(|| io::Error::other("missing fixture declaration"))?;
        let start = node.range.start + declaration + "fn ".len();
        let change = |file: &str, start| SourceReplacement {
            file: file.into(),
            range: start..start + "reset".len(),
            old: "reset".into(),
            new: name.clone(),
        };
        let mut replacements = vec![change(&file, start)];
        for path in snapshot
            .files()
            .keys()
            .filter(|path| path.ends_with(".rs") || path.ends_with(".txt"))
        {
            if !active() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Rename cancelled",
                ));
            }
            let bytes = snapshot.source(path)?;
            if let Ok(text) = std::str::from_utf8(&bytes) {
                for (offset, _) in text.match_indices("Engine::reset(") {
                    let preceding = text[..offset].chars().next_back();
                    if !preceding.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | ':')) {
                        replacements.push(change(path, offset + "Engine::".len()));
                    }
                }
            }
        }
        Ok(WorkspaceScope {
            transfer: Default::default(),
            semantic_digest: None,
            notes: vec![],
            replacements,
            moves: vec![],
        })
    }
}

const SOURCE: &str = "impl Engine { fn reset(&self) {} }";
const CALLER: &str = "Engine::reset(); Timer::reset(); OtherEngine::reset();";
const TARGET: &str = "engine.rs#impl Engine/fn reset";

fn declaration() -> Node {
    Node {
        path: TARGET.into(),
        label: "fn reset".into(),
        kind: "fn".into(),
        named_sibling: None,
        type_tag: "rust.fn".into(),
        range: 14..32,
        fingerprint: String::new(),
    }
}

fn fixture() -> io::Result<(tempfile::TempDir, Project)> {
    let dir = tempfile::tempdir()?;
    fs::create_dir(dir.path().join(".ardent"))?;
    fs::write(
        dir.path().join(".ardent/config.yaml"),
        "schema: 1\nexclude: [vendor/]\n",
    )?;
    fs::write(dir.path().join("engine.rs"), SOURCE)?;
    fs::write(dir.path().join("caller.txt"), CALLER)?;
    fs::create_dir(dir.path().join("vendor"))?;
    fs::write(dir.path().join("vendor/caller.txt"), CALLER)?;
    let project = Project::new(dir.path());
    Ok((dir, project))
}

#[test]
fn rename_projects_only_resolved_calls_without_touching_disk() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let provider = Arc::new(RenameProvider::default());
    let action = rename_registration(provider.clone());
    let mut snapshot =
        WorkspaceSnapshot::for_resolver(&project, action.resolver.as_ref(), &|| true)?;
    let args = [FieldValue::Text("restart".into())];
    let prepared = snapshot.prepare(&action, &declaration(), &args, &|| true)?;
    assert_eq!(prepared.files.len(), 2);
    assert_eq!(prepared.result_path, "engine.rs#impl Engine/fn restart");
    assert_eq!(
        prepared.files["caller.txt"].after,
        b"Engine::restart(); Timer::reset(); OtherEngine::reset();"
    );
    assert_eq!(fs::read(dir.path().join("engine.rs"))?, SOURCE.as_bytes());
    assert_eq!(fs::read(dir.path().join("caller.txt"))?, CALLER.as_bytes());

    snapshot.project(
        "caller.txt",
        b"Engine::reset(); Engine::reset(); Timer::reset();".to_vec(),
    )?;
    let projected = snapshot.prepare(&action, &declaration(), &args, &|| true)?;
    assert_eq!(projected.replacements.len(), 3);
    assert_eq!(provider.calls(), 2);
    Ok(())
}

#[test]
fn a_module_move_checks_both_names_and_every_directory_entry() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let root = dir.path();
    let moves = [ReviewedMove {
        from: "old".into(),
        to: "new".into(),
    }];
    fs::create_dir_all(root.join("old/empty"))?;
    fs::write(root.join("old/child.rs"), "pub fn example() {}")?;
    fs::write(root.join(".gitignore"), "/new/child.rs\n")?;
    let snapshot = WorkspaceSnapshot::capture(&project, "fixture", &|| true)?;
    let (directories, _) =
        super::super::workspace_publish::review_moves(root, &moves, snapshot.files(), &|| true)?;
    let error = snapshot
        .verify_move_policy(&moves, &directories, &|| true)
        .expect_err("ignored destination child");
    assert!(error.to_string().contains("new/child.rs"), "{error}");
    fs::write(root.join(".gitignore"), "/old/empty/\n")?;
    let error = snapshot
        .verify_move_policy(&moves, &directories, &|| true)
        .expect_err("ignored source directory");
    assert!(error.to_string().contains("old/empty"), "{error}");
    fs::write(root.join(".gitignore"), "")?;
    snapshot.verify_move_policy(&moves, &directories, &|| true)?;
    let unrelated = [ReviewedMove {
        from: "other".into(),
        to: "new".into(),
    }];
    assert!(verify_moves(&unrelated, &moves).is_err());
    let child = ReviewedMove {
        from: "old/empty".into(),
        to: "old/renamed".into(),
    };
    fs::write(root.join(".gitignore"), "/old/\n")?;
    let error = snapshot
        .verify_move_policy(&[child], &directories, &|| true)
        .expect_err("ignored ancestor of an empty directory");
    assert!(error.to_string().contains("old"), "{error}");

    let file = ReviewedMove {
        from: "old.rs".into(),
        to: "new.rs".into(),
    };
    let allowed = [moves[0].clone(), file.clone()];
    verify_moves(&[file, moves[0].clone()], &allowed)?;

    Ok(())
}

#[test]
fn a_rename_must_match_every_independently_resolved_write() -> io::Result<()> {
    let (_dir, project) = fixture()?;
    let provider = Arc::new(RenameProvider::default());
    let action = rename_registration(provider.clone());
    let snapshot = WorkspaceSnapshot::for_resolver(&project, action.resolver.as_ref(), &|| true)?;
    let arguments = [FieldValue::Text("restart".into())];
    let node = declaration();
    let scope = action
        .resolver
        .resolve_write_scope(&snapshot, &node, &arguments, &|| true)?;
    let proposed = || provider.prepare(&snapshot, &node, &arguments, &scope, &|| true);

    let mut omitted = proposed()?;
    omitted.replacements.retain(|r| r.file != "caller.txt");
    let rejected = snapshot
        .validate(omitted, &scope, &|| true)
        .expect_err("missing reference");
    assert!(rejected.to_string().contains("caller.txt"));

    let mut conflicting = scope.clone();
    let mut duplicate = conflicting.replacements[0].clone();
    duplicate.new = "unrequested".into();
    conflicting.replacements.insert(0, duplicate);
    let rejected = snapshot
        .validate(proposed()?, &conflicting, &|| true)
        .expect_err("conflicting grant");
    assert!(rejected.to_string().contains("Conflicting action grants"));

    let mut changed = proposed()?;
    for r in &mut changed.replacements {
        r.new = "unrequested".into();
    }
    assert!(snapshot.validate(changed, &scope, &|| true).is_err());
    Ok(())
}

#[test]
fn large_binary_inputs_are_hashed_without_loading_them_as_source_text() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let binary = fs::File::create(dir.path().join("grammar.wasm"))?;
    binary.set_len(MAX_SOURCE_BYTES as u64 + 1)?;
    drop(binary);
    let provider = Arc::new(RenameProvider::default());
    let action = rename_registration(provider.clone());
    let snapshot = WorkspaceSnapshot::for_resolver(&project, action.resolver.as_ref(), &|| true)?;
    assert!(snapshot.files().contains_key("grammar.wasm"));
    let edit = snapshot.prepare(
        &action,
        &declaration(),
        &[FieldValue::Text("restart".into())],
        &|| true,
    )?;
    assert_eq!(edit.files.len(), 2);
    fs::write(dir.path().join("caller.txt"), "a concurrent change")?;
    assert!(snapshot.source("caller.txt").is_err());
    Ok(())
}

#[test]
fn an_incomplete_inventory_cannot_be_used_to_resolve_callers() -> io::Result<()> {
    let (dir, project) = fixture()?;
    fs::create_dir_all(dir.path().join("sub/.gitignore"))?;
    fs::write(dir.path().join("sub/caller.rs"), CALLER)?;
    assert!(WorkspaceSnapshot::capture(&project, "first", &|| true).is_err());
    Ok(())
}

#[test]
fn rechecks_membership_previously_unedited_sources_and_resolver_settings() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let capture = |revision: &str| WorkspaceSnapshot::capture(&project, revision, &|| true);
    fs::write(dir.path().join("other.rs"), "fn main() {}")?;
    let approved = capture("first")?.revisions();
    assert_ne!(approved, capture("new resolver settings")?.revisions());
    fs::write(dir.path().join("new.rs"), "Engine::reset();")?;
    assert_ne!(approved, capture("first")?.revisions());
    fs::remove_file(dir.path().join("new.rs"))?;
    assert_eq!(approved, capture("first")?.revisions());
    fs::write(dir.path().join("other.rs"), "Engine::reset();")?;
    assert_ne!(approved, capture("first")?.revisions());
    Ok(())
}

#[test]
fn rejects_an_entire_edit_for_ineligible_paths_and_invalid_ranges() -> io::Result<()> {
    let (_dir, project) = fixture()?;
    let snapshot = WorkspaceSnapshot::capture(&project, "first", &|| true)?;
    let replace = |file: &str, range: Range<usize>, old: &str| SourceReplacement {
        file: file.into(),
        range,
        old: old.into(),
        new: "changed".into(),
    };
    for extra in [
        replace("vendor/caller.txt", 0..6, "Engine"),
        replace("../file", 0..0, ""),
        replace(".ardent/config.yaml", 0..0, ""),
        replace("caller.txt", 1..4, "ngi"),
        replace("caller.txt", 0..0, ""),
        replace("caller.txt", 6..usize::MAX, ":"),
        replace("caller.txt", 7..8, "?"),
    ] {
        let edit = ProviderEdit {
            moves: vec![],
            result_path: TARGET.into(),
            replacements: vec![replace("caller.txt", 0..6, "Engine"), extra],
        };
        let scope = WorkspaceScope {
            transfer: Default::default(),
            semantic_digest: None,
            notes: vec![],
            replacements: edit.replacements.clone(),
            moves: vec![],
        };
        assert!(snapshot.validate(edit, &scope, &|| true).is_err());
    }
    Ok(())
}

#[test]
fn projection_checks_cancellation_while_grouping_edits() -> io::Result<()> {
    let (_dir, project) = fixture()?;
    let snapshot = WorkspaceSnapshot::capture(&project, "first", &|| true)?;
    let replacement = SourceReplacement {
        file: "caller.txt".into(),
        range: 0..6,
        old: "Engine".into(),
        new: "changed".into(),
    };
    let edit = ProviderEdit {
        moves: vec![],
        result_path: TARGET.into(),
        replacements: vec![replacement.clone(), replacement],
    };
    let calls = AtomicUsize::new(0);
    let result = snapshot.validate(edit, &WorkspaceScope::default(), &|| {
        calls.fetch_add(1, Ordering::Relaxed) == 0
    });
    assert!(result.is_err_and(|e| e.kind() == io::ErrorKind::Interrupted));
    Ok(())
}
