//! Present project configuration under the provider that owns it.

use std::collections::BTreeMap;
use std::io;

use ardent_core::yaml;
use ardent_tui::Document;
use serde_json::Value;

pub(super) fn document(text: &str) -> io::Result<Document> {
    let mut system: BTreeMap<String, Value> =
        yaml::read_project_record(text).map_err(io::Error::other)?;
    let mut plugins = BTreeMap::new();
    for section in ["formats", "views"] {
        if let Some(value) = system.remove(section) {
            let Value::Object(entries) = value else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{section} must be a mapping"),
                ));
            };
            for (name, settings) in entries {
                plugins
                    .entry(name.clone())
                    .or_insert_with(BTreeMap::new)
                    .insert(section, BTreeMap::from([(name, settings)]));
            }
        }
    }
    let mut providers = vec![("system".to_owned(), yaml::to_string(&system)?)];
    for (name, settings) in plugins {
        providers.push((name, yaml::to_string(&settings)?));
    }
    Ok(Document::settings(providers))
}

#[cfg(test)]
mod tests {
    use super::*;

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
