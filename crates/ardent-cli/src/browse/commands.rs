//! Build the read-only catalog from the enabled packages' verified manifests.
use std::collections::BTreeMap;
use std::io;

use ardent_format::LanguageServer;
use ardent_tui::{CommandEntry, Document};

use super::DocumentPlugins;
use crate::sync::{Project, actions::lsp};

pub(super) fn open(project: &Project, plugins: &DocumentPlugins) -> io::Result<Document> {
    let mut definitions = plugins.tag_definitions.clone();
    let mut declarations = BTreeMap::new();
    let mut commands = Vec::new();
    for plugin in &plugins.formats {
        let Some(server) = &plugin.language_server else {
            continue;
        };
        let unavailable = lsp::unavailable(project, plugin);
        for command in &server.commands {
            let mut tag = command.tag_declaration();
            tag.format_plugin = Some(plugin.name.clone());
            declarations.insert(command.id.clone(), tag);
            commands.push(CommandEntry {
                plugin: plugin.name.clone(),
                id: command.id.clone(),
                title: command.title.clone(),
                unavailable: unavailable.clone(),
            });
        }
    }
    LanguageServer::include_shared_tags(&mut declarations).map_err(io::Error::other)?;
    declarations.retain(|id, _| !definitions.contains_tag(id));
    definitions.extend_format_metadata(declarations);
    Ok(Document::command_catalog(definitions, commands))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::layout::ARDENT_DIR;
    use ardent_format::FormatPlugin;
    use std::{fs, path::Path};

    #[test]
    fn inspect_unopened_format_command_in_a_project_without_sources()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join(ARDENT_DIR);
        let installed = dir.join("plugins/rust");
        fs::create_dir_all(&installed)?;
        fs::write(dir.join("config.yaml"), "schema: 1\nformats: {rust: {}}\n")?;
        let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust");
        for file in ["plugin.yaml", "format.wasm"] {
            fs::copy(bundled.join(file), installed.join(file))?;
        }
        let project = Project::new(root);
        let report = crate::sync::initial_browse(&project, &|_| {})
            .map_err(|error| io::Error::other(error.to_string()))?;
        let mut plugins = DocumentPlugins::new(report.browse_formats);
        plugins.tag_definitions = report.tag_definitions;
        let document = open(&project, &plugins)?;
        assert!(
            document
                .outline
                .nodes
                .iter()
                .any(|node| node.path == "Commands#rust/rust.rename")
        );
        let definitions = document.tag_definitions;
        let command = definitions
            .inspect_tag("rust.rename")
            .ok_or("missing command")?;
        assert_eq!(command.tags, ["lsp.rename"]);
        assert!(command.properties.contains(&"lsp.rename.new-name".into()));
        assert_eq!(
            definitions
                .tag_property_value("rust.rename", "lsp.rename.target")
                .as_deref(),
            Some("identifier")
        );
        assert!(!plugins.formats.iter().any(FormatPlugin::is_prepared));

        let manifest = installed.join("plugin.yaml");
        fs::write(
            &manifest,
            fs::read_to_string(&manifest)?.replace("namespace: \"rust\"", "namespace: syntax"),
        )?;
        fs::write(
            dir.join("config.yaml"),
            "schema: 1\nformats: {rust: {}}\ntag-definitions: {custom: {tags: [rust.rename]}}\n",
        )?;
        let report = crate::sync::initial_browse(&project, &|_| {})
            .map_err(|error| io::Error::other(error.to_string()))?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert!(
            report
                .tag_definitions
                .matches_tag("custom", &[], "lsp.rename")
        );
        let grants = report
            .tag_definitions
            .action_declarations("syntax.fn", &[])?;
        assert!(grants.iter().any(|grant| grant.target == "rust.rename"));
        Ok(())
    }
}
