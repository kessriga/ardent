//! Assign the values of one concrete node to its type, then its additional tags in assignment order.
use std::collections::{BTreeMap, BTreeSet};

use crate::Page;

#[derive(Clone, Copy)]
enum Header {
    Type(usize),
    Assigned(usize),
}

pub(super) struct Group {
    header: Header,
    pub values: Vec<usize>,
    pub children: Vec<usize>,
    pub declares_children: bool,
    pub declares_actions: bool,
}

pub(super) struct NodeGroups {
    pub tags: BTreeMap<String, Group>,
}

impl NodeGroups {
    pub fn owner_path(
        &self,
        path: &mut Vec<String>,
        includes: impl Fn(&Group) -> bool,
    ) -> Option<usize> {
        let (tag, group) = self.tags.iter().find(|(_, group)| includes(group))?;
        Some(match group.header {
            Header::Type(row) => {
                path.push("root.type".into());
                row
            }
            Header::Assigned(row) => {
                path.push("root.tags".into());
                path.push(tag.clone());
                row
            }
        })
    }

    pub fn new(page: &Page, node: usize) -> Self {
        let doc = &page.document;
        let fields = page.properties(node);
        let mut type_tag = None;
        let mut tags_row = None;
        for (index, field) in fields.iter().enumerate() {
            match doc.declarations.get(&(node, index)).map(String::as_str) {
                Some("root.type") => type_tag = Some((field.value.as_str(), Header::Type(index))),
                Some("root.tags") => tags_row = Some(index),
                _ => {}
            }
        }
        let assigned = tags_row.into_iter().flat_map(|row| {
            doc.tags
                .get(&node)
                .into_iter()
                .flatten()
                .map(move |(id, _)| (id.as_str(), Header::Assigned(row)))
        });
        let mut members = BTreeMap::new();
        let mut actions = std::collections::HashSet::new();
        let mut claimed = BTreeSet::new();
        let mut named_children = None;
        let mut tags = BTreeMap::new();
        for (tag, header) in type_tag.into_iter().chain(assigned) {
            let group = tags.entry(tag.to_owned()).or_insert_with(|| Group {
                header,
                values: Vec::new(),
                children: Vec::new(),
                declares_children: false,
                declares_actions: false,
            });
            if matches!(header, Header::Type(_)) {
                for key in ["root.description", "root.show-when-empty"] {
                    members.insert(key.to_owned(), tag);
                }
            }
            if let Some(definition) = doc.tag_definitions.inspect_tag(tag) {
                for action in definition.actions {
                    if actions.insert((action.verb, action.target)) {
                        group.declares_actions = true;
                    }
                }
                for key in definition.properties {
                    members.entry(key).or_insert(tag);
                }
                for name in definition.children {
                    if claimed.insert(name.clone()) {
                        group.declares_children = true;
                        let children = named_children.get_or_insert_with(|| {
                            doc.outline
                                .named_children(node, page.tree.direct_children(node))
                        });
                        if let Some(indices) = children.get(name.as_str()) {
                            group.children.extend(indices);
                        }
                    }
                }
            }
        }
        for index in 0..fields.len() {
            let Some(key) = doc.declarations.get(&(node, index)) else {
                continue;
            };
            // Legacy source providers qualify a supplied row with the type even without a member declaration.
            let owner = members.get(key).copied().or_else(|| {
                type_tag.map(|(id, _)| id).filter(|id| {
                    key.strip_prefix(*id)
                        .is_some_and(|local| local.starts_with('.'))
                })
            });
            if !matches!(key.as_str(), "root.type" | "root.tags")
                && let Some(group) = owner.and_then(|owner| tags.get_mut(owner))
            {
                group.values.push(index);
            }
        }
        Self { tags }
    }
}
