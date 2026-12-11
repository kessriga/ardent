use std::fs;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ardent_core::outline;
use ardent_core::tags::ValueType;

use super::*;

pub(crate) struct RenameProvider {
    owners: Vec<String>,
    calls: AtomicUsize,
    withdrawn: AtomicBool,
    projected: bool,
}

impl Default for RenameProvider {
    fn default() -> Self {
        Self {
            owners: vec!["rust.fn".into()],
            calls: AtomicUsize::new(0),
            withdrawn: AtomicBool::new(false),
            projected: true,
        }
    }
}

impl RenameProvider {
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
    fn id(&self) -> &str {
        "rust.rename"
    }

    fn owners(&self) -> &[String] {
        &self.owners
    }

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

    fn supports(&self, node: &Node) -> bool {
        !self.withdrawn.load(Ordering::Relaxed)
            && node.type_tag == "rust.fn"
            && node.path.ends_with("#impl Engine/fn reset")
    }

    fn resolver_revision(&self) -> io::Result<String> {
        Ok("fixture-1".into())
    }

    fn supports_projection(&self) -> bool {
        self.projected
    }

    fn prepare(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit> {
        self.calls.fetch_add(1, Ordering::Relaxed);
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
                    replacements.push(change(path, offset + "Engine::".len()));
                }
            }
        }
        let parent =
            outline::parent_path(&node.path).ok_or_else(|| io::Error::other("missing impl"))?;
        Ok(ProviderEdit {
            result_path: format!("{parent}/fn {name}"),
            replacements,
        })
    }
}

const SOURCE: &str = "impl Engine { fn reset(&self) {} }";
const CALLER: &str = "Engine::reset(); Timer::reset();";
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
    let provider = RenameProvider::default();
    let mut snapshot =
        WorkspaceSnapshot::capture(&project, &provider.resolver_revision()?, &|| true)?;
    let args = [FieldValue::Text("restart".into())];
    let prepared = snapshot.validate(
        provider.prepare(&snapshot, &declaration(), &args, &|| true)?,
        &|| true,
    )?;
    assert_eq!(prepared.files.len(), 2);
    assert_eq!(prepared.result_path, "engine.rs#impl Engine/fn restart");
    assert_eq!(
        prepared.files["caller.txt"].after,
        b"Engine::restart(); Timer::reset();"
    );
    assert_eq!(fs::read(dir.path().join("engine.rs"))?, SOURCE.as_bytes());
    assert_eq!(fs::read(dir.path().join("caller.txt"))?, CALLER.as_bytes());

    snapshot.project(
        "caller.txt",
        b"Engine::reset(); Engine::reset(); Timer::reset();".to_vec(),
    )?;
    let projected = snapshot.validate(
        provider.prepare(&snapshot, &declaration(), &args, &|| true)?,
        &|| true,
    )?;
    assert_eq!(projected.replacements.len(), 3);
    assert_eq!(provider.calls(), 2);
    Ok(())
}

#[test]
fn large_binary_inputs_are_hashed_without_loading_them_as_source_text() -> io::Result<()> {
    let (dir, project) = fixture()?;
    let binary = fs::File::create(dir.path().join("grammar.wasm"))?;
    binary.set_len(MAX_SOURCE_BYTES as u64 + 1)?;
    drop(binary);
    let provider = RenameProvider::default();
    let snapshot = WorkspaceSnapshot::capture(&project, &provider.resolver_revision()?, &|| true)?;
    assert!(snapshot.files().contains_key("grammar.wasm"));
    let edit = snapshot.validate(
        provider.prepare(
            &snapshot,
            &declaration(),
            &[FieldValue::Text("restart".into())],
            &|| true,
        )?,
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
            result_path: TARGET.into(),
            replacements: vec![replace("caller.txt", 0..6, "Engine"), extra],
        };
        assert!(snapshot.validate(edit, &|| true).is_err());
    }
    Ok(())
}
