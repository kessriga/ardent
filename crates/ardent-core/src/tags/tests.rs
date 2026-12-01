use super::*;
use crate::config::{Config, ConfigScope};
use crate::{view::ViewFile, yaml};
use std::error::Error;

const CONFIG: &str = include_str!("../../../../examples/.ardent/config.yaml");
const ENTRY: &str = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml");

#[test]
fn diamond_inheritance_and_edits_keep_per_node_values() -> Result<(), Box<dyn Error>> {
    let definitions = Config::from_yaml(CONFIG)?.tag_definitions;
    let view = ViewFile::from_yaml(ENTRY)?;
    let fields = &view.entries[0].fields;
    let mut sibling = fields.clone();
    sibling.insert(
        "review.priority".into(),
        definitions.parse_edit(fields, "review.priority", "7")?,
    );
    let node = definitions.assignment(fields)?;
    let other = definitions.assignment(&sibling)?;
    assert_eq!(
        node.tags,
        [
            ("urgent".into(), Rgb(255, 0, 0)),
            ("review".into(), Rgb(0, 0, 255))
        ]
    );
    assert_eq!(node.properties.len(), 2);
    assert!(node.properties.iter().all(|property| property.inline));
    assert_eq!(node.properties[0].label, "issue.priority");
    assert_eq!(node.properties[1].label, "review.priority");
    assert_eq!(node.properties[0], other.properties[0]);
    assert_eq!(node.properties[1].value, "1");
    assert_eq!(other.properties[1].value, "7");
    assert_eq!(view, ViewFile::from_yaml(&yaml::to_string(&view)?)?);
    Ok(())
}

#[test]
fn short_and_explicitly_hidden_declarations_stay_in_the_modal() -> Result<(), Box<dyn Error>> {
    let entry = ViewFile::from_yaml(ENTRY)?;
    for hidden in [
        "integer",
        "{type: integer}",
        "{type: integer, inline: false}",
    ] {
        let config = CONFIG.replacen("{type: integer, inline: true}", hidden, 1);
        let defs = Config::from_yaml(&config)?.tag_definitions;
        let assignment = defs.assignment(&entry.entries[0].fields)?;
        assert!(
            !assignment
                .properties
                .iter()
                .find(|p| p.key == "issue.priority")
                .ok_or("missing issue priority")?
                .inline
        );
        assert!(
            assignment
                .properties
                .iter()
                .find(|p| p.key == "review.priority")
                .ok_or("missing review priority")?
                .inline
        );
    }
    Ok(())
}

#[test]
fn an_unset_member_still_qualifies_another_members_label() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let mut fields = ViewFile::from_yaml(ENTRY)?.entries.remove(0).fields;
    fields.shift_remove("issue.priority");
    let node = defs.assignment(&fields)?;
    assert_eq!(node.member_keys, ["issue.priority", "review.priority"]);
    assert_eq!(node.properties.len(), 1);
    assert_eq!(node.properties[0].label, "review.priority");
    Ok(())
}

#[test]
fn custom_tags_share_declarations_from_format_bases() -> Result<(), Box<dyn Error>> {
    let config = CONFIG.replace("base: [issue]", "base: [issue, markdown.checkbox]");
    let mut defs = Config::from_yaml(&config)?.tag_definitions;
    assert_eq!(defs.format_bases(), BTreeSet::from(["markdown.checkbox"]));
    let mut fields = ViewFile::from_yaml(ENTRY)?.entries.remove(0).fields;
    fields.insert("markdown.item.done".into(), FieldValue::Flag(true));
    assert!(defs.assignment(&fields).is_err());
    assert!(defs.resolve_formats(BTreeMap::new()).is_err());
    defs.resolve_formats(BTreeMap::from([
        (
            "markdown.checkbox".into(),
            FormatTag {
                base: vec!["markdown.item".into()],
                properties: BTreeMap::new(),
            },
        ),
        (
            "markdown.item".into(),
            FormatTag {
                base: vec!["root".into()],
                properties: BTreeMap::from([(
                    "done".into(),
                    MemberDefinition::Type(ValueType::Boolean),
                )]),
            },
        ),
    ]))?;
    let node = defs.assignment(&fields)?;
    assert_eq!(
        node.member_keys,
        ["issue.priority", "markdown.item.done", "review.priority"]
    );
    assert_eq!(
        node.properties
            .iter()
            .find(|p| p.key == "markdown.item.done")
            .map(|p| p.label.as_str()),
        Some("done")
    );
    assert_eq!(
        defs.parse_edit(&fields, "markdown.item.done", "false")?,
        FieldValue::Flag(false)
    );
    assert!(
        defs.parse_edit(&fields, "markdown.item.done", "unfinished")
            .is_err()
    );
    assert!(defs.is_format_member("markdown.checkbox", "markdown.item.done"));
    assert!(!defs.is_format_member("markdown.heading", "markdown.item.done"));
    assert!(!defs.is_format_member("markdown.checkbox", "issue.priority"));
    assert!(defs.is_format_member("markdown.heading", "root.type"));
    assert!(defs.is_format_member("markdown.heading", "root.tags"));
    Ok(())
}

#[test]
fn invalid_declarations_and_wrong_value_types_are_rejected() -> Result<(), Box<dyn Error>> {
    for invalid in [
        CONFIG.replace("base: [tag]", "base: [urgent]"),
        CONFIG.replace("base: [tag]", "base: [unknown]"),
        CONFIG.replace("base: [tag]", "base: [root]"),
        CONFIG.replace("base: [tag]", "base: [markdown.checkbox]"),
        CONFIG.replace("base: [tag]", "base: [tag, unknown.checkbox]"),
        CONFIG.replace("base: [tag]", "base: [tag, markdown.invalid.path]"),
        CONFIG.replace("#888888", "gray"),
        CONFIG.replace("inline: true", "inlien: true"),
        CONFIG.replace("  urgent:", "  root:"),
        CONFIG.replace("  urgent:", "  tag:"),
        CONFIG.replace("  urgent:", "  markdown.checkbox:"),
        CONFIG.replace("color: \"#888888\"", "unknown: true"),
        CONFIG.replace(
            "priority: {type: integer, inline: true}",
            "priority: integer\n      priority: boolean",
        ),
    ] {
        assert!(Config::browse_settings(&invalid).is_err());
    }
    assert!(ConfigScope::User.parse(CONFIG).is_err());
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let mut fields = ViewFile::from_yaml(ENTRY)?.entries.remove(0).fields;
    assert!(defs.parse_edit(&fields, "issue.priority", "soon").is_err());
    assert!(defs.parse_edit(&fields, "tags", "review").is_err());
    fields.insert("issue.priority".into(), FieldValue::Flag(true));
    assert!(defs.assignment(&fields).is_err());
    fields.shift_remove("issue.priority");
    fields.insert("type".into(), FieldValue::Text("arbitrary".into()));
    assert!(defs.assignment(&fields).is_err());
    Ok(())
}

#[test]
fn repeated_tags_preserve_assignment_order_and_a_single_label() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let fields = Fields::from([
        (
            "tags".into(),
            FieldValue::Texts(vec!["urgent".into(), "urgent".into()]),
        ),
        ("issue.priority".into(), FieldValue::Integer(3)),
    ]);
    let assignment = defs.assignment(&fields)?;
    assert_eq!(assignment.tags.len(), 1);
    assert_eq!(assignment.properties[0].label, "priority");
    let keys = [
        "team.issue.priority",
        "other.issue.priority",
        "review.priority",
        "root.type",
    ]
    .map(str::to_owned);
    let labels = distinct_labels(&keys);
    assert_eq!(labels["team.issue.priority"], "team.issue.priority");
    assert_eq!(labels["review.priority"], "review.priority");
    assert_eq!(labels["root.type"], "type");
    Ok(())
}
