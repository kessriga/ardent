use std::cell::Cell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use ardent_core::config::{self, Config};
use ardent_core::layout;
use ardent_core::properties::{ChoiceChanges, EditKind, EditTarget};
use ardent_core::tags::{MemberDefinition, TAG_VIEW};
use ardent_core::view::{FieldValue, ViewFile};
use ardent_core::yaml;
use tempfile::TempDir;

use super::uses;
use crate::sync::{Project, views};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;
const NOTES: &str = include_str!("../../../../../../examples/notes.md");
const TAGS: &str = include_str!("../../../../../../examples/.ardent/views/notes.md/@tags.yaml");
const CONFIG: &str = r##"schema: 1
formats: {markdown: {}}
tag-definitions:
  review:
    color: '#123456'
    properties: {state: {type: string, allowed-values: [open, done, archived]}}
    fields: {review.state: done}
    children: [note]
    child-defaults: {note: {review.state: archived}}
  audit:
    color: '#abcdef'
    properties: {state: {type: string, allowed-values: [open, done, archived]}}
    fields: {audit.state: done}
"##;
const REVIEW: &str = "review.state";
const AUDIT: &str = "audit.state";
const LOCAL: &str = "@self.state";
const MAIN_VIEW: &str = "views/notes.md/@tags.yaml";
const OTHER_VIEW: &str = "views/other.md/@tags.yaml";

fn text(value: &str) -> FieldValue {
    FieldValue::Text(value.into())
}

struct Fixture {
    project: TempDir,
    dir: PathBuf,
}

impl Fixture {
    fn open() -> TestResult<Self> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(layout::ARDENT_DIR);
        let installed = dir.join("plugins/markdown");
        fs::create_dir_all(&installed)?;
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
        for file in ["plugin.yaml", "format.wasm"] {
            fs::copy(release.join(file), installed.join(file))?;
        }
        fs::write(dir.join(config::FILE_NAME), CONFIG)?;
        let config = Config::from_yaml(CONFIG)?;
        let (_, member) = config
            .tag_definitions
            .project_property_source(REVIEW)
            .ok_or("missing review state")?;
        for (file, path, id, tags, value) in [
            (
                "notes.md",
                MAIN_VIEW,
                "8m2tw4g6kp",
                vec!["review", "audit"],
                "done",
            ),
            (
                "other.md",
                OTHER_VIEW,
                "8m2tw4g6kq",
                vec!["audit"],
                "archived",
            ),
        ] {
            fs::write(project.path().join(file), NOTES)?;
            let mut view = ViewFile::from_yaml(TAGS)?;
            let entry = &mut view.entries[0];
            entry.id = Some(id.into());
            entry.anchor.link.path = entry.anchor.link.path.replacen("notes.md", file, 1);
            entry.fields.clear();
            entry.fields.insert(
                "tags".into(),
                FieldValue::Texts(tags.into_iter().map(String::from).collect()),
            );
            entry.fields.insert(REVIEW.into(), text(value));
            entry.fields.insert(AUDIT.into(), text("done"));
            entry.properties.insert("state".into(), member.clone());
            entry.fields.insert(LOCAL.into(), text("done"));
            layout::write_atomic(&dir, path, yaml::to_string(&view)?.as_bytes())?;
        }
        Ok(Self { project, dir })
    }

    fn config(&self) -> TestResult<Config> {
        Ok(Config::from_yaml(&fs::read_to_string(
            self.dir.join(config::FILE_NAME),
        )?)?)
    }

    fn view(&self, path: &str) -> TestResult<ViewFile> {
        Ok(ViewFile::from_yaml(&fs::read_to_string(
            self.dir.join(path),
        )?)?)
    }

    fn project_target(&self) -> TestResult<EditTarget> {
        let config = self.config()?;
        let (section, member) = config
            .tag_definitions
            .project_property_source(REVIEW)
            .ok_or("missing review state")?;
        Ok(EditTarget {
            kind: EditKind::FixedChoices {
                member: member.clone(),
                changes: None,
            },
            file: "notes.md".into(),
            node: "notes.md#list.1/item.2".into(),
            plugin: String::new(),
            entry: section.into(),
            field: REVIEW.into(),
            row_name: REVIEW.into(),
            original: String::new(),
        })
    }

    fn local_target(&self) -> TestResult<EditTarget> {
        let view = self.view(MAIN_VIEW)?;
        let entry = &view.entries[0];
        let id = entry.id.clone().ok_or("missing entry id")?;
        Ok(EditTarget {
            kind: EditKind::FixedChoices {
                member: entry
                    .properties
                    .get("state")
                    .ok_or("missing local state")?
                    .clone(),
                changes: None,
            },
            file: "notes.md".into(),
            node: entry.anchor.link.path.clone(),
            plugin: TAG_VIEW.into(),
            row_name: format!("@self:{id}.state"),
            entry: id,
            field: "state".into(),
            original: String::new(),
        })
    }

    fn saved_bytes(&self) -> TestResult<Vec<Vec<u8>>> {
        [config::FILE_NAME, MAIN_VIEW, OTHER_VIEW]
            .iter()
            .map(|path| Ok(fs::read(self.dir.join(path))?))
            .collect()
    }
}

fn draft(dir: &Path, target: &mut EditTarget) -> TestResult<usize> {
    let uses = uses(dir, target, &[(target.file.clone(), None)])?;
    let count = uses.values.len();
    let EditKind::FixedChoices { member, changes } = &mut target.kind else {
        return Err("expected fixed choices".into());
    };
    *changes = Some(Box::new(ChoiceChanges {
        uses,
        baseline: member
            .property_definition()
            .choices
            .into_allowed()
            .ok_or("missing baseline")?,
        items: vec![(Some(0), text("open")), (Some(1), text("closed"))],
        replacements: [(2, 0)].into(),
    }));
    Ok(count)
}

fn assert_choices(member: &MemberDefinition, expected: &[&str]) {
    assert_eq!(
        member.property_definition().choices.into_allowed(),
        Some(expected.iter().map(|v| text(v)).collect())
    );
}

#[test]
fn saving_a_project_choice_renames_and_replaces_all_qualified_uses() -> TestResult {
    let fixture = Fixture::open()?;
    let mut target = fixture.project_target()?;
    assert_eq!(draft(&fixture.dir, &mut target)?, 4);
    views::save_edit(&Project::new(fixture.project.path()), &target, "", &|| true)?;

    let definitions = fixture.config()?.tag_definitions;
    let (_, review) = definitions
        .project_property_source(REVIEW)
        .ok_or("missing review.state")?;
    let (_, audit) = definitions
        .project_property_source(AUDIT)
        .ok_or("missing audit.state")?;
    assert_choices(review, &["open", "closed"]);
    assert_choices(audit, &["open", "done", "archived"]);
    assert_eq!(
        definitions.tag_property_value("review", REVIEW).as_deref(),
        Some("closed")
    );
    assert_eq!(
        definitions.tag_property_value("audit", AUDIT).as_deref(),
        Some("done")
    );
    assert_eq!(
        definitions.effective_child_defaults("review", &[])?["note"][REVIEW],
        text("open")
    );
    for (path, expected) in [(MAIN_VIEW, "closed"), (OTHER_VIEW, "open")] {
        let view = fixture.view(path)?;
        let fields = &view.entries[0].fields;
        assert_eq!(fields[REVIEW], text(expected));
        assert_eq!(fields[AUDIT], text("done"));
        assert_eq!(fields[LOCAL], text("done"));
    }
    assert_eq!(
        fixture.view(OTHER_VIEW)?.entries[0].fields["tags"],
        FieldValue::Texts(vec!["audit".into()])
    );
    Ok(())
}

#[test]
fn saving_a_local_choice_only_changes_its_owning_entry() -> TestResult {
    let fixture = Fixture::open()?;
    let project = Project::new(fixture.project.path());
    crate::sync::run_at(&project, crate::sync::Run::Browse { verify: None })
        .map_err(|why| why.to_string())?;
    let mut target = fixture.local_target()?;
    let other = fs::read(fixture.dir.join(OTHER_VIEW))?;
    assert_eq!(draft(&fixture.dir, &mut target)?, 1);
    views::save_edit(&Project::new(fixture.project.path()), &target, "", &|| true)?;

    let saved = fixture.view(MAIN_VIEW)?;
    let entry = &saved.entries[0];
    assert_choices(
        entry.properties.get("state").ok_or("missing local state")?,
        &["open", "closed"],
    );
    assert_eq!(entry.fields[LOCAL], text("closed"));
    assert_eq!(entry.fields[REVIEW], text("done"));
    assert_eq!(fs::read(fixture.dir.join(OTHER_VIEW))?, other);
    assert_eq!(
        fs::read_to_string(fixture.dir.join(config::FILE_NAME))?,
        CONFIG
    );
    Ok(())
}

#[test]
fn first_numeric_restriction_and_legacy_duplicate_repairs_preserve_signed_zero_uses() -> TestResult
{
    use FieldValue::{Integer, Number, Values};
    use ardent_core::tags::{DeclarationValue, ValueType};
    let fixture = Fixture::open()?;
    let session = Project::new(fixture.project.path());
    let report = crate::sync::run_at(&session, crate::sync::Run::Browse { verify: None })
        .map_err(|why| why.to_string())?;
    for (original, items, expected) in [
        (
            vec![],
            vec![(None, Integer(0)), (None, Integer(2))],
            vec![Integer(0), Integer(2)],
        ),
        (
            vec![Integer(0), Number(-0.0)],
            vec![(Some(0), Integer(3)), (Some(1), Number(-0.0))],
            vec![Integer(3), Number(-0.0)],
        ),
        (
            vec![Integer(0), Number(-0.0)],
            vec![(Some(1), Number(-0.0))],
            vec![Number(-0.0)],
        ),
        (vec![Integer(0), Number(-0.0)], vec![], vec![]),
    ] {
        let options = original
            .iter()
            .cloned()
            .map(DeclarationValue::try_from)
            .collect::<Result<_, _>>()?;
        let member = MemberDefinition::draft(ValueType::NumberList, Some(options));
        let mut view = fixture.view(MAIN_VIEW)?;
        view.entries[0].properties.insert("state".into(), member);
        let saved = Values(vec![Integer(0), Number(-0.0)]);
        view.entries[0].fields.insert(LOCAL.into(), saved.clone());
        layout::write_atomic(&fixture.dir, MAIN_VIEW, yaml::to_string(&view)?.as_bytes())?;
        let mut target = fixture.local_target()?;
        let uses = uses(&fixture.dir, &target, &report.files)?;
        let EditKind::FixedChoices { changes, .. } = &mut target.kind else {
            return Err("wrong edit target".into());
        };
        let baseline = if original.is_empty() {
            vec![Integer(0)]
        } else {
            original
        };
        *changes = Some(Box::new(ChoiceChanges {
            uses,
            baseline,
            items,
            replacements: Default::default(),
        }));
        views::save_edit(&session, &target, "", &|| true)?;
        let reopened = fixture.view(MAIN_VIEW)?;
        assert_eq!(
            reopened.entries[0].properties["state"]
                .property_definition()
                .choices
                .into_allowed()
                .unwrap_or_default(),
            expected
        );
        let value = &reopened.entries[0].fields[LOCAL];
        assert_eq!(value, &saved);
        assert!(
            matches!(value, Values(items) if matches!(items[1], Number(v) if v.is_sign_negative()))
        );
    }
    Ok(())
}

#[test]
fn replacing_a_local_choice_rechecks_its_source_before_publication() -> TestResult {
    let fixture = Fixture::open()?;
    let project = Project::new(fixture.project.path());
    let report = crate::sync::run_at(&project, crate::sync::Run::Browse { verify: None })
        .map_err(|why| why.to_string())?;
    let mut target = fixture.local_target()?;
    draft(&fixture.dir, &mut target)?;
    let before = fixture.saved_bytes()?;
    let source = fixture.project.path().join(&target.file);
    let previous = fs::read(&source)?;
    fs::write(&source, "# Replaced before the draft\n")?;
    let stale_preview = uses(&fixture.dir, &target, &report.files)
        .expect_err("the local declaration's cached owner has changed");
    assert!(
        stale_preview.to_string().contains("changed"),
        "{stale_preview}"
    );
    fs::write(&source, previous)?;
    let error = super::commit(&fixture.dir, &report, &target, &|| {
        fs::write(&source, "# Replaced owner\n")
            .expect("replace the source after the edit was prepared");
        true
    })
    .expect_err("the local declaration's owner changed");
    assert!(error.to_string().contains("changed"), "{error}");
    assert_eq!(fs::read_to_string(source)?, "# Replaced owner\n");
    assert_eq!(fixture.saved_bytes()?, before);
    assert!(!fixture.dir.join(".pending-reorder.yaml").exists());
    Ok(())
}

#[test]
fn cancellation_and_a_concurrent_off_node_edit_leave_all_authored_files_intact() -> TestResult {
    let fixture = Fixture::open()?;
    let mut target = fixture.project_target()?;
    draft(&fixture.dir, &mut target)?;
    let session = Project::new(fixture.project.path());
    let original = fixture.saved_bytes()?;
    let first_check = Cell::new(true);
    assert!(views::save_edit(&session, &target, "", &|| first_check.replace(false)).is_err());
    assert_eq!(fixture.saved_bytes()?, original);

    let mut concurrent = fixture.view(OTHER_VIEW)?;
    concurrent.entries[0]
        .fields
        .insert(REVIEW.into(), text("done"));
    layout::write_atomic(
        &fixture.dir,
        OTHER_VIEW,
        yaml::to_string(&concurrent)?.as_bytes(),
    )?;
    let changed = fixture.saved_bytes()?;
    let stale = views::save_edit(&session, &target, "", &|| true).expect_err("stale off-node use");
    assert!(stale.to_string().contains("changed"), "{stale}");
    assert_eq!(fixture.saved_bytes()?, changed);
    Ok(())
}

#[test]
fn adding_a_choice_rechecks_unchanged_reference_targets() -> TestResult {
    let fixture = Fixture::open()?;
    let config = CONFIG.replacen(
        "    properties: {state:",
        "    properties: {links: {type: list<reference>, target-tag: review, allowed-values: ['@[other.md#list.1/item.2]']}, state:",
        1,
    );
    fs::write(fixture.dir.join(config::FILE_NAME), config)?;
    let project = Project::new(fixture.project.path());
    let report = crate::sync::run_at(&project, crate::sync::Run::Browse { verify: None })
        .map_err(|why| why.to_string())?;
    let key = "review.links";
    let (_, member) = report
        .tag_definitions
        .project_property_source(key)
        .ok_or("missing links")?;
    let mut target = EditTarget {
        field: key.into(),
        row_name: key.into(),
        kind: EditKind::FixedChoices {
            member: member.clone(),
            changes: None,
        },
        ..fixture.project_target()?
    };
    let uses = uses(&fixture.dir, &target, &report.files)?;
    let old = text("@[other.md#list.1/item.2]");
    let new = text("@[notes.md#list.1/item.2]");
    target.kind = EditKind::FixedChoices {
        member: member.clone(),
        changes: Some(Box::new(ChoiceChanges {
            uses,
            baseline: vec![old.clone()],
            items: vec![(Some(0), old), (None, new)],
            replacements: Default::default(),
        })),
    };
    let before = fixture.saved_bytes()?;
    let why =
        views::save_edit(&project, &target, "", &|| true).expect_err("other.md lacks #review");
    assert!(
        why.to_string().contains("@[other.md#list.1/item.2]"),
        "{why}"
    );
    assert_eq!(fixture.saved_bytes()?, before);
    Ok(())
}

#[test]
fn replacing_a_repeated_list_item_preserves_order_and_literal_text() -> TestResult {
    let fixture = Fixture::open()?;
    let config = CONFIG
        .replacen("type: string", "type: list<string>", 1)
        .replace("review.state: done", "review.state: [done, open, done]")
        .replace("review.state: archived", "review.state: [archived]");
    fs::write(fixture.dir.join(config::FILE_NAME), config)?;
    for (path, values) in [
        (MAIN_VIEW, vec!["done", "archived", "done"]),
        (OTHER_VIEW, vec!["archived"]),
    ] {
        let mut view = fixture.view(path)?;
        view.entries[0].fields.insert(
            REVIEW.into(),
            FieldValue::Texts(values.into_iter().map(str::to_owned).collect()),
        );
        layout::write_atomic(&fixture.dir, path, yaml::to_string(&view)?.as_bytes())?;
    }
    let mut target = fixture.project_target()?;
    assert_eq!(draft(&fixture.dir, &mut target)?, 8);
    views::save_edit(&Project::new(fixture.project.path()), &target, "", &|| true)?;
    assert_eq!(
        fixture.view(MAIN_VIEW)?.entries[0].fields[REVIEW],
        FieldValue::Texts(["closed", "open", "closed"].map(str::to_owned).into())
    );
    assert_eq!(
        fixture
            .config()?
            .tag_definitions
            .tag_property_value("review", REVIEW)
            .as_deref(),
        Some(r#"["closed","open","closed"]"#)
    );
    Ok(())
}
