use std::error::Error;
use std::fs;
use std::time::UNIX_EPOCH;

use ardent_core::config::Config;
use ardent_core::layout;
use ardent_core::outline::Outline;
use ardent_core::structure::{Stamp, Structure};
use ardent_core::tags::ValueType;
use ardent_core::view::ViewFile;
use ardent_eval::ResolvedFile;
use ardent_eval::predicates::Invocation;
use tempfile::TempDir;

use super::*;

const CONFIG: &str = "schema: 1
tag-definitions:
  review:
    color: '#334455'
    children: [note]
    properties:
      first: boolean
      state: string # keep this declaration
      last: integer
    fields: {review.state: done}
    child-defaults: {note: {review.state: pending}}
  audit:
    color: '#123456'
    properties: {state: string}
    fields: {audit.state: unrelated}
  linked:
    tags: [review]
    color: '#555555'
    owned-empty: [review.state]
";

struct Fixture {
    _temp: TempDir,
    dir: PathBuf,
    report: Report,
}

impl Fixture {
    fn open() -> Result<Self, Box<dyn Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join(layout::ARDENT_DIR);
        fs::create_dir(&dir)?;
        fs::write(dir.join(config::FILE_NAME), CONFIG)?;
        let mut report = Report {
            tag_definitions: Config::from_yaml(CONFIG)?.tag_definitions,
            outlines_complete: true,
            ..Default::default()
        };
        for (i, file) in ["a.md", "b.md"].into_iter().enumerate() {
            let bytes = file.as_bytes();
            fs::write(root.join(file), bytes)?;
            let outline = Outline::build("demo", file, bytes, &[]);
            let node = &outline.nodes[0];
            let local_value = if i == 0 { "one" } else { "two" };
            let (fields, empty) = if i == 0 {
                (
                    ", review.state: done, disabled-actions: ['set review.state', 'set-property audit.state']",
                    "",
                )
            } else {
                ("", "    owned-empty: [review.state]\n")
            };
            // A detached node keeps its qualified fields, even without an authored tags value.
            let view = format!(
                "schema: 1\nentries:\n  - id: '000000000{i}'\n    anchor: {{path: {file}, fingerprint: '{}', status: confirmed}}\n    properties: {{state: string}}\n    fields: {{'self.state': {local_value}{fields}}}\n{empty}",
                node.fingerprint
            );
            layout::write_atomic(&dir, view_path(file, TAG_VIEW), view.as_bytes())?;
            let structure = Structure::new(
                Stamp {
                    size: bytes.len() as u64,
                    mtime: UNIX_EPOCH,
                    hash: structure::content_hash(bytes),
                    format: "demo".into(),
                    format_version: "1".into(),
                    format_hash: "0".repeat(64),
                },
                outline,
            );
            layout::write_atomic(
                &dir,
                layout::structure_path(file),
                structure.to_yaml()?.as_bytes(),
            )?;
            report.files.push((file.into(), None));
        }
        Ok(Self {
            _temp: temp,
            dir,
            report,
        })
    }

    fn view(&self, file: &str) -> Result<ViewFile, Box<dyn Error>> {
        Ok(ViewFile::from_yaml(&fs::read_to_string(
            self.dir.join(view_path(file, TAG_VIEW)),
        )?)?)
    }

    fn project_target(&self) -> EditTarget {
        EditTarget {
            kind: EditKind::RenameProperty {
                member: MemberDefinition::Type(ValueType::String),
            },
            file: "a.md".into(),
            node: "a.md".into(),
            plugin: String::new(),
            entry: "tag-definitions".into(),
            field: "review.state".into(),
            row_name: "review.state".into(),
            original: "state".into(),
        }
    }
}

#[test]
fn project_rename_migrates_detached_slots_defaults_and_restrictions() -> Result<(), Box<dyn Error>>
{
    let f = Fixture::open()?;
    let target = f.project_target();
    assert!(commit(&f.dir, &f.report, &target, "last", &|| true).is_err());
    assert!(commit(&f.dir, &f.report, &target, "status", &|| false).is_err());
    assert_eq!(fs::read_to_string(f.dir.join(config::FILE_NAME))?, CONFIG);
    commit(&f.dir, &f.report, &target, "status", &|| true)?;
    let saved = fs::read_to_string(f.dir.join(config::FILE_NAME))?;
    assert!(saved.contains("status: string # keep this declaration"));
    let cfg = Config::from_yaml(&saved)?;
    assert_eq!(
        cfg.tag_definitions
            .tag_property_value("review", "review.status")
            .as_deref(),
        Some("done")
    );
    assert!(
        cfg.tag_definitions
            .configured_property_values("review.status")
            .any(|(_, v)| v == FieldValue::Text("pending".into()))
    );
    assert!(
        cfg.tag_definitions
            .owned_empty_tag_fields("linked")
            .is_some_and(|s| s.contains("review.status"))
    );
    assert_eq!(
        cfg.tag_definitions
            .tag_property_value("audit", "audit.state")
            .as_deref(),
        Some("unrelated")
    );
    let a = &f.view("a.md")?.entries[0];
    assert_eq!(
        a.fields.get("review.status"),
        Some(&FieldValue::Text("done".into()))
    );
    assert_eq!(
        a.fields.get("self.state"),
        Some(&FieldValue::Text("one".into()))
    );
    assert_eq!(
        a.fields.get(DISABLED_ACTIONS),
        Some(&FieldValue::Texts(vec![
            "set review.status".into(),
            "set-property audit.state".into()
        ]))
    );
    assert!(
        f.view("b.md")?.entries[0]
            .owned_empty
            .contains("review.status")
    );
    assert!(commit(&f.dir, &f.report, &target, "next", &|| true).is_err());
    assert!(commit(&f.dir, &f.report, &target, "state", &|| true).is_err());
    Ok(())
}

#[test]
fn rename_rechecks_views_outside_the_write_set_at_publication() -> Result<(), Box<dyn Error>> {
    let f = Fixture::open()?;
    let path = f.dir.join(view_path("b.md", TAG_VIEW));
    let before = fs::read_to_string(&path)?;
    let unrelated = before.replace("    owned-empty: [review.state]\n", "");
    assert_ne!(before, unrelated);
    fs::write(&path, &unrelated)?;
    let other_view = f.dir.join(view_path("a.md", TAG_VIEW));
    let original_other = fs::read(&other_view)?;
    let active = || {
        // A YAML editor adds a use after the rename has chosen its destinations.
        fs::write(&path, &before).expect("external edit");
        true
    };
    let error = commit(&f.dir, &f.report, &f.project_target(), "status", &active)
        .expect_err("the newly affected view must invalidate the rename");
    assert_eq!(error.to_string(), stale().to_string());
    assert_eq!(fs::read_to_string(path)?, before);
    assert_eq!(fs::read_to_string(f.dir.join(config::FILE_NAME))?, CONFIG);
    assert_eq!(fs::read(other_view)?, original_other);
    assert!(!f.dir.join(".pending-reorder.yaml").exists());
    Ok(())
}

#[test]
fn deletion_removes_only_the_declaring_tags_qualified_uses() -> Result<(), Box<dyn Error>> {
    let f = Fixture::open()?;
    let mut target = f.project_target();
    target.kind = EditKind::DeleteProperty {
        member: MemberDefinition::Type(ValueType::String),
    };
    assert!(commit(&f.dir, &f.report, &target, "", &|| false).is_err());
    assert_eq!(fs::read_to_string(f.dir.join(config::FILE_NAME))?, CONFIG);
    commit(&f.dir, &f.report, &target, "", &|| true)?;
    let saved = fs::read_to_string(f.dir.join(config::FILE_NAME))?;
    assert!(!saved.contains("review.state"));
    let cfg = Config::from_yaml(&saved)?;
    assert!(
        cfg.tag_definitions
            .project_property_source("review.state")
            .is_none()
    );
    assert!(
        cfg.tag_definitions
            .project_property_source("audit.state")
            .is_some()
    );
    assert!(
        cfg.tag_definitions
            .owned_empty_tag_fields("linked")
            .is_some_and(|s| s.is_empty())
    );
    let a = &f.view("a.md")?.entries[0];
    assert!(!a.fields.contains_key("review.state"));
    assert_eq!(
        a.fields[DISABLED_ACTIONS],
        FieldValue::Texts(vec!["set-property audit.state".into()])
    );
    assert_eq!(a.fields["self.state"], FieldValue::Text("one".into()));
    assert!(
        !f.view("b.md")?.entries[0]
            .owned_empty
            .contains("review.state")
    );
    assert!(commit(&f.dir, &f.report, &target, "", &|| true).is_err());
    Ok(())
}

#[test]
fn deleting_a_reference_prunes_only_metadata_exclusive_to_the_declaration()
-> Result<(), Box<dyn Error>> {
    let mut f = Fixture::open()?;
    let text = CONFIG
        .replace(
            "state: string # keep this declaration",
            "state: {type: list<reference>, allowed-values: ['@[only.md]', '@[shared.md]']}",
        )
        .replace("review.state: done", "review.state: ['@[only.md]']")
        .replace("review.state: pending", "review.state: ['@[shared.md]']")
        .replace(
            "properties: {state: string}",
            "properties: {state: reference}",
        )
        .replace("audit.state: unrelated", "audit.state: '@[shared.md]'")
        + "refs:\n  - {path: only.md, fingerprint: '0000000000000001', status: confirmed}\n  - {path: shared.md, fingerprint: '0000000000000002', status: confirmed}\n";
    let config = Config::from_yaml(&text)?;
    let member = config
        .tag_definitions
        .project_property_source("review.state")
        .ok_or("missing property")?
        .1
        .clone();
    f.report.tag_definitions = config.tag_definitions;
    fs::write(f.dir.join(config::FILE_NAME), text)?;
    let mut target = f.project_target();
    target.kind = EditKind::DeleteProperty { member };
    commit(&f.dir, &f.report, &target, "", &|| true)?;
    let config = Config::from_yaml(&fs::read_to_string(f.dir.join(config::FILE_NAME))?)?;
    assert_eq!(config.refs.len(), 1);
    assert_eq!(config.refs[0].path, "shared.md");
    assert_eq!(config.refs[0].fingerprint, "0000000000000002");
    Ok(())
}

#[test]
fn local_deletion_preserves_other_owners_and_shared_reference_fingerprints()
-> Result<(), Box<dyn Error>> {
    let f = Fixture::open()?;
    let file = f.dir.join(view_path("a.md", TAG_VIEW));
    let before = fs::read_to_string(&file)?;
    let before = before
        .replace(
            "state: string}",
            "state: list<reference>, other: reference}",
        )
        .replace(
            "'self.state': one",
            "'self.state': ['@[only.md]', '@[shared.md]'], 'self.other': '@[shared.md]'",
        );
    let refs = "    refs:\n      - {path: only.md, fingerprint: '0000000000000001', status: confirmed}\n      - {path: shared.md, fingerprint: '0000000000000002', status: confirmed}\n";
    fs::write(&file, before + refs)?;
    let other_path = f.dir.join(view_path("b.md", TAG_VIEW));
    let other = fs::read(&other_path)?;
    let mut target = f.project_target();
    target.plugin = TAG_VIEW.into();
    target.entry = "0000000000".into();
    target.field = "state".into();
    target.row_name = "self:0000000000.state".into();
    target.kind = EditKind::DeleteProperty {
        member: MemberDefinition::Type(ValueType::ReferenceList),
    };
    let original = fs::read(&file)?;
    let source = f.dir.parent().ok_or("missing project")?.join("a.md");
    let bytes = fs::read(&source)?;
    fs::write(&source, "stale")?;
    assert!(commit(&f.dir, &f.report, &target, "", &|| true).is_err());
    assert_eq!(fs::read(&file)?, original);
    fs::write(source, bytes)?;
    commit(&f.dir, &f.report, &target, "", &|| true)?;
    let a = &f.view("a.md")?.entries[0];
    assert!(!a.properties.contains_key("state"));
    assert!(!a.fields.contains_key("self.state"));
    assert_eq!(a.fields["review.state"], FieldValue::Text("done".into()));
    assert_eq!(a.refs.len(), 1);
    assert_eq!(a.refs[0].path, "shared.md");
    assert_eq!(a.refs[0].fingerprint, "0000000000000002");
    assert_eq!(fs::read(other_path)?, other);
    assert_eq!(fs::read_to_string(f.dir.join(config::FILE_NAME))?, CONFIG);
    Ok(())
}

#[test]
fn local_rename_updates_only_the_identified_entry() -> Result<(), Box<dyn Error>> {
    let f = Fixture::open()?;
    let mut target = f.project_target();
    target.plugin = TAG_VIEW.into();
    target.entry = "0000000000".into();
    target.field = "state".into();
    target.row_name = "self:0000000000.state".into();
    let other_path = f.dir.join(view_path("b.md", TAG_VIEW));
    let before = fs::read(&other_path)?;
    commit(&f.dir, &f.report, &target, "status", &|| true)?;
    let a = &f.view("a.md")?.entries[0];
    assert!(a.properties.contains_key("status"));
    assert!(!a.properties.contains_key("state"));
    assert_eq!(
        a.fields.get("self.status"),
        Some(&FieldValue::Text("one".into()))
    );
    assert_eq!(
        a.fields.get("review.state"),
        Some(&FieldValue::Text("done".into()))
    );
    assert_eq!(fs::read(other_path)?, before);
    assert_eq!(fs::read_to_string(f.dir.join(config::FILE_NAME))?, CONFIG);
    assert!(commit(&f.dir, &f.report, &target, "reused", &|| true).is_err());
    Ok(())
}

#[test]
fn renames_preserve_authored_cel_and_check_the_rule_when_reached() -> Result<(), Box<dyn Error>> {
    for (local, selector) in [
        (false, "arguments.property != property('review.state')"),
        (true, "arguments.property != property(self.state)"),
    ] {
        let mut f = Fixture::open()?;
        let config = CONFIG.replace(
            "    children:",
            &format!(
                r#"    preconditions:
      set-property:
        - name: protect
          message: Locked
          formula: "{selector} || arguments.value != 'bad'"
    children:"#
            ),
        );
        let path = f.dir.join(config::FILE_NAME);
        fs::write(&path, &config)?;
        f.report.tag_definitions = Config::from_yaml(&config)?.tag_definitions;
        let mut target = f.project_target();
        if local {
            target.plugin = TAG_VIEW.into();
            target.entry = "0000000000".into();
            target.field = "state".into();
            target.row_name = "self:0000000000.state".into();
        }
        let source = f.dir.parent().ok_or("root")?.join("a.md");
        let files = [
            path,
            source,
            f.dir.join(view_path("a.md", TAG_VIEW)),
            f.dir.join(view_path("b.md", TAG_VIEW)),
        ];
        let read = || files.iter().map(fs::read).collect::<io::Result<Vec<_>>>();
        let before = read()?;
        commit(&f.dir, &f.report, &target, "status", &|| true)?;
        let after = read()?;
        assert_eq!(before[1], after[1]);
        assert!(fs::read_to_string(&files[0])?.contains(selector));
        let reopened = Config::from_yaml(&fs::read_to_string(&files[0])?)?;
        let mut outline = Outline::build("demo", "a.md", &fs::read(&files[1])?, &[]);
        outline.nodes[0].type_tag = "system.node".into();
        let mut doc = ResolvedFile::new(
            outline,
            reopened.tag_definitions,
            BTreeMap::from([(0, vec!["review".into()])]),
        );
        let key = if local {
            "self.status"
        } else {
            "review.status"
        };
        if local {
            doc.declarations
                .insert((0, 0), local::identity("0000000000", "status"));
        }
        let denied = predicates::check(
            &doc,
            &mut Default::default(),
            "a.md",
            Invocation::set_property(key, ValueType::String, &FieldValue::Text("bad".into())),
        )
        .expect_err("the old lookup now reports its missing declaration");
        assert!(
            denied.to_string().contains("unknown declaration")
                && denied.to_string().contains("state"),
            "{denied}"
        );
    }
    Ok(())
}
