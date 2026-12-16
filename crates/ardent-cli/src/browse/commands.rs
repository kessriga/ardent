//! Build the read-only catalog from the enabled packages' verified manifests.
use std::collections::BTreeMap;
use std::io;

use ardent_core::tags::{COMMAND, FormatTag, Members, NODE_COMMANDS};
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
        for command in &server.commands {
            let mut tag = command.tag_declaration();
            tag.format_plugin = Some(plugin.name.clone());
            declarations.insert(command.id.clone(), tag);
            commands.push(CommandEntry {
                plugin: plugin.name.clone(),
                id: command.id.clone(),
                unavailable: lsp::unavailable(project, plugin, &command.prototype),
            });
        }
    }
    LanguageServer::include_shared_tags(&mut declarations).map_err(io::Error::other)?;
    // The source document keeps its action declarations and grants. This catalog
    // resolves the same qualified names in the command namespace.
    for (id, declaration) in &mut declarations {
        if LanguageServer::is_shared_tag(id) {
            declaration.type_tag = Some(COMMAND.into());
            declaration.fields.remove("system.action.call");
        }
    }
    let mut register = |provider: &str, id: String, title: &str, arguments: Option<Members>| {
        declarations.insert(
            id.clone(),
            FormatTag {
                type_tag: Some(COMMAND.into()),
                is_node: false,
                description: Some(title.into()),
                arguments,
                ..Default::default()
            },
        );
        commands.push(CommandEntry {
            plugin: provider.into(),
            id,
            unavailable: None,
        });
    };
    for &(id, title) in NODE_COMMANDS {
        register("system", id.into(), title, None);
    }
    for (kind, _) in plugins.computed.values.types() {
        if let Some((provider, _)) = kind.split_once('.') {
            for command in plugins.computed.values.commands(&kind) {
                register(
                    provider,
                    format!("{provider}.{}", command.name),
                    &command.title,
                    Some(command.arguments.clone()),
                );
            }
        }
    }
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
    fn two_scanners_in_one_namespace_keep_their_commands_and_file_root_grants()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let dir = root.join(ARDENT_DIR);
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        for name in ["rust", "markdown"] {
            let bundled = release.join(name);
            let installed = dir.join("plugins").join(name);
            fs::create_dir_all(&installed)?;
            fs::copy(bundled.join("format.wasm"), installed.join("format.wasm"))?;
            let mut manifest = fs::read_to_string(bundled.join("plugin.yaml"))?;
            if name == "rust" {
                manifest = manifest.replace("namespace: \"rust\"", "namespace: markdown");
            } else {
                manifest.push_str("language-server:\n  language: markdown\n  executable: markdown-server\n  commands:\n    rename: {base: lsp.rename, granted-by: [heading]}\n");
            }
            fs::write(installed.join("plugin.yaml"), manifest)?;
        }
        fs::write(
            dir.join("config.yaml"),
            "schema: 1\nformats: {rust: {}, markdown: {}}\n",
        )?;
        fs::write(
            root.join("engine.rs"),
            "struct Engine;\nimpl Engine { fn reset(&self) {} }\n",
        )?;
        fs::write(root.join("notes.md"), "# Heading\n")?;
        let project = Project::new(root);
        let report = crate::sync::run_at(&project, crate::sync::Run::Once)
            .map_err(|error| io::Error::other(error.to_string()))?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.scanned, 2);
        let report = crate::sync::initial_browse(&project, &|_| {})
            .map_err(|error| io::Error::other(error.to_string()))?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let mut plugins = DocumentPlugins::new(report.browse_formats);
        plugins.tag_definitions = report.tag_definitions;
        let catalog = open(&project, &plugins)?;
        for (name, file, kind, other_kind) in [
            ("rust", "engine.rs", "fn", "heading"),
            ("markdown", "notes.md", "heading", "fn"),
        ] {
            let id = format!("{name}.rename");
            let path = format!("Commands#{name}/{id}");
            assert!(catalog.outline.nodes.iter().any(|node| node.path == path));
            let command = catalog
                .tag_definitions
                .inspect_tag(&id)
                .ok_or("missing command")?;
            assert!(!command.properties.contains(&"lsp.rename.new-name".into()));
            assert!(
                catalog
                    .tag_definitions
                    .parameters(&id, "system.action.arguments")
                    .is_none()
            );
            let parameters = catalog
                .tag_definitions
                .parameters(&id, "system.command.arguments")
                .ok_or("missing argument contract")?;
            assert_eq!(
                parameters
                    .iter()
                    .map(|arg| arg.name.as_str())
                    .collect::<Vec<_>>(),
                ["new-name"]
            );
            let plugin = plugins
                .formats
                .iter_mut()
                .find(|p| p.name == name)
                .ok_or("missing format")?;
            let outline = plugin.outline(file, &fs::read(root.join(file))?)?;
            let mut definitions = plugins.tag_definitions.clone();
            crate::sync::tag_definitions::extend_document(
                &mut definitions,
                name,
                plugin.tag_definitions()?,
                &outline,
            )?;
            let kind = format!("markdown.{kind}");
            let roots = definitions.action_declarations("markdown.file", &[])?;
            assert!(roots.iter().any(|grant| grant.target == kind), "{roots:?}");
            assert!(
                !roots
                    .iter()
                    .any(|grant| grant.target == format!("markdown.{other_kind}")),
                "{roots:?}"
            );
            let concrete = definitions.action_declarations(&kind, &[])?;
            assert_eq!(
                concrete
                    .iter()
                    .filter(|grant| grant.target.ends_with(".rename"))
                    .map(|grant| &grant.target)
                    .collect::<Vec<_>>(),
                [&id]
            );
        }
        let manifest = dir.join("plugins/markdown/plugin.yaml");
        fs::write(
            &manifest,
            fs::read_to_string(&manifest)?.replace("    rename: {base:", "    fn: {base:"),
        )?;
        let result = crate::sync::run_at(&project, crate::sync::Run::Once);
        let problems = match result {
            Ok(report) => report.errors.join("\n"),
            Err(error) => error.to_string(),
        };
        assert!(
            problems.contains("tag \"markdown.fn\" is declared by both \"markdown\" and \"rust\""),
            "{problems}"
        );
        Ok(())
    }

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
        let movement = definitions
            .inspect_tag("rust.move")
            .ok_or("missing move command")?;
        assert_eq!(movement.type_tag.as_deref(), Some("lsp.move"));
        assert_eq!(
            definitions
                .tag_property_value("rust.move", "system.command.arguments")
                .as_deref(),
            Some(r#"["destination"]"#)
        );
        assert_eq!(
            definitions.tag_property_value("rust.move", "system.action.call"),
            None
        );
        let command = definitions
            .inspect_tag("rust.rename")
            .ok_or("missing command")?;
        assert_eq!(command.type_tag.as_deref(), Some("lsp.rename"));
        assert!(command.tags.is_empty());
        let shared = definitions
            .inspect_tag("lsp.rename")
            .ok_or("missing shared command")?;
        assert_eq!(shared.type_tag.as_deref(), Some("system.command"));
        assert!(shared.tags.is_empty());
        assert_eq!(
            definitions.tag_property_value("rust.rename", "system.action.call"),
            None
        );
        assert!(!command.properties.contains(&"lsp.rename.granted-by".into()));
        assert_eq!(
            definitions
                .tag_property_value("rust.rename", "system.command.arguments")
                .as_deref(),
            Some(r#"["new-name"]"#)
        );
        assert!(!command.properties.contains(&"lsp.rename.new-name".into()));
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
