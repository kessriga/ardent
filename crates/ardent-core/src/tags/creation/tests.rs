use super::*;
use crate::{
    config::Config,
    tags::{FormatTag, ValueType},
    view::FieldValue,
};

const CONFIG: &str = r##"schema: 1
formats: {demo: {}}
tag-definitions:
  review:
    color: '#123456'
    properties:
      priority: {value-type: string, required: true, allowed-values: [low, high]}
  optional: {color: '#123456', tag-applications: [{tag: review, required: false}]}
tag-extensions:
  demo.part: {tag-applications: [{tag: review, required: true}]}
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
        child_type: ty.into(),
        nodes: vec![DraftNode {
            owner: ".".into(),
            node_type: ty.into(),
            supplied: vec!["root.name".into()],
        }],
        properties: Vec::new(),
    }
}

fn field(owner: &str, declaration: &str) -> DraftProperty {
    DraftProperty {
        owner: owner.into(),
        declaration: declaration.into(),
        value_type: ValueType::String,
        required: false,
        stored: false,
        allowed_values: None,
        description: None,
        constraint: None,
        default_value: None,
    }
}

#[test]
fn recursively_resolves_a_fixed_child_and_its_required_application() -> Result<(), String> {
    let defs = schema()?;
    let mut section = signature("demo.section");
    defs.resolve_creation(&mut section)?;
    assert_eq!(section.nodes[1].owner, "slot");
    assert_eq!(section.nodes[1].node_type, "demo.part");
    assert!(section.properties.is_empty());
    let first = section.clone();
    defs.resolve_creation(&mut section)?;
    assert_eq!(section, first);
    assert_eq!(
        defs.required_children("demo.section", &[])
            .map_err(|e| e.to_string())?,
        ["slot"]
    );
    assert!(
        defs.property_definition("root.name")
            .is_some_and(|p| p.required)
    );
    assert!(
        defs.inspect_tag("property")
            .is_some_and(|tag| tag.properties.iter().any(|p| p == "property.required"))
    );
    let mut part = signature("demo.part");
    defs.resolve_creation(&mut part)?;
    assert_eq!(part.properties.len(), 1);
    assert!(part.properties[0].stored);
    assert_eq!(part.properties[0].declaration, "review.priority");
    let first = part.clone();
    defs.resolve_creation(&mut part)?;
    assert_eq!(part, first);
    defs.resolve_creation(&mut signature("demo.other"))?;
    defs.resolve_creation(&mut signature("optional"))?;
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
    draft.properties = vec![field(".", "root.name"), field("variable", "root.name")];
    defs.resolve_creation(&mut draft)?;
    assert!(draft.properties.iter().all(|field| field.required));
    assert!(draft.properties[2].stored);
    assert_eq!(draft.properties[2].owner, "variable");
    assert_eq!(draft.properties[2].declaration, "review.priority");
    assert_eq!(
        draft.properties[2].allowed_values,
        Some(vec![
            FieldValue::Text("low".into()),
            FieldValue::Text("high".into())
        ])
    );
    for (owner, key) in [
        ("missing", "root.name"),
        ("variable", "root.name"),
        (".", "review.priority"),
        (".", "missing.property"),
    ] {
        let mut bad = draft.clone();
        bad.properties.push(field(owner, key));
        assert!(defs.resolve_creation(&mut bad).is_err());
    }
    let mut wrong = signature("demo.section");
    wrong.nodes.push(DraftNode {
        owner: "slot".into(),
        node_type: "demo.other".into(),
        supplied: vec!["root.name".into()],
    });
    assert!(defs.resolve_creation(&mut wrong).is_err());
    Ok(())
}

#[test]
fn old_member_and_catalog_spellings_round_trip_without_new_flags()
-> Result<(), Box<dyn std::error::Error>> {
    use crate::yaml;
    let old = "tags: []\nproperties: {label: string}\nchildren: []\nallow_custom_children: false\nallow_custom_properties: false\n";
    let catalog: FormatTag = serde_saphyr::from_str(old)?;
    assert!(catalog.tag_applications.is_empty());
    assert!(!catalog.properties["label"].property_definition().required);
    let serialized = yaml::to_string(&catalog)?;
    assert!(!serialized.contains("tag-applications"));
    assert_eq!(serde_saphyr::from_str::<FormatTag>(&serialized)?, catalog);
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
      priority: {value-type: string, required: true, allowed-values: [low, high]}
  derived-review: {color: '#123457', tags: [review]}
  parent-defaults:
    color: '#123458'
    children: [slot]
    child-defaults: {slot: {review.priority: low}}
tag-extensions:
  demo.part: {tag-applications: [{tag: derived-review, required: true}]}
  demo.section: {tag-applications: [{tag: parent-defaults, required: true}]}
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
        supplied: vec!["root.name".into()],
    });
    defs.resolve_creation(&mut draft)?;
    assert!(draft.properties.is_empty());
    assert!(
        matches!(draft.resolve_values(&[])?, crate::actions::Initialization::Complete(values) if values.is_empty())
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
  demo.part: {tag-applications: [{tag: review, required: true}]}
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
    assert!(error.contains("cyclic tag hierarchy"));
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
        supplied: vec!["root.name".into()],
    });
    defs.resolve_creation(&mut draft)?;
    assert_eq!(
        draft
            .properties
            .iter()
            .map(|p| (p.owner.as_str(), p.declaration.as_str(), p.stored))
            .collect::<Vec<_>>(),
        [
            (".", "review.priority", true),
            ("nested", "review.priority", true)
        ]
    );
    let resolved = draft.clone();
    defs.resolve_creation(&mut draft)?;
    assert_eq!(draft, resolved);
    let outstanding = draft.resolve_values(&[])?;
    assert!(
        matches!(outstanding, crate::actions::Initialization::Outstanding(fields) if fields == draft.properties)
    );

    let mut unbound = signature("demo.part");
    unbound.nodes[0].supplied.clear();
    assert!(
        defs.resolve_creation(&mut unbound)
            .expect_err("missing native name")
            .contains("root.name")
    );
    for spoof in [false, true] {
        let mut invalid = signature("demo.part");
        if spoof {
            invalid.nodes[0].supplied.push("review.priority".into());
        } else {
            invalid.properties.push(field(".", "review.priority"));
        }
        assert!(defs.resolve_creation(&mut invalid).is_err());
    }
    Ok(())
}

#[test]
fn tag_applications_accept_only_assignable_custom_tags() {
    for target in ["root", "demo.part", "unknown"] {
        let config = format!(
            "schema: 1\nformats: {{demo: {{}}}}\ntag-extensions:\n  demo.part: {{tag-applications: [{{tag: {target}, required: false}}]}}"
        );
        let error = Config::from_yaml(&config).expect_err("invalid application");
        assert!(
            error.to_string().contains("must be a custom tag"),
            "{error}"
        );
    }
}

#[test]
fn oversized_required_layouts_fail_without_mutating_the_proposal() {
    let mut defs = TagDefinitions::default();
    let mut tag = FormatTag::default();
    tag.children = (0..MAX_DRAFT_NODES).map(|i| format!("child-{i}")).collect();
    defs.extend_format_metadata(BTreeMap::from([("demo.wide".into(), tag)]));
    let mut draft = signature("demo.wide");
    let original = draft.clone();
    assert_eq!(
        defs.resolve_creation(&mut draft),
        Err("creation exceeds the draft node limit".into())
    );
    assert_eq!(draft, original);
}

#[test]
fn project_named_children_keep_distinct_owners_even_for_reserved_characters() -> Result<(), String>
{
    let mut defs = TagDefinitions::default();
    let tag = FormatTag {
        children: [".", "a/b", "a%2Fb"].map(String::from).to_vec(),
        ..Default::default()
    };
    defs.extend_format_metadata(BTreeMap::from([("demo.named".into(), tag)]));
    let mut draft = signature("demo.named");
    defs.resolve_creation(&mut draft)?;
    assert_eq!(
        draft
            .nodes
            .iter()
            .map(|n| n.owner.as_str())
            .collect::<Vec<_>>(),
        [".", "%2E", "a%2Fb", "a%252Fb"]
    );
    Ok(())
}
