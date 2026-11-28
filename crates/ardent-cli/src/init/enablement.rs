use std::collections::BTreeMap;

use ardent_core::config::Config;
use yaml_edit::{Mapping, YamlFile};

pub(super) fn edit(source: &str, before: &Config, after: &Config) -> Result<String, String> {
    let file = source.parse::<YamlFile>().map_err(|err| err.to_string())?;
    let root = file
        .document()
        .and_then(|doc| doc.as_mapping())
        .ok_or("expected a project configuration mapping")?;
    edit_section(&root, "formats", &before.formats, &after.formats)?;
    edit_section(&root, "views", &before.views, &after.views)?;
    let rendered = file.to_string();
    let parsed = Config::from_yaml(&rendered).map_err(|err| err.to_string())?;
    if parsed != *after {
        return Err(
            "could not preserve the other settings while editing enabled plugins".to_owned(),
        );
    }
    Ok(rendered)
}

fn edit_section<T>(
    root: &Mapping,
    key: &str,
    before: &BTreeMap<String, T>,
    after: &BTreeMap<String, T>,
) -> Result<(), String> {
    if before.keys().eq(after.keys()) {
        return Ok(());
    }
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
    let section = root
        .get_mapping(key)
        .ok_or_else(|| format!("expected a mapping for {key}"))?;
    for name in after.keys().filter(|name| !before.contains_key(*name)) {
        section.set(name.as_str(), Mapping::new_flow());
    }
    for name in before.keys().filter(|name| !after.contains_key(*name)) {
        section.remove(name.as_str());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let source = format!("# header\nschema: 1\n{body}theme: 'night' # presentation\n");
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
