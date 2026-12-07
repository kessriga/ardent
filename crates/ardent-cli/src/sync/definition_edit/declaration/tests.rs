use super::*;
use crate::sync::definition_edit;
use ardent_core::properties::EditKind;
use ardent_core::tags::TagDefinitions;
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
      note: {value-type: string, description: 'structure notes'}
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

#[test]
fn adds_a_declaration_to_its_own_tag_and_preserves_a_shared_mapping() -> io::Result<()> {
    use ardent_core::properties::PropertyOwner;
    use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};

    let original = "schema: 1\nformats: {rust: {}} # enabled\ntag-definitions:\n  review: {color: '#888888', properties: &shared {score: integer}}\n  issue: {color: '#008888', properties: *shared}\n";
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
fn edits_and_clears_the_existing_field_of_a_final_tag() -> io::Result<()> {
    let source = "schema: 1\ntag-definitions:\n  base: {color: '#112233', properties: {priority: integer}, fields: {base.priority: 1}}\n  review: {color: '#abcdef', tags: [base], final: true}\n";
    let resolved = TagDefinitions::default();
    let mut field = target("tag-definitions", "base.priority");
    field.kind = EditKind::TagField {
        owner: "review".into(),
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
        local: Some("3".into()),
    };
    field.original = "3".into();
    let cleared = definition_edit::edit(&saved, &field, "", &resolved)?;
    let defs = Config::browse_settings(&cleared)
        .map_err(io::Error::other)?
        .tag_definitions;
    assert_eq!(defs.local_tag_field("review", "base.priority"), None);
    assert_eq!(
        defs.tag_property_value("review", "base.priority")
            .as_deref(),
        Some("1")
    );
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
        definition_edit::commit(
            dir.path(),
            &target,
            "true",
            &|| true,
            &TagDefinitions::default(),
        )?;
        let saved = fs::read_to_string(&path)?;
        let config = Config::browse_settings(&saved).map_err(io::Error::other)?;
        assert_eq!(visible(&config.tag_definitions, key), Some(true));
        assert!(
            definition_edit::commit(
                dir.path(),
                &target,
                "false",
                &|| true,
                &TagDefinitions::default()
            )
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
        ("tag-definitions", "root.description", "true"),
        ("tag-extensions", "review.message", "true"),
        ("tag-definitions", "review.score", "show"),
    ] {
        let target = target(section, key);
        assert!(
            definition_edit::commit(
                dir.path(),
                &target,
                draft,
                &|| true,
                &TagDefinitions::default()
            )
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
        },
        row_name: field.name().into(),
        original: current.value,
        ..target(current.section, key)
    })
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
    for key in ["review", "root"] {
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
        "tag-extensions:\n  property: {show-when-empty: false}",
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
