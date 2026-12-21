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
        additions: view.entries.clone(),
        draft: view,
        digest: String::new(),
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
fn initialization_cannot_bind_to_the_new_occupant_of_a_numbered_path() -> io::Result<()> {
    use crate::sync::views::reference_choices::CreationChoices;
    use ardent_core::outline::ScannedNode;

    let project = tempfile::tempdir()?;
    let item = |range| ScannedNode {
        kind: "item".into(),
        label: "item".into(),
        declared_name: false,
        range,
        label_ranges: vec![],
        children: vec![],
    };
    let mut original_item = item(0..3);
    original_item.children.push(ScannedNode {
        kind: "leaf".into(),
        label: "leaf".into(),
        declared_name: true,
        ..item(0..3)
    });
    let before = Outline::build("demo", "a.md", b"old", &[original_item]);
    let mut relocated_item = item(3..6);
    relocated_item.children.push(ScannedNode {
        kind: "leaf".into(),
        label: "leaf".into(),
        declared_name: true,
        ..item(3..6)
    });
    let after = Outline::build("demo", "a.md", b"newold", &[item(0..3), relocated_item]);
    let definitions = Config::from_yaml(
        "schema: 1\ntag-definitions: {review: {properties: {links: list<reference>}}}",
    )
    .map_err(io::Error::other)?
    .tag_definitions;
    let targets = CreationChoices::from_outlines(
        project.path(),
        [("a.md".into(), before)].into(),
        &definitions,
        std::iter::empty(),
    )?;
    let mut entry = draft()?;
    let path = "a.md#item.1";
    assert_eq!(after.nodes[1].path, path);
    entry.entries[0].fields.insert(
        "review.links".into(),
        FieldValue::Texts(vec![
            format!("@[{path}]"),
            format!("@[{path}/leaf]"),
            "@[a.md]".into(),
        ]),
    );
    let moved = [(path.into(), "a.md#item.2".into())].into();
    targets.capture(&mut entry.entries, &after, &moved, &definitions)?;
    assert_eq!(
        entry.entries[0].fields["review.links"],
        FieldValue::Texts(
            ["@[a.md#item.2]", "@[a.md#item.2/leaf]", "@[a.md]"]
                .map(String::from)
                .into()
        )
    );
    assert_eq!(
        entry.entries[0].refs[0].fingerprint,
        after.nodes[2].fingerprint
    );
    assert_eq!(
        entry.entries[0].refs[1].fingerprint,
        after.nodes[3].fingerprint
    );
    assert_eq!(
        entry.entries[0].refs[2].fingerprint,
        after.nodes[0].fingerprint
    );
    Ok(())
}

#[test]
fn creation_checks_fixed_paths_and_instance_tags_after_a_numbered_target_moves() -> io::Result<()> {
    use crate::sync::views::reference_choices::CreationChoices;
    use ardent_core::layout;
    use ardent_core::outline::ScannedNode;

    let project = tempfile::tempdir()?;
    let item = |range| ScannedNode {
        kind: "item".into(),
        label: "item".into(),
        declared_name: false,
        range,
        label_ranges: vec![],
        children: vec![],
    };
    let before = Outline::build("demo", "a.md", b"onetwo", &[item(0..3), item(3..6)]);
    let after = Outline::build(
        "demo",
        "a.md",
        b"newonetwo",
        &[item(0..3), item(3..6), item(6..9)],
    );
    let old = "a.md#item.2";
    assert_eq!(before.nodes[2].path, old);
    let tag_view = format!(
        "schema: 1\nentries:\n  - anchor: {{path: '{old}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [eligible]}}\n",
        before.nodes[2].fingerprint
    );
    layout::write_atomic(
        project.path(),
        view_path("a.md", TAG_VIEW),
        tag_view.as_bytes(),
    )?;
    let definitions = Config::from_yaml(
        "schema: 1\ntag-definitions:\n  eligible: {}\n  review:\n    properties:\n      fixed: {type: list<reference>, allowed-values: ['@[a.md#item.2]']}\n      tagged: {type: list<reference>, target-tag: eligible}\n",
    ).map_err(io::Error::other)?.tag_definitions;
    let targets = CreationChoices::from_outlines(
        project.path(),
        [("a.md".into(), before.clone())].into(),
        &definitions,
        std::iter::empty(),
    )?;
    let moved = [
        ("a.md#item.1".into(), old.into()),
        (old.into(), "a.md#item.3".into()),
    ]
    .into();
    for (field, reason) in [
        ("review.fixed", "outside its fixed choices"),
        ("review.tagged", "outside its declaration"),
    ] {
        let mut view = draft()?;
        view.entries[0]
            .fields
            .insert(field.into(), FieldValue::Texts(vec![format!("@[{old}]")]));
        targets.capture(
            &mut view.entries,
            &before,
            &Default::default(),
            &definitions,
        )?;
        let error = targets
            .capture(&mut view.entries, &after, &moved, &definitions)
            .expect_err("the surviving target must still satisfy the restriction at its new path");
        assert!(error.to_string().contains(reason), "{error}");
    }
    Ok(())
}

#[test]
fn interrupted_creation_preserves_the_identity_of_repeated_reference_items() -> io::Result<()> {
    use crate::sync::views::reference_choices::CreationChoices;

    let project = tempfile::tempdir()?;
    let root = project.path();
    let dir = root.join(ARDENT_DIR);
    fs::create_dir(&dir)?;
    fs::write(root.join(FILE), OLD)?;
    let definitions = Config::from_yaml(
        "schema: 1\ntag-definitions: {review: {properties: {links: list<reference>, words: list<string>}}}",
    ).map_err(io::Error::other)?.tag_definitions;
    let target = Outline::build("demo", "before.md", b"target", &[]);
    let targets = CreationChoices::from_outlines(
        &dir,
        [("before.md".into(), target.clone())].into(),
        &definitions,
        std::iter::empty(),
    )?;
    let mut view_file = draft()?;
    let markers = FieldValue::Texts(vec!["@[before.md]".into(); 2]);
    for key in ["review.links", "review.words"] {
        view_file.entries[0]
            .fields
            .insert(key.into(), markers.clone());
    }
    targets.capture(
        &mut view_file.entries,
        &Outline::build("demo", FILE, NEW, &[]),
        &Default::default(),
        &definitions,
    )?;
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
            (&BTreeMap::new(), &Default::default()),
            (&target, Some(&replacement)),
        )?;
        let view = draft()?;
        StoredInitialization {
            before: Some(structure::content_hash(previous.as_bytes())),
            additions: view.entries.clone(),
            draft: view,
            digest: String::new(),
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
