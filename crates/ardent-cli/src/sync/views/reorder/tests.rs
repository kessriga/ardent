use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use ardent_core::view::{DeletedSubtree, FieldValue, Status};
use ardent_core::{
    config,
    layout::{self, ARDENT_DIR},
    structure, yaml,
};
use ardent_format::MAX_SOURCE_BYTES;

use super::{Heading, RECORD, Receipt, Target, files, parse, recover, require_settled, stage};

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
    let paths = BTreeMap::from([(ONE.into(), TWO.into()), (TWO.into(), ONE.into())]);
    interrupted_change(after, at, (&paths, None))
}

fn interrupted_change(
    after: &[u8],
    at: Interruption,
    change: (&BTreeMap<String, String>, Option<&DeletedSubtree>),
) -> io::Result<tempfile::TempDir> {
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
    let target = Target::open(root, Path::new(SOURCE), OLD)?;
    let replacement = (after != OLD).then(|| target.stage(after)).transpose()?;
    assert!(
        stage(
            root,
            SOURCE,
            OLD,
            after,
            change,
            (&BTreeMap::new(), &Default::default(), None),
            (&target, replacement.as_ref())
        )?
        .is_some()
    );
    if let (Interruption::AfterPublication, Some(candidate)) = (at, replacement) {
        candidate.publish(&target, OLD)?;
    }
    Ok(dir)
}

#[test]
fn recover_fixed_strings_from_the_journal_after_declarations_change() -> io::Result<()> {
    for fixed_before in [true, false] {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let metadata = root.join(ARDENT_DIR);
        let tag_view = metadata.join("views/notes.md/@tags.yaml");
        fs::create_dir_all(metadata.join("views/notes.md"))?;
        fs::write(root.join(SOURCE), OLD)?;
        let config_path = metadata.join(config::FILE_NAME);
        let config_text = |fixed| {
            let options = format!("{{type: string, allowed-values: ['@[{ONE}]', '@[{TWO}]']}}");
            let label = if fixed { options.as_str() } else { "string" };
            format!(
                "schema: 1\ntag-definitions:\n  review:\n    color: '#334455'\n    properties: {{label: {label}, unused: {options}, target: reference}}\n"
            )
        };
        let original_config = config_text(fixed_before);
        fs::write(&config_path, &original_config)?;
        let project = config::Config::from_yaml(&original_config).map_err(io::Error::other)?;
        fs::write(
            &tag_view,
            format!(
                "schema: 1\nentries:\n- anchor: {{path: '{ONE}', fingerprint: '0123456789abcdef', status: confirmed}}\n  fields: {{tags: [review], review.label: '@[{ONE}]', review.target: '@[{ONE}]'}}\n"
            ),
        )?;
        let paths = [
            (ONE.to_owned(), TWO.to_owned()),
            (TWO.to_owned(), ONE.to_owned()),
        ]
        .into();
        let target = Target::open(root, Path::new(SOURCE), OLD)?;
        let replacement = target.stage(NEW)?;
        let record = stage(
            root,
            SOURCE,
            OLD,
            NEW,
            (&paths, None),
            (&BTreeMap::new(), &project.tag_definitions, None),
            (&target, Some(&replacement)),
        )?
        .expect("affected tag view");
        assert_eq!(record.schema, 1);
        let fields = record.fixed_string_fields.expect("snapshot for tag views");
        assert_eq!(
            fields.into_iter().collect::<Vec<_>>(),
            if fixed_before {
                vec!["review.label"]
            } else {
                vec![]
            }
        );
        replacement.publish(&target, OLD)?;

        let edited = config_text(!fixed_before);
        fs::write(&config_path, &edited)?;
        fs::remove_dir_all(metadata.join("cache"))?;
        recover(root)?;
        recover(root)?;
        let view = parse(&fs::read(tag_view)?)?;
        let entry = &view.entries[0];
        let label = if fixed_before { ONE } else { TWO };
        assert_eq!(
            entry.fields["review.label"],
            FieldValue::Text(format!("@[{label}]"))
        );
        assert_eq!(
            entry.fields["review.target"],
            FieldValue::Text(format!("@[{TWO}]"))
        );
        assert_eq!(fs::read_to_string(config_path)?, edited);
        require_settled(root)?;
    }
    Ok(())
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
fn replay_distinguishes_cached_links_from_authored_links() -> io::Result<()> {
    let dir = interrupted(NEW, Interruption::AfterPublication)?;
    let metadata = dir.path().join(ARDENT_DIR);
    let record = fs::read_to_string(metadata.join(RECORD))?;
    let receipt: Receipt = yaml::read(&record, 1).map_err(io::Error::other)?;
    let mut original = parse(&fs::read(metadata.join(VIEW))?)?;
    let entry = &mut original.entries[0];
    entry.refs.push(entry.anchor.link.clone());
    let input = files::serialize(&original, MAX_SOURCE_BYTES)?;
    let mut heading = original.clone();
    assert!(heading.remap_heading(&receipt.paths, None));
    assert!(heading.entries[0].refs.is_empty());
    assert!(original.remap_node_paths(&receipt.paths));
    assert_eq!(original.entries[0].refs[0].path, TWO);
    for view in [heading, original] {
        let expected = files::serialize(&view, MAX_SOURCE_BYTES)?;
        let digest = structure::content_hash(expected.as_bytes());
        assert_eq!(
            receipt.remap_view(&metadata, Path::new(VIEW), input.as_bytes(), &digest)?,
            expected
        );
    }
    Ok(())
}

#[test]
fn recover_deletion_without_renumbering_from_persisted_fingerprints() -> io::Result<()> {
    let child = format!("{ONE}/child");
    let unused = format!("{TWO}/unused");
    let deleted = DeletedSubtree {
        root: "notes.md#list.1".into(),
        id: "0123456789abcdef0123456789abcdef".into(),
        fingerprints: [
            (ONE.to_owned(), "0123456789abcdef".into()),
            (TWO.to_owned(), "fedcba9876543210".into()),
            (child.clone(), "1010101010101010".into()),
            (unused.clone(), "2020202020202020".into()),
        ]
        .into(),
    };
    let dir = interrupted_change(
        b"",
        Interruption::AfterPublication,
        (&BTreeMap::new(), Some(&deleted)),
    )?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    let record = fs::read_to_string(metadata.join(RECORD))?;
    let receipt: super::Receipt = ardent_core::yaml::read(&record, 1).map_err(io::Error::other)?;
    let captured = receipt.deleted.expect("persisted deletion");
    assert_eq!(captured.id, deleted.id);
    assert_eq!(captured.fingerprints.len(), 3);
    assert!(!captured.fingerprints.contains_key(&unused));
    let before_incoming = fs::read(metadata.join(INCOMING))?;
    let malformed = record.replace("1010101010101010", "incomplete");
    fs::write(metadata.join(RECORD), malformed)?;
    let error = recover(root).expect_err("invalid deleted fingerprint");
    assert!(error.to_string().contains("Invalid saved reorder record"));
    assert_eq!(fs::read(metadata.join(INCOMING))?, before_incoming);
    fs::write(metadata.join(RECORD), &record)?;
    recover(root)?;
    let expected = deleted.reference(&child).expect("known deleted child");
    assert_eq!(expected.status, Status::Deleted);
    let saved = fs::read_to_string(metadata.join(config::FILE_NAME))?;
    let config = config::Config::from_yaml(&saved).map_err(io::Error::other)?;
    assert_eq!(config.refs.as_slice(), std::slice::from_ref(&expected));
    let view = parse(&fs::read(metadata.join(VIEW))?)?;
    assert_eq!(
        view.entries[0].anchor.link,
        deleted.reference(ONE).expect("deleted anchor")
    );
    // Replay with the source and config published but the incoming view still at its original revision.
    fs::write(metadata.join(RECORD), record)?;
    fs::write(metadata.join(INCOMING), before_incoming)?;
    recover(root)?;
    assert_eq!(fs::read_to_string(metadata.join(config::FILE_NAME))?, saved);
    let view = parse(&fs::read(metadata.join(INCOMING))?)?;
    assert!(view.entries[0].refs.contains(&expected));
    require_settled(root)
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
        ardent_core::yaml::read(&fs::read_to_string(metadata.join(RECORD))?, 1)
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
fn replay_keeps_the_heading_receipt_until_the_surviving_parent_is_flushed() -> io::Result<()> {
    const DESTINATION: &str = "views/other.md/deadlines.yaml";
    let dir = interrupted(NEW, Interruption::AfterPublication)?;
    let root = dir.path();
    let metadata = root.join(ARDENT_DIR);
    let record = metadata.join(RECORD);
    let mut receipt: Receipt =
        yaml::read(&fs::read_to_string(&record)?, 1).map_err(io::Error::other)?;
    let text = fs::read_to_string(metadata.join(VIEW))?;
    let hash = structure::content_hash(text.as_bytes());
    receipt.views.clear();
    receipt.config = None;
    receipt.fixed_string_fields = None;
    receipt.heading = Some(Heading::Previous(serde_json::from_value(
        serde_json::json!({
            (VIEW): {"before": hash, "after": null, "destinations": [DESTINATION]},
            (DESTINATION): {"before": null, "after": {"hash": hash, "text": text}, "donor": VIEW}
        }),
    )?));
    let saved = yaml::to_string(&receipt)?;
    fs::write(&record, &saved)?;
    fs::rename(metadata.join(VIEW), metadata.join(DESTINATION))?;
    fs::remove_dir(metadata.join("views/notes.md"))?;
    let error = receipt
        .finish_with(root, |parent| {
            if parent.join("other.md/links.yaml").exists() {
                return Err(io::Error::other("flush failed"));
            }
            layout::sync_dir(parent)
        })
        .expect_err("failed flush must block completion");
    assert!(error.to_string().contains("flush failed"), "{error}");
    assert_eq!(fs::read_to_string(&record)?, saved);
    recover(root)?;
    assert!(!record.exists());
    assert!(!metadata.join(VIEW).exists());
    assert_eq!(fs::read_to_string(metadata.join(DESTINATION))?, text);
    Ok(())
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

#[test]
fn projected_views_must_fit_the_writer_and_the_reader() -> io::Result<()> {
    use crate::sync::views::{Candidate, ViewPlan};
    use ardent_core::view::ViewFile;
    let mut view = parse(b"schema: 1\nentries:\n- anchor: {path: 'notes.md#Design', fingerprint: '2bc74ace523e7329', status: confirmed}\n  fields: {note: 'Plan note'}\n")?;
    let incomplete = view.clone();
    view.entries[0].id = Some("5k2m9qx7tb".into());
    view.entries[0].created = Some("2026-11-29T08:00:00Z".into());
    let size = files::serialize(&view, MAX_SOURCE_BYTES)?.len();
    let prepare = |view: ViewFile| {
        let mut all = files::Files::new();
        let original = &mut all.entry(VIEW.into()).or_default().view;
        original.clone_from(&view);
        original.entries[0].anchor.link.status = Status::Orphan;
        let entries = view
            .entries
            .into_iter()
            .enumerate()
            .map(|(i, entry)| Candidate {
                entry,
                resolved_fields: None,
                destination: if i == 0 { VIEW.into() } else { INCOMING.into() },
                valid: true,
            })
            .collect();
        ViewPlan::from_candidates(&all, vec![(VIEW.into(), entries)])
    };
    let check = |view, limit| prepare(view)?.checked_results(limit).map(|_| ());
    let plan = prepare(incomplete)?;
    let results = plan.checked_results(MAX_SOURCE_BYTES)?;
    let generated = results[Path::new(VIEW)].view;
    assert!(generated.entries[0].id.is_some() && generated.entries[0].created.is_some());
    let generated_size = results[Path::new(VIEW)].text.len();
    assert_eq!(parse(results[Path::new(VIEW)].text.as_bytes())?, *generated);
    plan.checked_results(generated_size)?;
    assert!(plan.checked_results(generated_size - 1).is_err());
    let mut before_move = view.clone();
    let mut second = view.entries[0].clone();
    second.id = Some("6k2m9qx7tb".into());
    before_move.entries.push(second);
    let error = check(before_move, size)
        .expect_err("the two final views fit separately but the intermediate source is too large");
    assert!(error.to_string().contains("exceeds"), "{error}");
    check(view.clone(), size + 1)?;
    check(view.clone(), size)?;
    let error = check(view.clone(), size - 1).expect_err("one byte over");
    assert!(error.to_string().contains("stored view exceeds"), "{error}");
    view.entries[0].fields.insert(
        "note".into(),
        FieldValue::Texts(vec![String::from("a"); 250_001]),
    );
    let error = check(view, MAX_SOURCE_BYTES).expect_err("too many YAML nodes");
    assert!(error.to_string().contains("budget breached"), "{error}");
    Ok(())
}
