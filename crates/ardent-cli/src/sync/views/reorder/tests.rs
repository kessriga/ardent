use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use ardent_core::view::FieldValue;
use ardent_core::{config, layout::ARDENT_DIR};

use super::{RECORD, Target, parse, recover, require_settled, stage};

const SOURCE: &str = "notes.md";
const VIEW: &str = "views/notes.md/deadlines.yaml";
const INCOMING: &str = "views/other.md/links.yaml";
const ONE: &str = "notes.md#list.1/item.1";
const TWO: &str = "notes.md#list.1/item.2";
const OLD: &[u8] = b"- [ ] First\n- [ ] Second\n";
const NEW: &[u8] = b"- [ ] Second\n- [ ] First\n";

enum Interruption {
    BeforePublication,
    AfterPublication,
}

fn interrupted(after: &[u8], at: Interruption) -> io::Result<tempfile::TempDir> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    fs::create_dir_all(metadata.join("views/notes.md"))?;
    fs::create_dir_all(metadata.join("views/other.md"))?;
    fs::write(
        metadata.join(config::FILE_NAME),
        format!(
            "schema: 1\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{target: reference}}\n    fields: {{review.target: '@[{ONE}/child]'}}\n"
        ),
    )?;
    fs::write(root.join(SOURCE), OLD)?;
    fs::write(
        metadata.join(VIEW),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: '{ONE}', fingerprint: '0123456789abcdef', status: confirmed}}\n    fields: {{deadline: early}}\n  - anchor: {{path: '{TWO}', fingerprint: 'fedcba9876543210', status: confirmed}}\n    fields: {{deadline: late}}\n"
        ),
    )?;
    fs::write(
        metadata.join(INCOMING),
        format!(
            "schema: 1\nentries:\n  - anchor: {{path: other.md, fingerprint: '0000000000000000', status: confirmed}}\n    fields: {{note: 'See @[{ONE}/child] and @[{TWO}].'}}\n"
        ),
    )?;
    let paths = BTreeMap::from([(ONE.into(), TWO.into()), (TWO.into(), ONE.into())]);
    let target = Target::open(root, Path::new(SOURCE), OLD)?;
    let replacement = (after != OLD).then(|| target.stage(after)).transpose()?;
    assert!(
        stage(
            root,
            SOURCE,
            OLD,
            after,
            &paths,
            &BTreeMap::new(),
            (&target, replacement.as_ref())
        )?
        .is_some()
    );
    if let (Interruption::AfterPublication, Some(candidate)) = (at, replacement) {
        candidate.publish(&target, OLD)?;
    }
    Ok(dir)
}

fn assert_swapped(root: &Path) -> io::Result<()> {
    let metadata = root.join(ARDENT_DIR);
    let view = parse(&fs::read(metadata.join(VIEW))?)?;
    assert_eq!(
        view.entries[0].fields["deadline"],
        FieldValue::Text("early".into())
    );
    assert_eq!(view.entries[0].anchor.link.path, TWO);
    assert_eq!(
        view.entries[1].fields["deadline"],
        FieldValue::Text("late".into())
    );
    assert_eq!(view.entries[1].anchor.link.path, ONE);
    let incoming = parse(&fs::read(metadata.join(INCOMING))?)?;
    assert_eq!(
        incoming.entries[0].fields["note"],
        FieldValue::Text(format!("See @[{TWO}/child] and @[{ONE}]."))
    );
    let config = config::Config::from_yaml(&fs::read_to_string(metadata.join(config::FILE_NAME))?)
        .map_err(io::Error::other)?;
    assert_eq!(
        config
            .tag_definitions
            .tag_property_value("review", "review.target"),
        Some(format!("@[{TWO}/child]"))
    );
    require_settled(root)
}

#[test]
fn recover_the_reviewed_swap_and_its_incoming_reference_once() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::AfterPublication)?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    let record = fs::read(metadata.join(RECORD))?;
    let before_incoming = fs::read(metadata.join(INCOMING))?;
    recover(root)?;
    assert_swapped(root)?;
    // Interrupt publication after the first view was replaced.
    fs::write(metadata.join(INCOMING), before_incoming)?;
    fs::write(metadata.join(RECORD), record)?;
    recover(root)?;
    recover(root)?;
    assert_swapped(root)
}

#[test]
fn byte_identical_reorder_commits_when_the_record_is_persisted() -> io::Result<()> {
    let dir = interrupted(OLD, Interruption::AfterPublication)?;
    recover(dir.path())?;
    assert_eq!(fs::read(dir.path().join(SOURCE))?, OLD);
    assert_swapped(dir.path())
}

#[test]
fn failed_directory_flush_after_identical_swap_keeps_the_committed_receipt() -> io::Result<()> {
    let dir = interrupted(OLD, Interruption::AfterPublication)?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    let original = fs::read(metadata.join(VIEW))?;
    let receipt: super::Receipt =
        ardent_core::yaml::read(&fs::read_to_string(metadata.join(RECORD))?, 3)
            .map_err(io::Error::other)?;
    let error = receipt
        .finish_with(root, |path| {
            assert_eq!(path, metadata);
            Err(io::Error::other("directory flush failed"))
        })
        .expect_err("failed directory flush");
    assert_eq!(error.to_string(), "directory flush failed");
    assert_eq!(fs::read(metadata.join(VIEW))?, original);
    assert!(metadata.join(RECORD).is_file());
    recover(root)?;
    assert_swapped(root)
}

#[test]
fn recovery_before_source_publication_preserves_views() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::BeforePublication)?;
    let root = dir.path();
    let before = fs::read(root.join(ARDENT_DIR).join(VIEW))?;
    recover(root)?;
    assert_eq!(fs::read(root.join(ARDENT_DIR).join(VIEW))?, before);
    require_settled(root)
}

#[test]
fn a_conflicting_external_edit_survives_recovery() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::AfterPublication)?;
    let root = dir.path();
    let view = root.join(ARDENT_DIR).join(VIEW);
    fs::write(&view, "external edit")?;
    let error = recover(root).expect_err("view revision conflict");
    assert!(error.to_string().contains("deadlines.yaml"), "{error}");
    assert_eq!(fs::read_to_string(view)?, "external edit");
    assert!(require_settled(root).is_err());
    Ok(())
}

#[test]
fn a_conflicting_external_config_edit_survives_recovery() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::AfterPublication)?;
    let root = dir.path();
    let config = root.join(ARDENT_DIR).join(config::FILE_NAME);
    let unrelated = "schema: 1\n# edited after the source moved\n";
    fs::write(&config, unrelated)?;
    let error = recover(root).expect_err("configuration revision conflict");
    assert!(error.to_string().contains("config.yaml"), "{error}");
    assert_eq!(fs::read_to_string(config)?, unrelated);
    assert!(require_settled(root).is_err());
    Ok(())
}

#[test]
fn matching_source_bytes_from_an_external_replacement_leave_views_pending() -> io::Result<()> {
    for candidate in [NEW, OLD] {
        let dir = interrupted(candidate, Interruption::AfterPublication)?;
        let root = dir.path();
        let before = fs::read(root.join(ARDENT_DIR).join(VIEW))?;
        let source = root.join(SOURCE);
        fs::write(root.join("external"), candidate)?;
        fs::rename(root.join("external"), &source)?;
        let error = recover(root).expect_err("different source identity");
        assert!(error.to_string().contains(SOURCE), "{error}");
        assert_eq!(fs::read(source)?, candidate);
        assert_eq!(fs::read(root.join(ARDENT_DIR).join(VIEW))?, before);
        assert!(require_settled(root).is_err());
    }
    Ok(())
}

#[test]
fn an_external_in_place_edit_cannot_commit_a_staged_reorder() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::BeforePublication)?;
    let root = dir.path();
    let before = fs::read(root.join(ARDENT_DIR).join(VIEW))?;
    fs::write(root.join(SOURCE), NEW)?;
    assert!(recover(root).is_err());
    assert_eq!(fs::read(root.join(ARDENT_DIR).join(VIEW))?, before);
    assert!(require_settled(root).is_err());
    Ok(())
}
