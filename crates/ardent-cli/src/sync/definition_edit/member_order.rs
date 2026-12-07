//! Preserve declaration order when shared YAML mappings are materialized during an edit.
use std::collections::BTreeMap;
use std::io;

use ardent_core::tags::Members;
use ardent_core::yaml;
use serde::Deserialize;
use yaml_edit::Document;

use super::mapping_at;

pub(super) type Orders = BTreeMap<(String, String), Vec<String>>;

pub(super) fn read(text: &str) -> io::Result<Orders> {
    #[derive(Deserialize)]
    struct Decl {
        #[serde(default)]
        properties: Members,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "kebab-case")]
    struct Sections {
        #[serde(default)]
        tag_definitions: BTreeMap<String, Decl>,
        #[serde(default)]
        tag_extensions: BTreeMap<String, Decl>,
    }
    let sections: Sections = yaml::read_project_record(text).map_err(io::Error::other)?;
    let mut orders = BTreeMap::new();
    for (group, tags) in [
        ("tag-definitions", sections.tag_definitions),
        ("tag-extensions", sections.tag_extensions),
    ] {
        for (tag, decl) in tags {
            if !decl.properties.is_empty() {
                orders.insert(
                    (group.to_owned(), tag),
                    decl.properties.keys().cloned().collect(),
                );
            }
        }
    }
    Ok(orders)
}

pub(super) fn restore(doc: &Document, expected: &Orders) -> io::Result<()> {
    let actual = read(&doc.to_string())?;
    for ((section, owner), order) in expected {
        if actual.get(&(section.clone(), owner.clone())) != Some(order) {
            let (mapping, _) = mapping_at(doc, section, [owner.as_str(), "properties"])?;
            mapping.reorder_fields(order.iter().map(String::as_str));
        }
    }
    if read(&doc.to_string())? != *expected {
        return Err(io::Error::other(
            "Editing the project would change property order",
        ));
    }
    Ok(())
}
