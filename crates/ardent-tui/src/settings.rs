//! Group the nodes of a settings file by provider while preserving their YAML paths and source ranges.

use std::collections::BTreeMap;
use std::io;

use ardent_core::outline::{self, Node};
use ardent_core::tags;

use crate::{Document, Page, tree::Tree};

const GROUP_PREFIX: &str = "\0settings-group/";

pub(super) fn is_group(path: &str) -> bool {
    path.starts_with(GROUP_PREFIX)
}

impl Page {
    pub(super) fn settings(document: Document) -> io::Result<Self> {
        let mut page = Self::new(document)?;
        let document = &mut page.document;
        let mut order = ProviderOrder::default();
        order.rows.push((0, None));
        let system = order.group(document, "system", "system");
        let mut plugins = BTreeMap::<String, Vec<(String, usize)>>::new();
        for index in page.tree.direct_children(0) {
            let section = document.outline.nodes[index].name();
            if matches!(section, "formats" | "views") {
                for entry in page.tree.direct_children(index) {
                    let name = document.outline.nodes[entry].name();
                    plugins
                        .entry(name.into())
                        .or_default()
                        .push((section.into(), entry));
                }
            } else {
                order.branch(&page.tree, index, system);
            }
        }
        for (name, roles) in plugins {
            if let [(_, entry)] = roles.as_slice() {
                document.hidden_empty_nodes.remove(entry);
                order.branch(&page.tree, *entry, 0);
            } else {
                let group = order.group(document, &format!("plugin/{name}"), &name);
                for (role, entry) in roles {
                    document.names.insert(entry, role);
                    document.hidden_empty_nodes.remove(&entry);
                    order.branch(&page.tree, entry, group);
                }
            }
        }
        let nodes = &document.outline.nodes;
        let parents = order.rows.iter().map(|&(index, parent)| {
            let path = parent
                .map(|parent| nodes[parent].path.as_str())
                .or_else(|| outline::parent_path(&nodes[index].path));
            (index, path)
        });
        page.tree = page
            .tree
            .grouped(&document.outline, &document.hidden_empty_nodes, parents)?;
        Ok(page)
    }
}

/// A parent override reparents the root of a source branch. Its descendants retain their original parents.
#[derive(Default)]
struct ProviderOrder {
    rows: Vec<(usize, Option<usize>)>,
}

impl ProviderOrder {
    fn group(&mut self, document: &mut Document, id: &str, label: &str) -> usize {
        let index = document.outline.nodes.len();
        document.outline.nodes.push(Node {
            path: format!("{GROUP_PREFIX}{id}"),
            label: label.to_owned(),
            kind: "group".into(),
            named_sibling: None,
            type_tag: tags::NODE.into(),
            range: 0..0,
            fingerprint: String::new(),
        });
        self.rows.push((index, Some(0)));
        index
    }

    fn branch(&mut self, tree: &Tree, node: usize, parent: usize) {
        self.rows.push((node, Some(parent)));
        self.rows
            .extend((node + 1..tree.subtree_end(node)).map(|child| (child, None)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{keymap::Action, tests::scanned_document};
    use ardent_core::outline::ScannedNode;

    fn entry(name: &str, children: Vec<ScannedNode>) -> ScannedNode {
        ScannedNode {
            kind: "entry".into(),
            declared_name: true,
            label: name.into(),
            range: 0..0,
            label_ranges: Vec::new(),
            children,
        }
    }

    fn settings(views: Vec<ScannedNode>) -> io::Result<Page> {
        let mut entries = Vec::new();
        let mut source = String::new();
        if !views.is_empty() {
            entries.push(entry("views", views));
            source.push_str("views: {tools: {}}\n");
        }
        source.push_str("formats:\n  tools:\n    port: 80\n  yaml: {}\nschema: 1\n");
        let mut port = entry("port", Vec::new());
        let offset = source.find("port: 80").expect("fixture contains port");
        port.range = offset..offset + "port: 80".len();
        let formats = entry(
            "formats",
            vec![entry("tools", vec![port]), entry("yaml", Vec::new())],
        );
        entries.extend([formats, entry("schema", Vec::new())]);
        Page::settings(scanned_document("yaml", "config.yaml", source, &entries))
    }

    #[test]
    fn provider_navigation_keeps_source_identity_and_restores_selection_across_role_changes()
    -> io::Result<()> {
        let mut page = settings(Vec::new())?;
        let labels = |page: &Page| {
            page.tree
                .visible()
                .map(|node| page.document.node_label(node).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(labels(&page), ["system", "tools", "yaml"]);
        assert_eq!(page.tree.siblings(page.tree.selected, None).next(), None);
        page.tree.navigate(Action::FirstChild);
        assert_eq!(
            page.document.outline.nodes[page.tree.selected].path,
            "config.yaml#schema"
        );
        page.tree.navigate(Action::Next);
        page.tree.navigate(Action::FirstChild);
        let port = "config.yaml#formats/tools/port";
        assert_eq!(
            page.tree
                .siblings(page.tree.selected, None)
                .collect::<Vec<_>>(),
            [false]
        );
        let node = &page.document.outline.nodes[page.tree.selected];
        assert_eq!(node.path, port);
        assert_eq!(&page.document.bytes[node.range.clone()], b"port: 80");
        page.tree.navigate(Action::ToggleProperties);

        let mut refreshed = settings(vec![entry("tools", Vec::new())])?;
        refreshed.restore(page);
        let selected = refreshed.tree.selected;
        assert_eq!(refreshed.document.outline.nodes[selected].path, port);
        assert!(refreshed.tree.properties_open(selected));
        assert!(refreshed.tree.visible().any(|index| index == selected));
        assert_eq!(
            labels(&refreshed),
            [
                "system", "schema", "tools", "views", "formats", "port", "yaml"
            ]
        );

        refreshed.tree.navigate(Action::Parent);
        let package = refreshed.tree.selected;
        assert_eq!(
            refreshed.document.outline.nodes[package].path,
            "config.yaml#formats/tools"
        );
        assert_eq!(
            refreshed
                .document
                .outline
                .named_children(package, refreshed.tree.direct_children(package))["port"],
            [selected]
        );
        refreshed.tree.navigate(Action::PreviousSibling);
        assert_eq!(
            refreshed.document.outline.nodes[refreshed.tree.selected].path,
            "config.yaml#views/tools"
        );
        Ok(())
    }
}
