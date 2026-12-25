use std::error::Error;

use crate::config::Config;
use crate::tags::ValueType;
use crate::view::{FieldValue, ViewFile};
use crate::yaml;

const PROJECT: &str = r##"schema: 1
tag-definitions:
  review:
    final: true
    color: '#334455'
    children: [note]
    properties:
      steps: {type: 'list<integer>', allowed-values: [1, 2, 3], required: true}
      label: string
    fields: {review.steps: [2, 1, 2]}
    child-defaults: {note: {review.steps: [3, 1, 3]}}
  branch: {color: '#334455', tags: [review]}
  leaf: {color: '#334455', tags: [branch]}
  sibling: {color: '#334455', tags: [review]}
"##;

const VIEW: &str = r#"schema: 1
entries:
  - anchor: {path: 'notes.md#item', fingerprint: '0000000000000001', status: confirmed}
    properties:
      labels: {type: 'list<string>', allowed-values: ['x,y', '@[literal]']}
    fields:
      tags: [review]
      review.steps: [3, 2, 3]
      review.label: 'x,y'
      'self.labels': ['x,y', '@[literal]', 'x,y']
"#;

#[test]
fn schema_two_project_and_view_keep_typed_values_when_reopened() -> Result<(), Box<dyn Error>> {
    let old_project = PROJECT.replacen("schema: 1", "schema: 2", 1);
    assert_eq!(
        Config::from_yaml(&old_project)?,
        Config::from_yaml(PROJECT)?
    );
    let old_view = VIEW.replacen("schema: 1", "schema: 2", 1);
    let view = ViewFile::from_yaml(&old_view)?;
    assert_eq!(view, ViewFile::from_yaml(VIEW)?);
    let saved = yaml::to_string(&view)?;
    assert!(saved.starts_with("schema: 1\n"));
    assert_eq!(ViewFile::from_yaml(&saved)?, view);
    Ok(())
}

fn integers(items: &[i64]) -> FieldValue {
    FieldValue::Values(items.iter().copied().map(FieldValue::Integer).collect())
}

#[test]
fn editing_an_inherited_list_detaches_that_branch_and_preserves_duplicate_order()
-> Result<(), Box<dyn Error>> {
    let mut defs = Config::from_yaml(PROJECT)?.tag_definitions;
    assert!(defs.is_final("review"));
    let key = "review.steps";
    for owner in ["branch", "leaf", "sibling"] {
        assert_eq!(
            defs.prototype_field_value(owner, &[], key),
            Some(integers(&[2, 1, 2]))
        );
    }
    assert_eq!(defs.local_tag_field("branch", key), None);
    defs.set_tag_field("review", key, "[2,1,2,3]")?;
    assert_eq!(
        defs.tag_property_value("branch", key).as_deref(),
        Some("[2,1,2,3]")
    );
    defs.set_tag_field("branch", key, "[2,1,2,3,1]")?;
    defs.set_tag_field("review", key, "[1]")?;
    assert_eq!(
        defs.local_tag_field("branch", key).as_deref(),
        Some("[2,1,2,3,1]")
    );
    assert_eq!(
        defs.prototype_field_value("leaf", &[], key),
        Some(integers(&[2, 1, 2, 3, 1]))
    );
    assert_eq!(
        defs.prototype_field_value("sibling", &[], key),
        Some(integers(&[1]))
    );
    Ok(())
}

#[test]
fn tag_fields_and_child_defaults_check_choices_and_allow_empty_lists() -> Result<(), Box<dyn Error>>
{
    let mut defs = Config::from_yaml(PROJECT)?.tag_definitions;
    let key = "review.steps";
    assert_eq!(
        defs.effective_child_defaults("branch", &[])?["note"][key],
        integers(&[3, 1, 3])
    );
    defs.set_child_default("review", "note", key, "[2,1,2]")?;
    for bad in ["[2,4,2]", r#"[2,"1"]"#] {
        assert!(defs.set_tag_field("review", key, bad).is_err(), "{bad}");
        assert!(
            defs.set_child_default("review", "note", key, bad).is_err(),
            "{bad}"
        );
    }
    assert_eq!(
        defs.prototype_field_value("review", &[], key),
        Some(integers(&[2, 1, 2]))
    );
    assert_eq!(
        defs.effective_child_defaults("branch", &[])?["note"][key],
        integers(&[2, 1, 2])
    );
    for fragment in ["[2, 1, 2]", "[3, 1, 3]"] {
        assert!(Config::from_yaml(&PROJECT.replace(fragment, "[]")).is_ok());
        let bad = "[1, 4]";
        assert!(
            Config::from_yaml(&PROJECT.replace(fragment, bad)).is_err(),
            "{fragment} ⇒ {bad}"
        );
    }
    Ok(())
}

#[test]
fn view_round_trip_preserves_scalar_project_list_and_node_local_list_values()
-> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(PROJECT)?.tag_definitions;
    let view = ViewFile::from_yaml(VIEW)?;
    let encoded = yaml::to_string(&view)?;
    let reopened = ViewFile::from_yaml(&encoded)?;
    assert_eq!(view, reopened);
    let entry = &reopened.entries[0];
    assert_eq!(entry.fields["review.label"], FieldValue::Text("x,y".into()));
    assert_eq!(entry.fields["review.steps"], integers(&[3, 2, 3]));
    let local = FieldValue::Texts(["x,y", "@[literal]", "x,y"].map(String::from).to_vec());
    assert_eq!(entry.fields["self.labels"], local);
    let assignment = defs.assignment_for_entry(None, entry)?;
    let row = assignment
        .properties
        .iter()
        .find(|row| row.key == "self.labels")
        .ok_or("missing local list row")?;
    assert_eq!(row.kind, ValueType::StringList);
    let definition = defs
        .entry_property_definition(entry, "self.labels")
        .ok_or("missing local declaration")?;
    assert_eq!(definition.parse(&row.value), Some(local));
    assert_eq!(definition.parse("[]"), Some(FieldValue::Texts(vec![])));

    let mut empty = entry.clone();
    empty.fields.insert("review.steps".into(), integers(&[]));
    defs.assignment_for_entry(None, &empty)?;
    for (field, invalid) in [
        ("self.labels", FieldValue::Texts(vec!["unknown".into()])),
        ("review.steps", integers(&[1, 4])),
        ("review.steps", FieldValue::Texts(vec!["bad".into()])),
    ] {
        let mut edited = entry.clone();
        edited.fields.insert(field.into(), invalid);
        assert!(defs.assignment_for_entry(None, &edited).is_err(), "{field}");
    }
    Ok(())
}
