use std::error::Error;

use super::*;
use crate::actions::{DraftRole, Initialization};
use crate::{
    config::Config,
    tags::{FormatTag, ValueType},
    view::{FieldValue, Fields},
};

const CONFIG: &str = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      priority: {type: string, required: true, allowed-values: [low, high]}
  optional: {color: '#123456', tags: [{tag: review, required: false}]}
tag-extensions:
  demo.part: {tags: [{tag: review, required: true}]}
  demo.section:
    child-defaults: {slot: {review.priority: high}}
"##;

fn schema() -> Result<TagDefinitions, String> {
    let mut definitions = Config::from_yaml(CONFIG)
        .map_err(|e| e.to_string())?
        .tag_definitions;
    let mut section = FormatTag::default();
    section.children.push("slot".into());
    section
        .child_types
        .insert("slot".into(), "demo.part".into());
    definitions.resolve_formats(
        BTreeMap::from([
            ("demo.section".into(), section),
            ("demo.part".into(), FormatTag::default()),
            ("demo.other".into(), FormatTag::default()),
        ]),
        BTreeSet::new(),
    )?;
    Ok(definitions)
}

fn signature(ty: &str) -> CreateSignature {
    CreateSignature {
        context: Default::default(),
        child_type: ty.into(),
        nodes: vec![DraftNode {
            owner: ".".into(),
            node_type: ty.into(),
            supplied: vec!["system.root.name".into()],
        }],
        properties: Vec::new(),
    }
}

fn field(owner: &str, declaration: &str) -> DraftProperty {
    DraftProperty {
        owner: owner.into(),
        declaration: declaration.into(),
        value_type: ValueType::String,
        role: DraftRole::OptionalInput(declaration.into()),
        allowed_values: None,
        description: None,
        constraint: None,
        suggestion: None,
        default_value: None,
    }
}

#[test]
fn configured_integer_reaches_creation_and_preserves_choice_intersection()
-> Result<(), Box<dyn Error>> {
    let source = CONFIG
        .replace(
            "priority: {type: string, required: true, allowed-values: [low, high]}",
            "priority: {type: integer, required: true}",
        )
        .replace("review.priority: high", "review.priority: 4");
    let mut defs = Config::from_yaml(&source)
        .map_err(|why| why.to_string())?
        .tag_definitions;
    let mut section = FormatTag::default();
    section.children.push("slot".into());
    section
        .child_types
        .insert("slot".into(), "demo.part".into());
    let min = ValueType::Integer.setting_fields()[0];
    let mut format = FormatTag::default();
    let kind = ValueType::Integer.with_setting(min, "2")?;
    format.properties.insert(
        "level".into(),
        crate::tags::MemberDefinition::draft(kind, None),
    );
    defs.resolve_formats(
        BTreeMap::from([
            ("demo.section".into(), section),
            ("demo.part".into(), format),
        ]),
        BTreeSet::new(),
    )?;
    defs.set_declaration_field(
        "tag-definitions",
        "review.priority",
        crate::properties::DeclarationField::type_setting(ValueType::Integer, min),
        "2",
    )?;
    let mut draft = signature("demo.part");
    let mut offered = field(".", "demo.part.level");
    offered.value_type = ValueType::Integer;
    offered.allowed_values = Some(vec![FieldValue::Integer(1), FieldValue::Integer(2)]);
    draft.properties.push(offered);
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    let resolved = &draft.properties[0];
    assert_eq!(resolved.allowed_values, Some(vec![FieldValue::Integer(2)]));
    assert!(resolved.parse_value("1").is_none());
    assert_eq!(resolved.parse_value("2"), Some(FieldValue::Integer(2)));
    let stored = defs.resolve_creation(&CreationContext::default(), &signature("demo.part"))?;
    assert!(stored.properties.is_empty());
    assert!(
        defs.creation_declarations("demo.part")?
            .writable("review.priority")?
            .parse_value("1")
            .is_none()
    );
    let mut definition = defs
        .property_definition("review.priority")
        .ok_or("missing property")?;
    definition.required = false;
    assert!(
        defs.property_default("review.priority", &definition, |_| Err(
            "unexpected context".into()
        ))
        .is_err()
    );
    defs.set_declaration_field(
        "tag-definitions",
        "review.priority",
        crate::properties::DeclarationField::type_setting(ValueType::Integer, min),
        "",
    )?;
    let mut unbounded = defs
        .property_definition("review.priority")
        .ok_or("missing property")?;
    unbounded.required = false;
    assert_eq!(
        defs.property_default("review.priority", &unbounded, |_| Err(
            "unexpected context".into()
        ))?,
        Some(FieldValue::Integer(0))
    );
    Ok(())
}

#[test]
fn creation_accepts_inherited_node_content_as_a_source_binding() -> Result<(), String> {
    let defs = schema()?;
    let mut draft = signature("demo.other");
    draft.properties.push(field(".", "system.node.content"));
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    assert_eq!(draft.properties.len(), 1);
    assert!(!draft.properties[0].stored());
    assert!(!draft.properties[0].required());
    let mut supplied = signature("demo.other");
    supplied.nodes[0]
        .supplied
        .push("system.node.content".into());
    let supplied = defs.resolve_creation(&CreationContext::default(), &supplied)?;
    assert!(supplied.properties.is_empty());
    let mut non_node = signature("system.property");
    non_node.properties.push(field(".", "system.node.content"));
    assert!(
        defs.resolve_creation(&CreationContext::default(), &non_node)
            .is_err()
    );
    Ok(())
}

#[test]
fn fixed_children_and_stored_members_are_absent_from_construction_inputs() -> Result<(), String> {
    let defs = schema()?;
    let section = defs.resolve_creation(&CreationContext::default(), &signature("demo.section"))?;
    assert_eq!(section.nodes.len(), 1);
    assert!(section.properties.is_empty());
    assert!(
        matches!(section.resolve_values(&[])?, Initialization::Complete(values) if values.is_empty())
    );
    let first = section.clone();
    let section = defs.resolve_creation(&CreationContext::default(), &section)?;
    assert_eq!(section, first);
    assert_eq!(
        defs.required_children("demo.section", &[])
            .map_err(|e| e.to_string())?,
        ["slot"]
    );
    assert!(
        defs.property_definition("system.root.name")
            .is_some_and(|p| p.required)
    );
    assert!(
        defs.inspect_tag("system.tag")
            .is_some_and(|tag| { tag.properties.iter().any(|p| p == "system.tag.requires") })
    );
    let part = defs.resolve_creation(&CreationContext::default(), &signature("demo.part"))?;
    assert!(part.properties.is_empty());
    assert!(
        defs.creation_declarations("demo.part")?
            .writable("review.priority")
            .is_ok()
    );
    let first = part.clone();
    let part = defs.resolve_creation(&CreationContext::default(), &part)?;
    assert_eq!(part, first);
    defs.resolve_creation(&CreationContext::default(), &signature("demo.other"))?;
    defs.resolve_creation(&CreationContext::default(), &signature("optional"))?;
    assert_eq!(defs.tag_applications("optional").len(), 1);
    assert!(!defs.tag_applications("optional")[0].required);
    assert!(
        !defs
            .grants_property("demo.part", &[], "review.priority")
            .map_err(|e| e.to_string())?
    );
    let mut stored = Fields::new();
    stored.insert("review.priority".into(), FieldValue::Text("high".into()));
    assert!(defs.assignment_for_type(Some("demo.part"), &stored).is_ok());
    assert!(
        defs.assignment_for_type(Some("demo.part"), &Fields::new())
            .is_ok()
    );
    Ok(())
}

#[test]
fn the_same_required_declaration_is_resolved_separately_on_each_owner() -> Result<(), String> {
    let defs = schema()?;
    let mut draft = signature("demo.section");
    draft.nodes[0].supplied.clear();
    draft.nodes.push(DraftNode {
        owner: "variable".into(),
        node_type: "demo.part".into(),
        supplied: Vec::new(),
    });
    draft.properties = vec![
        field(".", "system.root.name"),
        field("variable", "system.root.name"),
    ];
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    assert!(draft.properties.iter().all(|field| !field.required()));
    assert_eq!(draft.properties.len(), 2);
    assert_eq!(
        defs.creation_declarations("demo.part")?
            .writable("priority")?
            .allowed_values,
        Some(vec![
            FieldValue::Text("low".into()),
            FieldValue::Text("high".into())
        ])
    );
    for (owner, key) in [
        ("missing", "system.root.name"),
        ("variable", "system.root.name"),
        (".", "review.priority"),
        (".", "missing.property"),
    ] {
        let mut bad = draft.clone();
        bad.properties.push(field(owner, key));
        assert!(
            defs.resolve_creation(&CreationContext::default(), &bad)
                .is_err()
        );
    }
    let mut wrong = signature("demo.section");
    wrong.nodes.push(DraftNode {
        owner: "slot".into(),
        node_type: "demo.other".into(),
        supplied: vec!["system.root.name".into()],
    });
    // The plugin describes its outputs. Named defaults never override those types.
    assert_eq!(
        defs.resolve_creation(&CreationContext::default(), &wrong)?
            .nodes,
        wrong.nodes
    );
    Ok(())
}

#[test]
fn the_tags_value_on_a_final_format_type_contributes_required_members() -> Result<(), Box<dyn Error>>
{
    let yaml = r##"schema: 1
formats: {rust: {}}
tag-definitions:
  review: {color: '#123456', properties: {priority: {type: integer, required: true, default: 5}}}
  label: {color: '#654321'}
tag-extensions:
  rust.field: {tags: [review, {tag: label, required: false}]}
"##;
    let mut defs = Config::from_yaml(yaml)?.tag_definitions;
    defs.resolve_formats(
        BTreeMap::from([("rust.field".into(), FormatTag::default())]),
        BTreeSet::new(),
    )?;
    let field = defs.inspect_tag("rust.field").ok_or("missing field")?;
    assert!(field.is_final);
    assert_eq!(field.tags, ["review", "label"]);
    assert_eq!(defs.required_tags("rust.field")?, ["review"]);
    let draft = defs.resolve_creation(
        &defs.creation_parent("rust.field", &[])?.context,
        &signature("rust.field"),
    )?;
    assert!(draft.properties.is_empty());
    assert!(
        defs.creation_declarations("rust.field")?
            .writable("review.priority")?
            .suggestion
            .is_none()
    );
    let mut updated = Config::from_yaml(&yaml.replace("default: 5", "default: 7"))?.tag_definitions;
    updated.resolve_with_metadata(&defs)?;
    let next = updated.resolve_creation(
        &updated.creation_parent("rust.field", &[])?.context,
        &signature("rust.field"),
    )?;
    assert!(next.properties.is_empty());
    assert_ne!(draft.context, next.context);
    assert!(
        matches!(draft.resolve_values(&[])?, Initialization::Complete(values) if values.is_empty())
    );
    Ok(())
}

#[test]
fn old_member_and_catalog_spellings_round_trip_without_new_flags() -> Result<(), Box<dyn Error>> {
    use crate::yaml;
    let old = "tags: []\nproperties: {label: string}\nchildren: []\nallow_custom_children: false\nallow_custom_properties: false\n";
    let catalog: FormatTag = serde_saphyr::from_str(old)?;
    assert!(catalog.tags.is_empty());
    assert!(catalog.is_final);
    assert!(!catalog.properties["label"].property_definition().required);
    let serialized = yaml::to_string(&catalog)?;
    assert!(!serialized.contains("tag-applications"));
    assert!(!serialized.contains("allow_custom"));
    assert!(serialized.contains("final: true"));
    assert_eq!(serde_saphyr::from_str::<FormatTag>(&serialized)?, catalog);
    let mixed = old
        .replace(
            "tags: []",
            "tags: [demo.base]\ntag-applications: [{tag: review, required: true}]",
        )
        .replace(
            "allow_custom_properties: false",
            "allow_custom_properties: true",
        );
    let mixed: FormatTag = serde_saphyr::from_str(&mixed)?;
    assert!(mixed.is_final);
    assert_eq!(
        mixed.tags.iter().map(|r| r.id()).collect::<Vec<_>>(),
        ["demo.base", "review"]
    );
    let saved = yaml::to_string(&mixed)?;
    assert!(!saved.contains("tag-applications") && !saved.contains("allow_custom"));
    assert_eq!(serde_saphyr::from_str::<FormatTag>(&saved)?, mixed);
    Ok(())
}

#[test]
fn defaults_are_inherited_through_the_parents_required_tag_and_the_childs_prototype()
-> Result<(), String> {
    let config = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      priority: {type: string, required: true, allowed-values: [low, high]}
  derived-review: {color: '#123457', tags: [review]}
  parent-defaults:
    color: '#123458'
    children: [slot]
    child-defaults: {slot: {review.priority: low}}
tag-extensions:
  demo.part: {tags: [{tag: derived-review, required: true}]}
  demo.section: {tags: [{tag: parent-defaults, required: true}]}
"##;
    let mut defs = Config::from_yaml(config)
        .map_err(|e| e.to_string())?
        .tag_definitions;
    let mut base = FormatTag::default();
    base.children.push("slot".into());
    base.child_types.insert("slot".into(), "demo.part".into());
    defs.resolve_formats(
        BTreeMap::from([
            ("demo.section".into(), base),
            ("demo.part".into(), FormatTag::default()),
        ]),
        BTreeSet::new(),
    )?;
    let mut draft = signature("demo.section");
    draft.nodes.push(DraftNode {
        owner: "slot".into(),
        node_type: "demo.part".into(),
        supplied: vec!["system.root.name".into()],
    });
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    let explicit = [crate::actions::PropertyBinding {
        owner: "slot".into(),
        declaration: "review.priority".into(),
        value: "high".into(),
    }];
    assert_eq!(explicit[0].owner, "slot");
    assert_eq!(explicit[0].declaration, "review.priority");
    assert!(draft.resolve_values(&explicit).is_ok());
    assert!(
        matches!(draft.resolve_values(&[])?, Initialization::Complete(values) if values.is_empty())
    );
    assert_eq!(
        defs.effective_child_defaults("demo.section", &[])
            .map_err(|error| error.to_string())?["slot"]["review.priority"],
        FieldValue::Text("low".into())
    );
    let mut fields = Fields::new();
    fields.insert("review.priority".into(), FieldValue::Text("other".into()));
    assert!(
        defs.assignment_for_type(Some("demo.part"), &fields)
            .is_err()
    );
    Ok(())
}

#[test]
fn cycles_through_a_package_fail_without_replacing_the_current_definitions() -> Result<(), String> {
    let config = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review: {color: '#123456', tags: [demo.part]}
tag-extensions:
  demo.part: {tags: [{tag: review, required: true}]}
"##;
    let mut defs = Config::from_yaml(config)
        .map_err(|e| e.to_string())?
        .tag_definitions;
    let original = defs.clone();
    let error = defs
        .resolve_formats(
            BTreeMap::from([("demo.part".into(), FormatTag::default())]),
            BTreeSet::new(),
        )
        .expect_err("cyclic application");
    assert!(error.to_string().contains("cyclic tag hierarchy"));
    assert_eq!(defs, original);
    Ok(())
}

#[test]
fn stored_requirements_respect_each_owner_and_never_replace_a_native_binding() -> Result<(), String>
{
    let defs = schema()?;
    let mut draft = signature("demo.part");
    draft.nodes.push(DraftNode {
        owner: "nested".into(),
        node_type: "demo.part".into(),
        supplied: vec!["system.root.name".into()],
    });
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    assert!(draft.properties.is_empty());
    assert!(
        defs.creation_declarations("demo.part")?
            .writable("priority")
            .is_ok()
    );
    let resolved = draft.clone();
    let draft = defs.resolve_creation(&CreationContext::default(), &draft)?;
    assert_eq!(draft, resolved);
    let outstanding = draft.resolve_values(&[])?;
    assert!(matches!(outstanding, Initialization::Complete(values) if values.is_empty()));

    let mut unbound = signature("demo.part");
    unbound.nodes[0].supplied.clear();
    let unbound = defs.resolve_creation(&CreationContext::default(), &unbound)?;
    assert!(
        unbound
            .properties
            .iter()
            .all(|field| field.declaration != "system.root.name")
    );
    for spoof in [false, true] {
        let mut invalid = signature("demo.part");
        if spoof {
            invalid.nodes[0].supplied.push("review.priority".into());
        } else {
            invalid.properties.push(field(".", "review.priority"));
        }
        assert!(
            defs.resolve_creation(&CreationContext::default(), &invalid)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn tag_applications_accept_only_assignable_custom_tags() {
    for target in ["system.root", "demo.part", "unknown"] {
        let config = format!(
            "schema: 1\nformats: {{demo: {{}}}}\ntag-extensions:\n  demo.part: {{tags: [{{tag: {target}, required: false}}]}}"
        );
        let error = Config::from_yaml(&config).expect_err("invalid application");
        assert!(
            error.to_string().contains("must be a custom tag"),
            "{error}"
        );
    }
}

#[test]
fn draft_limit_counts_only_format_outputs_before_scanning() {
    let mut defs = TagDefinitions::default();
    let tag = FormatTag {
        children: (0..MAX_DRAFT_NODES).map(|i| format!("child-{i}")).collect(),
        ..Default::default()
    };
    defs.extend_format_metadata(BTreeMap::from([("demo.wide".into(), tag)]));
    let mut draft = signature("demo.wide");
    assert_eq!(
        defs.resolve_creation(&CreationContext::default(), &draft)
            .expect("format inputs only")
            .nodes
            .len(),
        1
    );
    draft
        .nodes
        .resize(MAX_DRAFT_NODES + 1, draft.nodes[0].clone());
    let original = draft.clone();
    assert_eq!(
        defs.resolve_creation(&CreationContext::default(), &draft)
            .expect_err("oversized creation"),
        "creation exceeds the draft node limit"
    );
    assert_eq!(draft, original);
}

#[test]
fn project_named_children_do_not_introduce_draft_names() -> Result<(), String> {
    let mut defs = TagDefinitions::default();
    let tag = FormatTag {
        children: [".", "a/b", "a%2Fb"].map(String::from).to_vec(),
        ..Default::default()
    };
    defs.extend_format_metadata(BTreeMap::from([("demo.named".into(), tag)]));
    let draft = defs.resolve_creation(&CreationContext::default(), &signature("demo.named"))?;
    assert_eq!(
        draft
            .nodes
            .iter()
            .map(|n| n.owner.as_str())
            .collect::<Vec<_>>(),
        ["."]
    );
    Ok(())
}

#[test]
fn tag_references_resolve_after_loading_formats_and_validate_assignments_and_creation()
-> Result<(), String> {
    let source = CONFIG.replace(
        "priority: {type: string, required: true, allowed-values: [low, high]}",
        "priority: {type: tag, required: true, allowed-values: [review, demo.other]}\n      any: tag"
    ).replace("review.priority: high", "review.priority: demo.other");
    let config = |text: &str| {
        Config::from_yaml(text)
            .map(|config| config.tag_definitions)
            .map_err(|e| e.to_string())
    };
    let mut defs = config(&source)?;
    assert!(config(&source.replace("demo.other", "unknown")).is_err());
    assert!(
        config(&source.replace("review.priority: demo.other", "review.priority: root")).is_err()
    );
    let mut section = FormatTag::default();
    section.children.push("slot".into());
    section
        .child_types
        .insert("slot".into(), "demo.part".into());
    let mut formats = BTreeMap::from([
        ("demo.section".into(), section),
        ("demo.part".into(), FormatTag::default()),
    ]);
    assert!(
        defs.resolve_formats(formats.clone(), BTreeSet::new())
            .is_err()
    );
    formats.insert("demo.other".into(), FormatTag::default());
    defs.resolve_formats(formats, BTreeSet::new())?;
    let restricted = defs
        .property_definition("review.priority")
        .expect("restricted tag");
    assert_eq!(
        restricted.choices.into_allowed(),
        Some(vec![
            FieldValue::Text("review".into()),
            FieldValue::Text("demo.other".into())
        ])
    );
    let unrestricted = defs
        .property_definition("review.any")
        .expect("unrestricted tag");
    for name in ["system.root", "demo.other", "review"] {
        assert!(unrestricted.parse(name).is_some());
    }
    assert!(unrestricted.parse("missing").is_none());
    let assignment: Fields = [
        ("tags".into(), FieldValue::Texts(vec!["review".into()])),
        ("review.priority".into(), FieldValue::Text("review".into())),
        ("review.any".into(), FieldValue::Text("system.root".into())),
    ]
    .into();
    for (key, value, accepted) in [
        ("review.priority", "demo.other", true),
        ("review.priority", "system.root", false),
        ("review.any", "demo.part", true),
        ("review.any", "demo.unknown", false),
    ] {
        let mut fields = assignment.clone();
        fields.insert(key.into(), FieldValue::Text(value.into()));
        assert_eq!(defs.assignment(&fields).is_ok(), accepted, "{key}: {value}");
        assert_eq!(
            defs.parse_edit(&assignment, key, value).is_ok(),
            accepted,
            "{key}: {value}"
        );
    }
    let section = defs.resolve_creation(&CreationContext::default(), &signature("demo.section"))?;
    assert!(
        matches!(section.resolve_values(&[])?, Initialization::Complete(values) if values.is_empty()),
        "the named child inherits demo.other"
    );
    assert!(
        section
            .properties
            .iter()
            .all(|field| field.stored() && !field.required())
    );
    let part = defs.creation_declarations("demo.part")?;
    for (tag, accepted) in [
        ("review", true),
        ("demo.other", true),
        ("system.root", false),
        ("demo.unknown", false),
    ] {
        assert_eq!(
            part.writable("priority")?.parse_value(tag).is_some(),
            accepted,
            "{tag}"
        );
    }
    Ok(())
}

#[test]
fn stored_bindings_leave_prototype_values_inherited() -> Result<(), String> {
    let source = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      priority: {type: integer, required: true}
      note: {type: string, required: true, inherit-value: false}
    fields: {review.priority: 2, review.note: "private"}
  reviewed: {color: '#123456', tags: [review]}
tag-extensions:
  demo.part: {tags: [{tag: reviewed, required: true}]}
"##;
    let mut definitions = Config::from_yaml(source)
        .map_err(|e| e.to_string())?
        .tag_definitions;
    definitions.resolve_formats(
        BTreeMap::from([("demo.part".into(), FormatTag::default())]),
        BTreeSet::new(),
    )?;
    let draft =
        definitions.resolve_creation(&CreationContext::default(), &signature("demo.part"))?;
    assert!(draft.properties.is_empty());
    assert_eq!(
        definitions
            .prototype_value("demo.part", &[], "review.priority")
            .as_deref(),
        Some("2")
    );
    assert!(
        definitions
            .creation_declarations("demo.part")?
            .stored
            .values()
            .all(|field| field.default_value.is_none())
    );
    assert!(
        matches!(draft.resolve_values(&[])?, Initialization::Complete(values) if values.is_empty())
    );
    Ok(())
}
