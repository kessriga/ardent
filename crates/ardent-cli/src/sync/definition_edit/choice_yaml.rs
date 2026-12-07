//! Edit fixed choices and the project values that use their qualified declaration.
use std::io;

use ardent_core::tags::{MemberDefinition, ValueType};
use ardent_core::view::FieldValue;
use ardent_core::yaml;
use serde_json::{Value, json};
use yaml_edit::anchor_resolution::{DocumentResolvedExt, MappingMergedExt};
use yaml_edit::{Document, ScalarValue, YamlFile};

use super::{child_default, declaration, mapping_at, member_order, stale};
use crate::config_edit;

pub(in crate::sync) fn edit(
    text: &str,
    key: &str,
    section: &str,
    member: &MemberDefinition,
    mut remap: impl FnMut(&FieldValue) -> io::Result<FieldValue>,
) -> io::Result<String> {
    let (owner, name) = key.rsplit_once('.').ok_or_else(stale)?;
    let mut expected = yaml::read_project_record::<Value>(text).map_err(io::Error::other)?;
    let file = text.parse::<YamlFile>().map_err(io::Error::other)?;
    let doc = file.document().ok_or_else(stale)?;
    crate::config_edit::set_project_schema(&doc).map_err(io::Error::other)?;
    expected["schema"] = ardent_core::config::SCHEMA.into();
    if !matches!(section, "tag-definitions" | "tag-extensions") {
        return Err(stale());
    }
    let declared = expected
        .get_mut(section)
        .and_then(|tags| tags.get_mut(owner))
        .and_then(|tag| tag.get_mut("properties"))
        .and_then(|fields| fields.get_mut(name))
        .ok_or_else(stale)?;
    update_choices(&doc, section, owner, name, declared, member)?;
    for section in ["tag-definitions", "tag-extensions"] {
        let Some(tags) = expected.get_mut(section).and_then(Value::as_object_mut) else {
            continue;
        };
        for (tag, definition) in tags {
            if let Some(fields) = definition.get_mut("fields") {
                remap_field(
                    &doc,
                    section,
                    [tag.as_str(), "fields"],
                    fields,
                    key,
                    &mut remap,
                )?;
            }
            if let Some(children) = definition
                .get_mut("child-defaults")
                .and_then(Value::as_object_mut)
            {
                for (child, fields) in children {
                    if fields.get(key).and_then(Value::as_str) == Some("")
                        && matches!(
                            member.property_definition().kind(),
                            Some(ValueType::Tag | ValueType::Reference)
                        )
                    {
                        continue;
                    }
                    remap_field(
                        &doc,
                        section,
                        [tag.as_str(), "child-defaults", child],
                        fields,
                        key,
                        &mut remap,
                    )?;
                }
            }
        }
    }
    if text.contains(['&', '*']) || text.contains("<<") {
        member_order::restore(&doc, &member_order::read(text)?)?;
    }
    let updated = file.to_string();
    if yaml::read_project_record::<Value>(&updated).map_err(io::Error::other)? != expected {
        return Err(io::Error::other(
            "Editing these choices would change other project settings.",
        ));
    }
    Ok(updated)
}

fn update_choices(
    doc: &Document,
    section: &str,
    owner: &str,
    name: &str,
    declared: &mut Value,
    member: &MemberDefinition,
) -> io::Result<()> {
    let new_member = serde_json::to_value(member)?;
    let choices = new_member.get("allowed-values");
    if declared.get("allowed-values") == choices {
        return Ok(());
    }
    let (mapping, resolved) = declaration::property_mapping(doc, section, owner, name)?;
    if let Some(previous) = resolved
        .as_mapping()
        .and_then(|fields| fields.get("allowed-values"))
    {
        config_edit::detach_aliases(doc, &mapping, "allowed-values", || Ok(previous.clone()))
            .map_err(io::Error::other)?;
    }
    if let Some(kind) = declared.as_str() {
        *declared = json!({"value-type": kind});
    }
    let fields = declared.as_object_mut().ok_or_else(stale)?;
    if let Some(choices) = choices {
        let sequence = serde_json::to_string(choices)?
            .parse::<YamlFile>()
            .map_err(io::Error::other)?
            .document()
            .and_then(|value| value.as_sequence())
            .ok_or_else(stale)?;
        mapping.set("allowed-values", sequence);
        fields.insert("allowed-values".into(), choices.clone());
    } else {
        mapping.remove("allowed-values");
        fields.remove("allowed-values");
        if mapping
            .merged(&doc.build_anchor_registry())
            .map_err(io::Error::other)?
            .get("allowed-values")
            .is_some()
        {
            mapping.set("allowed-values", ScalarValue::null());
            fields.insert("allowed-values".into(), Value::Null);
        }
    }
    Ok(())
}

fn remap_field<'a>(
    doc: &Document,
    section: &str,
    parents: impl IntoIterator<Item = &'a str>,
    fields: &mut Value,
    key: &str,
    remap: &mut impl FnMut(&FieldValue) -> io::Result<FieldValue>,
) -> io::Result<()> {
    let Some(value) = fields.get_mut(key) else {
        return Ok(());
    };
    let original = serde_json::from_value(value.clone())?;
    let replacement = remap(&original)?;
    if replacement != original {
        *value = serde_json::to_value(&replacement)?;
        let (mapping, resolved) = mapping_at(doc, section, parents)?;
        child_default::set_value(doc, &mapping, &resolved, key, Some(replacement))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_choices_preserves_property_order_for_every_reader_of_a_yaml_alias() -> io::Result<()>
    {
        let config = "schema: 1\ntag-definitions:\n  first: {properties: &p {z: integer, state: string, a: boolean}}\n  second: {properties: *p}\n";
        let updated: MemberDefinition = serde_json::from_value(
            json!({"value-type": "string", "allowed-values": ["open", "closed"]}),
        )?;
        for owner in ["first", "second"] {
            let saved = edit(
                config,
                &format!("{owner}.state"),
                "tag-definitions",
                &updated,
                |value| Ok(value.clone()),
            )?;
            assert_eq!(member_order::read(&saved)?, member_order::read(config)?);
            let definitions = ardent_core::config::Config::from_yaml(&saved)
                .map_err(io::Error::other)?
                .tag_definitions;
            for id in ["first", "second"] {
                let (_, member) = definitions
                    .project_property_source(&format!("{id}.state"))
                    .ok_or_else(stale)?;
                assert_eq!(
                    member.property_definition().allowed_values.is_some(),
                    id == owner
                );
            }
        }
        Ok(())
    }

    #[test]
    fn list_choice_replacement_reaches_values_owned_by_an_extension() -> io::Result<()> {
        let config = r#"schema: 1
tag-extensions:
  demo.item:
    properties: {labels: {value-type: list<string>, allowed-values: [old, keep]}}
    fields: {demo.item.labels: [old, keep, old]}
tag-definitions:
  review:
    properties: {labels: list<string>}
    fields: {review.labels: [old]}
"#;
        let member = serde_json::from_value(
            json!({"value-type": "list<string>", "allowed-values": ["new", "keep"]}),
        )?;
        let text = edit(
            config,
            "demo.item.labels",
            "tag-extensions",
            &member,
            |value| {
                assert_eq!(
                    value,
                    &FieldValue::Texts(["old", "keep", "old"].map(String::from).into())
                );
                Ok(FieldValue::Texts(
                    ["new", "keep", "new"].map(String::from).into(),
                ))
            },
        )?;
        let data = yaml::read_project_record::<Value>(&text).map_err(io::Error::other)?;
        assert_eq!(
            data["tag-extensions"]["demo.item"]["fields"]["demo.item.labels"],
            json!(["new", "keep", "new"])
        );
        assert_eq!(
            data["tag-definitions"]["review"]["fields"]["review.labels"],
            json!(["old"])
        );
        Ok(())
    }

    #[test]
    fn a_rename_updates_qualified_fields_and_defaults_and_preserves_a_shared_declaration()
    -> io::Result<()> {
        let text = r##"schema: 1
theme: 'evening' # keep my selector
tag-definitions:
  review:
    color: "#112233"
    properties:
      state: &state {type: string, allowed-values: &options [todo, done], description: 'keep, exactly'}
    fields: &fields {review.state: done}
    child-defaults: {assigned: *fields}
  audit:
    color: "#112244"
    properties: {state: *state}
    fields: {audit.state: done}
tag-extensions:
  rust.fn: {child-defaults: {body: *fields}}
"##;
        let updated: MemberDefinition = serde_json::from_value(json!({
            "type": "string",
            "allowed-values": ["todo", "@[literal]"],
            "description": "keep, exactly"
        }))?;
        let saved = edit(text, "review.state", "tag-definitions", &updated, |value| {
            assert_eq!(value, &FieldValue::Text("done".into()));
            Ok(FieldValue::Text("@[literal]".into()))
        })?;
        let config: Value = yaml::read_project_record(&saved).map_err(io::Error::other)?;
        let review = &config["tag-definitions"]["review"];
        assert_eq!(
            review["properties"]["state"]["allowed-values"],
            json!(["todo", "@[literal]"])
        );
        assert_eq!(review["fields"]["review.state"], "@[literal]");
        assert_eq!(
            review["child-defaults"]["assigned"]["review.state"],
            "@[literal]"
        );
        assert_eq!(
            config["tag-extensions"]["rust.fn"]["child-defaults"]["body"]["review.state"],
            "@[literal]"
        );
        assert_eq!(
            config["tag-definitions"]["audit"]["properties"]["state"]["allowed-values"],
            json!(["todo", "done"])
        );
        assert_eq!(
            config["tag-definitions"]["audit"]["fields"]["audit.state"],
            "done"
        );
        assert!(saved.contains("theme: 'evening' # keep my selector"));
        Ok(())
    }
}
