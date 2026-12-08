use std::collections::BTreeMap;
use std::error::Error;

use crate::config::Config;
use crate::tags::PropertyDefinition;
use crate::view::{FieldValue, ViewFile};
use crate::yaml;

const VIEW: &str = "schema: 1
entries:
  - id: 8m2tw4g6kp
    created: 2026-11-30T00:00:00Z
    anchor: {path: 'a.rs#fn old', fingerprint: '0000000000000001', status: confirmed}
    fields: {review.score: 0}
";

const PROJECT: &str = r##"schema: 1
tag-definitions:
  base:
    color: "#4477aa"
    properties: {priority: integer}
    fields: {base.priority: 3}
  branch:
    color: "#4477aa"
    tags: [base]
    owned-empty: [base.priority]
  leaf: {color: "#4477aa", tags: [branch]}
  tip: {color: "#4477aa", tags: [leaf]}
"##;

#[test]
fn owned_empty_survives_node_remap_and_reopen() -> Result<(), Box<dyn Error>> {
    let mut view = ViewFile::from_yaml(VIEW)?;
    let original = yaml::to_string(&view)?;
    assert_eq!(view, yaml::read(&original, 1)?);

    view.entries[0].owned_empty.insert("review.priority".into());
    let encoded = yaml::to_string(&view)?;
    assert_eq!(view, yaml::read(&encoded, 1)?);
    let mut reopened = ViewFile::from_yaml(&encoded)?;
    assert_eq!(view.entries, reopened.entries);
    let moves = BTreeMap::from([("a.rs#fn old".into(), "a.rs#fn new".into())]);
    assert!(reopened.remap_node_paths(&moves));
    let after_move = ViewFile::from_yaml(&yaml::to_string(&reopened)?)?;
    assert_eq!(after_move.entries[0].anchor.link.path, "a.rs#fn new");
    assert_eq!(
        after_move.entries[0].owned_empty,
        view.entries[0].owned_empty
    );
    assert_eq!(after_move.entries[0].fields, view.entries[0].fields);
    Ok(())
}

#[test]
fn view_rejects_conflicting_and_invalid_empty_ownership() {
    for keys in [
        "[review.score]",
        "[review.priority, review.priority]",
        "[priority]",
    ] {
        let mut text = VIEW.to_owned();
        text.push_str(&format!("    owned-empty: {keys}\n"));
        assert!(ViewFile::from_yaml(&text).is_err(), "{text}");
    }
}

#[test]
fn editing_an_inherited_tag_field_detaches_its_descendants_from_the_original_provider()
-> Result<(), Box<dyn Error>> {
    let key = "base.priority";
    let project = PROJECT.replace("    owned-empty: [base.priority]\n", "");
    let mut tags = Config::from_yaml(&project)?.tag_definitions;
    assert_eq!(tags.tag_property_value("tip", key).as_deref(), Some("3"));
    tags.set_tag_field("base", key, "5")?;
    assert_eq!(tags.tag_property_value("tip", key).as_deref(), Some("5"));
    tags.set_tag_field("branch", key, "0")?;
    tags.set_tag_field("base", key, "7")?;
    for owner in ["branch", "leaf", "tip"] {
        assert_eq!(tags.tag_property_value(owner, key).as_deref(), Some("0"));
    }
    Ok(())
}

#[test]
fn a_tag_owning_an_empty_value_masks_ancestors_until_a_new_value_is_written()
-> Result<(), Box<dyn Error>> {
    let key = "base.priority";
    let mut tags = Config::from_yaml(PROJECT)?.tag_definitions;
    assert_eq!(tags.tag_property_value("base", key).as_deref(), Some("3"));
    tags.set_tag_field("base", key, "8")?;
    for owner in ["branch", "leaf", "tip"] {
        assert_eq!(tags.tag_property_value(owner, key), None);
    }
    assert_eq!(
        tags.set_tag_field("branch", key, "0")?,
        Some(FieldValue::Integer(0))
    );
    assert_eq!(tags.tag_property_value("tip", key).as_deref(), Some("0"));
    Ok(())
}

#[test]
fn project_rejects_an_owned_empty_required_property() {
    let project = PROJECT.replace(
        "priority: integer",
        "priority: {value-type: integer, required: true}",
    );
    assert!(Config::from_yaml(&project).is_err());
}

#[test]
fn clearing_a_tag_color_keeps_the_tag_and_its_writable_color_setting() -> Result<(), Box<dyn Error>>
{
    use crate::properties::DeclarationField::TagColor;
    let mut defs = Config::from_yaml(PROJECT)?.tag_definitions;
    defs.set_declaration_field("tag-definitions", "base", TagColor, "")?;
    assert_eq!(defs.tag_color("base"), None);
    assert_eq!(
        defs.declaration_edit("base", TagColor)
            .ok_or("missing color row")?
            .value,
        ""
    );
    defs.set_declaration_field("tag-definitions", "base", TagColor, "#224466")?;
    assert_eq!(
        defs.tag_color("base").ok_or("missing color")?.to_string(),
        "#224466"
    );
    let plain = Config::from_yaml("schema: 1\ntag-definitions: {plain: {}}\n")?.tag_definitions;
    assert!(plain.contains_tag("plain"));
    assert_eq!(plain.tag_color("plain"), None);
    for key in [
        "system.property.required",
        "system.property.inline",
        "system.property.inherit-value",
        "system.action.enabled",
    ] {
        assert!(
            plain
                .property_definition(key)
                .ok_or("missing setting")?
                .required,
            "{key}"
        );
    }
    assert!(
        !plain
            .property_definition("system.tag.color")
            .ok_or("missing color")?
            .required
    );
    Ok(())
}

#[test]
fn reset_uses_the_declared_type_and_preserves_choice_and_required_constraints() -> Result<(), String>
{
    for (kind, key, expected) in [
        ("String", "review.note", Some("")),
        ("Boolean", "review.active", Some("false")),
        ("Boolean", "system.root.show-when-empty", Some("true")),
        ("Integer", "review.priority", Some("0")),
        ("Number", "review.weight", Some("0")),
        ("List<Tag>", "review.labels", Some("[]")),
        ("Tag", "review.category", None),
        ("Reference", "review.target", None),
    ] {
        let mut definition = PropertyDefinition::new(kind, false);
        assert_eq!(definition.reset_value(key)?, expected, "{key}");
        definition.required = true;
        assert!(definition.reset_value(key).is_err(), "{key}");
    }
    let mut definition = PropertyDefinition::new("Integer", false);
    definition.allowed_values = Some(vec![FieldValue::Integer(1)]);
    assert!(definition.reset_value("review.priority").is_err());
    Ok(())
}
