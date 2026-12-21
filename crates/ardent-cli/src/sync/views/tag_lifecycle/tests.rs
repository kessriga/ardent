use std::error::Error;
use std::fs;

use ardent_core::config::Config;
use ardent_core::view::{FieldValue, ViewFile};
use ardent_core::yaml;
use serde_json::{Value, json};
use tempfile::tempdir;

use super::*;

fn report(definitions: &TagDefinitions) -> Report {
    Report {
        tag_definitions: definitions.clone(),
        outlines_complete: true,
        ..Report::default()
    }
}

fn preview(dir: &Path, defs: &TagDefinitions, name: &str) -> io::Result<(usize, String)> {
    super::preview(dir, &mut report(defs), name)
}

fn commit(
    dir: &Path,
    defs: &TagDefinitions,
    name: &str,
    replacement: Option<&str>,
    revision: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    super::commit(dir, &mut report(defs), name, replacement, revision, active)
}

const CONFIG: &str = r#"schema: 1
tag-definitions:
  issue:
    properties:
      priority: integer # keep order
      label: string
  reviewer:
    tags: [issue]
    properties:
      route: {type: list<tag>, allowed-values: [issue, reviewer]}
      memo: string
      handoff: {type: list<tag>, required: true}
    fields: {reviewer.route: [issue, reviewer, issue], reviewer.memo: issue, reviewer.handoff: [issue], issue.priority: 8}
    children: [note]
    child-defaults: {note: {issue.priority: 5}}
  issue.other:
    properties: {priority: integer}
  bug: {base: issue}
  defect: {base: bug}
"#;
const VIEW: &str = r#"schema: 1
entries:
  - id: '0000000000'
    anchor: {path: a.md, fingerprint: '0000000000000000', status: confirmed}
    fields: {tags: [issue, reviewer], issue.priority: 3, issue.other.priority: 9, '@self.label': issue}
    properties: {label: string}
  - id: '0000000001'
    anchor: {path: 'a.md#Gone', fingerprint: '0000000000000001', status: orphan}
    fields: {}
    owned-empty: [issue.label]
"#;
const TAGS: &str = "views/a.md/@tags.yaml";

#[test]
fn rename_moves_typed_uses_and_preserves_strings_and_hidden_values() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    fs::write(dir.path().join(FILE_NAME), CONFIG)?;
    layout::write_atomic(dir.path(), TAGS, VIEW.as_bytes())?;
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let (count, rev) = preview(dir.path(), &defs, "issue")?;
    assert_eq!(count, 5);
    assert!(commit(dir.path(), &defs, "issue", Some("bug"), &rev, &|| true).is_err());
    commit(dir.path(), &defs, "issue", Some("ticket"), &rev, &|| true)?;
    let saved = fs::read_to_string(dir.path().join(FILE_NAME))?;
    assert!(saved.contains("priority: integer # keep order"), "{saved}");
    let cfg: Value = yaml::read_project_record(&saved)?;
    let tags = &cfg["tag-definitions"];
    assert_eq!(tags["bug"]["base"], "ticket");
    assert_eq!(tags["defect"]["base"], "bug");
    assert_eq!(
        tags["reviewer"]["properties"]["route"]["allowed-values"],
        json!(["ticket", "reviewer"])
    );
    assert_eq!(
        tags["reviewer"]["fields"]["reviewer.route"],
        json!(["ticket", "reviewer", "ticket"])
    );
    assert_eq!(tags["reviewer"]["fields"]["reviewer.memo"], "issue");
    assert_eq!(
        tags["reviewer"]["child-defaults"]["note"]["ticket.priority"],
        5
    );
    let view = ViewFile::from_yaml(&fs::read_to_string(dir.path().join(TAGS))?)?;
    assert_eq!(
        view.entries[0].fields["ticket.priority"],
        FieldValue::Integer(3)
    );
    assert_eq!(
        view.entries[0].fields["issue.other.priority"],
        FieldValue::Integer(9)
    );
    assert_eq!(
        view.entries[1].owned_empty,
        BTreeSet::from(["ticket.label".into()])
    );
    Ok(())
}

#[test]
fn renaming_a_tag_keeps_yaml_tagged_expressions() -> Result<(), Box<dyn Error>> {
    let temp = tempdir()?;
    let config_path = temp.path().join(FILE_NAME);
    let text = r#"schema: 1
tag-definitions:
  base:
    properties: {caption: string}
    computed:
      base.caption: !template 'hello $name' # keep the template
  another:
    tags: [base]
    computed: {base.caption: !formula node.kind}
"#;
    fs::write(&config_path, text)?;
    let defs = Config::from_yaml(text)?.tag_definitions;
    let (_, revision) = preview(temp.path(), &defs, "base")?;
    commit(
        temp.path(),
        &defs,
        "base",
        Some("renamed"),
        &revision,
        &|| true,
    )?;
    let updated = fs::read_to_string(&config_path)?;
    Config::from_yaml(&updated)?;
    assert!(
        updated.contains("renamed.caption: !template 'hello $name' # keep the template"),
        "{updated}"
    );
    assert!(
        updated.contains("renamed.caption: !formula node.kind"),
        "{updated}"
    );
    super::migration::preview_update_config(temp.path(), &updated)?;
    Ok(())
}

#[test]
fn rename_and_delete_project_tags_with_computed_declarations() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    let config_path = dir.path().join(FILE_NAME);
    let original = r#"schema: 1
tag-definitions:
  base: {properties: {priority: integer}}
  foo:
    tags: [base]
    properties: {caption: string}
    computed: {foo.caption: {formula: node.kind}}
  derived:
    tags: [foo]
    computed:
      foo.caption: {template: literal foo.caption}
      base.priority: {formula: '3'}
      system.node.label: {template: alias}
  independent:
    tags: [foo, base]
    computed: {base.priority: {formula: '4'}}
"#;
    fs::write(&config_path, original)?;
    let defs = Config::from_yaml(original)?.tag_definitions;
    let (_, rev) = preview(dir.path(), &defs, "foo")?;
    commit(dir.path(), &defs, "foo", Some("renamed"), &rev, &|| true)?;
    let saved = fs::read_to_string(&config_path)?;
    let cfg: Value = yaml::read_project_record(&saved)?;
    let tags = &cfg["tag-definitions"];
    assert_eq!(
        tags["renamed"]["computed"],
        json!({"renamed.caption": {"formula": "node.kind"}})
    );
    assert_eq!(
        tags["derived"]["computed"]["renamed.caption"],
        json!({"template": "literal foo.caption"})
    );
    let defs = Config::from_yaml(&saved)?.tag_definitions;
    let (_, rev) = preview(dir.path(), &defs, "renamed")?;
    commit(dir.path(), &defs, "renamed", None, &rev, &|| true)?;
    let saved = fs::read_to_string(&config_path)?;
    Config::from_yaml(&saved)?;
    let cfg: Value = yaml::read_project_record(&saved)?;
    let tags = &cfg["tag-definitions"];
    assert!(tags.get("renamed").is_none());
    assert_eq!(
        tags["derived"]["computed"],
        json!({"system.node.label": {"template": "alias"}})
    );
    assert_eq!(
        tags["independent"]["computed"],
        json!({"base.priority": {"formula": "4"}})
    );
    Ok(())
}

#[test]
fn deletion_cannot_check_required_values_after_incomplete_discovery() -> Result<(), Box<dyn Error>>
{
    let dir = tempdir()?;
    fs::write(dir.path().join(FILE_NAME), CONFIG)?;
    layout::write_atomic(dir.path(), TAGS, VIEW.as_bytes())?;
    let mut report = report(&Config::from_yaml(CONFIG)?.tag_definitions);
    report.outlines_complete = false;
    let revision = super::revision(dir.path(), &mut report, "issue")?;
    let error = super::commit(dir.path(), &mut report, "issue", None, &revision, &|| true)
        .expect_err("cannot check every receiver");
    assert!(error.to_string().contains("affected nodes"), "{error}");
    assert_eq!(fs::read_to_string(dir.path().join(FILE_NAME))?, CONFIG);
    assert_eq!(fs::read_to_string(dir.path().join(TAGS))?, VIEW);
    Ok(())
}

#[test]
fn delete_retires_declarations_and_rechecks_the_reviewed_inventory() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    fs::write(dir.path().join(FILE_NAME), CONFIG)?;
    layout::write_atomic(dir.path(), TAGS, VIEW.as_bytes())?;
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let (_, rev) = preview(dir.path(), &defs, "issue")?;
    assert!(commit(dir.path(), &defs, "issue", None, &rev, &|| false).is_err());
    assert_eq!(fs::read_to_string(dir.path().join(FILE_NAME))?, CONFIG);
    let other_view = VIEW
        .replace("a.md", "b.md")
        .replace("id: '0000000000'", "id: '0000000002'")
        .replace("id: '0000000001'", "id: '0000000003'");
    layout::write_atomic(dir.path(), "views/b.md/@tags.yaml", other_view.as_bytes())?;
    assert!(commit(dir.path(), &defs, "issue", None, &rev, &|| true).is_err());
    let (count, rev) = preview(dir.path(), &defs, "issue")?;
    assert_eq!(count, 7);
    commit(dir.path(), &defs, "issue", None, &rev, &|| true)?;
    let saved = fs::read_to_string(dir.path().join(FILE_NAME))?;
    let cfg: Value = yaml::read_project_record(&saved)?;
    let tags = &cfg["tag-definitions"];
    assert!(tags.get("issue").is_none());
    assert_eq!(tags["bug"]["base"], "system.tag");
    assert_eq!(tags["defect"]["base"], "bug");
    assert_eq!(
        tags["reviewer"]["fields"],
        json!({"reviewer.memo":"issue","reviewer.route":["reviewer"]})
    );
    for path in [TAGS, "views/b.md/@tags.yaml"] {
        let view = ViewFile::from_yaml(&fs::read_to_string(dir.path().join(path))?)?;
        assert!(!view.entries[0].fields.contains_key("issue.priority"));
        assert!(view.entries[1].owned_empty.is_empty());
    }
    Ok(())
}

#[test]
fn deletion_keeps_independent_paths_and_recreation_starts_empty() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    let config = "schema: 1\ntag-definitions:\n  base: {properties: {priority: integer}}\n  issue: {tags: [base], properties: {priority: integer}}\n  unused: {}\n  keeper: {base: issue, tags: [base], fields: {base.priority: 4, issue.priority: 3}}\n";
    fs::write(dir.path().join(FILE_NAME), config)?;
    let defs = Config::from_yaml(config)?.tag_definitions;
    let (unused, _) = preview(dir.path(), &defs, "unused")?;
    assert_eq!(unused, 0);
    let (count, rev) = preview(dir.path(), &defs, "issue")?;
    assert_eq!(count, 1);
    commit(dir.path(), &defs, "issue", None, &rev, &|| true)?;
    let saved = fs::read_to_string(dir.path().join(FILE_NAME))?;
    let cfg: Value = yaml::read_project_record(&saved)?;
    assert_eq!(
        cfg["tag-definitions"]["keeper"]["fields"],
        json!({"base.priority":4})
    );
    let mut recreated = cfg;
    recreated["tag-definitions"]["issue"] = json!({"properties":{"priority":"integer"}});
    recreated["tag-definitions"]["keeper"]["base"] = "issue".into();
    let defs = Config::from_yaml(&yaml::to_string(&recreated)?)?.tag_definitions;
    assert!(
        defs.tag_property_value("keeper", "issue.priority")
            .is_none()
    );
    assert_eq!(
        defs.tag_property_value("keeper", "base.priority")
            .as_deref(),
        Some("4")
    );
    Ok(())
}

#[test]
fn type_fallback_retires_unreachable_builtin_values_and_empty_markers() -> Result<(), Box<dyn Error>>
{
    let dir = tempdir()?;
    let config = "schema: 1\ntag-definitions:\n  base: {properties: {memo: string}}\n  setting: {base: system.property, tags: [base]}\n  option: {base: setting, fields: {system.property.inline: true}, owned-empty: [base.memo]}\n  choice: {base: setting, tags: [system.property, base], fields: {system.property.inline: true}, owned-empty: [base.memo]}\n";
    fs::write(dir.path().join(FILE_NAME), config)?;
    let defs = Config::from_yaml(config)?.tag_definitions;
    let (count, rev) = preview(dir.path(), &defs, "setting")?;
    assert_eq!(count, 2);
    commit(dir.path(), &defs, "setting", None, &rev, &|| true)?;
    let text = fs::read_to_string(dir.path().join(FILE_NAME))?;
    let cfg: Value = yaml::read_project_record(&text)?;
    let tags = &cfg["tag-definitions"];
    assert_eq!(tags["option"]["base"], "system.tag");
    assert_eq!(tags["option"]["fields"], json!({}));
    assert!(tags["option"].get("owned-empty").is_none());
    assert_eq!(
        tags["choice"]["fields"],
        json!({"system.property.inline":true})
    );
    assert_eq!(tags["choice"]["owned-empty"], json!(["base.memo"]));
    Ok(())
}

#[test]
fn renaming_a_merged_tag_preserves_the_other_definitions() -> Result<(), Box<dyn Error>> {
    let dir = tempdir()?;
    let config = "schema: 1\ntag-definitions:\n  <<: {issue: {properties: {rank: integer}}}\n  other: {base: issue}\n";
    fs::write(dir.path().join(FILE_NAME), config)?;
    let defs = Config::from_yaml(config)?.tag_definitions;
    let (count, rev) = preview(dir.path(), &defs, "issue")?;
    assert_eq!(count, 1);
    commit(dir.path(), &defs, "issue", Some("ticket"), &rev, &|| true)?;
    let saved = fs::read_to_string(dir.path().join(FILE_NAME))?;
    let cfg: Value = yaml::read_project_record(&saved)?;
    assert_eq!(
        cfg["tag-definitions"],
        json!({
            "ticket": {"properties": {"rank": "integer"}},
            "other": {"base": "ticket"}
        })
    );
    Ok(())
}

#[test]
fn an_ambiguous_anchor_allows_rename_but_blocks_deletion() -> Result<(), Box<dyn Error>> {
    use crate::sync::{Project, Run};
    use ardent_core::project_tags::TagHost;

    let temp = tempdir()?;
    let root = temp.path();
    let dir = root.join(layout::ARDENT_DIR);
    let config = "schema: 1\nformats: {markdown: {}}\ntag-definitions:\n  base: {properties: {rank: integer}}\n  issue: {tags: [base]}\ntag-extensions:\n  markdown.paragraph: {tags: [base]}\n";
    fs::create_dir(&dir)?;
    fs::write(dir.join(FILE_NAME), config)?;
    let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
    let installed = dir.join("plugins/markdown");
    fs::create_dir_all(&installed)?;
    for name in ["plugin.yaml", "format.wasm"] {
        fs::copy(package.join(name), installed.join(name))?;
    }
    fs::write(root.join("a.md"), "# First\n\nKeep my rank.\n")?;
    let project = Project::new(root);
    let synced = sync::run_at(&project, Run::Browse { verify: None })
        .map_err(|error| io::Error::other(error.to_string()))?;
    assert!(synced.errors.is_empty(), "{:?}", synced.errors);
    let cached = Structure::from_yaml(&fs::read_to_string(
        dir.join(layout::structure_path("a.md")),
    )?)?;
    let paragraph = cached
        .outline
        .nodes
        .iter()
        .find(|n| n.type_tag == "markdown.paragraph")
        .ok_or("missing paragraph")?;
    let saved = format!(
        "schema: 1\nentries:\n  - id: '0000000000'\n    anchor: {{path: '{}', fingerprint: '{}', status: confirmed}}\n    fields: {{tags: [issue], base.rank: 3}}\n",
        paragraph.path, paragraph.fingerprint
    );
    layout::write_atomic(&dir, TAGS, saved.as_bytes())?;
    fs::write(root.join("a.md"), "# First\n")?;
    fs::write(root.join("b.md"), "# Second\n\nKeep my rank.\n")?;
    let (_, revision) = project.tag_uses("issue")?;

    fs::write(root.join("c.md"), "# Third\n\nKeep my rank.\n")?;
    assert!(project.change_tag("issue", None, &revision).is_err());
    let error = project
        .tag_uses("issue")
        .expect_err("ambiguous fingerprint");
    assert!(error.to_string().contains("Resolve its anchor"), "{error}");
    assert_eq!(fs::read_to_string(dir.join(FILE_NAME))?, config);
    assert_eq!(fs::read_to_string(dir.join(TAGS))?, saved);

    let revision = project.tag_revision("issue")?;
    project.change_tag("issue", Some("ticket"), &revision)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAGS))?)?;
    assert_eq!(view.entries[0].fields["base.rank"], FieldValue::Integer(3));
    assert_eq!(
        view.entries[0].fields["tags"],
        FieldValue::Texts(vec!["ticket".into()])
    );

    fs::remove_file(root.join("c.md"))?;
    let (_, revision) = project.tag_uses("ticket")?;
    project.change_tag("ticket", None, &revision)?;
    let view = ViewFile::from_yaml(&fs::read_to_string(dir.join(TAGS))?)?;
    assert_eq!(view.entries[0].fields["base.rank"], FieldValue::Integer(3));
    assert_eq!(view.entries[0].fields["tags"], FieldValue::Texts(vec![]));
    Ok(())
}
