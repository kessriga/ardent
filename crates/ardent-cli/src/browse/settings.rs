//! Present project configuration under the provider that owns it.

use std::collections::BTreeMap;
use std::io;

use ardent_core::yaml;
use ardent_tui::Document;
use yaml_edit::{YamlFile, YamlValue};

pub(super) fn document(text: &str) -> io::Result<Document> {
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
                    .entry(name.clone())
                    .or_insert_with(BTreeMap::new)
                    .insert(
                        section.to_owned(),
                        YamlValue::Mapping(BTreeMap::from([(name, settings)])),
                    );
            }
        }
    }
    let mut providers = vec![("system".to_owned(), YamlValue::Mapping(system).to_string())];
    for (name, settings) in plugins {
        providers.push((name, YamlValue::Mapping(settings).to_string()));
    }
    Ok(Document::settings(providers))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_yaml_expression_tags_in_the_system_settings() -> io::Result<()> {
        let doc = document(
            "schema: 1\ntag-definitions:\n  base:\n    properties: {caption: string}\n    computed: {base.caption: !template hello}\n",
        )?;
        let range = doc.outline.nodes[1].range.clone();
        let text = std::str::from_utf8(&doc.bytes[range]).map_err(io::Error::other)?;
        assert!(text.contains("!template"), "{text}");
        ardent_core::config::Config::from_yaml(text).map_err(io::Error::other)?;
        Ok(())
    }

    #[test]
    fn selects_configuration_by_package_name() -> io::Result<()> {
        let doc = document(
            "schema: 1\nformats: {markdown: {files: [notes.md]}}\nviews: {markdown-task: {}}\n",
        )?;
        let labels: Vec<_> = doc
            .outline
            .nodes
            .iter()
            .skip(1)
            .map(|n| n.label.as_str())
            .collect();
        assert_eq!(labels, ["system", "markdown", "markdown-task"]);
        let source = |index: usize| {
            let range = doc.outline.nodes[index].range.clone();
            std::str::from_utf8(&doc.bytes[range]).expect("UTF-8 project settings")
        };
        assert!(source(1).contains("schema"));
        assert!(!source(1).contains("markdown"));
        assert!(source(2).contains("formats:") && source(2).contains("notes.md"));
        assert!(source(3).contains("views:") && source(3).contains("markdown-task"));
        Ok(())
    }
}
