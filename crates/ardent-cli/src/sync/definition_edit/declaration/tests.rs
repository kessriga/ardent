use super::*;
use crate::sync::Report;
use crate::sync::definition_edit;
use ardent_core::properties::EditKind;
use ardent_core::tags::{ReferenceType, TagDefinitions, ValueType};
use std::fs;

const CONFIG: &str = "\
schema: 1
formats: {rust: {}}
tag-definitions:
  review:
    color: '#888888'
    properties:
      score: 'integer' # scale of 1 to 5
      message:
        type: string
        description: words # keep this
        visible: false # older spelling
tag-extensions:
  rust.struct:
    properties:
      note: {type: string, description: 'structure notes'}
";

fn visible(definitions: &TagDefinitions, key: &str) -> Option<bool> {
    definitions
        .project_property_source(key)
        .map(|(_, m)| m.property_definition().inline)
}

fn target(section: &str, key: &str) -> EditTarget {
    EditTarget {
        kind: EditKind::Declaration {
            field: DeclarationField::PropertyInline,
            member: None,
            local: Some("false".into()),
        },
        file: String::new(),
        node: String::new(),
        plugin: String::new(),
        entry: section.into(),
        field: key.into(),
        row_name: "inline".into(),
        original: "false".into(),
    }
}

const SHARED_PROPERTIES: &str = "schema: 1\nformats: {rust: {}} # enabled\ntag-definitions:\n  review: {color: '#888888', properties: &shared {score: integer}}\n  issue: {color: '#008888', properties: *shared}\n";

fn extensible_format() -> TagDefinitions {
    use ardent_core::tags::FormatTag;
    let mut formats = TagDefinitions::default();
    formats.extend_format_metadata(
        [(
            "rust.struct".into(),
            FormatTag {
                is_final: false,
                ..Default::default()
            },
        )]
        .into(),
    );
    formats
}

#[test]
fn adds_a_declaration_to_its_own_tag_and_preserves_a_shared_mapping() -> io::Result<()> {
    use ardent_core::properties::PropertyOwner;
    use ardent_core::tags::{MemberDefinition, ValueType};
    let original = SHARED_PROPERTIES;
    let formats = extensible_format();
    let extended =
        format!("{original}tag-extensions:\n  review: {{properties: {{extra: boolean}}}}\n");
    for (source, owner, section) in [
        (original, "review", "tag-definitions"),
        (extended.as_str(), "review", "tag-extensions"),
        (original, "rust.struct", "tag-extensions"),
    ] {
        let mut add = target(section, "note");
        add.kind = EditKind::AddProperty {
            owner: PropertyOwner::Tag(owner.into()),
            member: MemberDefinition::Type(ValueType::String),
        };
        let saved = definition_edit::edit(source, &add, "", &formats)?;
        let config = Config::browse_settings(&saved).map_err(io::Error::other)?;
        let (saved_section, note) = config
            .tag_definitions
            .project_property_source(&format!("{owner}.note"))
            .ok_or_else(stale)?;
        assert_eq!(saved_section, section);
        if source == extended {
            let properties = config
                .tag_definitions
                .property_keys(owner, &[])
                .map_err(io::Error::other)?;
            assert!(properties.ends_with(&[
                "review.score".into(),
                "review.extra".into(),
                "review.note".into()
            ]));
        }
        assert_eq!(note.property_definition().value_type, "String");
        assert!(
            config
                .tag_definitions
                .project_property_source("issue.note")
                .is_none()
        );
        assert!(saved.contains("# enabled"));
        assert!(definition_edit::edit(&saved, &add, "", &formats).is_err());
    }
    Ok(())
}

#[test]
fn list_created_on_a_format_tag_preserves_values_across_edits() -> io::Result<()> {
    use ardent_core::properties::PropertyOwner;
    use ardent_core::tags::{DeclarationValue, MemberDefinition, ValueType};
    let original = SHARED_PROPERTIES;
    let formats = extensible_format();
    let owner = "rust.struct";
    let mut list = target("tag-extensions", "labels");
    list.kind = EditKind::AddProperty {
        owner: PropertyOwner::Tag(owner.into()),
        member: MemberDefinition::draft(
            ValueType::StringList,
            Some(["b", "a"].map(|v| DeclarationValue::Text(v.into())).into()),
        ),
    };
    let saved = definition_edit::edit(original, &list, "", &formats)?;
    let key = format!("{owner}.labels");
    let before = r#"["b","a"]"#;
    let mut field = target("tag-extensions", &key);
    field.row_name = key.clone();
    field.original = before.into();
    field.kind = EditKind::TagField {
        owner: owner.into(),
        declaration: ValueType::StringList,
        local: Some(DeclarationValue::List(
            ["b", "a"].map(|v| DeclarationValue::Text(v.into())).into(),
        )),
    };
    let edited = definition_edit::edit(&saved, &field, r#"["a"]"#, &formats)?;
    assert!(definition_edit::edit(&edited, &field, "[]", &formats).is_err());
    let mut reopened = Config::browse_settings(&edited)
        .map_err(io::Error::other)?
        .tag_definitions;
    reopened.use_format_metadata(&formats);
    assert_eq!(
        reopened.local_tag_field(owner, &key).as_deref(),
        Some(r#"["a"]"#)
    );
    assert_eq!(
        reopened.project_property_source(&key).ok_or_else(stale)?.0,
        "tag-extensions"
    );
    assert_eq!(
        reopened.tag_property_value(owner, &key).as_deref(),
        Some(r#"["a"]"#)
    );
    assert!(saved.contains("# enabled"));
    Ok(())
}

#[test]
fn lists_seed_typed_values_on_a_custom_tag_when_declarations_are_extended() -> io::Result<()> {
    use ardent_core::properties::PropertyOwner;
    use ardent_core::tags::{DeclarationValue, MemberDefinition, ValueType};
    let formats = TagDefinitions::default();
    let extended = format!(
        "{SHARED_PROPERTIES}tag-extensions:\n  review: {{properties: {{extra: boolean}}}}\n"
    );
    for (name, kind, choices, expected) in [
        (
            "ordered",
            ValueType::IntegerList,
            Some(vec![
                DeclarationValue::Integer(3),
                DeclarationValue::Integer(-2),
            ]),
            Some("[3,-2]"),
        ),
        (
            "flags",
            ValueType::BooleanList,
            Some(vec![
                DeclarationValue::Flag(false),
                DeclarationValue::Flag(true),
            ]),
            Some("[false,true]"),
        ),
        (
            "labels",
            ValueType::TagList,
            Some(vec![
                DeclarationValue::Text("issue".into()),
                DeclarationValue::Text("review".into()),
            ]),
            Some(r#"["issue","review"]"#),
        ),
        ("empty", ValueType::StringList, None, Some("[]")),
        (
            "scalar",
            ValueType::Integer,
            Some(vec![DeclarationValue::Integer(1)]),
            None,
        ),
    ] {
        let mut add = target("tag-extensions", name);
        add.kind = EditKind::AddProperty {
            owner: PropertyOwner::Tag("review".into()),
            member: MemberDefinition::draft(kind, choices),
        };
        let saved = definition_edit::edit(&extended, &add, "", &formats)?;
        let config = Config::browse_settings(&saved).map_err(io::Error::other)?;
        let key = format!("review.{name}");
        assert_eq!(
            config
                .tag_definitions
                .local_tag_field("review", &key)
                .as_deref(),
            expected,
            "{name}"
        );
        assert_eq!(config.tag_definitions.local_tag_field("issue", &key), None);
    }
    Ok(())
}

#[test]
fn edits_and_clears_the_existing_field_of_a_final_tag() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  base: {color: '#112233', properties: {priority: integer}, fields: {base.priority: 1}}\n  review: {color: '#abcdef', tags: [base], final: true}\n";
    let resolved = TagDefinitions::default();
    let mut field = target("tag-definitions", "base.priority");
    field.kind = EditKind::TagField {
        owner: "review".into(),
        declaration: ValueType::Integer,
        local: None,
    };
    field.row_name.clone_from(&field.field);
    field.original = "1".into();
    let saved = definition_edit::edit(source, &field, "3", &resolved)?;
    assert!(definition_edit::edit(&saved, &field, "4", &resolved).is_err());
    let defs = Config::browse_settings(&saved)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(
        defs.local_tag_field("review", "base.priority").as_deref(),
        Some("3")
    );
    field.kind = EditKind::TagField {
        owner: "review".into(),
        declaration: ValueType::Integer,
        local: defs
            .local_tag_field_value("review", "base.priority")
            .cloned(),
    };
    field.original = "3".into();
    field.kind = EditKind::UnsetValue {
        declaration: field.field.clone(),
        writer: Box::new(field.kind),
    };
    let cleared = definition_edit::edit(&saved, &field, "", &resolved)?;
    let defs = Config::browse_settings(&cleared)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(
        defs.local_tag_field("review", "base.priority").as_deref(),
        None
    );
    assert_eq!(
        defs.tag_property_value("review", "base.priority")
            .as_deref(),
        None
    );
    let restricted = saved.replace(
        "priority: integer",
        "priority: {type: integer, allowed-values: [1, 3]}",
    );
    assert_ne!(saved, restricted);
    definition_edit::edit(&restricted, &field, "", &resolved)?;
    Ok(())
}

#[test]
fn edits_shorthand_and_both_visibility_spellings_without_rewriting_siblings() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(ardent_core::config::FILE_NAME);
    fs::write(&path, CONFIG)?;
    for (section, key) in [
        ("tag-definitions", "review.score"),
        ("tag-definitions", "review.message"),
        ("tag-extensions", "rust.struct.note"),
    ] {
        let target = target(section, key);
        definition_edit::commit(dir.path(), &target, "true", &|| true, &Report::default())?;
        let saved = fs::read_to_string(&path)?;
        let config = Config::browse_settings(&saved).map_err(io::Error::other)?;
        assert_eq!(visible(&config.tag_definitions, key), Some(true));
        assert!(
            definition_edit::commit(dir.path(), &target, "false", &|| true, &Report::default())
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, saved);
    }
    let saved = fs::read_to_string(&path)?;
    assert!(saved.contains("# scale of 1 to 5"));
    assert!(saved.contains("type: string\n        description: words # keep this\n        visible: true # older spelling"));
    assert!(saved.contains("color: '#888888'"));
    assert!(saved.contains("description: 'structure notes'"));
    Ok(())
}

#[test]
fn shared_declarations_can_be_edited_from_either_side() -> io::Result<()> {
    for alias in ["*decl", "{<<: *decl}"] {
        let original = format!(
            "schema: 1\ntag-definitions:\n  review:\n    color: '#888888'\n    properties:\n      a: &decl {{type: integer, inline: false}}\n      b: {alias}\n"
        );
        for (selected, other) in [("review.a", "review.b"), ("review.b", "review.a")] {
            let target = target("tag-definitions", selected);
            let saved =
                definition_edit::edit(&original, &target, "true", &TagDefinitions::default())?;
            let definitions = Config::browse_settings(&saved)
                .map_err(io::Error::other)?
                .tag_definitions;
            assert_eq!(visible(&definitions, selected), Some(true));
            assert_eq!(visible(&definitions, other), Some(false));
        }
    }
    Ok(())
}

#[test]
fn invalid_or_moved_declarations_and_non_booleans_leave_configuration_intact() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(ardent_core::config::FILE_NAME);
    fs::write(&path, CONFIG)?;
    for (section, key, draft) in [
        ("tag-definitions", "system.root.description", "true"),
        ("tag-extensions", "review.message", "true"),
        ("tag-definitions", "review.score", "show"),
    ] {
        let target = target(section, key);
        assert!(
            definition_edit::commit(dir.path(), &target, draft, &|| true, &Report::default())
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path)?, CONFIG);
    }
    Ok(())
}

fn open_target(
    config: &str,
    formats: &TagDefinitions,
    key: &str,
    field: DeclarationField,
) -> io::Result<EditTarget> {
    let mut defs = Config::browse_settings(config)
        .map_err(io::Error::other)?
        .tag_definitions;
    defs.use_format_metadata(formats);
    let current = defs
        .declaration_edit(key, field)
        .expect("editable declaration");
    Ok(EditTarget {
        kind: EditKind::Declaration {
            field,
            local: current.local,
            member: current.member,
        },
        row_name: field.name().into(),
        original: current.value,
        ..target(current.section, key)
    })
}

#[test]
fn edits_typed_defaults_without_overwriting_values_or_other_declarations() -> io::Result<()> {
    let formats = extensible_format();
    let config=CONFIG.replace("    properties:\n      score:", "    fields: {review.score: 7}\n    properties:\n      active: boolean\n      labels: 'list<string>'\n      score:");
    for (key, first, second) in [
        ("review.score", "0", "5"),
        ("review.active", "true", "false"),
        ("review.labels", r#"["done"]"#, "[]"),
        ("rust.struct.note", "notes", ""),
    ] {
        let open = |s: &str| open_target(s, &formats, key, DeclarationField::PropertyDefault);
        let target = open(&config)?;
        let saved = definition_edit::edit(&config, &target, first, &formats)?;
        assert_eq!(open(&saved)?.original, first);
        assert!(definition_edit::edit(&saved, &target, second, &formats).is_err());
        let changed = definition_edit::edit(&saved, &open(&saved)?, second, &formats)?;
        let mut clear = open(&changed)?;
        assert_eq!(clear.original, second);
        assert!(matches!(&clear.kind,EditKind::Declaration{local:Some(value),..} if value==second));
        clear.kind = EditKind::UnsetValue {
            declaration: "system.property.default".into(),
            writer: Box::new(clear.kind),
        };
        let removed = definition_edit::edit(&changed, &clear, "", &formats)?;
        assert!(matches!(
            open(&removed)?.kind,
            EditKind::Declaration { local: None, .. }
        ));
        assert!(removed.contains("review.score: 7"));
        assert!(removed.contains("description: words # keep this"));
    }
    Ok(())
}

#[test]
fn changes_and_clears_tag_and_property_descriptions_without_touching_siblings() -> io::Result<()> {
    let formats = TagDefinitions::default();
    for (field, key) in [
        (DeclarationField::TagDescription, "review"),
        (DeclarationField::PropertyDescription, "review.score"),
        (DeclarationField::PropertyDescription, "rust.struct.note"),
    ] {
        let target = open_target(CONFIG, &formats, key, field)?;
        let text = "Scale: 'low' to high.\nSecond line";
        let saved = definition_edit::edit(CONFIG, &target, text, &formats)?;
        let updated = open_target(&saved, &formats, key, field)?;
        assert_eq!(updated.original, text);
        assert!(saved.contains("type: string\n        description: words # keep this"));
        assert!(definition_edit::edit(&saved, &target, "stale", &formats).is_err());
        let mut reset = updated.clone();
        reset.kind = EditKind::UnsetValue {
            declaration: "system.root.description".into(),
            writer: Box::new(reset.kind),
        };
        let empty = definition_edit::edit(&saved, &reset, "", &formats)?;
        assert!(
            matches!(open_target(&empty, &formats, key, field)?.kind, EditKind::Declaration {local: Some(text), ..} if text.is_empty())
        );
        let cleared = definition_edit::edit(&saved, &updated, "", &formats)?;
        let updated = open_target(&cleared, &formats, key, field)?;
        assert!(matches!(
            updated.kind,
            EditKind::Declaration { local: None, .. }
        ));
        assert!(cleared.contains("color: '#888888'"));
    }
    Ok(())
}

#[test]
fn color_validation_and_empty_defaults_follow_schema_ownership() -> io::Result<()> {
    let formats = TagDefinitions::default();
    let color = open_target(CONFIG, &formats, "review", DeclarationField::TagColor)?;
    assert!(definition_edit::edit(CONFIG, &color, "#Mauve!", &formats).is_err());
    let saved = definition_edit::edit(CONFIG, &color, "#aBc123", &formats)?;
    assert_eq!(
        open_target(&saved, &formats, "review", DeclarationField::TagColor)?.original,
        "#abc123"
    );
    for key in ["review", "system.root"] {
        let target = open_target(CONFIG, &formats, key, DeclarationField::TagShowWhenEmpty)?;
        let saved = definition_edit::edit(CONFIG, &target, "false", &formats)?;
        assert_eq!(
            open_target(&saved, &formats, key, DeclarationField::TagShowWhenEmpty)?.original,
            "false"
        );
        assert!(saved.contains("description: words # keep this"));
        let explicit = definition_edit::edit(CONFIG, &target, &target.original, &formats)?;
        assert!(definition_edit::edit(&explicit, &target, "false", &formats).is_err());
    }
    Ok(())
}

#[test]
fn creates_the_first_extension_for_a_format_type_using_its_actual_default() -> io::Result<()> {
    use ardent_core::tags::FormatTag;
    let original = "schema: 1\nformats: {rust: {}} # enabled\n";
    let mut formats = TagDefinitions::default();
    formats.extend_format_metadata(
        [(
            "rust.params".into(),
            FormatTag {
                show_when_empty: Some(false),
                ..Default::default()
            },
        )]
        .into(),
    );
    let field = DeclarationField::TagShowWhenEmpty;
    let target = open_target(original, &formats, "rust.params", field)?;
    assert_eq!(target.entry, "tag-extensions");
    assert_eq!(target.original, "false");
    assert!(definition_edit::edit(original, &target, "true", &TagDefinitions::default()).is_err());
    let saved = definition_edit::edit(original, &target, "true", &formats)?;
    assert!(saved.starts_with(original));
    assert_eq!(
        open_target(&saved, &formats, "rust.params", field)?.original,
        "true"
    );
    Ok(())
}

#[test]
fn property_emptiness_can_override_an_inherited_default() -> io::Result<()> {
    let source = CONFIG.replace(
        "tag-extensions:",
        "tag-extensions:\n  system.property: {show-when-empty: false}",
    );
    let formats = TagDefinitions::default();
    let field = DeclarationField::PropertyShowWhenEmpty;
    let target = open_target(&source, &formats, "review.score", field)?;
    assert_eq!(target.original, "false");
    let updated = definition_edit::edit(&source, &target, "true", &formats)?;
    assert_eq!(
        open_target(&updated, &formats, "review.score", field)?.original,
        "true"
    );
    assert_eq!(
        open_target(&updated, &formats, "review.message", field)?.original,
        "false"
    );
    assert!(updated.contains("# scale of 1 to 5"));
    assert!(definition_edit::edit(&updated, &target, "false", &formats).is_err());
    Ok(())
}

#[test]
fn format_property_overrides_only_change_the_selected_declaration() -> io::Result<()> {
    use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};
    use std::collections::BTreeMap;
    let native = |names: &[&str]| FormatTag {
        properties: names
            .iter()
            .map(|name| (name.to_string(), MemberDefinition::Type(ValueType::String)))
            .collect(),
        ..FormatTag::default()
    };
    let schema = BTreeMap::from([
        ("rust.fn".into(), native(&["visibility", "return-type"])),
        ("rust.struct".into(), native(&["visibility"])),
    ]);
    let mut formats = TagDefinitions::default();
    formats.extend_format_metadata(schema.clone());
    let field = DeclarationField::PropertyShowWhenEmpty;
    let original = "schema: 1\nformats: {rust: {}} # enabled\n";
    let key = "rust.fn.visibility";
    let target = open_target(original, &formats, key, field)?;
    assert_eq!(target.original, "true");
    assert_eq!(target.entry, "property-overrides");
    assert!(definition_edit::edit(original, &target, "false", &TagDefinitions::default()).is_err());
    let edited = definition_edit::edit(original, &target, "false", &formats)?;
    assert!(edited.contains("# enabled"));
    assert!(edited.contains("property-overrides:"));
    let clear = open_target(&edited, &formats, key, field)?;
    let removed = definition_edit::edit(&edited, &clear, "", &formats)?;
    assert!(!removed.contains("show-when-empty"));
    assert_eq!(
        open_target(&removed, &formats, key, field)?.original,
        "true"
    );
    assert!(definition_edit::edit(&edited, &target, "true", &formats).is_err());
    let mut defs = Config::browse_settings(&edited)
        .map_err(io::Error::other)?
        .tag_definitions;
    defs.resolve_formats(schema.clone(), Default::default())
        .map_err(io::Error::other)?;
    assert_eq!(
        defs.property_definition(key)
            .expect("native declaration")
            .show_when_empty,
        Some(false)
    );
    assert!(
        defs.declaration_edit(key, DeclarationField::PropertyInline)
            .is_none()
    );
    assert!(defs.project_property_source(key).is_none());
    assert!(
        !defs
            .grants_property("rust.fn", &[], key)
            .expect("valid grant query")
    );
    for other in ["rust.struct.visibility", "rust.fn.return-type"] {
        assert_eq!(
            open_target(&edited, &formats, other, field)?.original,
            "true"
        );
    }
    let hidden = open_target(&edited, &formats, key, field)?;
    let shown = definition_edit::edit(&edited, &hidden, "true", &formats)?;
    assert_eq!(open_target(&shown, &formats, key, field)?.original, "true");
    let missing = edited.replace("visibility:", "unknown:");
    let mut missing = Config::browse_settings(&missing)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert!(missing.resolve_formats(schema, Default::default()).is_err());
    assert!(Config::browse_settings(&edited.replace("show-when-empty:", "inline:")).is_err());
    Ok(())
}

#[test]
fn edits_property_flags_on_the_declaring_owner_and_rejects_stale_saves() -> io::Result<()> {
    use DeclarationField::{PropertyFormula, PropertyInline};
    let formats = TagDefinitions::default();
    for key in ["review.score", "rust.struct.note"] {
        for (field, initial, changed) in [
            (PropertyFormula, "replace(this)", "this.value"),
            (PropertyInline, "false", "true"),
        ] {
            let target = open_target(CONFIG, &formats, key, field)?;
            assert_eq!(target.original, initial);
            let explicit = definition_edit::edit(CONFIG, &target, initial, &formats)?;
            if field == PropertyFormula {
                let reopened = open_target(&explicit, &formats, key, field)?;
                assert!(
                    matches!(&reopened.kind, EditKind::Declaration { local: Some(text), .. } if text == initial)
                );
                assert!(definition_edit::edit(&explicit, &target, changed, &formats).is_err());
                assert_eq!(
                    definition_edit::edit(&explicit, &reopened, initial, &formats)?,
                    explicit
                );
                let broken = definition_edit::edit(CONFIG, &target, "(", &formats)?;
                let reopened = open_target(&broken, &formats, key, field)?;
                assert_eq!(reopened.original, "(");
                assert!(definition_edit::edit(&broken, &target, changed, &formats).is_err());
                let repaired = definition_edit::edit(&broken, &reopened, changed, &formats)?;
                assert_eq!(
                    open_target(&repaired, &formats, key, field)?.original,
                    changed
                );
            } else {
                assert_eq!(explicit, CONFIG);
                assert!(definition_edit::edit(CONFIG, &target, "(", &formats).is_err());
            }
            let saved = definition_edit::edit(CONFIG, &target, changed, &formats)?;
            assert_eq!(open_target(&saved, &formats, key, field)?.original, changed);
            assert!(saved.contains("# scale of 1 to 5"));
            assert!(saved.contains("description: 'structure notes'"));
            assert!(definition_edit::edit(&saved, &target, initial, &formats).is_err());
        }
    }
    Ok(())
}

#[test]
fn target_tag_requires_a_reference_and_a_known_tag() -> io::Result<()> {
    let target_tag =
        DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG);
    let source = r##"schema: 1
tag-definitions:
  review:
    color: "#4477aa"
    properties: {score: integer, peer: reference}
    fields: {review.score: 3}
"##;
    let formats = TagDefinitions::default();
    let config = Config::browse_settings(source).map_err(io::Error::other)?;
    assert!(
        config
            .tag_definitions
            .declaration_edit("review.score", target_tag)
            .is_none()
    );
    let reference = open_target(source, &formats, "review.peer", target_tag)?;
    assert!(definition_edit::edit(source, &reference, "missing", &formats).is_err());
    let saved = definition_edit::edit(source, &reference, "review", &formats)?;
    let yaml: serde_json::Value = ardent_core::yaml::read(&saved, 1).map_err(io::Error::other)?;
    let peer = &yaml["tag-definitions"]["review"]["properties"]["peer"];
    assert_eq!(peer["type"]["reference"]["target-tag"], "review");
    assert!(peer.get("target-tag").is_none());
    let filled = open_target(&saved, &formats, "review.peer", target_tag)?;
    assert_eq!(filled.original, "review");
    let cleared = definition_edit::edit(&saved, &filled, "", &formats)?;
    assert!(
        open_target(&cleared, &formats, "review.peer", target_tag)?
            .original
            .is_empty()
    );
    Ok(())
}

fn integer_setting(kind: ValueType, name: &str) -> DeclarationField {
    let setting = kind
        .setting_fields()
        .iter()
        .find(|setting| setting.name == name)
        .expect("known Integer setting");
    DeclarationField::type_setting(kind, *setting)
}

#[test]
fn edits_and_clears_one_type_setting_through_the_authored_yaml_key() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  review: {properties: &p {z: string, score: {type: list<integer>, description: keep}, a: integer}}\n  other: {properties: *p}\n";
    let resolved = TagDefinitions::default();
    let key = "review.score";
    let min = integer_setting(ValueType::IntegerList, "min");
    let max = integer_setting(ValueType::IntegerList, "max");
    let apply = |text: &str, field, draft: &str| {
        let target = open_target(text, &resolved, key, field)?;
        definition_edit::edit(text, &target, draft, &resolved)
    };
    let saved = apply(source, min, "-2")?;
    let saved = apply(&saved, max, "18446744073709551615")?;
    let saved = apply(&saved, min, "")?;
    assert_eq!(open_target(&saved, &resolved, key, min)?.original, "");
    assert_eq!(
        open_target(&saved, &resolved, key, max)?.original,
        u64::MAX.to_string()
    );
    assert_eq!(
        open_target(&saved, &resolved, "other.score", max)?.original,
        ""
    );
    let data: serde_json::Value =
        ardent_core::yaml::read_project_record(&saved).map_err(io::Error::other)?;
    let score = &data["tag-definitions"]["review"]["properties"]["score"];
    assert_eq!(score["description"], "keep");
    assert!(score.get("type").is_some());
    assert!(score.get("value-type").is_none());
    assert_eq!(
        super::super::member_order::read(&saved)?,
        super::super::member_order::read(source)?
    );
    let plain = apply(&saved, max, "")?;
    assert!(plain.contains("list<integer>"));
    Ok(())
}

#[test]
fn a_bound_draft_rejects_replacement_of_its_scalar_or_list_declaration() -> io::Result<()> {
    let formats = TagDefinitions::default();
    let scalar = "schema: 1\ntag-definitions:\n  review: {properties: {score: integer}}\n";
    let list = scalar.replace("score: integer", "score: list<integer>");
    for (before, after, kind) in [
        (scalar, list.as_str(), ValueType::Integer),
        (list.as_str(), scalar, ValueType::IntegerList),
    ] {
        let target = open_target(
            before,
            &formats,
            "review.score",
            integer_setting(kind, "max"),
        )?;
        let error = definition_edit::edit(after, &target, "4", &formats).expect_err("stale type");
        assert!(error.to_string().contains("changed"), "{error}");
    }
    Ok(())
}

#[test]
fn an_integer_bound_draft_preserves_independent_edits_and_rejects_conflicts() -> io::Result<()> {
    use ardent_core::tags::ValueType;
    let formats = TagDefinitions::default();
    let min = integer_setting(ValueType::Integer, "min");
    let max = integer_setting(ValueType::Integer, "max");
    let DeclarationField::ValueTypeSetting { setting: lower, .. } = min else {
        return Err(stale());
    };
    let restricted = ValueType::Integer
        .with_setting(lower, "1")
        .map_err(io::Error::other)?;
    let encoded = serde_json::to_string(&restricted)?.replace(":1", ": &low 1");
    assert!(encoded.contains("&low"));
    let source = format!(
        "schema: 1\ntag-definitions:\n  review:\n    properties: {{score: {{type: {encoded}}}, other: integer}}\n    fields: {{review.other: *low}}\n"
    );
    let key = "review.score";
    let lower = open_target(&source, &formats, key, min)?;
    let upper = open_target(&source, &formats, key, max)?;
    let capped = definition_edit::edit(&source, &upper, "5", &formats)?;
    assert!(definition_edit::edit(&capped, &upper, "4", &formats).is_err());
    assert!(definition_edit::edit(&capped, &lower, "6", &formats).is_err());
    let saved = definition_edit::edit(&capped, &lower, "3", &formats)?;
    assert_eq!(open_target(&saved, &formats, key, max)?.original, "5");
    assert_eq!(open_target(&saved, &formats, key, min)?.original, "3");
    let clear = definition_edit::edit(&source, &lower, "", &formats)?;
    assert_eq!(open_target(&clear, &formats, key, min)?.original, "");
    for text in [saved, clear] {
        let config = Config::browse_settings(&text).map_err(io::Error::other)?;
        assert_eq!(
            config
                .tag_definitions
                .tag_property_value("review", "review.other")
                .as_deref(),
            Some("1")
        );
    }
    Ok(())
}

#[test]
fn project_bounds_recheck_detached_and_orphaned_values_during_publication() -> io::Result<()> {
    use ardent_core::{config, layout};
    let project = tempfile::tempdir()?;
    let root = project.path();
    let path = root.join(config::FILE_NAME);
    let source = "schema: 1\ntag-definitions:\n  review: {properties: {score: list<integer>}}\n";
    fs::write(&path, source)?;
    let target = open_target(
        source,
        &TagDefinitions::default(),
        "review.score",
        integer_setting(ValueType::IntegerList, "max"),
    )?;
    let side = "views/untracked.md/@tags.yaml";
    let entry = "schema: 1\nentries:\n  - anchor: {path: 'untracked.md', fingerprint: '0000000000000000', status: orphan}\n    fields: {review.score: [1, 7]}\n";
    let error = definition_edit::commit(
        root,
        &target,
        "6",
        &|| {
            layout::write_atomic(root, side, entry.as_bytes()).expect("external tag view save");
            true
        },
        &Report::default(),
    )
    .expect_err("the newly saved list exceeds the bound");
    assert!(error.to_string().contains("untracked.md"), "{error}");
    assert_eq!(fs::read_to_string(&path)?, source);
    assert_eq!(fs::read_to_string(root.join(side))?, entry);
    definition_edit::commit(root, &target, "7", &|| true, &Report::default())?;
    let saved = fs::read_to_string(&path)?;
    assert_eq!(
        open_target(
            &saved,
            &TagDefinitions::default(),
            "review.score",
            integer_setting(ValueType::IntegerList, "max")
        )?
        .original,
        "7"
    );
    Ok(())
}

#[test]
fn project_bounds_preserve_excluded_choices_defaults_and_tag_values() -> io::Result<()> {
    let formats = TagDefinitions::default();
    for (kind, config) in [
        (
            ValueType::Integer,
            "properties: {score: {type: integer, allowed-values: [1, 5]}}",
        ),
        (
            ValueType::IntegerList,
            "properties: {score: 'list<integer>'}, fields: {review.score: [1, 5]}",
        ),
        (
            ValueType::Integer,
            "properties: {score: integer}, children: [note], child-defaults: {note: {review.score: 5}}",
        ),
    ] {
        let source = format!("schema: 1\ntag-definitions:\n  review: {{{config}}}\n");
        let target = open_target(
            &source,
            &formats,
            "review.score",
            integer_setting(kind, "max"),
        )?;
        assert!(definition_edit::edit(&source, &target, "4", &formats).is_err());
    }
    Ok(())
}

#[test]
fn edits_typed_defaults_and_rule_lists_round_trip_and_reject_stale_changes() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  task.markDone: {base: system.action}\n  task.task: {properties: {count: integer}, actions: [[workspace, task.markDone]]}\n  task.recurring: {base: task.task}\n";
    let defs = TagDefinitions::default();
    let field = DeclarationField::TagRules;
    let original = open_target(source, &defs, "task.recurring", field)?;
    let rule = r#"{"action":"task.markDone","name":"period-started","formula":"today >= entity.properties.start","message":"Wait"}"#;
    let draft = serde_json::to_string(&[rule])?;
    let saved = definition_edit::edit(source, &original, &draft, &defs)?;
    let current = open_target(&saved, &defs, "task.recurring", field)?;
    assert_eq!(current.original, draft);
    assert!(definition_edit::edit(&saved, &original, "[]", &defs).is_err());
    let renamed = serde_json::to_string(&[
        r#"{"action":"task.markDone","name":"ready","description":"Needs approval","formula":"false","message":"Not yet"}"#,
    ])?;
    let changed = definition_edit::edit(&saved, &current, &renamed, &defs)?;
    let reopened = open_target(&changed, &defs, "task.recurring", field)?;
    assert_eq!(reopened.original, renamed);
    let removed = definition_edit::edit(&changed, &reopened, "[]", &defs)?;
    assert!(!removed.contains("preconditions"));
    assert_eq!(
        Config::from_yaml(source).map_err(io::Error::other)?,
        Config::from_yaml(&removed).map_err(io::Error::other)?
    );
    let formats = extensible_format();
    let target = open_target(CONFIG, &formats, "rust.struct", field)?;
    let item = r#"{"name":"nonempty","formula":"children.size() > 0","message":"Keep a child"}"#;
    let value = serde_json::to_string(&[item])?;
    let saved = definition_edit::edit(CONFIG, &target, &value, &formats)?;
    assert_eq!(
        open_target(&saved, &formats, "rust.struct", field)?.original,
        value
    );
    assert!(saved.contains("# keep this"));
    Ok(())
}

#[test]
fn edits_typed_defaults_and_requirements_across_both_project_sections() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  issue: {properties: {rank: integer}, requires: [issue.rank]}\ntag-extensions:\n  issue: {properties: {points: {type: integer, required: true}}}\n";
    let defs = TagDefinitions::default();
    let target = open_target(source, &defs, "issue", DeclarationField::TagRequires)?;
    assert_eq!(target.original, "issue.rank, issue.points");
    let updated = definition_edit::edit(source, &target, "issue.rank", &defs)?;
    assert!(!updated.contains("required:"));
    let reopened = Config::from_yaml(&updated)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(reopened.local_requirements("issue"), ["issue.rank"]);
    assert!(
        !reopened
            .requirements("issue", &[])
            .map_err(io::Error::other)?
            .contains_key("issue.points")
    );
    Ok(())
}

#[test]
fn edits_typed_defaults_migrate_flags_and_preserve_local_lists() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  review:\n    properties: {score: {type: integer, required: true}, title: string}\n";
    let defs = TagDefinitions::default();
    let target = open_target(
        source,
        &defs,
        "review.score",
        DeclarationField::PropertyDefault,
    )?;
    let saved = definition_edit::edit(source, &target, "4", &defs)?;
    assert!(!saved.contains("required:"));
    let target = open_target(&saved, &defs, "review", DeclarationField::TagRequires)?;
    assert_eq!(target.original, "review.score");
    let updated = definition_edit::edit(&saved, &target, "review.title", &defs)?;
    assert!(definition_edit::edit(&updated, &target, "", &defs).is_err());
    let defs = Config::from_yaml(&updated)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(defs.local_requirements("review"), ["review.title"]);
    let extended = source.replace(
        "tag-definitions:\n  review:",
        "tag-definitions: {review: {}}\ntag-extensions:\n  review:",
    );
    let target = open_target(
        &extended,
        &TagDefinitions::default(),
        "review.score",
        DeclarationField::PropertyDefault,
    )?;
    let result = definition_edit::edit(&extended, &target, "4", &TagDefinitions::default())?;
    assert!(!result.contains("required:"));
    let defs = Config::from_yaml(&result)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(
        defs.requirements_in("tag-extensions", "review"),
        ["review.score"]
    );
    assert!(defs.requirements_in("tag-definitions", "review").is_empty());
    Ok(())
}

#[test]
fn target_tag_checks_explicit_tag_fields_and_named_child_defaults()
-> Result<(), Box<dyn std::error::Error>> {
    use ardent_core::{
        layout,
        outline::Outline,
        structure::{Stamp, Structure},
    };
    use std::time::SystemTime;

    let project = tempfile::tempdir()?;
    let root = project.path();
    let config_file = root.join(ardent_core::config::FILE_NAME);
    let structure = Structure::new(
        Stamp {
            size: 0,
            mtime: SystemTime::UNIX_EPOCH,
            hash: String::new(),
            format: "demo".into(),
            format_version: "1".into(),
            format_hash: String::new(),
        },
        Outline::build("demo", "dest.md", b"", &[]),
    );
    layout::write_atomic(
        root,
        layout::structure_path("dest.md"),
        structure.to_yaml()?.as_bytes(),
    )?;
    for setting in [
        "fields: {review.peer: '@[dest.md]'}",
        "child-defaults: {note: {review.peer: '@[dest.md]'}}",
    ] {
        let config = format!(
            "schema: 1\ntag-definitions:\n  review:\n    color: '#123456'\n    properties: {{peer: reference}}\n    children: [note]\n    {setting}\n"
        );
        fs::write(&config_file, &config)?;
        let report = Report {
            tag_definitions: Config::browse_settings(&config)?.tag_definitions,
            files: vec![("dest.md".into(), None)],
            ..Report::default()
        };
        let target = open_target(
            &config,
            &report.tag_definitions,
            "review.peer",
            DeclarationField::type_setting(ValueType::Reference, ReferenceType::TARGET_TAG),
        )?;
        let error = definition_edit::commit(root, &target, "review", &|| true, &report)
            .expect_err("dest.md does not carry #review");
        assert!(error.to_string().contains("dest.md"), "{error}");
        assert_eq!(fs::read_to_string(&config_file)?, config);
    }
    Ok(())
}

#[test]
fn cancellation_and_external_edits_preserve_the_configuration() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join(ardent_core::config::FILE_NAME);
    let source = "schema: 1\ntag-definitions: {review: {properties: {score: integer}}}\n";
    fs::write(&path, source)?;
    let target = open_target(
        source,
        &TagDefinitions::default(),
        "review.score",
        DeclarationField::PropertyInline,
    )?;
    let commit = |active: &dyn Fn() -> bool| {
        definition_edit::commit(dir.path(), &target, "true", active, &Report::default())
    };
    let err = commit(&|| false).expect_err("cancelled save");
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read_to_string(&path)?, source);
    let external = format!("{source}# from another editor\n");
    let result = commit(&|| {
        fs::write(&path, &external).expect("simulate an external edit");
        true
    });
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path)?, external);
    let incoming = dir.path().join("editor.yaml");
    fs::write(&incoming, source)?;
    let result = definition_edit::publish(dir.path(), &external, "schema: 1\n", || {
        fs::rename(&incoming, &path)
    });
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&path)?, source);
    Ok(())
}

#[test]
fn edits_typed_defaults_and_formula_ownership_independently()
-> Result<(), Box<dyn std::error::Error>> {
    let mut source = String::from(
        "schema: 1\ntag-definitions:\n  review:\n    properties:\n      score: {type: integer, inherit-value: false, default: 5}\n    fields: {review.score: 3}\n",
    );
    let key = "review.score";
    let field = DeclarationField::PropertyFormula;
    let mut edit = target("tag-definitions", key);
    edit.row_name = field.name().into();
    for (text, expected) in [
        ("this.value * 2", Some("this.value * 2")),
        ("null", Some("null")),
        ("", Some("")),
        ("", None),
    ] {
        let defs = Config::from_yaml(&source)?.tag_definitions;
        let current = defs.declaration_edit(key, field).ok_or("missing formula")?;
        edit.original = current.value;
        edit.kind = EditKind::Declaration {
            field,
            member: current.member,
            local: current.local,
        };
        if expected.is_none() {
            edit.kind = EditKind::RestoreValue {
                formula: None,
                writer: Box::new(edit.kind),
            };
        } else if text.is_empty() {
            edit.kind = EditKind::UnsetValue {
                declaration: field.unset_key().ok_or("unset")?.into(),
                writer: Box::new(edit.kind),
            };
        }
        source = definition_edit::edit(&source, &edit, text, &defs)?;
        assert!(!source.contains("inherit-value"));
        let next = Config::from_yaml(&source)?.tag_definitions;
        assert_eq!(
            next.declaration_edit(key, field)
                .ok_or("missing formula")?
                .local
                .as_deref(),
            expected
        );
        assert_eq!(next.local_tag_field("review", key).as_deref(), Some("3"));
        assert!(source.contains("default: 5"));
        assert!(definition_edit::edit(&source, &edit, text, &next).is_err());
    }
    Ok(())
}

#[test]
fn edits_typed_defaults_keep_legacy_formula_at_its_original_owner()
-> Result<(), Box<dyn std::error::Error>> {
    let source = "schema: 1\ntag-definitions:\n  review:\n    properties: {score: integer}\n    computed:\n      review.score: {formula: '1'}\n";
    let key = "review.score";
    let defs = Config::from_yaml(source)?.tag_definitions;
    let field = DeclarationField::PropertyFormula;
    let current = defs.declaration_edit(key, field).ok_or("missing formula")?;
    let mut edit = target("tag-definitions", key);
    edit.row_name = field.name().into();
    edit.original = current.value;
    edit.kind = EditKind::Declaration {
        field,
        member: current.member,
        local: current.local,
    };
    let saved = definition_edit::edit(source, &edit, "2", &defs)?;
    assert_eq!(
        Config::from_yaml(&saved)?
            .tag_definitions
            .authored_formula(key),
        Some("2")
    );
    assert!(saved.contains("score: integer"));
    let legacy = source.replace(
        "score: integer",
        "score: {type: integer, inherit-value: false}",
    );
    let migrated = Config::from_yaml(&legacy)?.tag_definitions;
    let current = migrated
        .declaration_edit(key, field)
        .ok_or("missing computation")?;
    let mut restore = edit.clone();
    restore.kind = EditKind::RestoreValue {
        formula: None,
        writer: Box::new(EditKind::Declaration {
            field,
            local: current.local,
            member: current.member,
        }),
    };
    let restored = definition_edit::edit(&legacy, &restore, "", &migrated)?;
    assert!(!restored.contains("inherit-value"));
    let defs_after = Config::from_yaml(&restored)?.tag_definitions;
    assert!(
        defs_after
            .declaration_edit(key, field)
            .ok_or("missing property")?
            .local
            .is_none()
    );
    assert!(definition_edit::edit(source, &edit, "", &defs).is_err());
    edit.kind = EditKind::UnsetValue {
        declaration: "system.property.formula".into(),
        writer: Box::new(edit.kind),
    };
    let cleared = definition_edit::edit(source, &edit, "", &defs)?;
    let next = Config::from_yaml(&cleared)?.tag_definitions;
    assert_eq!(next.authored_formula(key), None);
    assert_eq!(
        next.declaration_edit(key, field)
            .ok_or("missing formula")?
            .local
            .as_deref(),
        Some("")
    );
    Ok(())
}
