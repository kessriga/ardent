use std::collections::BTreeMap;
use std::io;

use ardent_core::{config::Config, yaml};
use yaml_edit::anchor_resolution::{AnchorRegistry, DocumentResolvedExt};
use yaml_edit::{AsYaml, Document, Mapping, YamlFile, YamlNode};

pub(super) fn edit(source: &str, before: &Config, after: &Config) -> Result<String, String> {
    let file = source.parse::<YamlFile>().map_err(|err| err.to_string())?;
    let doc = file.document().ok_or("expected a project configuration")?;
    let root = doc
        .as_mapping()
        .ok_or("expected a project configuration mapping")?;
    edit_section(&doc, &root, "formats", &before.formats, &after.formats)?;
    edit_section(&doc, &root, "views", &before.views, &after.views)?;
    let rendered = file.to_string();
    let parsed = Config::from_yaml(&rendered).map_err(|err| err.to_string())?;
    if parsed == *after {
        return Ok(rendered);
    }
    // Removing a direct key can expose an inherited value. YAML has no deletion override.
    if parsed.formats != after.formats && before.formats != after.formats {
        materialize_selection(&root, "formats", yaml::to_string(&after.formats))?;
    }
    if parsed.views != after.views && before.views != after.views {
        materialize_selection(&root, "views", yaml::to_string(&after.views))?;
    }
    let rendered = file.to_string();
    if Config::from_yaml(&rendered).map_err(|err| err.to_string())? != *after {
        return Err(
            "could not preserve the other settings while editing enabled plugins".to_owned(),
        );
    }
    Ok(rendered)
}

fn edit_section<T>(
    doc: &Document,
    root: &Mapping,
    key: &str,
    before: &BTreeMap<String, T>,
    after: &BTreeMap<String, T>,
) -> Result<(), String> {
    if before.keys().eq(after.keys()) {
        return Ok(());
    }
    detach_shared_section(doc, root, key)?;
    if after.is_empty() {
        root.set(key, Mapping::new_flow());
        return Ok(());
    }
    if before.is_empty() {
        let section = if root.is_flow_style() {
            Mapping::new_flow()
        } else {
            Mapping::new()
        };
        for name in after.keys() {
            section.set(name.as_str(), Mapping::new_flow());
        }
        root.set(key, section);
        return Ok(());
    }
    let Some(section) = root.get_mapping(key) else {
        // A top-level merge can supply the entire section.
        return Ok(());
    };
    for name in after.keys().filter(|name| !before.contains_key(*name)) {
        section.set(name.as_str(), Mapping::new_flow());
    }
    for name in before.keys().filter(|name| !after.contains_key(*name)) {
        remove_setting(doc, &section, name);
    }
    Ok(())
}

fn remove_setting(doc: &Document, section: &Mapping, name: &str) {
    section.remove(name);
    for entry in section.entries() {
        let Some(key) = entry.key_node() else {
            continue;
        };
        let merge = key.as_scalar().is_some_and(|scalar| scalar.value() == "<<")
            || key
                .as_tagged()
                .and_then(|tag| tag.resolved_tag())
                .as_deref()
                == Some("!!merge");
        if merge
            && let Some(operand) = entry.value_node()
            && remove_inline_default(&operand, name, &doc.build_anchor_registry())
        {
            entry.set_value(Mapping::new_flow(), true);
        }
    }
}

/// Edit literal merge operands in place so surviving settings keep their comments.
/// Return true when the caller needs to write an explicit empty mapping in its place.
fn remove_inline_default(operand: &YamlNode, name: &str, anchors: &AnchorRegistry) -> bool {
    if anchors
        .anchor_names()
        .any(|anchor| anchors.resolve(anchor) == operand.as_node())
    {
        return false;
    }
    if let Some(map) = operand.as_mapping() {
        return map.remove(name).is_some() && map.is_empty();
    }
    if let Some(sequence) = operand.as_sequence() {
        for (index, item) in sequence.values().enumerate().collect::<Vec<_>>() {
            if remove_inline_default(&item, name, anchors) {
                sequence.set(index, Mapping::new_flow());
            }
        }
    }
    false
}

/// Replace merge operands with the selected settings, keeping the syntax of surviving direct entries.
fn materialize_selection(
    root: &Mapping,
    key: &str,
    selected: io::Result<String>,
) -> Result<(), String> {
    let file = selected
        .map_err(|e| e.to_string())?
        .parse::<YamlFile>()
        .map_err(|e| e.to_string())?;
    let values = file
        .document()
        .and_then(|doc| doc.as_mapping())
        .ok_or("expected plugin settings")?;
    let Some(section) = root.get_mapping(key) else {
        root.set(key, values);
        return Ok(());
    };
    for name in section.keys().collect::<Vec<_>>() {
        if !values.contains_key(&name) {
            section.remove(&name);
        }
    }
    for (name, value) in values.iter() {
        if !section.contains_key(&name) {
            section.set(name, value);
        }
    }
    Ok(())
}

/// Give a shared section and its readers independent values before changing its entries.
fn detach_shared_section(doc: &Document, root: &Mapping, key: &str) -> Result<(), String> {
    let Some(section) = root.get(key) else {
        return Ok(());
    };
    let anchors = doc.build_anchor_registry();
    if anchors.anchor_names().next().is_none() {
        return Ok(());
    }
    let references_section = |node: &YamlNode| -> Result<bool, String> {
        let Some(alias) = node.as_alias() else {
            return Ok(false);
        };
        let target = anchors.resolve_alias(alias).map_err(|e| e.to_string())?;
        Ok(section.as_alias() == Some(alias) || target.as_node() == section.as_node())
    };
    let mut entries = Vec::new();
    let mut items = Vec::new();
    for node in doc
        .as_node()
        .into_iter()
        .flat_map(|node| node.descendants())
        .filter_map(YamlNode::from_syntax)
    {
        if let Some(map) = node.as_mapping() {
            for entry in map.entries() {
                if let Some(value) = entry.value_node()
                    && references_section(&value)?
                {
                    entries.push(entry);
                }
            }
        } else if let Some(seq) = node.as_sequence() {
            for (index, value) in seq.values().enumerate() {
                if references_section(&value)? {
                    items.push((seq.clone(), index));
                }
            }
        }
    }
    if !entries.is_empty() || !items.is_empty() {
        let value = doc
            .get_resolved(key)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("expected a mapping for {key}"))?;
        for entry in entries {
            entry.set_value(&value, true);
        }
        for (sequence, index) in items {
            sequence.set(index, &value);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pruning_merge_operands_keeps_comments_and_sibling_indentation()
    -> Result<(), Box<dyn std::error::Error>> {
        for sections in [
            "formats:\n  <<:\n    - markdown: {}\n      # Rust sources\n      rust: {files: ['src/*.rs']} # custom patterns\n",
            "<<: {formats: &defaults {markdown: {}, rust: {files: ['src/*.rs']}}}\nformats:\n  <<: *defaults\n  # Rust sources\n  notes: {} # custom patterns\n  zig: {}\n",
        ] {
            let source = format!("schema: 1\n{sections}");
            let before = Config::from_yaml(&source)?;
            let mut after = before.clone();
            after.formats.remove("markdown");
            let output = edit(&source, &before, &after)?;
            assert_eq!(Config::from_yaml(&output)?, after);
            assert!(output.contains("# Rust sources"), "{output}");
            assert!(output.contains("# custom patterns"), "{output}");
        }
        Ok(())
    }

    #[test]
    fn removing_inherited_plugins_preserves_other_sections_and_direct_settings()
    -> Result<(), Box<dyn std::error::Error>> {
        let rust = "rust: {files: ['src/*.rs']}";
        for section in [
            format!("formats:\n  !!merge '<<': {{markdown: {{}}}}\n  {rust} # project patterns"),
            format!("<<: {{formats: {{markdown: {{}}, {rust}}}}} # project patterns"),
            "views: {<<: [{notes: {}, bookmarks: {}}]} # project patterns".into(),
        ] {
            let source = format!("schema: 1\n{section}\nexclude: ['tmp/'] # leave alone\n");
            let before = Config::from_yaml(&source)?;
            let mut after = before.clone();
            after.formats.remove("markdown");
            after.views.remove("notes");
            let output = edit(&source, &before, &after)?;
            assert_eq!(Config::from_yaml(&output)?, after);
            assert!(output.contains("# project patterns"), "{output}");
            assert!(
                output.contains("exclude: ['tmp/'] # leave alone\n"),
                "{output}"
            );
        }
        Ok(())
    }

    #[test]
    fn edits_either_side_of_a_shared_section_independently()
    -> Result<(), Box<dyn std::error::Error>> {
        for sections in [
            "formats: &shared {}\nviews: *shared # keep the other selection\n",
            "formats: &shared {rust: {}}\nviews: *shared # keep the other selection\n",
            "views: &shared {rust: {}} # keep the other selection\nformats: *shared\n",
            "formats: &shared {}\nviews: {notes: *shared} # keep the other selection\n",
        ] {
            let unchanged = "theme: &night 'night'\nexclude: [*night] # retain this alias\n";
            let source = format!("schema: 1\n{sections}{unchanged}");
            let before = Config::from_yaml(&source)?;
            let mut enabled = before.clone();
            enabled
                .formats
                .insert("markdown".into(), Default::default());
            let mut disabled = before.clone();
            disabled.formats.clear();
            for after in [enabled, disabled] {
                let output = edit(&source, &before, &after)?;
                assert_eq!(Config::from_yaml(&output)?, after);
                assert!(output.contains("# keep the other selection"), "{output}");
                assert!(output.contains(unchanged), "{output}");
            }
        }
        Ok(())
    }

    #[test]
    fn removing_a_plugin_preserves_references_to_its_settings()
    -> Result<(), Box<dyn std::error::Error>> {
        let header = "schema: 1\n# keep this setting\ncompilation_cache: &cache 'user'\n";
        for other in ["", ", markdown: {}"] {
            for (rust, readers) in [
                ("&default {}", "views: {notes: *default}"),
                ("{files: &patterns ['*.rs']}", "exclude: *patterns"),
                ("{files: [&name 'night']}", "theme: *name"),
            ] {
                let source = format!(
                    "{header}formats: {{rust: {rust}{other}}}\n{readers} # keep the reader\n"
                );
                let before = Config::from_yaml(&source)?;
                let mut after = before.clone();
                after.formats.remove("rust");
                let output = edit(&source, &before, &after)?;
                assert_eq!(Config::from_yaml(&output)?, after);
                assert!(output.starts_with(header), "{output}");
                assert!(output.contains("# keep the reader"), "{output}");
            }
        }
        Ok(())
    }

    #[test]
    fn edits_flow_and_block_mappings_preserving_unrelated_text()
    -> Result<(), Box<dyn std::error::Error>> {
        for (body, retained) in [
            (
                "\"formats\": {'rust': {}, markdown: {files: ['*.md']}} # matchers\n",
                "markdown: {files: ['*.md']}",
            ),
            (
                "'formats':\n  'rust': {}\n  # project matcher\n  markdown: {files: ['*.md']}\n",
                "# project matcher\n  markdown: {files: ['*.md']}",
            ),
        ] {
            let source = format!(
                "# header\nschema: 1\n{body}theme: 'night' # presentation\ncomputed: {{markdown: {{'notes.md#Tasks': {{properties: {{total: '1'}}}}}}}}\n"
            );
            let before = Config::from_yaml(&source)?;
            let mut after = before.clone();
            after.formats.remove("rust");
            after.formats.insert("html".into(), Default::default());
            after.views.insert("notes".into(), Default::default());
            let output = edit(&source, &before, &after)?;
            assert!(output.starts_with("# header\nschema: 1\n"), "{output}");
            assert!(output.contains("theme: 'night' # presentation"), "{output}");
            assert!(output.contains(retained), "{output}");
        }
        Ok(())
    }

    #[test]
    fn newly_enabled_plugins_form_a_block_in_fresh_config() -> Result<(), Box<dyn std::error::Error>>
    {
        let before = Config::from_yaml(super::super::INITIAL)?;
        let mut after = before.clone();
        after.formats.insert("markdown".into(), Default::default());
        after.formats.insert("rust".into(), Default::default());
        let output = edit(super::super::INITIAL, &before, &after)?;
        assert_eq!(
            output,
            "schema: 1\nformats:\n  markdown: {}\n  rust: {}\nviews: {}\nexclude: []\n"
        );
        Ok(())
    }

    #[test]
    fn removes_the_last_entry_in_block_and_flow_sections() -> Result<(), Box<dyn std::error::Error>>
    {
        for source in [
            "schema: 1\nformats: {rust: {}}\ntheme: 'night'\n",
            "schema: 1\nformats:\n  rust: {}\n# presentation\ntheme: 'night'\n",
            "{schema: 1, formats: {rust: {}}, theme: 'night'}",
        ] {
            let before = Config::from_yaml(source)?;
            let mut after = before.clone();
            after.formats.clear();
            let output = edit(source, &before, &after)?;
            assert!(output.contains("theme: 'night'"), "{output}");
            if source.contains("# presentation") {
                assert!(
                    output.contains("# presentation\ntheme: 'night'"),
                    "{output}"
                );
            }
        }
        Ok(())
    }
}
