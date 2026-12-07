//! Edit targets for declared view properties that have no stored value yet.
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::outline::Node;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::view::ViewEntry;
use ardent_format::ViewPlugin;

#[derive(Default)]
pub(crate) struct UnsetFields {
    fields: BTreeMap<String, (String, String)>,
    entries: BTreeMap<String, BTreeMap<usize, Option<Entry>>>,
}

struct Entry {
    id: String,
    fields: BTreeSet<String>,
    empty: BTreeSet<String>,
}

impl UnsetFields {
    pub(super) fn provider(&mut self, plugin: &ViewPlugin) {
        for (tag, declaration) in plugin.tag_definitions() {
            for member in declaration.properties.keys() {
                let key = format!("{tag}.{member}");
                if let Some(field) = plugin.writable_property(&key) {
                    self.entries.entry(plugin.name.clone()).or_default();
                    self.fields
                        .insert(key, (plugin.name.clone(), field.to_owned()));
                }
            }
        }
    }

    pub(super) fn entry(&mut self, plugin: &str, index: usize, entry: &ViewEntry, valid: bool) {
        let Some(nodes) = self.entries.get_mut(plugin) else {
            return;
        };
        nodes
            .entry(index)
            .and_modify(|candidate| *candidate = None)
            .or_insert_with(|| {
                Some(Entry {
                    id: entry.id.as_ref().filter(|_| valid)?.clone(),
                    fields: entry.fields.keys().cloned().collect(),
                    empty: entry.owned_empty.clone(),
                })
            });
    }

    pub(crate) fn owns_empty(&self, node: usize, key: &str) -> bool {
        self.fields
            .get(key)
            .and_then(|(plugin, _)| self.entries.get(plugin)?.get(&node)?.as_ref())
            .is_some_and(|entry| entry.empty.contains(key))
    }

    pub(crate) fn target(
        &self,
        key: &str,
        index: usize,
        item: &Node,
        file: &str,
    ) -> Option<EditTarget> {
        let (plugin, field) = self.fields.get(key)?;
        let entry = match self.entries.get(plugin).and_then(|nodes| nodes.get(&index)) {
            Some(candidate) => {
                let unique = candidate.as_ref()?;
                if unique.fields.contains(field) {
                    return None;
                }
                unique.id.clone()
            }
            None => String::new(),
        };
        Some(EditTarget {
            kind: EditKind::UnsetStored {
                declaration: key.into(),
                fingerprint: item.fingerprint.clone(),
            },
            plugin: plugin.clone(),
            file: file.into(),
            node: item.path.clone(),
            field: field.clone(),
            row_name: key.rsplit_once('.')?.1.into(),
            entry,
            original: String::new(),
        })
    }
}
