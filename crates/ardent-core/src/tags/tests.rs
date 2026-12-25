use super::*;
use crate::config::{Config, ConfigScope};
use crate::{view::ViewFile, yaml};
use std::error::Error;

const CONFIG: &str = include_str!("../../../../examples/.ardent/config.yaml");
const ENTRY: &str = include_str!("../../../../examples/.ardent/views/notes.md/@tags.yaml");

#[test]
fn receipt_follows_prototypes_and_is_independent_of_creation() -> Result<(), Box<dyn Error>> {
    let mut defs = Config::from_yaml(
        "schema: 1\nformats: {demo: {}}\ntag-definitions:\n  inbox: {base: system.node, fields: {system.node.receives: [demo.item]}}\n  nested: {tags: [inbox]}",
    )?.tag_definitions;
    let file = FormatTag {
        actions: vec![CreateGrant::new("demo.item".into())],
        ..Default::default()
    };
    defs.resolve_formats(
        [
            ("demo.file".into(), file.clone()),
            ("demo.item".into(), FormatTag::default()),
        ]
        .into(),
        BTreeSet::new(),
    )?;
    defs.bind_document_root("demo", "demo.file", &file);
    assert!(!defs.accepts_subtree("demo.file", &[], "demo.item"));
    let tags = ["nested".into()];
    assert!(defs.accepts_subtree("demo.file", &tags, "demo.item"));
    assert!(!defs.accepts_subtree("demo.file", &tags, "demo.file"));
    assert_eq!(
        defs.tag_property_value("inbox", "system.node.receives")
            .as_deref(),
        Some(r#"["demo.item"]"#)
    );
    defs.unset_tag_field("inbox", "system.node.receives")?;
    assert!(!defs.accepts_subtree("demo.file", &tags, "demo.item"));
    assert!(defs.grants_move("demo.item")?);
    Ok(())
}

#[test]
fn action_properties_round_trip_qualified_and_targeted_grants() {
    for (kind, draft) in [
        (ValueType::Action, "@rust.rename"),
        (ValueType::Action, "@set-property system.node.content"),
        (
            ValueType::ActionList,
            r#"["@rust.rename","@set-property system.node.content"]"#,
        ),
    ] {
        let value = kind.parse(draft).expect("valid action reference");
        assert_eq!(kind.display(&value).as_deref(), Some(draft));
    }
    for invalid in [
        ">rust.rename",
        "@rust..rename",
        "@rust.",
        "@rust.rename extra",
        "@rust.rename\n",
    ] {
        assert!(ValueType::Action.parse(invalid).is_none(), "{invalid:?}");
    }
}

#[test]
fn tag_and_node_local_range_choices_compare_endpoints() -> Result<(), Box<dyn Error>> {
    let source = "schema: 1
tag-definitions:
  region:
    properties: {span: {type: range, allowed-values: [+012..027]}}
    fields: {region.span: 12..27}";
    let mut defs = Config::from_yaml(source)?.tag_definitions;
    defs.set_tag_field("region", "region.span", "12..27")?;
    assert_eq!(
        defs.tag_property_value("region", "region.span").as_deref(),
        Some("12..27")
    );
    assert!(
        defs.set_tag_field("region", "region.span", "12..28")
            .is_err()
    );
    assert!(
        Config::from_yaml(&source.replace("region.span: 12..27", "region.span: 27..12")).is_err()
    );

    let view = ViewFile::from_yaml(
        "schema: 1
entries:
  - anchor: {path: x, fingerprint: '0000000000000000', status: confirmed}
    properties: {span: {type: range, allowed-values: [12..27]}}
    fields: {'self.span': +012..027}",
    )?;
    let mut reopened = ViewFile::from_yaml(&yaml::to_string(&view)?)?;
    let entry = &mut reopened.entries[0];
    let assignment = defs.assignment_for_entry(None, entry)?;
    assert!(
        assignment
            .properties
            .iter()
            .any(|p| p.key == "self.span" && p.value == "12..27")
    );
    entry
        .fields
        .insert("self.span".into(), FieldValue::Text("12..28".into()));
    assert!(defs.assignment_for_entry(None, entry).is_err());
    Ok(())
}

#[test]
fn derived_computations_make_their_inherited_fields_read_only() -> Result<(), Box<dyn Error>> {
    let text = "schema: 1
tag-definitions:
  base: {properties: {priority: integer}}
  calculated: {tags: [base], computed: {base.priority: {formula: '3'}}}
  derived: {tags: [calculated]}";
    let mut defs = Config::from_yaml(text)?.tag_definitions;
    let key = "base.priority";
    assert!(defs.set_tag_field("derived", key, "5").is_err());
    assert!(defs.unset_tag_field("derived", key).is_err());
    defs.set_tag_field("base", key, "5")?;
    for field in ["fields: {base.priority: 5}", "owned-empty: [base.priority]"] {
        let invalid = text.replace(
            "derived: {tags: [calculated]}",
            &format!("derived: {{tags: [calculated], {field}}}"),
        );
        assert!(Config::from_yaml(&invalid).is_err());
    }
    let mut view = ViewFile::from_yaml(
        "schema: 1
entries:
  - anchor: {path: x, fingerprint: '0000000000000000', status: confirmed}
    fields: {}",
    )?;
    let entry = &mut view.entries[0];
    for (ty, tags, writable) in [
        ("system.node", vec!["base".into()], true),
        ("system.node", vec!["derived".into()], false),
        ("derived", vec![], false),
    ] {
        assert_eq!(
            defs.writable_instance_members(ty, &tags)?.contains_key(key),
            writable
        );
        entry.owned_empty.clear();
        entry.fields.insert("tags".into(), FieldValue::Texts(tags));
        entry.fields.insert(key.into(), FieldValue::Integer(5));
        assert_eq!(defs.assignment_for_entry(Some(ty), entry).is_ok(), writable);
        entry.fields.shift_remove(key);
        assert!(defs.assignment_for_entry(Some(ty), entry).is_ok());
        entry.owned_empty.insert(key.into());
        assert_eq!(defs.assignment_for_entry(Some(ty), entry).is_ok(), writable);
    }
    Ok(())
}

#[test]
fn chosen_types_resolve_required_fields_without_changing_node_identity()
-> Result<(), Box<dyn Error>> {
    let text = "schema: 1
formats: {rust: {}}
tag-definitions:
  issue: {properties: {severity: {type: integer, required: true}}}
  bug: {base: issue, fields: {issue.severity: 3}}
  field: {base: rust.field, fields: {rust.field.declared-type: usize}}
  derived-field: {base: field}
  flag: {base: system.property, fields: {system.property.type: Boolean, system.property.inline: true}}
  plain: {base: system.root}
";
    let format = FormatTag {
        properties: [(
            "declared-type".into(),
            serde_saphyr::from_str("{type: string, required: true}")?,
        )]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    let mut defs = Config::from_yaml(text)?.tag_definitions;
    assert_eq!(defs.referenced_format_tags(), ["rust.field"].into());
    defs.resolve_formats(
        [("rust.field".into(), format.clone())].into(),
        Default::default(),
    )?;
    assert_eq!(defs.prototype_type("issue"), Some("system.tag"));
    assert_eq!(defs.prototype_type("bug"), Some("issue"));
    assert_eq!(defs.prototype_type("plain"), Some("system.root"));
    assert!(defs.matches_tag("field", &[], "system.node"));
    assert_eq!(
        defs.tag_property_value("derived-field", "rust.field.declared-type")
            .as_deref(),
        Some("usize")
    );
    assert_eq!(
        defs.tag_field_kind("flag", "system.property.type"),
        Some(ValueType::TypeReference)
    );
    assert_eq!(
        defs.prototype_value("rust.field", &["bug".into()], "issue.severity")
            .as_deref(),
        Some("3")
    );
    assert!(
        defs.assignment_for_type(
            Some("rust.field"),
            &Fields::from([(
                "rust.field.declared-type".into(),
                FieldValue::Text("other".into())
            )])
        )
        .is_err()
    );
    for bad in [
        text.replace("base: issue", "base: unknown"),
        text.replace("issue: {properties:", "issue: {tags: [bug], properties:"),
        text.replace("system.property.inline: true", "system.property.inline: 5"),
        text.replace(
            "base: system.property, fields:",
            "base: system.property, owned-empty: [system.property.required], fields:",
        ),
    ] {
        assert!(Config::from_yaml(&bad).is_err());
    }
    let bad = text.replace("declared-type: usize", "declared-type: 5");
    let mixed = text.replace(
        "base: system.property, fields:",
        "base: system.property, tags: [rust.field], fields:",
    );
    let mut mixed_defs = Config::from_yaml(&mixed)?.tag_definitions;
    mixed_defs.resolve_formats(
        [("rust.field".into(), format.clone())].into(),
        Default::default(),
    )?;
    assert_eq!(
        mixed_defs.tag_field_kind("flag", "system.property.inline"),
        Some(ValueType::Boolean)
    );
    let mut defs = Config::from_yaml(&bad)?.tag_definitions;
    assert!(
        defs.resolve_formats([("rust.field".into(), format)].into(), Default::default())
            .is_err()
    );
    Ok(())
}

#[test]
fn declarations_and_values_have_independent_inheritance() -> Result<(), Box<dyn Error>> {
    let source = "schema: 1\ntag-definitions: {review: {color: '#abcdef', properties: {a: string, b: {type: string, inherit-value: false}}}}";
    let mut defs = Config::from_yaml(source)?.tag_definitions;
    defs.extend_format_metadata([("rust.fn".into(), FormatTag::default())].into());
    for (key, inherit) in [
        ("review.a", true),
        ("review.b", false),
        ("system.tag.final", false),
        ("system.root.description", false),
        ("system.tag.actions", true),
    ] {
        assert_eq!(
            defs.property_definition(key)
                .ok_or("missing property")?
                .formula
                != FormulaSetting::Cleared,
            inherit
        );
    }
    assert!(
        Config::from_yaml(&source.replace("inherit-value: false", "inherit-value: 'false'"))
            .is_err()
    );
    assert!(defs.inspect_tag("rust.fn").ok_or("missing type")?.is_final);
    assert_eq!(
        defs.prototype_value("rust.fn", &["review".into()], "system.tag.final")
            .as_deref(),
        Some("false")
    );
    let via_review = ["review".into()];
    assert_eq!(
        defs.prototype_value("rust.fn", &via_review, "system.root.description"),
        None
    );
    assert_eq!(
        defs.prototype_value("rust.fn", &via_review, "system.tag.color")
            .as_deref(),
        Some("#abcdef")
    );
    assert!(
        defs.property_keys("rust.fn", &["review".into()])?
            .contains(&"review.b".to_owned())
    );
    Ok(())
}

#[test]
fn a_tag_supplies_its_own_fields_and_controls_what_descendants_receive()
-> Result<(), Box<dyn Error>> {
    let source = "
schema: 1
tag-definitions:
  review:
    color: '#999999'
    properties:
      priority: integer
      note: {type: string, inherit-value: false}
    fields: {review.priority: 1, review.note: private}
  urgent:
    color: '#aa0000'
    tags: [review]
    fields: {review.priority: 3}
";
    let defs = Config::from_yaml(source)?.tag_definitions;
    let urgent = ["urgent".to_owned()];
    assert_eq!(
        defs.tag_property_value("review", "review.note").as_deref(),
        Some("private")
    );
    assert_eq!(defs.tag_property_value("urgent", "review.note"), None);
    assert_eq!(
        defs.prototype_value("system.node", &urgent, "review.priority")
            .as_deref(),
        Some("3")
    );
    assert_eq!(
        defs.prototype_value("system.node", &urgent, "review.note"),
        None
    );
    assert_eq!(
        defs.prototype_value("review", &[], "review.priority")
            .as_deref(),
        Some("1")
    );
    let fields = Fields::from([
        ("tags".into(), FieldValue::Texts(urgent.to_vec())),
        ("review.note".into(), FieldValue::Text("own".into())),
    ]);
    let assignment = defs.assignment(&fields)?;
    assert!(
        assignment
            .properties
            .iter()
            .any(|property| property.key == "review.note" && property.value == "own")
    );
    Ok(())
}

#[test]
fn local_declarations_round_trip_and_keep_independent_values() -> Result<(), Box<dyn Error>> {
    let mut defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let mut file = ViewFile::from_yaml(ENTRY)?;
    let legacy = yaml::to_string(&file)?;
    assert!(!legacy.contains("properties:"));
    let entry = &mut file.entries[0];
    entry
        .properties
        .insert("priority".into(), MemberDefinition::Type(ValueType::String));
    entry.properties.insert(
        "review-note".into(),
        MemberDefinition::Type(ValueType::String),
    );
    entry
        .fields
        .insert("self.priority".into(), FieldValue::Text("high".into()));
    let file = ViewFile::from_yaml(&yaml::to_string(&file)?)?;
    let entry = &file.entries[0];
    let assignment = defs.assignment_for_entry(None, entry)?;
    assert!(assignment.member_keys.contains(&"self.review-note".into()));
    assert!(
        assignment
            .properties
            .iter()
            .any(|p| p.key == "self.priority" && p.value == "high")
    );
    assert!(
        assignment
            .properties
            .iter()
            .any(|p| p.key == "review.priority" && p.value == "1")
    );
    assert!(
        defs.add_property(
            "review",
            "priority",
            MemberDefinition::Type(ValueType::Boolean)
        )
        .is_err()
    );
    assert_eq!(
        defs.add_property(
            "review",
            "review-note",
            MemberDefinition::Type(ValueType::String)
        )?,
        "tag-definitions"
    );
    defs.extend_format_metadata([("rust.fn".into(), FormatTag::default())].into());
    assert!(
        defs.add_property(
            "rust.fn",
            "review-note",
            MemberDefinition::Type(ValueType::String)
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn replacement_stops_at_the_last_set_or_clear() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(
        "schema: 1
tag-definitions:
  issue: {properties: {priority: integer}, fields: {issue.priority: 3}}
  reset: {tags: [issue], owned-empty: [issue.priority]}
  urgent: {tags: [issue], fields: {issue.priority: 0}}
  other: {tags: [issue]}",
    )?
    .tag_definitions;
    let value = |tags: [&str; 3]| {
        defs.replacement_value("issue", &tags.map(String::from), "issue.priority")
    };
    assert_eq!(value(["urgent", "reset", "other"]), None);
    assert_eq!(
        value(["reset", "urgent", "other"]),
        Some(FieldValue::Integer(0))
    );
    Ok(())
}

#[test]
fn command_markers_survive_an_unavailable_plugin() -> Result<(), Box<dyn Error>> {
    let mut defs = Config::from_yaml(
        "schema: 1
formats: {demo: {}}
tag-definitions:
  build.compile: {base: system.command, tags: [demo.missing]}
  build.release: {base: build.compile, tags: [system.action]}
  optional: {tags: [{tag: build.compile, required: false}]}",
    )?
    .tag_definitions;
    let check = |defs: &TagDefinitions| {
        assert_eq!(defs.declaration_label("build.compile"), ">build.compile");
        assert_eq!(defs.declaration_label("build.release"), ">build.release");
        assert_eq!(defs.declaration_label("optional"), "#optional");
        assert_eq!(defs.declaration_label(COMMAND), "#system.command");
    };
    check(&defs);
    defs.resolve_formats(BTreeMap::new(), BTreeSet::from(["demo.missing".into()]))?;
    check(&defs);
    assert!(matches!(
        defs.action_declarations("build.release", &[]),
        Err(AssignmentError::UnavailableTag(_))
    ));
    defs.resolve_formats(
        [("demo.missing".into(), FormatTag::default())].into(),
        BTreeSet::new(),
    )?;
    check(&defs);
    Ok(())
}

#[test]
fn unavailable_plugins_cannot_hide_known_declarations() -> Result<(), Box<dyn Error>> {
    let yaml = "schema: 1
formats: {demo: {}}
tag-definitions:
  custom: {base: system.action, tags: [demo.missing]}
  flag: {base: system.property, tags: [demo.missing], fields: {system.property.type: Boolean}}
  base: {properties: {priority: integer}}
  calculated: {tags: [base], computed: {base.priority: {formula: '3'}}}";
    let mut defs = Config::from_yaml(yaml)?.tag_definitions;
    defs.resolve_formats(BTreeMap::new(), BTreeSet::from(["demo.missing".into()]))?;
    assert_eq!(defs.declaration_label("custom"), "@custom");
    assert_eq!(defs.catalog_kind("flag"), CatalogKind::Property);
    assert!(matches!(
        defs.action_declarations("custom", &[]),
        Err(AssignmentError::UnavailableTag(_))
    ));
    let unavailable = ["custom".into()];
    assert!(matches!(
        defs.grants_property("system.root", &unavailable, "system.root.name"),
        Err(AssignmentError::UnavailableTag(_))
    ));
    assert!(matches!(
        defs.create_grants("", &unavailable),
        Err(AssignmentError::UnavailableTag(_))
    ));
    for tags in ["calculated, demo.missing", "demo.missing, calculated"] {
        for field in ["fields: {base.priority: 5}", "owned-empty: [base.priority]"] {
            let invalid = format!("{yaml}\n  derived: {{tags: [{tags}], {field}}}");
            let error = Config::from_yaml(&invalid).expect_err("known computed property");
            assert!(
                error.to_string().contains("base.priority is computed"),
                "{error}"
            );
        }
    }
    Ok(())
}

#[test]
fn property_lookup_follows_every_type_and_tag_once() -> Result<(), Box<dyn Error>> {
    let yaml = "schema: 1
formats: {demo: {}}
tag-definitions:
  shared: {color: '#123456', properties: {note: string}, actions: [[create-node, demo.item]]}
  left: {color: '#123456', tags: [demo.missing, shared], properties: {note: integer}}
  right: {color: '#123456', tags: [shared]}
tag-extensions:
  system.action: {tags: [{tag: left, required: false}]}
";
    let mut defs = Config::from_yaml(yaml)?.tag_definitions;
    defs.resolve_formats(BTreeMap::new(), BTreeSet::from(["demo.missing".to_owned()]))?;
    let keys = defs.property_keys("system.action", &["right".into()])?;
    for key in [
        "system.root.name",
        "system.tag.final",
        "system.action.enabled",
        "shared.note",
        "left.note",
    ] {
        assert_eq!(
            keys.iter().filter(|k| k.as_str() == key).count(),
            1,
            "{key}"
        );
    }
    assert!(defs.required_tags("system.action")?.is_empty());
    assert!(matches!(
        defs.action_declarations("left", &[]),
        Err(AssignmentError::UnavailableTag(tag)) if tag == "demo.missing"
    ));
    let active = defs.action_declarations("system.action", &["right".into()])?;
    let grant = active.iter().find(|action| action.target == "demo.item");
    assert_eq!(grant.expect("required path").granted_by, ["shared"]);
    assert!(
        defs.action_declarations("system.action", &[])?
            .iter()
            .all(|a| a.target != "demo.item")
    );
    let cycle = yaml.replace(
        "right: {color: '#123456', tags: [shared]}",
        "right: {color: '#123456', tags: [{tag: right, required: false}]}",
    );
    assert!(
        Config::from_yaml(&cycle)
            .expect_err("optional cycle")
            .to_string()
            .contains("cyclic")
    );
    let cycle = "schema: 1\nformats: {demo: {}}\ntag-extensions: {system.tag: {tags: [demo.missing, system.action]}}";
    assert!(
        Config::from_yaml(cycle)
            .expect_err("cycle through a built-in type")
            .to_string()
            .contains("cyclic")
    );
    Ok(())
}

#[test]
fn action_tag_exposes_common_and_verb_specific_declarations() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml("schema: 1\ntag-definitions: {set-property: {color: '#ffffff'}}")?
        .tag_definitions;
    let metadata = defs
        .inspect_tag("system.action")
        .ok_or("missing action tag")?;
    for (key, kind) in [
        ("system.root.name", "String"),
        ("system.action.enabled", "Boolean"),
        ("system.action.call", "Operation"),
        ("system.action.arguments", "List<Argument>"),
        ("system.action.granted-by", "List<Tag>"),
    ] {
        assert!(metadata.properties.iter().any(|name| name == key), "{key}");
        assert_eq!(
            defs.property_definition(key)
                .ok_or("missing declaration")?
                .value_type,
            kind
        );
    }
    assert!(defs.property_definition("system.action.offered").is_none());
    let argument = defs
        .inspect_tag("system.argument")
        .ok_or("missing argument tag")?;
    assert_eq!(
        defs.prototype_edges("system.argument", PrototypeEdges::All),
        Some(vec!["system.tag"])
    );
    for key in [
        "system.root.name",
        "system.root.description",
        "system.argument.required",
        "system.argument.type",
        "system.argument.allowed-values",
    ] {
        assert!(argument.properties.iter().any(|p| p == key));
    }
    assert!(
        defs.property_definition("system.property.allowed-values")
            .is_some()
    );
    assert!(defs.tag_color("set-property").is_some());
    Ok(())
}

#[test]
fn create_permissions_are_inherited_and_deduplicated() -> Result<(), Box<dyn Error>> {
    let text = "schema: 1
formats: {rust: {}}
tag-definitions:
  make: {color: '#110000', actions: [[create-node, rust.fn]]}
  review: {tags: [make], color: '#001100'}
";
    let tags = Config::from_yaml(text)?.tag_definitions;
    let assigned = ["review".into(), "make".into()];
    assert_eq!(
        tags.create_grants("rust.impl", &assigned)?,
        BTreeSet::from(["rust.fn"])
    );
    assert!(tags.create_grants("rust.impl", &[])?.is_empty());
    let legacy = Config::from_yaml(&text.replace("[create-node,", "[create,"))?;
    assert_eq!(
        legacy
            .tag_definitions
            .create_grants("rust.impl", &assigned)?,
        BTreeSet::from(["rust.fn"])
    );
    for invalid in [
        "[create-node, rust.fn, reset]",
        "[delete-node, rust.fn]",
        "[create-node, fn]",
        "[set-property, visibility]",
        "[set-property, rust.visibility]",
        "[set-property, unknown.fn.visibility]",
        "[set-property, rust.fn.]",
        "[set-property, rust.fn.visibility, pub]",
    ] {
        let error = Config::from_yaml(&text.replace("[create-node, rust.fn]", invalid))
            .expect_err("invalid declaration")
            .to_string();
        assert!(error.contains("make"), "{error}");
    }
    Ok(())
}

#[test]
fn cached_types_inherit_name_from_root_and_structural_actions_from_node()
-> Result<(), Box<dyn Error>> {
    use crate::actions::{ArgumentEditor, PrimaryAction};

    let edit = NodeEditDeclaration {
        action: PrimaryAction::SetProperty("system.root.name".into()),
        editor: ArgumentEditor::SingleLine,
    };
    let cached_edit = yaml::to_string(&edit)?;
    assert!(cached_edit.contains("set-property"));
    let legacy_edit = cached_edit.replace("set-property", "set");
    assert_eq!(
        serde_saphyr::from_str::<NodeEditDeclaration>(&legacy_edit)?,
        edit
    );
    let tag = FormatTag {
        commands: BTreeMap::from([("demo.rename".into(), "Rename".into())]),
        ..Default::default()
    };
    let cached = serde_saphyr::from_str(&yaml::to_string(&tag)?)?;
    assert_eq!(tag, cached);
    let mut defs = Config::from_yaml(
        "schema: 1\nformats: {demo: {}}\ntag-definitions: {entry: {tags: [demo.item], color: '#123456'}}",
    )?.tag_definitions;
    defs.extend_format_metadata([("demo.item".into(), cached)].into());
    let inherited = defs.inspect_tag("entry").expect("derived tag");
    assert_eq!(inherited.edit_action.as_ref(), Some(&edit));
    assert_eq!(inherited.actions.len(), 4);
    assert_eq!(inherited.actions[1].verb, ActionVerb::AddProperty);
    assert!(defs.grants_move("demo.item")?);
    assert_eq!(inherited.actions[3].verb, ActionVerb::MoveNode);
    assert!(defs.grants_delete("demo.item")?);
    assert_eq!(inherited.actions[2].verb, ActionVerb::DeleteNode);
    assert_eq!(inherited.actions[3].granted_by, ["system.node"]);
    assert_eq!(inherited.actions[2].granted_by, ["system.node"]);
    assert_eq!(inherited.actions[0].target, "system.root.name");
    assert_eq!(inherited.actions[0].granted_by, ["system.root"]);
    assert!(defs.grants_property("demo.item", &[], "system.root.name")?);
    defs.extend_format_metadata(
        [(
            "demo.item".into(),
            FormatTag {
                set_properties: vec!["system.root.name".into()],
                ..tag
            },
        )]
        .into(),
    );
    let live = defs
        .inspect_tag("entry")
        .expect("derived tag with a live grant");
    assert!(
        live.actions
            .iter()
            .any(|a| a.verb == ActionVerb::SetProperty
                && a.target == "system.root.name"
                && a.granted_by == ["system.root", "demo.item"])
    );
    assert_eq!(
        defs.edit_action_source("demo.item"),
        Some(("system.node", edit))
    );
    assert_eq!(defs.edit_action_source("system.root"), None);
    Ok(())
}

#[test]
fn structural_types_and_mixins_expose_their_own_prototype_contracts() -> Result<(), Box<dyn Error>>
{
    let mut defs = Config::from_yaml(
        "schema: 1\nformats: {demo: {}}\ntag-definitions: {review: {color: '#123456', actions: [[set-property, system.node.content]]}}",
    )?.tag_definitions;
    let mixin = FormatTag {
        is_node: false,
        ..Default::default()
    };
    let legacy = yaml::to_string(&FormatTag::default())?;
    assert!(!legacy.contains("is-node"));
    defs.resolve_formats(
        BTreeMap::from([
            (
                "demo.scope".into(),
                serde_saphyr::from_str(&yaml::to_string(&mixin)?)?,
            ),
            ("demo.item".into(), serde_saphyr::from_str(&legacy)?),
        ]),
        BTreeSet::new(),
    )?;
    assert!(defs.tag_names().any(|id| id == "system.node"));
    assert_eq!(defs.prototype_type("system.node"), Some("system.tag"));
    assert_eq!(defs.prototype_type("demo.item"), Some("system.node"));
    for id in [
        "demo.scope",
        "review",
        "system.action",
        "system.argument",
        "system.property",
    ] {
        assert_eq!(defs.prototype_type(id), Some("system.tag"));
        let keys = defs.property_keys(id, &[])?;
        assert!(keys.iter().any(|key| key == "system.tag.actions"));
        assert!(!keys.iter().any(|key| key.starts_with("system.node.")));
        assert!(defs.edit_action(id).is_none());
        assert!(!defs.grants_delete(id)?);
        assert!(!defs.grants_move(id)?);
    }
    for id in ["system.node", "demo.item"] {
        assert!(defs.is_format_type(id, "system.node"));
        let keys = defs.property_keys(id, &[])?;
        for key in [
            "system.node.content",
            "system.node.edit-action",
            SOURCE_RANGE,
            "system.tag.actions",
        ] {
            assert!(keys.iter().any(|k| k == key), "{id}: {key}");
        }
        assert!(defs.is_format_member(id, "system.node.content"));
        assert!(defs.is_format_member(id, SOURCE_RANGE));
        assert!(!defs.grants_property(id, &[], SOURCE_RANGE)?);
    }
    assert_eq!(
        defs.property_definition("system.tag.actions")
            .ok_or("system.tag.actions")?
            .value_type,
        "List<Action>"
    );
    assert!(defs.property_definition("system.tag.edit-action").is_none());
    assert!(!defs.is_format_member("demo.scope", "system.node.content"));
    assert!(!defs.grants_property("demo.item", &[], "system.node.content")?);
    assert!(defs.grants_property("demo.item", &["review".into()], "system.node.content")?);
    let definition = defs
        .property_definition("system.node.content")
        .ok_or("system.node.content")?;
    assert_eq!(definition.kind(), Some(ValueType::String));
    assert!(!definition.required);
    assert!(!definition.inline);
    Ok(())
}

#[test]
fn action_list_membership_and_fixed_children_follow_prototypes_without_granting_targets()
-> Result<(), Box<dyn Error>> {
    use ActionVerb::{AddProperty, CreateNode, DeleteNode, MoveNode, SetProperty};

    let mut defs = Config::from_yaml(
        "schema: 1
formats: {demo: {}}
tag-definitions:
  review: {color: '#123456', children: [note], actions: [[create-node, demo.item]]}
",
    )?
    .tag_definitions;
    defs.extend_format_metadata(
        [
            ("demo.item".into(), FormatTag::default()),
            (
                "demo.body".into(),
                FormatTag {
                    set_properties: vec!["system.node.content".into()],
                    ..Default::default()
                },
            ),
            (
                "demo.mixin".into(),
                FormatTag {
                    is_node: false,
                    children: vec!["part".into()],
                    ..Default::default()
                },
            ),
        ]
        .into(),
    );

    assert!(defs.action_verbs("system.root", &[])?.is_empty());
    assert!(defs.grants_property("system.root", &[], "system.root.name")?);
    for id in [
        "system.tag",
        "system.action",
        "system.argument",
        "system.property",
        "demo.mixin",
    ] {
        let mut expected = vec![SetProperty, AddProperty];
        if id == "system.property" {
            expected.push(ActionVerb::UnsetValue);
            expected.push(ActionVerb::RestoreValue);
            expected.push(ActionVerb::DeleteProperty);
            expected.push(ActionVerb::AppendListItem);
        }
        assert_eq!(defs.action_verbs(id, &[])?, expected);
        let keys = defs.property_keys(id, &[])?;
        assert!(keys.iter().any(|key| key == "system.tag.children"));
    }
    assert_eq!(
        defs.property_definition("system.tag.children")
            .ok_or("child declaration")?
            .value_type,
        "List<Node>"
    );
    assert_eq!(
        defs.required_children("demo.item", &["demo.mixin".into(), "review".into()])?,
        ["part", "note"]
    );
    let structural = [SetProperty, AddProperty, CreateNode, MoveNode, DeleteNode];
    assert_eq!(defs.action_verbs("system.node", &[])?, structural);
    assert_eq!(defs.action_verbs("demo.item", &[])?, structural);
    assert!(defs.create_grants("demo.item", &[])?.is_empty());
    assert!(
        !defs
            .action_declarations("system.node", &[])?
            .iter()
            .any(|action| action.verb == CreateNode)
    );

    let assigned = ["review".into()];
    assert_eq!(
        defs.action_verbs("review", &[])?,
        [SetProperty, AddProperty, CreateNode]
    );
    assert_eq!(defs.action_verbs("demo.item", &assigned)?, structural);
    assert_eq!(
        defs.create_grants("demo.item", &assigned)?,
        BTreeSet::from(["demo.item"])
    );
    assert_eq!(
        defs.action_verbs("demo.body", &assigned)?,
        [SetProperty, AddProperty, CreateNode, MoveNode, DeleteNode]
    );
    Ok(())
}

#[test]
fn project_tags_grant_only_the_named_format_property() -> Result<(), Box<dyn Error>> {
    let config = "schema: 1
formats: {example: {}}
tag-definitions:
  edit: {color: '#110000', actions: [[set-property, example.item.name], [create-node, example.item], [create-node, example.item]]}
  review: {tags: [edit], color: '#001100', actions: [[set-property, example.item.name]]}
";
    let mut defs = Config::from_yaml(config)?.tag_definitions;
    let legacy = config.replace("[set-property,", "[set,");
    assert_eq!(Config::from_yaml(&legacy)?.tag_definitions, defs);
    let item = FormatTag {
        properties: [("name".into(), MemberDefinition::Type(ValueType::String))]
            .into_iter()
            .collect(),
        ..FormatTag::default()
    };
    let section = FormatTag {
        tags: vec!["example.item".into()],
        ..FormatTag::default()
    };
    defs.extend_format_metadata(BTreeMap::from([
        ("example.item".into(), item.clone()),
        ("example.other".into(), item),
        ("example.section".into(), section),
    ]));
    let inspected = defs.inspect_tag("review").expect("project tag");
    assert_eq!(
        inspected.actions,
        [
            ActionDeclaration {
                verb: ActionVerb::SetProperty,
                target: "system.root.name".into(),
                granted_by: vec!["system.root".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::AddProperty,
                target: String::new(),
                granted_by: vec!["system.tag".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::SetProperty,
                target: "example.item.name".into(),
                granted_by: vec!["edit".into(), "review".into()]
            },
            ActionDeclaration {
                verb: ActionVerb::CreateNode,
                target: "example.item".into(),
                granted_by: vec!["edit".into()]
            }
        ]
    );
    let assigned = ["review".into()];
    let grants = defs.action_declarations("example.section", &assigned)?;
    for verb in [ActionVerb::DeleteNode, ActionVerb::MoveNode] {
        let grant = grants
            .iter()
            .find(|action| action.verb == verb)
            .ok_or("missing node grant")?;
        assert_eq!(grant.granted_by, ["system.node"]);
    }
    assert_eq!(
        grants
            .into_iter()
            .filter(|action| !matches!(action.verb, ActionVerb::DeleteNode | ActionVerb::MoveNode))
            .collect::<Vec<_>>(),
        inspected.actions
    );
    assert!(defs.grants_property("example.section", &assigned, "example.item.name")?);
    assert!(!defs.grants_property("example.section", &[], "example.item.name")?);
    assert!(!defs.grants_property("example.other", &assigned, "example.item.name")?);
    assert!(!defs.grants_property("example.other", &assigned, "example.other.name")?);
    assert_eq!(
        defs.create_grants("example.section", &assigned)?,
        BTreeSet::from(["example.item"])
    );
    Ok(())
}

fn with_issue_priority(declaration: &str) -> String {
    let (before, remainder) = CONFIG
        .split_once("priority: ")
        .expect("example issue priority");
    let (_, after) = remainder
        .split_once('\n')
        .expect("example review declaration");
    format!("{before}priority: {declaration}\n{after}")
}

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
            ("urgent".into(), Some(Rgb(255, 0, 0))),
            ("review".into(), Some(Rgb(0, 0, 255)))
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
        let config = with_issue_priority(hidden);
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
    assert_eq!(
        node.member_keys,
        [
            "system.root.description",
            "system.root.show-when-empty",
            "system.tag.final",
            "issue.priority",
            "review.reviewer",
            "review.priority"
        ]
    );
    assert_eq!(node.properties.len(), 1);
    assert_eq!(node.properties[0].label, "review.priority");
    Ok(())
}

#[test]
fn custom_tags_share_declarations_from_referenced_format_tags() -> Result<(), Box<dyn Error>> {
    let config = CONFIG.replace("tags: [issue]", "tags: [issue, markdown.checkbox]");
    let mut defs = Config::from_yaml(&config)?.tag_definitions;
    defs.custom.remove("service");
    assert_eq!(
        defs.referenced_format_tags(),
        BTreeSet::from(["markdown.checkbox"])
    );
    let mut fields = ViewFile::from_yaml(ENTRY)?.entries.remove(0).fields;
    fields.insert("markdown.item.done".into(), FieldValue::Flag(true));
    assert!(defs.assignment(&fields).is_err());
    assert!(
        defs.resolve_formats(BTreeMap::new(), BTreeSet::new())
            .is_err()
    );
    defs.resolve_formats(
        BTreeMap::from([
            (
                "markdown.checkbox".into(),
                FormatTag {
                    tags: vec!["markdown.item".into()],
                    ..FormatTag::default()
                },
            ),
            (
                "markdown.item".into(),
                FormatTag {
                    properties: [("done".into(), MemberDefinition::Type(ValueType::Boolean))]
                        .into_iter()
                        .collect(),
                    ..FormatTag::default()
                },
            ),
        ]),
        BTreeSet::new(),
    )?;
    let node = defs.assignment(&fields)?;
    assert_eq!(
        node.member_keys,
        [
            "system.root.description",
            "system.root.show-when-empty",
            "system.tag.final",
            "issue.priority",
            "system.node.label",
            "markdown.item.done",
            "review.reviewer",
            "review.priority"
        ]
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
    let checkbox = defs
        .inspect_tag("markdown.checkbox")
        .ok_or("missing checkbox")?;
    assert_eq!(checkbox.type_tag.as_deref(), Some("system.node"));
    assert_eq!(checkbox.tags, ["markdown.item"]);
    assert!(defs.is_format_type("markdown.checkbox", "system.root"));
    assert!(defs.is_format_member("markdown.checkbox", "markdown.item.done"));
    assert!(!defs.is_format_member("markdown.heading", "markdown.item.done"));
    assert!(!defs.is_format_member("markdown.checkbox", "issue.priority"));
    assert!(defs.is_format_member("markdown.heading", "system.root.base"));
    assert!(defs.is_format_member("markdown.heading", "system.root.tags"));
    Ok(())
}

#[test]
fn invalid_declarations_and_wrong_value_types_are_rejected() -> Result<(), Box<dyn Error>> {
    for invalid in [
        CONFIG.replace("  issue:", "  issue:\n    tags: [urgent]"),
        CONFIG.replace("  issue:", "  issue:\n    tags: [unknown]"),
        CONFIG.replace("  issue:", "  issue:\n    tags: [unknown.checkbox]"),
        CONFIG.replace("  issue:", "  issue:\n    tags: [markdown.invalid.path]"),
        CONFIG.replace("#888888", "gray"),
        with_issue_priority("{type: integer, visble: true}"),
        CONFIG.replace("  urgent:", "  system.root:"),
        CONFIG.replace("  urgent:", "  system.node:"),
        CONFIG.replace("  urgent:", "  system.tag:"),
        CONFIG.replace("  urgent:", "  system.property:"),
        CONFIG.replace("  urgent:", "  markdown.checkbox:"),
        CONFIG.replace("color: \"#888888\"", "unknown: true"),
        with_issue_priority("integer\n      priority: boolean"),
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
    fields.insert("base".into(), FieldValue::Text("arbitrary".into()));
    assert!(defs.assignment(&fields).is_err());
    Ok(())
}

#[test]
fn removing_and_reapplying_a_tag_keeps_its_typed_value() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    let mut fields = Fields::from([("issue.priority".into(), FieldValue::Integer(3))]);
    for _ in 0..2 {
        let hidden = defs.assignment(&fields)?;
        assert!(hidden.properties.is_empty());
        assert!(!hidden.member_keys.iter().any(|key| key == "issue.priority"));
        fields.insert("tags".into(), FieldValue::Texts(vec!["urgent".into()]));
        let shown = defs.assignment(&fields)?;
        assert_eq!(shown.properties.len(), 1);
        assert_eq!(shown.properties[0].value, "3");
        fields.shift_remove("tags");
    }
    fields.insert("issue.priority".into(), FieldValue::Flag(false));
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
        "system.root.base",
    ]
    .map(str::to_owned);
    let labels = distinct_labels(&keys);
    assert_eq!(labels["team.issue.priority"], "team.issue.priority");
    assert_eq!(labels["review.priority"], "review.priority");
    assert_eq!(labels["system.root.base"], "base");
    Ok(())
}

#[test]
fn metadata_is_inherited_and_descriptions_belong_to_individual_entities()
-> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(CONFIG)?.tag_definitions;
    assert_eq!(
        defs.prototype_edges("system.root", PrototypeEdges::All),
        Some(vec![])
    );
    assert_eq!(
        defs.prototype_edges("system.tag", PrototypeEdges::All),
        Some(vec!["system.root"])
    );
    assert_eq!(
        defs.prototype_edges("system.property", PrototypeEdges::All),
        Some(vec!["system.tag"])
    );
    assert_eq!(
        defs.tag_description("issue"),
        Some("Work that needs a decision or a fix.")
    );
    assert_eq!(
        defs.property_definition("issue.priority"),
        Some(PropertyDefinition {
            default: None,
            value_type: "Integer".into(),
            formula: Default::default(),
            required: false,
            inline: true,
            show_when_empty: None,
            choices: Default::default(),
            description: Some("Priority of the issue.".into())
        })
    );
    for (key, kind) in [
        ("system.root.base", "Tag"),
        ("system.root.tags", "List<Tag>"),
        ("system.root.description", "String"),
        ("system.property.type", "Type"),
        ("system.property.inline", "Boolean"),
        ("system.tag.color", "Color"),
    ] {
        let property = defs
            .property_definition(key)
            .ok_or("missing built-in declaration")?;
        assert_eq!(property.value_type, kind);
        assert!(property.description.is_some());
    }

    let mut fields = Fields::from([(
        "system.root.description".into(),
        FieldValue::Text("One node.".into()),
    )]);
    let node = defs.assignment(&fields)?;
    assert!(node.tags.is_empty());
    assert_eq!(node.properties[0].value, "One node.");
    assert!(!node.properties[0].inline);
    assert_eq!(
        defs.parse_edit(&fields, "system.root.description", "Edited.")?,
        FieldValue::Text("Edited.".into())
    );
    assert!(!defs.is_format_member("markdown.heading", "system.root.description"));
    assert!(defs.assignment(&Fields::new())?.properties.is_empty());
    for key in [
        "system.tag.color",
        "system.root.base",
        "system.property.inline",
        "system.property.type",
    ] {
        fields.insert(key.into(), FieldValue::Text("forged".into()));
        assert!(defs.assignment(&fields).is_err());
        fields.shift_remove(key);
    }
    fields.insert("system.root.description".into(), FieldValue::Flag(true));
    assert!(defs.assignment(&fields).is_err());
    Ok(())
}

#[test]
fn assignment_and_base_order_control_members_independently_of_value_order()
-> Result<(), Box<dyn Error>> {
    let config = r##"schema: 1
tag-definitions:
  shared: {color: "#aaaaaa", properties: {z: integer, a: integer}}
  left: {tags: [shared], color: "#aaaaaa", properties: {n: integer}}
  right: {tags: [shared], color: "#aaaaaa", properties: {n: integer}}
  both: {tags: [right, left], color: "#aaaaaa", properties: {n: integer}}
  first: {color: "#aaaaaa", properties: {n: integer}}
"##;
    let defs = Config::from_yaml(config)?.tag_definitions;
    let mut fields = Fields::from([(
        "tags".into(),
        FieldValue::Texts(vec!["first".into(), "both".into()]),
    )]);
    for key in [
        "both.n", "left.n", "right.n", "shared.a", "shared.z", "first.n",
    ] {
        fields.insert(key.into(), FieldValue::Integer(1));
    }
    let node = defs.assignment(&fields)?;
    let expected = [
        "first.n", "shared.z", "shared.a", "right.n", "left.n", "both.n",
    ];
    assert_eq!(&node.member_keys[3..], expected);
    assert_eq!(
        node.properties
            .iter()
            .map(|property| property.key.as_str())
            .collect::<Vec<_>>(),
        expected
    );
    Ok(())
}

#[test]
fn number_edits_preserve_exact_integers_and_finite_fractions() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(&with_issue_priority("number"))?.tag_definitions;
    let entry = ViewFile::from_yaml(ENTRY)?;
    let fields = &entry.entries[0].fields;
    for (draft, expected) in [
        ("9007199254740993", FieldValue::Integer(9007199254740993)),
        ("-9007199254740993", FieldValue::Integer(-9007199254740993)),
        ("18446744073709551615", FieldValue::Unsigned(u64::MAX)),
        ("0.125", FieldValue::Number(0.125)),
        ("1e-2", FieldValue::Number(0.01)),
    ] {
        assert_eq!(defs.parse_edit(fields, "issue.priority", draft)?, expected);
    }
    assert!(defs.parse_edit(fields, "issue.priority", "inf").is_err());
    Ok(())
}

#[test]
fn custom_property_subtypes_inherit_typed_members_in_base_order() -> Result<(), Box<dyn Error>> {
    let config = CONFIG.replace("  issue:", "  issue:\n    tags: [system.property]");
    let defs = Config::from_yaml(&config)?.tag_definitions;
    let mut fields = ViewFile::from_yaml(ENTRY)?.entries.remove(0).fields;
    fields.insert("system.property.inline".into(), FieldValue::Flag(true));
    fields.insert(
        "system.property.type".into(),
        FieldValue::Text("Integer".into()),
    );
    let node = defs.assignment(&fields)?;
    assert_eq!(
        node.member_keys,
        [
            "system.root.description",
            "system.root.show-when-empty",
            "system.tag.final",
            "system.property.type",
            "system.property.inline",
            "system.property.formula",
            "issue.priority",
            "review.reviewer",
            "review.priority"
        ]
    );
    assert_eq!(
        defs.parse_edit(&fields, "system.property.inline", "false")?,
        FieldValue::Flag(false)
    );
    assert_eq!(
        defs.parse_edit(&fields, "system.property.type", "Boolean")?,
        FieldValue::Text("Boolean".into())
    );
    assert!(
        defs.parse_edit(&fields, "system.property.type", "unknown")
            .is_err()
    );
    fields.insert("system.property.inline".into(), FieldValue::Integer(1));
    assert!(defs.assignment(&fields).is_err());
    Ok(())
}

#[test]
fn required_names_and_extension_members_follow_declaration_order() -> Result<(), Box<dyn Error>> {
    let yaml = r##"schema: 1
tag-definitions:
  shared: {color: "#aaaaaa", children: [one]}
  left: {tags: [shared], color: "#aaaaaa", children: [two]}
  right: {tags: [shared], color: "#aaaaaa", children: [three]}
  both: {tags: [right, left], color: "#aaaaaa", children: [one]}
tag-extensions:
  both: {children: [review], properties: {reviewer: string}}
"##;
    let defs = Config::from_yaml(yaml)?.tag_definitions;
    let tags = vec!["both".into(), "right".into()];
    assert_eq!(
        defs.required_children("rust.fn", &tags)?,
        ["one", "three", "two", "review"]
    );
    let fields = Fields::from([
        ("tags".into(), FieldValue::Texts(tags)),
        ("both.reviewer".into(), FieldValue::Text("Ada".into())),
    ]);
    assert_eq!(defs.assignment(&fields)?.properties[0].value, "Ada");
    assert_eq!(
        defs.property_definition("system.tag.final")
            .ok_or("permission declaration")?
            .value_type,
        "Boolean"
    );
    Ok(())
}

#[test]
fn final_definitions_accept_values_and_reject_structural_extensions() {
    let config = r##"schema: 1
tag-definitions:
  review: {color: "#4477aa", final: true, children: [review], properties: {priority: integer}}
  label: {color: "#222222"}
tag-extensions:
  review: {tags: [label], show-when-empty: false}
"##;
    let defs = Config::from_yaml(config)
        .expect("existing properties can be set")
        .tag_definitions;
    let inspect = defs.inspect_tag("review").expect("review");
    assert!(inspect.is_final);
    assert_eq!(inspect.tags, ["label"]);
    assert!(!inspect.show_when_empty);
    assert!(!defs.inspect_tag("label").expect("label").is_final);
    for extension in ["children: [approval]", "properties: {reviewer: string}"] {
        let closed = config.replace("tags: [label], show-when-empty: false", extension);
        assert!(Config::from_yaml(&closed).is_err());
        assert!(Config::from_yaml(&closed.replace("final: true", "final: false")).is_ok());
        for legacy in [
            "allow-custom-children: false",
            "allow-custom-properties: false",
            "allow-custom-children: true, allow-custom-properties: false",
        ] {
            assert!(Config::from_yaml(&closed.replace("final: true", legacy)).is_err());
        }
    }
    for bad in [
        "final: null",
        "final: perhaps",
        "final: true, allow-custom-children: true",
        "unrecognized: true",
    ] {
        assert!(
            Config::from_yaml(&config.replace("final: true", bad)).is_err(),
            "{bad}"
        );
    }
    let field: Fields = [("review.priority".into(), FieldValue::Integer(3))].into();
    assert!(defs.assignment_for_type(Some("review"), &field).is_ok());
    assert!(ConfigScope::User.parse(config).is_err());
}

#[test]
fn inherited_format_property_overrides_identify_the_declaring_tag() -> Result<(), Box<dyn Error>> {
    let config = "schema: 1\nformats: {demo: {}}\ntag-extensions: {demo.field: {property-overrides: {flag: {show-when-empty: false}}}}";
    let mut defs = Config::from_yaml(config)?.tag_definitions;
    let property_owner = FormatTag {
        properties: [("flag".into(), MemberDefinition::Type(ValueType::Boolean))]
            .into_iter()
            .collect(),

        ..Default::default()
    };
    let formats = BTreeMap::from([
        ("demo.item".into(), property_owner.clone()),
        (
            "demo.field".into(),
            FormatTag {
                tags: vec!["demo.item".into()],
                ..Default::default()
            },
        ),
    ]);
    let error = defs
        .resolve_formats(formats, BTreeSet::new())
        .expect_err("wrong declaration owner");
    assert!(error.to_string().contains("demo.item.flag"), "{error}");
    defs.resolve_formats(
        [("demo.field".into(), property_owner)].into(),
        BTreeSet::new(),
    )?;
    Ok(())
}

#[test]
fn format_extensions_require_the_owner_permission_and_preserve_source_members()
-> Result<(), Box<dyn Error>> {
    let config = "schema: 1\nformats: {rust: {}}\ntag-extensions: {rust.fn: {properties: {reviewer: string}}}\n";
    let mut defs = Config::from_yaml(config)?.tag_definitions;
    assert_eq!(defs.referenced_format_tags(), BTreeSet::from(["rust.fn"]));
    let mut tag = FormatTag {
        children: vec!["params".into()],
        properties: [(
            "visibility".into(),
            MemberDefinition::Type(ValueType::String),
        )]
        .into_iter()
        .collect(),
        ..FormatTag::default()
    };
    assert!(
        defs.resolve_formats(
            BTreeMap::from([("rust.fn".into(), tag.clone())]),
            BTreeSet::new()
        )
        .is_err()
    );
    tag.is_final = false;
    defs.resolve_formats(BTreeMap::from([("rust.fn".into(), tag)]), BTreeSet::new())?;
    assert_eq!(defs.required_children("rust.fn", &[])?, ["params"]);
    assert_eq!(
        defs.project_property_source("rust.fn.reviewer")
            .map(|(_, m)| m.settings().1),
        Some(false)
    );
    assert!(defs.project_property_source("rust.fn.visibility").is_none());
    assert!(!defs.set_project_property_inline("rust.fn.visibility", true));
    let mut fields = Fields::from([("rust.fn.reviewer".into(), FieldValue::Text("Ada".into()))]);
    assert_eq!(
        defs.assignment_for_type(Some("rust.fn"), &fields)?
            .properties[0]
            .value,
        "Ada"
    );
    let detached = defs.assignment_for_type(Some("rust.trait"), &fields)?;
    assert!(detached.properties.is_empty());
    fields.insert("rust.fn.reviewer".into(), FieldValue::Flag(true));
    assert!(
        defs.assignment_for_type(Some("rust.trait"), &fields)
            .is_err()
    );
    fields.insert("rust.fn.reviewer".into(), FieldValue::Text("Ada".into()));
    fields.insert("rust.fn.visibility".into(), FieldValue::Text("pub".into()));
    assert!(defs.assignment_for_type(Some("rust.fn"), &fields).is_err());
    Ok(())
}

#[test]
fn shared_content_visibility_preserves_an_older_local_text_setting() -> Result<(), Box<dyn Error>> {
    use crate::properties::DeclarationField::PropertyShowWhenEmpty;

    let source = "schema: 1
formats: {markdown: {}}
tag-extensions:
  system.node: {property-overrides: {content: {show-when-empty: true}}}
  markdown.paragraph: {property-overrides: {text: {show-when-empty: false}}}
";
    let mut defs = Config::from_yaml(source)?.tag_definitions;
    let formats = |tag| BTreeMap::from([("markdown.paragraph".into(), tag)]);
    defs.resolve_formats(formats(FormatTag::default()), BTreeSet::new())?;
    assert_eq!(
        defs.legacy_content_key("markdown.paragraph"),
        Some("markdown.paragraph.text")
    );
    assert_eq!(
        defs.content_visibility_for("markdown.paragraph"),
        Some(false)
    );
    assert_eq!(
        defs.property_definition("system.node.content")
            .ok_or("shared declaration")?
            .show_when_empty,
        Some(true)
    );
    let edit = defs
        .declaration_edit("system.node.content", PropertyShowWhenEmpty)
        .ok_or("shared setting")?;
    assert_eq!(edit.section, "property-overrides");
    assert_eq!(edit.local.as_deref(), Some("true"));
    defs.set_declaration_field(
        edit.section,
        "system.node.content",
        PropertyShowWhenEmpty,
        "false",
    )?;
    assert_eq!(
        defs.property_definition("system.node.content")
            .ok_or("shared declaration")?
            .show_when_empty,
        Some(false)
    );

    let old = FormatTag {
        properties: [("text".into(), MemberDefinition::Type(ValueType::String))]
            .into_iter()
            .collect(),
        ..Default::default()
    };
    defs.resolve_formats(formats(old), BTreeSet::new())?;
    assert!(defs.legacy_content_key("markdown.paragraph").is_none());
    assert!(defs.content_visibility_for("markdown.paragraph").is_none());
    assert_eq!(
        defs.property_definition("markdown.paragraph.text")
            .ok_or("old declaration")?
            .show_when_empty,
        Some(false)
    );

    let invalid = source.replace("markdown.paragraph", "markdown.list");
    assert!(
        Config::from_yaml(&invalid)?
            .tag_definitions
            .resolve_formats(
                BTreeMap::from([("markdown.list".into(), FormatTag::default())]),
                BTreeSet::new()
            )
            .is_err()
    );
    assert!(Config::from_yaml(&source.replace("content: {show", "edit-action: {show")).is_err());
    Ok(())
}

#[test]
fn extending_a_derived_tag_leaves_its_inherited_declaration_owned_by_the_base()
-> Result<(), Box<dyn Error>> {
    let yaml = r##"schema: 1
tag-definitions:
  issue: {color: "#aaaaaa", properties: {priority: integer}}
  review: {tags: [issue], color: "#123456"}
tag-extensions:
  review: {properties: {priority: string}}
"##;
    let defs = Config::from_yaml(yaml)?.tag_definitions;
    let fields = Fields::from([
        ("tags".into(), FieldValue::Texts(vec!["review".into()])),
        ("issue.priority".into(), FieldValue::Integer(3)),
        ("review.priority".into(), FieldValue::Text("high".into())),
    ]);
    let values = defs.assignment(&fields)?;
    assert_eq!(values.properties[0].kind, ValueType::Integer);
    assert_eq!(values.properties[1].kind, ValueType::String);
    let qualified = yaml.replace("priority: string", "issue.priority: string");
    let error =
        Config::from_yaml(&qualified).expect_err("cannot modify a base declaration through review");
    assert!(error.to_string().contains("issue.priority"), "{error}");
    Ok(())
}

#[test]
fn visibility_edits_follow_the_qualified_declaration_in_the_project() -> Result<(), Box<dyn Error>>
{
    let source = r##"schema: 1
tag-definitions:
  issue: {color: "#aaaaaa", properties: {priority: integer, title: string}}
  review: {tags: [issue], color: "#123456"}
tag-extensions:
  review: {properties: {priority: {type: string, inline: true, description: "Review stage"}}}
"##;
    let mut defs = Config::from_yaml(source)?.tag_definitions;
    assert_eq!(
        defs.project_property_source("issue.priority")
            .map(|(section, _)| section),
        Some("tag-definitions")
    );
    assert_eq!(
        defs.project_property_source("review.priority")
            .map(|(section, _)| section),
        Some("tag-extensions")
    );
    assert_eq!(
        defs.project_property_source("issue.priority")
            .map(|(_, m)| m.settings().1),
        Some(false)
    );
    assert_eq!(
        defs.project_property_source("review.priority")
            .map(|(_, m)| m.settings().1),
        Some(true)
    );
    let before = defs.clone();
    assert!(defs.set_project_property_inline("issue.priority", false));
    assert_eq!(defs, before);
    for key in ["system.root.base", "system.property.inline", "review.title"] {
        assert!(defs.project_property_source(key).is_none());
        assert!(!defs.set_project_property_inline(key, true));
    }
    assert!(defs.set_project_property_inline("issue.priority", true));
    assert!(defs.set_project_property_inline("review.priority", false));
    let expected = source
        .replace(
            "priority: integer",
            "priority: {type: integer, inline: true}",
        )
        .replace("string, inline: true", "string, inline: false");
    assert_eq!(defs, Config::from_yaml(&expected)?.tag_definitions);
    Ok(())
}

#[test]
fn visibility_defaults_can_be_overridden_on_a_type_or_one_node() -> Result<(), Box<dyn Error>> {
    let config = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review: {color: "#123456", show-when-empty: false}
tag-extensions:
  demo.params: {show-when-empty: true}
"##;
    let mut defs = Config::from_yaml(config)?.tag_definitions;
    let template = FormatTag {
        show_when_empty: Some(false),
        ..Default::default()
    };
    defs.resolve_formats(
        BTreeMap::from([
            (
                "demo.params".into(),
                FormatTag {
                    empty_spelling: Some("()".into()),
                    ..template.clone()
                },
            ),
            ("demo.return".into(), template),
        ]),
        BTreeSet::new(),
    )?;
    assert!(defs.show_when_empty("system.root"));
    assert!(defs.show_when_empty("demo.params"));
    assert!(!defs.show_when_empty("demo.return"));
    assert!(
        !defs
            .inspect_tag("review")
            .ok_or("missing review")?
            .show_when_empty
    );
    assert!(!defs.has_source_content("demo.params", b"( \r\n\t)"));
    assert!(defs.has_source_content("demo.params", b"( /* comment */ )"));
    assert!(defs.has_source_content("demo.return", b"()"));
    let fields = Fields::from([("system.root.show-when-empty".into(), FieldValue::Flag(true))]);
    let node = defs.assignment_for_type(Some("demo.return"), &fields)?;
    assert_eq!(node.properties[0].kind, ValueType::Boolean);
    assert_eq!(node.properties[0].value, "true");
    for invalid in ["null", "'false'", "42"] {
        assert!(
            Config::from_yaml(&config.replace(
                "show-when-empty: true",
                &format!("show-when-empty: {invalid}")
            ))
            .is_err(),
            "accepted invalid Boolean {invalid}"
        );
    }
    Ok(())
}

#[test]
fn inspector_resolves_base_members_and_project_extensions_in_order() -> Result<(), Box<dyn Error>> {
    let conf = format!(
        "{CONFIG}\ntag-extensions:\n  review: {{children: [approval], properties: {{approved: boolean}}}}\n"
    );
    let mut defs = Config::from_yaml(&conf)?.tag_definitions;
    let review = defs.inspect_tag("review").ok_or("missing review")?;
    assert_eq!(review.type_tag.as_deref(), Some("system.tag"));
    assert_eq!(review.tags, ["issue"]);
    assert_eq!(review.color, Some(Rgb(0, 0, 255)));
    assert!(!review.is_final);
    assert_eq!(review.children, ["review", "approval"]);
    assert!(review.properties.contains(&"issue.priority".to_owned()));
    assert_eq!(
        review.properties.last().map(String::as_str),
        Some("review.approved")
    );
    assert_eq!(
        defs.add_property("review", "note", MemberDefinition::Type(ValueType::String))?,
        "tag-extensions"
    );
    let mut expected = review.properties;
    expected.push("review.note".into());
    assert_eq!(
        defs.inspect_tag("review")
            .ok_or("missing review")?
            .properties,
        expected
    );
    let root = defs.inspect_tag("system.root").ok_or("missing root")?;
    assert_eq!(root.type_tag, None);
    assert!(root.tags.is_empty());
    assert_eq!(
        defs.inspect_tag("system.tag")
            .ok_or("missing tag")?
            .type_tag
            .as_deref(),
        Some("system.root")
    );
    assert!(defs.inspect_tag("unknown").is_none());
    assert_eq!(
        root.properties,
        [
            "system.root.base",
            "system.root.tags",
            "system.root.description",
            "system.root.show-when-empty",
            "system.root.commands",
            "system.root.name"
        ]
    );
    Ok(())
}

#[test]
fn empty_node_default_edits_override_the_selected_tag_and_report_the_original_owner()
-> Result<(), Box<dyn Error>> {
    use crate::properties::DeclarationField::TagShowWhenEmpty;
    let yaml = r##"schema: 1
formats: {rust: {}}
tag-definitions:
  issue: {color: "#654321", show-when-empty: false}
  review: {tags: [issue], color: "#123456"}
"##;
    let mut defs = Config::from_yaml(yaml)?.tag_definitions;
    defs.extend_format_metadata(BTreeMap::from([(
        "rust.params".into(),
        FormatTag {
            show_when_empty: Some(false),
            ..Default::default()
        },
    )]));
    assert_eq!(
        defs.show_when_empty_source("review"),
        ShowWhenEmpty {
            value: false,
            owner: "issue",
            source: DeclarationSource::Project,
        }
    );
    let edit = defs
        .declaration_edit("review", TagShowWhenEmpty)
        .ok_or("review")?;
    assert_eq!(
        (edit.section, edit.local, edit.value.as_str()),
        ("tag-definitions", None, "false")
    );
    defs.set_declaration_field(edit.section, "review", TagShowWhenEmpty, "true")?;
    assert_eq!(defs.show_when_empty_source("review").owner, "review");
    assert!(!defs.show_when_empty("issue"));
    let fields = Fields::from([(
        "system.root.show-when-empty".into(),
        FieldValue::Flag(false),
    )]);
    assert_eq!(
        defs.assignment_for_type(Some("review"), &fields)?
            .properties[0]
            .value,
        "false"
    );

    assert_eq!(
        defs.show_when_empty_source("rust.params").source,
        DeclarationSource::Format
    );
    let edit = defs
        .declaration_edit("rust.params", TagShowWhenEmpty)
        .ok_or("rust.params")?;
    assert_eq!((edit.section, edit.local), ("tag-extensions", None));
    defs.set_declaration_field(edit.section, "rust.params", TagShowWhenEmpty, "true")?;
    assert_eq!(
        defs.show_when_empty_source("rust.params"),
        ShowWhenEmpty {
            value: true,
            owner: "rust.params",
            source: DeclarationSource::Project,
        }
    );
    let mut reloaded = Config::from_yaml(yaml)?.tag_definitions;
    reloaded.use_format_metadata(&defs);
    assert!(!reloaded.show_when_empty("rust.params"));
    assert_eq!(
        reloaded.show_when_empty_source("system.tag"),
        ShowWhenEmpty {
            value: true,
            owner: "system.root",
            source: DeclarationSource::Core,
        }
    );
    Ok(())
}

#[test]
fn editable_descriptions_and_color_belong_to_their_project_declarations()
-> Result<(), Box<dyn Error>> {
    use crate::properties::DeclarationField::*;
    let yaml = r##"schema: 1
tag-definitions:
  issue: {color: "#654321", properties: {priority: integer}}
  review: {tags: [issue], color: "#123456"}
tag-extensions:
  review: {properties: {priority: {type: string, inline: true}}}
"##;
    let mut defs = Config::from_yaml(yaml)?.tag_definitions;
    for (key, field, section) in [
        ("issue", TagDescription, "tag-definitions"),
        ("issue.priority", PropertyDescription, "tag-definitions"),
        ("review.priority", PropertyDescription, "tag-extensions"),
    ] {
        let edit = defs
            .declaration_edit(key, field)
            .ok_or("editable declaration")?;
        assert_eq!(
            (edit.local, edit.section, edit.value.as_str()),
            (None, section, "")
        );
        defs.set_declaration_field(section, key, field, " first description ")?;
        assert_eq!(
            defs.declaration_edit(key, field)
                .ok_or("edited")?
                .local
                .as_deref(),
            Some(" first description ")
        );
        defs.set_declaration_field(section, key, field, "")?;
        assert_eq!(
            defs.declaration_edit(key, field).ok_or("cleared")?.local,
            None
        );
    }
    assert!(
        defs.property_definition("review.priority")
            .ok_or("review.priority")?
            .inline
    );
    assert!(
        !defs
            .property_definition("issue.priority")
            .ok_or("issue.priority")?
            .inline
    );
    assert!(
        defs.declaration_edit("system.root", TagDescription)
            .is_none()
    );
    assert!(
        defs.declaration_edit("system.tag.color", PropertyDescription)
            .is_none()
    );
    assert!(defs.declaration_edit("system.tag", TagColor).is_none());
    assert!(
        defs.set_declaration_field("tag-definitions", "review", TagColor, "#bad")
            .is_err()
    );
    defs.set_declaration_field("tag-definitions", "review", TagColor, "#AbCDEF")?;
    assert_eq!(
        defs.inspect_tag("review").ok_or("review tag")?.color,
        Some(Rgb(0xab, 0xcd, 0xef))
    );
    Ok(())
}

#[test]
fn a_shortened_property_label_uses_the_color_of_its_declaring_tag() -> Result<(), Box<dyn Error>> {
    let defs = Config::from_yaml(
        "schema: 1\ntag-definitions:\n  review: {color: '#ff1122'}\n  team.review: {tags: [review], color: '#334455', properties: {priority: integer}}",
    )?.tag_definitions;
    let key = "team.review.priority";
    let color = Rgb(0x33, 0x44, 0x55);
    assert_eq!(defs.property_owner_color(key, key), Some((0..11, color)));
    assert_eq!(
        defs.property_owner_color(key, "review.priority"),
        Some((0..6, color))
    );
    assert_eq!(defs.property_owner_color(key, "priority"), None);
    assert_eq!(defs.property_owner_color(key, "view.priority"), None);
    assert_eq!(
        defs.property_owner_color("review.unrelated", "review.unrelated"),
        None
    );
    Ok(())
}

#[test]
fn the_legacy_base_list_is_rejected_with_or_without_tags() {
    for declaration in [
        "{color: '#aaaaaa', base: [system.tag]}",
        "{color: '#aaaaaa', tags: [], base: [system.tag]}",
    ] {
        let project = format!("schema: 1\ntag-definitions:\n  review: {declaration}");
        let error = Config::from_yaml(&project).expect_err("legacy key");
        assert!(
            error.to_string().contains("expected string scalar"),
            "{error}"
        );
    }
}

#[test]
fn cached_format_declarations_preserve_inherited_property_grants() -> Result<(), Box<dyn Error>> {
    let formats: BTreeMap<String, FormatTag> = BTreeMap::from([
        (
            "rust.vis-item".into(),
            FormatTag {
                is_node: false,
                set_properties: vec!["rust.vis-item.visibility".into()],
                ..Default::default()
            },
        ),
        (
            "rust.fn".into(),
            FormatTag {
                tags: vec!["rust.vis-item".into()],
                ..Default::default()
            },
        ),
    ]);
    let project = "schema: 1\nformats: {rust: {}}\ntag-definitions: {review: {tags: [rust.fn], color: '#0000ff'}}";
    let mut definitions = Config::from_yaml(project)?.tag_definitions;
    let cache = crate::yaml::to_string(&formats)?;
    definitions.resolve_formats(serde_saphyr::from_str(&cache)?, BTreeSet::new())?;
    let review = definitions.inspect_tag("review").ok_or("missing review")?;
    assert_eq!(
        review.actions,
        [
            ActionDeclaration {
                verb: ActionVerb::SetProperty,
                target: "system.root.name".into(),
                granted_by: vec!["system.root".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::AddProperty,
                target: String::new(),
                granted_by: vec!["system.tag".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::DeleteNode,
                target: "subtree".into(),
                granted_by: vec!["system.node".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::MoveNode,
                target: "subtree".into(),
                granted_by: vec!["system.node".into()],
            },
            ActionDeclaration {
                verb: ActionVerb::SetProperty,
                target: "rust.vis-item.visibility".into(),
                granted_by: vec!["rust.vis-item".into()],
            }
        ]
    );
    Ok(())
}

#[test]
fn copying_a_resolved_tag_picker_keeps_the_authored_choices() -> Result<(), Box<dyn Error>> {
    let schema = |extra: &str| {
        Config::from_yaml(&format!(
            "schema: 1
tag-definitions:
  review:
    properties:
      open: tag
      empty: {{type: tag, allowed-values: []}}
      fixed: {{type: tag, allowed-values: [review]}}
{extra}"
        ))
        .map(|config| config.tag_definitions)
    };
    let initial = schema("")?;
    let later = schema("  future: {}")?;
    for name in ["open", "empty", "fixed"] {
        let key = format!("review.{name}");
        let resolved = initial
            .property_definition(&key)
            .ok_or("missing tag property")?;
        let copy = PropertyChoice::from_definition(name, resolved.clone()).member?;
        let saved = serde_json::to_string(&copy)?;
        let reopened: MemberDefinition = serde_json::from_str(&saved)?;
        let declared = reopened.property_definition();
        assert_eq!(
            Some(&declared),
            initial.declared_property_definition(&key).as_ref()
        );
        for definition in [declared, resolved] {
            let choices = later.resolve_member_choices(definition);
            assert!(choices.parse("review").is_some());
            assert_eq!(choices.parse("future").is_some(), name != "fixed", "{name}");
            let recopy = PropertyChoice::from_definition(name, choices).member?;
            assert_eq!(recopy, reopened);
        }
    }
    Ok(())
}

#[test]
fn empty_authored_choices_use_the_ordinary_type_and_catalog() -> Result<(), Box<dyn Error>> {
    let definitions = Config::from_yaml(
        "schema: 1\ntag-definitions:\n  review:\n    color: '#abcdef'\n    properties:\n      tag: {type: tag, allowed-values: []}",
    )?
    .tag_definitions;
    assert!(definitions.needs_tag_catalog());
    let tag = definitions
        .property_definition("review.tag")
        .ok_or("system.tag")?;
    assert!(tag.parse("review").is_some());
    assert!(tag.parse("missing").is_none());
    for (kind, input) in [
        (ValueType::String, "later"),
        (ValueType::Boolean, "false"),
        (ValueType::Reference, "@[notes.md]"),
    ] {
        let declaration = MemberDefinition::draft(kind, Some(vec![]));
        let projected = declaration.property_definition();
        assert!(projected.parse(input).is_some());
        let copied = PropertyChoice::from_definition("local", projected.clone()).member?;
        assert_eq!(copied.property_definition(), projected);
        assert_eq!(
            projected.keeps_reference_markers_literal(),
            declaration.keeps_reference_markers_literal()
        );
        assert_eq!(
            declaration.keeps_reference_markers_literal(),
            kind == ValueType::String
        );
    }
    Ok(())
}

#[test]
fn property_and_argument_rules_distinguish_types_and_empty_choices() {
    let mut property = PropertyDefinition::new("String", false);
    assert_eq!(
        property.parse("done"),
        Some(FieldValue::Text("done".into()))
    );
    property
        .choices
        .resolve(vec![FieldValue::Text(String::new())]);
    assert!(property.parse("").is_some());
    property.required = true;
    assert_eq!(property.parse(""), Some(FieldValue::Text(String::new())));
    property.choices = Default::default();
    assert_eq!(property.parse(""), Some(FieldValue::Text(String::new())));
    property.choices.resolve(vec![]);
    assert_eq!(property.parse("done"), None);
    property.choices.resolve(vec![
        FieldValue::Text("todo".into()),
        FieldValue::Text("done".into()),
    ]);
    assert!(property.parse("done").is_some());
    assert!(property.parse("other").is_none());
    property.value_type = "Number".into();
    property.choices.resolve(vec![FieldValue::Number(1.0)]);
    assert_eq!(property.parse("1"), Some(FieldValue::Number(1.0)));
    property.value_type = "Boolean".into();
    property.choices.resolve(vec![FieldValue::Flag(false)]);
    assert_eq!(property.parse("false"), Some(FieldValue::Flag(false)));
    assert!(property.parse("true").is_none());
    for (verb, reference, kind) in [
        (ActionVerb::CreateNode, "rust.field", ValueType::Tag),
        (
            ActionVerb::SetProperty,
            "rust.field.declared-type",
            ValueType::Property,
        ),
    ] {
        let selector =
            crate::actions::ActionParameter::selector(verb, [reference.into()]).expect("selector");
        assert_eq!(selector.value_type, kind);
        let choices = selector.allowed_values.as_deref();
        assert_eq!(
            kind.parse_allowed(reference, choices),
            Some(FieldValue::Text(reference.into()))
        );
        assert!(kind.parse_allowed("other.name", choices).is_none());
    }
}

#[test]
fn configured_members_round_trip_under_value_type_and_keep_scalar_values()
-> Result<(), Box<dyn std::error::Error>> {
    let source = "schema: 1\ntag-definitions:\n  review:\n    properties:\n      score: {type: {integer: {min: 1, max: 5}}}\n      scores: {type: {list: {integer: {min: 1, max: 5}}}}\n    fields: {review.score: 1, review.scores: [5, 1, 5]}\n";
    let config = Config::from_yaml(source)?;
    let defs = &config.tag_definitions;
    let scalar = defs
        .property_definition("review.score")
        .ok_or("missing scalar")?;
    let list = defs
        .property_definition("review.scores")
        .ok_or("missing list")?;
    let kind = scalar.kind().ok_or("no scalar type")?;
    assert_eq!(list.kind().and_then(ValueType::item_type), Some(kind));
    assert_eq!(kind.to_string(), "Integer (min 1, max 5)");
    assert!(
        defs.property_default(
            "review.score",
            &scalar,
            |_| Err("unexpected context".into())
        )
        .is_err()
    );
    assert_eq!(
        defs.property_default("review.scores", &list, |_| Err("unexpected context".into()))?,
        Some(FieldValue::Texts(vec![]))
    );
    let wire = serde_json::to_value(MemberDefinition::Type(kind))?;
    assert_eq!(
        wire,
        serde_json::json!({"type": {"integer": {"min": 1, "max": 5}}})
    );
    let restored: MemberDefinition = serde_json::from_value(wire)?;
    assert_eq!(restored.property_definition(), scalar);
    assert!(Config::from_yaml(&source.replace("review.score: 1", "review.score: 0")).is_err());
    assert!(Config::from_yaml(&source.replace("[5, 1, 5]", "[5, 6, 5]")).is_err());
    assert!(
        Config::from_yaml(&source.replace(
            "{type: {integer: {min: 1, max: 5}}}",
            "{integer: {min: 1, max: 5}}"
        ))
        .is_err()
    );
    Ok(())
}

#[test]
fn rule_prototype_inherits_identity_and_fixes_both_unions() -> Result<(), Box<dyn Error>> {
    let mut defs = TagDefinitions::default();
    assert_eq!(defs.prototype_type(RULE), Some(TAG));
    let keys = defs.property_keys(RULE, &[])?;
    for key in [
        "system.root.name",
        "system.root.description",
        "system.rule.formula",
        "system.rule.message",
    ] {
        assert!(keys.iter().any(|id| id == key), "{key}");
    }
    for (key, kind) in [
        ("system.rule.formula", ValueType::Formula),
        ("system.rule.message", ValueType::String),
    ] {
        let def = defs.property_definition(key).ok_or("missing rule field")?;
        assert!(def.required);
        assert_eq!(def.kind(), Some(kind));
    }
    for key in ["system.tag.invariants", "system.action.preconditions"] {
        let def = defs.property_definition(key).ok_or("missing rule list")?;
        assert_eq!(def.kind(), Some(ValueType::RuleList));
        assert_eq!(defs.formula(&def), Some("union(this)"));
        assert!(defs.clear_property_formula(key).is_err());
        assert!(defs.restore_property_formula(key).is_err());
    }
    Ok(())
}
