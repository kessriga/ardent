use std::io;

use ardent_core::config::Config;
use ardent_core::properties::EditTarget;
use yaml_edit::{Document, Mapping};

use super::{local_mapping, mapping_at, stale};
use crate::config_edit;

pub(super) fn edit(
    expected: &mut Config,
    doc: &Document,
    target: &EditTarget,
    value: &str,
) -> io::Result<()> {
    let (owner, name) = target.field.rsplit_once('.').ok_or_else(stale)?;
    let definitions = &mut expected.tag_definitions;
    let (section, member) = definitions
        .project_property_source(&target.field)
        .filter(|(section, _)| *section == target.entry)
        .ok_or_else(stale)?;
    let old = member.property_definition().visible;
    if target.row_name != "visible" || target.original != old.to_string() {
        return Err(stale());
    }
    let visible: bool = value
        .parse()
        .map_err(|_| io::Error::other("visible: expected true or false"))?;
    if old == visible {
        return Ok(());
    }
    definitions.set_project_property_visibility(&target.field, visible);

    let (members, resolved) = mapping_at(doc, section, [owner, "properties"])?;
    let declaration = resolved
        .as_mapping()
        .and_then(|members| members.get(name))
        .ok_or_else(stale)?;
    if declaration.is_scalar() {
        config_edit::detach_aliases(doc, &members, name, || Ok(declaration.clone()))
            .map_err(io::Error::other)?;
        let detailed = Mapping::new_flow();
        detailed.set("value-type", declaration);
        detailed.set("visible", visible);
        members.set(name, detailed);
        return Ok(());
    }

    let fields = declaration.as_mapping().ok_or_else(stale)?;
    let detailed = local_mapping(doc, &members, name, declaration)?;
    let key = if fields.contains_key("inline") {
        "inline"
    } else {
        "visible"
    };
    if let Some(previous) = fields.get(key) {
        config_edit::detach_aliases(doc, &detailed, key, || Ok(previous.clone()))
            .map_err(io::Error::other)?;
    }
    detailed.set(key, visible);
    Ok(())
}

#[cfg(test)]
mod tests {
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
    base: [tag]
    color: '#888888'
    properties:
      score: 'integer' # scale of 1 to 5
      message:
        type: string
        description: words # keep this
        inline: false # older spelling
tag-extensions:
  rust.struct:
    properties:
      note: {value-type: string, description: 'structure notes'}
";

    fn visible(definitions: &TagDefinitions, key: &str) -> Option<bool> {
        definitions
            .project_property_source(key)
            .map(|(_, m)| m.property_definition().visible)
    }

    fn target(section: &str, key: &str) -> EditTarget {
        EditTarget {
            kind: EditKind::PropertyVisibility,
            file: String::new(),
            node: String::new(),
            plugin: String::new(),
            entry: section.into(),
            field: key.into(),
            row_name: "visible".into(),
            original: "false".into(),
        }
    }

    #[test]
    fn edits_shorthand_and_both_visibility_spellings_without_rewriting_siblings() -> io::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(ardent_core::config::FILE_NAME);
        fs::write(&path, CONFIG)?;
        for (section, key) in [
            ("tag-definitions", "review.score"),
            ("tag-definitions", "review.message"),
            ("tag-extensions", "rust.struct.note"),
        ] {
            let target = target(section, key);
            definition_edit::commit(dir.path(), &target, "true", &|| true)?;
            let saved = fs::read_to_string(&path)?;
            let config = Config::browse_settings(&saved).map_err(io::Error::other)?;
            assert_eq!(visible(&config.tag_definitions, key), Some(true));
            assert!(definition_edit::commit(dir.path(), &target, "false", &|| true).is_err());
            assert_eq!(fs::read_to_string(&path)?, saved);
        }
        let saved = fs::read_to_string(&path)?;
        assert!(saved.contains("# scale of 1 to 5"));
        assert!(saved.contains("type: string\n        description: words # keep this\n        inline: true # older spelling"));
        assert!(saved.contains("color: '#888888'"));
        assert!(saved.contains("description: 'structure notes'"));
        Ok(())
    }

    #[test]
    fn shared_declarations_can_be_edited_from_either_side() -> io::Result<()> {
        for alias in ["*decl", "{<<: *decl}"] {
            let original = format!(
                "schema: 1\ntag-definitions:\n  review:\n    base: [tag]\n    color: '#888888'\n    properties:\n      a: &decl {{type: integer, inline: false}}\n      b: {alias}\n"
            );
            for (selected, other) in [("review.a", "review.b"), ("review.b", "review.a")] {
                let target = target("tag-definitions", selected);
                let saved = definition_edit::edit(&original, &target, "true")?;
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
    fn invalid_or_moved_declarations_and_non_booleans_leave_configuration_intact() -> io::Result<()>
    {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join(ardent_core::config::FILE_NAME);
        fs::write(&path, CONFIG)?;
        for (section, key, draft) in [
            ("tag-definitions", "root.description", "true"),
            ("tag-extensions", "review.message", "true"),
            ("tag-definitions", "review.score", "show"),
        ] {
            let target = target(section, key);
            assert!(definition_edit::commit(dir.path(), &target, draft, &|| true).is_err());
            assert_eq!(fs::read_to_string(&path)?, CONFIG);
        }
        Ok(())
    }
}
