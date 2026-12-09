//! Present project configuration under the provider that owns it.

use std::collections::BTreeMap;
use std::io;

use ardent_core::yaml;
use ardent_format::FormatPlugin;
use ardent_tui::Document;
use yaml_edit::{YamlFile, YamlValue};

pub(super) fn document(text: &str, yaml_format: &mut FormatPlugin) -> io::Result<Document> {
    yaml::read_project_record::<serde::de::IgnoredAny>(text).map_err(io::Error::other)?;
    let file = text.parse::<YamlFile>().map_err(io::Error::other)?;
    let document = file
        .document()
        .ok_or_else(|| io::Error::other("missing settings document"))?;
    let YamlValue::Mapping(mut system) =
        YamlValue::from_document(&document).map_err(io::Error::other)?
    else {
        return Err(io::Error::other("expected a settings mapping"));
    };
    let mut plugins = BTreeMap::new();
    for section in ["formats", "views"] {
        if let Some(value) = system.remove(section) {
            let YamlValue::Mapping(entries) = value else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{section} must be a mapping"),
                ));
            };
            for (name, settings) in entries {
                plugins
                    .entry(name)
                    .or_insert_with(BTreeMap::new)
                    .insert(section.to_owned(), settings);
            }
        }
    }
    let mut providers = vec![("system".to_owned(), YamlValue::Mapping(system))];
    for (name, mut sections) in plugins {
        // Keep both roles distinct if the config lists the same package under formats and views.
        let settings = if sections.len() == 1
            && let Some((_, settings)) = sections.pop_first()
        {
            settings
        } else {
            YamlValue::Mapping(sections)
        };
        providers.push((name, settings));
    }
    let mut source = String::new();
    for (name, settings) in providers {
        source.push_str(&YamlValue::Mapping(BTreeMap::from([(name, settings)])).to_string());
        source.push('\n');
    }
    let nodes = yaml_format
        .scan("settings.yaml", source.as_bytes())
        .map_err(io::Error::other)?;
    Ok(Document::settings(source.into_bytes(), &nodes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> io::Result<Document> {
        let project = tempfile::tempdir()?;
        let mut yaml = crate::release::settings_format(project.path(), None)?;
        document(text, &mut yaml)
    }

    fn preview<'a>(doc: &'a Document, path: &str) -> &'a str {
        let path = format!("{}#{path}", ardent_tui::SETTINGS);
        let node = doc
            .outline
            .nodes
            .iter()
            .find(|node| node.path == path)
            .expect(&path);
        std::str::from_utf8(&doc.bytes[node.range.clone()]).expect("UTF-8 settings")
    }

    #[test]
    fn keeps_yaml_expression_tags_in_the_system_settings() -> io::Result<()> {
        let doc = settings(
            "schema: 1\ntag-definitions:\n  base:\n    properties: {caption: string}\n    computed: {base.caption: !template hello}\n",
        )?;
        let expression = preview(&doc, r"system/tag-definitions/base/computed/base\.caption");
        assert!(
            expression.contains("!template") && expression.contains("hello"),
            "{expression}"
        );
        Ok(())
    }

    #[test]
    fn selects_configuration_by_package_name() -> io::Result<()> {
        let doc = settings(
            "schema: 1\nformats: {markdown: {files: [notes.md], prefixes: {docs: [a.md, b.md]}}}\nviews: {markdown-task: {}}\n",
        )?;
        let paths: Vec<_> = doc
            .outline
            .nodes
            .iter()
            .skip(1)
            .map(|node| node.path.split_once('#').expect("settings path").1)
            .collect();
        assert_eq!(
            paths,
            [
                "system",
                "system/schema",
                "markdown",
                "markdown/files",
                "markdown/files/item.1",
                "markdown/prefixes",
                "markdown/prefixes/docs",
                "markdown/prefixes/docs/item.1",
                "markdown/prefixes/docs/item.2",
                "markdown-task"
            ]
        );
        assert_eq!(preview(&doc, "system/schema"), "schema: 1");
        assert!(!preview(&doc, "system").contains("markdown"));
        assert!(preview(&doc, "markdown/files/item.1").contains("notes.md"));
        assert!(preview(&doc, "markdown/prefixes/docs/item.2").contains("b.md"));
        assert!(preview(&doc, "markdown-task").contains("{}"));
        Ok(())
    }
}
