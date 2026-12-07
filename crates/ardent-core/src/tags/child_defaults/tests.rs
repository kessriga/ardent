use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use super::super::{FormatTag, TagDefinitions, ValueType};
use crate::config::Config;
use crate::view::FieldValue;

const PROJECT: &str = r##"
schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: "#4477aa"
    children: [note]
    properties: {score: number, done: boolean}
    child-defaults:
      note: {root.description: Review note, review.score: 1.25, review.done: false}
  urgent:
    tags: [review]
    color: "#ff0000"
    child-defaults: {note: {root.description: Urgent note}}
tag-extensions:
  demo.fn:
    child-defaults: {params: {root.show-when-empty: true}}
"##;

fn formats() -> BTreeMap<String, FormatTag> {
    [(
        "demo.fn".into(),
        FormatTag {
            children: vec!["params".into()],
            ..Default::default()
        },
    )]
    .into()
}

fn schema() -> Result<TagDefinitions, Box<dyn Error>> {
    let mut defs = Config::from_yaml(PROJECT)?.tag_definitions;
    defs.resolve_formats(formats(), BTreeSet::new())?;
    Ok(defs)
}

#[test]
fn child_visibility_uses_its_declared_type_until_the_parent_overrides_it()
-> Result<(), Box<dyn Error>> {
    let project = r##"
schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    tags: [demo.fn]
    color: "#4477aa"
    children: [note]
"##;
    let mut defs = Config::from_yaml(project)?.tag_definitions;
    let mut formats = formats();
    formats
        .get_mut("demo.fn")
        .ok_or("missing fn")?
        .child_types
        .insert("params".into(), "demo.args".into());
    formats.insert(
        "demo.args".into(),
        FormatTag {
            show_when_empty: Some(false),
            ..Default::default()
        },
    );
    defs.resolve_formats(formats.clone(), BTreeSet::new())?;
    let visibility = |defs: &TagDefinitions, owner: &str, child: &str| {
        defs.child_default_fields(owner, child)
            .and_then(|fields| fields.into_iter().find(|f| f.key == "root.show-when-empty"))
            .map(|field| (field.value, field.local))
    };
    let hidden = Some((Some("false".into()), None));
    let shown = Some((Some("true".into()), None));
    assert_eq!(visibility(&defs, "demo.fn", "params"), hidden);
    assert_eq!(visibility(&defs, "review", "params"), hidden);
    assert_eq!(visibility(&defs, "review", "note"), shown);
    assert_eq!(visibility(&defs, "review", "unknown"), None);
    defs.set_child_default("demo.fn", "params", "root.show-when-empty", "true")?;
    assert_eq!(visibility(&defs, "review", "params"), shown);
    defs.set_child_default("review", "params", "root.show-when-empty", "false")?;
    assert_eq!(
        visibility(&defs, "review", "params"),
        Some((Some("false".into()), Some("false".into())))
    );
    defs.set_child_default("review", "params", "root.show-when-empty", "")?;
    assert_eq!(visibility(&defs, "review", "params"), shown);
    defs.set_child_default("demo.fn", "params", "root.show-when-empty", "")?;
    assert_eq!(visibility(&defs, "review", "params"), hidden);
    let project = format!("{project}\ntag-extensions:\n  demo.args: {{show-when-empty: true}}");
    let mut defs = Config::from_yaml(&project)?.tag_definitions;
    defs.resolve_formats(formats, BTreeSet::new())?;
    assert_eq!(visibility(&defs, "demo.fn", "params"), shown);
    Ok(())
}

#[test]
fn lists_child_type_members_and_existing_conditional_defaults() -> Result<(), Box<dyn Error>> {
    let project = format!(
        "{PROJECT}  demo.group: {{properties: {{caption: string}}}}\n  demo.args: {{properties: {{count: integer}}}}"
    );
    let mut defs = Config::from_yaml(&project)?.tag_definitions;
    let mut formats = formats();
    formats.get_mut("demo.fn").ok_or("missing fn")?.child_types =
        BTreeMap::from([("params".into(), "demo.args".into())]);
    for (tag, tags) in [
        ("demo.group", vec![]),
        ("demo.args", vec!["demo.group".into()]),
    ] {
        formats.insert(
            tag.into(),
            FormatTag {
                tags,
                is_final: false,
                ..Default::default()
            },
        );
    }
    defs.resolve_formats(formats, BTreeSet::new())?;
    let fields = defs
        .child_default_fields("demo.fn", "params")
        .ok_or("missing params")?;
    let keys: BTreeSet<_> = fields.iter().map(|field| field.key.as_str()).collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "root.description",
            "root.show-when-empty",
            "tag.final",
            "demo.group.caption",
            "demo.args.count"
        ])
    );
    defs.set_child_default("demo.fn", "params", "tag.final", "true")?;
    assert_eq!(
        defs.effective_child_defaults("demo.fn", &[])?["params"]["tag.final"],
        FieldValue::Flag(true)
    );
    defs.set_child_default("demo.fn", "params", "demo.group.caption", "Parameters")?;
    defs.set_child_default("review", "note", "review.score", "")?;
    let fields = defs
        .child_default_fields("review", "note")
        .ok_or("missing note")?;
    assert!(!fields.iter().any(|field| field.key == "review.score"));
    assert!(
        fields
            .iter()
            .any(|field| field.key == "review.done" && field.value.as_deref() == Some("false"))
    );
    Ok(())
}

#[test]
fn inherits_by_child_and_property_and_clears_a_local_override() -> Result<(), Box<dyn Error>> {
    let mut defs = schema()?;
    let fields = defs.effective_child_defaults("demo.fn", &["urgent".into()])?;
    assert_eq!(
        fields["params"]["root.show-when-empty"],
        FieldValue::Flag(true)
    );
    assert_eq!(fields["note"]["review.score"], FieldValue::Number(1.25));
    assert_eq!(fields["note"]["review.done"], FieldValue::Flag(false));
    assert_eq!(
        fields["note"]["root.description"],
        FieldValue::Text("Urgent note".into())
    );
    assert_eq!(
        defs.writable_child_property("root", &[], "review.score")?,
        None
    );
    assert_eq!(
        defs.writable_child_property("root", &["urgent".into()], "review.score")?,
        Some((ValueType::Number, false))
    );
    assert!(defs.effective_child_defaults("root", &[])?.is_empty());
    let field = |defs: &TagDefinitions| {
        defs.child_default_fields("urgent", "note")?
            .into_iter()
            .find(|f| f.key == "review.score")
    };
    let inherited = field(&defs).ok_or("missing field")?;
    assert_eq!(inherited.value.as_deref(), Some("1.25"));
    assert_eq!(inherited.local, None);
    assert_eq!(inherited.section, "tag-definitions");
    defs.set_child_default("urgent", "note", "review.score", "-2.75")?;
    assert_eq!(
        field(&defs).ok_or("missing local")?.local.as_deref(),
        Some("-2.75")
    );
    defs.set_child_default("urgent", "note", "review.score", "")?;
    assert_eq!(field(&defs), Some(inherited));
    assert!(
        defs.set_child_default("demo.fn", "params", "root.show-when-empty", "yes")
            .is_err()
    );
    defs.set_child_default("demo.fn", "params", "root.show-when-empty", "false")?;
    assert_eq!(
        defs.effective_child_defaults("demo.fn", &[])?["params"]["root.show-when-empty"],
        FieldValue::Flag(false)
    );
    Ok(())
}

#[test]
fn validates_names_ownership_and_value_types_before_using_child_defaults()
-> Result<(), Box<dyn Error>> {
    for invalid in [
        PROJECT.replace(
            "note: {root.description: Urgent note}",
            "absent: {root.description: Urgent note}",
        ),
        PROJECT.replace("review.score: 1.25", "review.score: '1.25'"),
        PROJECT.replace("review.done: false", "review.done: 0"),
        PROJECT.replace("root.show-when-empty: true", "root.type: demo.params"),
        PROJECT.replace("root.show-when-empty: true", "demo.fn.visibility: pub"),
        PROJECT.replace("root.description: Review note", "other.unknown: text"),
    ] {
        assert!(Config::from_yaml(&invalid).is_err(), "accepted {invalid}");
    }
    let bad_format = PROJECT.replace(
        "params: {root.show-when-empty",
        "typo: {root.show-when-empty",
    );
    let mut defs = Config::from_yaml(&bad_format)?.tag_definitions;
    defs.resolve_formats(BTreeMap::new(), BTreeSet::from(["demo.fn".into()]))?;
    assert!(defs.resolve_formats(formats(), BTreeSet::new()).is_err());
    assert!(defs.inspect_tag("demo.fn").is_none());
    Ok(())
}
