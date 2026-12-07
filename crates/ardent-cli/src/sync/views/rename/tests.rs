use std::error::Error;
use std::fs;
use std::time::UNIX_EPOCH;

use ardent_core::config::Config;
use ardent_core::layout;
use ardent_core::outline::Outline;
use ardent_core::structure::{Stamp, Structure};
use ardent_core::tags::ValueType;
use ardent_core::view::ViewFile;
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
                "schema: 1\nentries:\n  - id: '000000000{i}'\n    anchor: {{path: {file}, fingerprint: '{}', status: confirmed}}\n    properties: {{state: string}}\n    fields: {{'@self.state': {local_value}{fields}}}\n{empty}",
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
        a.fields.get("@self.state"),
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
fn local_rename_updates_only_the_identified_entry() -> Result<(), Box<dyn Error>> {
    let f = Fixture::open()?;
    let mut target = f.project_target();
    target.plugin = TAG_VIEW.into();
    target.entry = "0000000000".into();
    target.field = "state".into();
    target.row_name = "@self:0000000000.state".into();
    let other_path = f.dir.join(view_path("b.md", TAG_VIEW));
    let before = fs::read(&other_path)?;
    commit(&f.dir, &f.report, &target, "status", &|| true)?;
    let a = &f.view("a.md")?.entries[0];
    assert!(a.properties.contains_key("status"));
    assert!(!a.properties.contains_key("state"));
    assert_eq!(
        a.fields.get("@self.status"),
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
