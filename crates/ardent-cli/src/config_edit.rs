//! Preserve independent configuration values when editing YAML anchors and aliases.
use yaml_edit::anchor_resolution::DocumentResolvedExt;
use yaml_edit::{AsYaml, Document, Mapping, YamlNode, YamlValue};

/// Keep the current schema header when saving a project configuration, preserving other uses of its old value.
pub(crate) fn set_project_schema(doc: &Document) -> Result<(), String> {
    let schema = doc
        .get_resolved("schema")
        .map_err(|error| error.to_string())?
        .ok_or("missing project schema")?;
    let current = i64::from(ardent_core::config::SCHEMA);
    if schema != YamlValue::from(current) {
        let root = doc.as_mapping().ok_or("expected a project mapping")?;
        detach_aliases(doc, &root, "schema", || Ok(schema))?;
        root.set("schema", current);
    }
    Ok(())
}

/// Give a shared section and its readers independent values before changing its entries.
pub(crate) fn detach_aliases(
    doc: &Document,
    root: &Mapping,
    key: &str,
    resolved: impl FnOnce() -> Result<YamlValue, String>,
) -> Result<(), String> {
    detach_value_aliases(doc, root.get(key), resolved)
}

pub(crate) fn detach_value_aliases(
    doc: &Document,
    section: Option<YamlNode>,
    resolved: impl FnOnce() -> Result<YamlValue, String>,
) -> Result<(), String> {
    let Some(section) = section else {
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
        let value = resolved()?;
        for entry in entries {
            entry.set_value(&value, true);
        }
        for (sequence, index) in items {
            sequence.set(index, &value);
        }
    }
    Ok(())
}
