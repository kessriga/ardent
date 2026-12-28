use std::fs;
use std::io;
use std::path::Path;

use ardent_core::config::Config;
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::Outline;
use ardent_core::tags::TAG_VIEW;
use ardent_core::view::{AnchorIndex, FieldValue, ViewFile};
use tempfile::TempDir;

use super::{RECEIPT, StoredInitialization, parse, recover, require_settled, view_path};

const FILE: &str = "C#.rs";
const OLD: &[u8] = b"struct State {}";
const NEW: &[u8] = b"struct State { count: u32 }";

fn staged() -> io::Result<TempDir> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    fs::create_dir(root.join(ARDENT_DIR))?;
    fs::write(root.join(FILE), OLD)?;
    stage(root)?;
    Ok(project)
}

fn draft() -> io::Result<ViewFile> {
    ViewFile::from_yaml(
        r"schema: 1
entries:
  - anchor: {path: 'C\#.rs#struct State/count', fingerprint: '0123456789abcdef', status: confirmed}
    fields: {root.audit.rank: 2}
",
    )
    .map_err(io::Error::other)
}

fn stage_view(root: &Path, view: ViewFile) -> io::Result<()> {
    StoredInitialization {
        before: None,
        first_addition: 0,
        draft: view,
    }
    .stage(root, FILE, OLD, NEW, None)
    .map(|_| ())
}

fn stage(root: &Path) -> io::Result<()> {
    stage_view(root, draft()?)
}

fn view(root: &Path) -> std::path::PathBuf {
    root.join(ARDENT_DIR).join(view_path(FILE, TAG_VIEW))
}

#[test]
fn interruption_before_source_publication_discards_the_intent() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    assert!(require_settled(root).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(root.join(ARDENT_DIR).join(RECEIPT))?
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
    recover(root)?;
    require_settled(root)?;
    assert_eq!(fs::read(root.join(FILE))?, OLD);
    assert!(!view(root).exists());
    Ok(())
}

#[test]
fn recovery_after_either_write_finishes_the_same_entry_once() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    let receipt_path = root.join(ARDENT_DIR).join(RECEIPT);
    let receipt = fs::read(&receipt_path)?;
    fs::write(root.join(FILE), NEW)?;
    recover(root)?;
    let saved = fs::read(view(root))?;
    let result = parse(&saved)?;
    assert_eq!(result.entries.len(), 1);
    assert_eq!(
        result.entries[0].fields["root.audit.rank"],
        FieldValue::Integer(2)
    );
    assert!(result.entries[0].id.is_some());
    assert!(result.entries[0].created.is_some());
    // Reproduce a crash after the view was persisted, before journal cleanup.
    fs::write(&receipt_path, receipt)?;
    recover(root)?;
    recover(root)?;
    assert_eq!(fs::read(view(root))?, saved);
    assert_eq!(fs::read(root.join(FILE))?, NEW);
    require_settled(root)
}

#[test]
fn recovery_preserves_boolean_like_strings_and_actual_booleans() -> io::Result<()> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    fs::create_dir(root.join(ARDENT_DIR))?;
    fs::write(root.join(FILE), OLD)?;
    let mut pending = draft()?;
    let fields = &mut pending.entries[0].fields;
    fields.insert("root.audit.answer".into(), FieldValue::Text("yes".into()));
    fields.insert("root.audit.active".into(), FieldValue::Flag(true));
    fields.insert(
        "root.audit.labels".into(),
        FieldValue::Texts(
            ["Y", "n", "No", "ON", "off", "true", "green"]
                .map(String::from)
                .into(),
        ),
    );
    stage_view(root, pending.clone())?;
    fs::write(root.join(FILE), NEW)?;
    recover(root)?;
    let saved = parse(&fs::read(view(root))?)?;
    assert_eq!(saved.entries[0].fields, pending.entries[0].fields);
    require_settled(root)
}

#[test]
fn interrupted_creation_preserves_the_identity_of_repeated_reference_items() -> io::Result<()> {
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    fs::create_dir(&dir)?;
    fs::write(root.join(FILE), OLD)?;
    let definitions = Config::from_yaml(
        "schema: 1\ntag-definitions: {review: {properties: {links: list<reference>, words: list<string>}}}",
    ).map_err(io::Error::other)?.tag_definitions;
    let target = Outline::build("demo", "before.md", b"target", &[]);
    let index = AnchorIndex::new([("before.md", &target)]);
    let mut view_file = draft()?;
    let markers = FieldValue::Texts(vec!["@[before.md]".into(); 2]);
    for key in ["review.links", "review.words"] {
        view_file.entries[0]
            .fields
            .insert(key.into(), markers.clone());
    }
    view_file.entries[0].capture_references(Some(&definitions.fixed_string_fields()), |path| {
        index.reference(path)
    });
    let mut invalid = view_file.clone();
    invalid.entries[0].refs[0].path = "unmentioned.md".into();
    assert!(stage_view(root, invalid).is_err());
    let mut duplicate = view_file.clone();
    duplicate.entries[0]
        .refs
        .extend(view_file.entries[0].refs.clone());
    assert!(stage_view(root, duplicate).is_err());
    stage_view(root, view_file)?;
    fs::write(root.join(FILE), NEW)?;
    recover(root)?;
    let mut saved = parse(&fs::read(view(root))?)?;
    let entry = &mut saved.entries[0];
    assert_eq!(entry.refs.len(), 1);
    assert_eq!(entry.refs[0].fingerprint, target.nodes[0].fingerprint);
    let renamed = Outline::build("demo", "after.md", b"target", &[]);
    AnchorIndex::new([("after.md", &renamed)])
        .resolve_refs(entry, Some(&definitions.fixed_string_fields()));
    assert_eq!(
        entry.fields["review.links"],
        FieldValue::Texts(vec!["@[after.md]".into(); 2])
    );
    assert_eq!(entry.fields["review.words"], markers);
    Ok(())
}

#[test]
fn recovery_preserves_intervening_edits_and_the_pending_intent() -> io::Result<()> {
    let project = staged()?;
    let root = project.path();
    fs::write(root.join(FILE), b"unrelated source edit")?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(root.join(FILE))?, b"unrelated source edit");
    assert!(!view(root).exists());
    fs::write(root.join(FILE), NEW)?;
    let sidecar = view(root);
    fs::create_dir_all(
        sidecar
            .parent()
            .ok_or_else(|| io::Error::other("missing parent"))?,
    )?;
    fs::write(&sidecar, b"unrelated view edit")?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(&sidecar)?, b"unrelated view edit");
    assert_eq!(fs::read(root.join(FILE))?, NEW);
    assert!(require_settled(root).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn unwritable_tag_directory_refuses_staging_before_the_source_write() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR).join("views").join(FILE);
    fs::create_dir_all(&dir)?;
    fs::write(root.join(FILE), OLD)?;
    let original = fs::metadata(&dir)?.permissions();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555))?;
    // A privileged test runner can still create files here.
    let writable = tempfile::tempfile_in(&dir).is_ok();
    let result = if writable { Ok(()) } else { stage(root) };
    fs::set_permissions(&dir, original)?;
    if !writable {
        assert!(result.is_err());
        require_settled(root)?;
        assert!(!view(root).exists());
        assert_eq!(fs::read(root.join(FILE))?, OLD);
    }
    Ok(())
}

#[test]
fn creation_and_reorder_recover_the_same_tag_file() -> io::Result<()> {
    use crate::sync::{recover_interrupted_edits, source_insertion::Target, views::reorder};
    use ardent_core::structure;
    use std::collections::BTreeMap;

    for published in [false, true] {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let dir = root.join(ARDENT_DIR);
        let path = dir.join(view_path(FILE, TAG_VIEW));
        fs::create_dir_all(path.parent().expect("view directory"))?;
        fs::write(dir.join("config.yaml"), "schema: 1\n")?;
        fs::write(root.join(FILE), OLD)?;
        let previous = r"schema: 1
entries:
  - anchor: {path: 'C\#.rs#struct State/old.1', fingerprint: '0123456789abcdef', status: confirmed}
    fields: {root.audit.rank: 1}
";
        fs::write(&path, previous)?;
        let target = Target::open(root, Path::new(FILE), OLD)?;
        let replacement = target.stage(NEW)?;
        let paths = BTreeMap::from([(
            r"C\#.rs#struct State/old.1".into(),
            r"C\#.rs#struct State/old.2".into(),
        )]);
        let remap = reorder::stage(
            root,
            FILE,
            OLD,
            NEW,
            (&paths, None),
            (&BTreeMap::new(), &Default::default(), None),
            (&target, Some(&replacement)),
        )?;
        let view = draft()?;
        StoredInitialization {
            before: Some(structure::content_hash(previous.as_bytes())),
            first_addition: 0,
            draft: view,
        }
        .stage(root, FILE, OLD, NEW, remap.as_ref())?;
        if published {
            replacement.publish(&target, OLD)?;
        }
        recover_interrupted_edits(root)?;
        recover_interrupted_edits(root)?;
        let actual = fs::read_to_string(path)?;
        if published {
            assert!(actual.contains("old.2") && actual.contains("/count"));
        } else {
            assert_eq!(actual, previous);
        }
        assert!(!dir.join(RECEIPT).exists());
        assert!(!dir.join(".pending-reorder.yaml").exists());
    }
    Ok(())
}
