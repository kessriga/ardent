//! Lay out the concrete node's values by contributor without putting dividers in the cursor model.

use std::collections::{BTreeMap, BTreeSet};

use ardent_core::tags::TagDefinitions;

use super::{Contents, Field, NodeGroups, Projection, Row, actions, property};
use crate::Document;
use crate::instance_actions::InstanceActions;

impl<'a> Projection<'a, '_> {
    pub(super) fn sections(&mut self, node: usize) {
        let doc = &self.page.document;
        let groups = NodeGroups::new(self.page, node);
        let properties = self.page.properties(node);
        let mut remaining: BTreeSet<_> = (0..properties.len()).collect();
        let root_rows = (0..properties.len()).filter(|&i| {
            doc.declarations.get(&(node, i)).is_none_or(|key| {
                key.rsplit_once('.')
                    .is_some_and(|(owner, _)| owner == "root")
            })
        });
        for i in root_rows {
            remaining.remove(&i);
            self.concrete_property(node, i, &groups);
        }
        let type_tag = &doc.outline.nodes[node].type_tag;
        let routes = std::iter::once(type_tag.as_str()).chain(
            doc.tags
                .get(&node)
                .into_iter()
                .flatten()
                .map(|(tag, _)| tag.as_str()),
        );
        let offers = self.page.instance_actions(node);
        let mut seen = BTreeSet::new();
        let child_owners: BTreeMap<_, _> = groups
            .tags
            .iter()
            .flat_map(|(tag, group)| group.children.iter().map(move |&i| (i, tag.as_str())))
            .collect();
        let mut children_by_tag = BTreeMap::<_, Vec<usize>>::new();
        for child in self.page.tree.direct_children(node) {
            let owner = child_owners.get(&child).copied().unwrap_or(type_tag);
            children_by_tag.entry(owner).or_default().push(child);
        }
        let mut list_index = properties.len();
        for tag in routes.filter(|tag| seen.insert(*tag)) {
            let start = self.rows.len();
            let group = groups.tags.get(tag);
            for &i in group.into_iter().flat_map(|g| &g.values) {
                if remaining.remove(&i) {
                    self.concrete_property(node, i, &groups);
                }
            }
            let children = children_by_tag.remove(tag).unwrap_or_default();
            if !children.is_empty() || group.is_some_and(|g| g.declares_children) {
                self.field(
                    list_index,
                    &[],
                    children_field(doc, tag, children),
                    None,
                    &mut Vec::new(),
                );
                list_index += 1;
            }
            let declares_actions = group.is_some_and(|g| g.declares_actions);
            if let Some(field) = action_list(
                tag,
                tag == type_tag,
                declares_actions,
                &offers,
                &doc.tag_definitions,
            ) {
                self.field(list_index, &[], field, None, &mut Vec::new());
                list_index += 1;
            }
            if tag != "root"
                && let Some(row) = self.rows.get_mut(start)
            {
                row.section = Some(format!("#{tag}"));
            }
        }
        let mut external = BTreeMap::<String, Vec<usize>>::new();
        for i in remaining {
            let key = &doc.declarations[&(node, i)];
            let source = external_source(key, &properties[i].name);
            external.entry(source).or_default().push(i);
        }
        for (source, values) in external {
            let start = self.rows.len();
            for index in values {
                self.concrete_property(node, index, &groups);
            }
            self.rows[start].section = Some(source);
        }
    }

    fn concrete_property(&mut self, node: usize, index: usize, groups: &NodeGroups) {
        let property = &self.page.properties(node)[index];
        let row = Row::from_node(&self.page.document, index, node, index, property, &[]);
        self.append(row, Some(groups), &mut Vec::new());
    }
}

fn external_source(key: &str, name: &str) -> String {
    if let Some(view) = key.strip_prefix("@view.") {
        let provider = view
            .strip_suffix(name)
            .and_then(|s| s.strip_suffix('.'))
            .and_then(|s| s.split_once('.'))
            .map_or(view, |(_, provider)| provider);
        format!("View {provider}")
    } else if key.starts_with("@computed.") || key.contains(".@computed.") {
        "Computed".into()
    } else {
        key.rsplit_once('.').map_or_else(
            || "Other properties".into(),
            |(owner, _)| format!("#{owner}"),
        )
    }
}

fn children_field(doc: &Document, tag: &str, children: Vec<usize>) -> Field {
    let labels = children
        .iter()
        .map(|&i| doc.outline.nodes[i].label.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let contents = if children.is_empty() {
        Contents::Scalar
    } else {
        Contents::Children(children)
    };
    (
        format!("@children/{tag}"),
        property("children", labels),
        None,
        contents,
    )
}

pub(super) fn action_list(
    tag: &str,
    is_type: bool,
    declared: bool,
    offers: &InstanceActions<'_>,
    definitions: &TagDefinitions,
) -> Option<Field> {
    let (summary, contents) = match offers {
        InstanceActions::Loading if declared => ("Loading…".into(), Contents::Scalar),
        InstanceActions::Failed(error) if is_type || declared => {
            ((*error).to_owned(), Contents::Scalar)
        }
        InstanceActions::Ready(actions) => {
            let fields: Vec<_> = actions
                .iter()
                .filter(|action| action.owner == tag)
                .map(|action| actions::instance(action, definitions))
                .collect();
            if fields.is_empty() && !declared {
                return None;
            }
            let summary = fields
                .iter()
                .map(|(_, p, _, _)| p.value.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let contents = if fields.is_empty() {
                Contents::Scalar
            } else {
                Contents::Fields(fields)
            };
            (summary, contents)
        }
        _ => return None,
    };
    Some((
        format!("@actions/{tag}"),
        property("actions", summary),
        None,
        contents,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance_actions::{InspectorAction, Signature};
    use ardent_core::tags::{ActionDeclaration, ActionVerb};

    #[test]
    fn actual_action_signatures_fold_under_their_contributing_tag() {
        let actions = [
            InspectorAction {
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::SetProperty,
                    target: "rust.fn.return-type".into(),
                    granted_by: vec!["rust.fn".into()],
                }),
                owner: "rust.fn".into(),
                key: "set-property rust.fn.return-type".into(),
                node_path: "example.rs/#reset".into(),
                enabled: true,
                supported: true,
                can_change_enabled: true,
                label: "set-property return-type".into(),
                signature: Signature {
                    arguments: vec!["value (required text): type".into()],
                    ..Signature::default()
                },
            },
            InspectorAction {
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::SetProperty,
                    target: "rust.vis-item.visibility".into(),
                    granted_by: vec!["rust.vis-item".into(), "project-grant".into()],
                }),
                owner: "rust.vis-item".into(),
                key: "set-property rust.vis-item.visibility".into(),
                node_path: "example.rs/#reset".into(),
                enabled: false,
                supported: false,
                can_change_enabled: false,
                label: "set-property visibility".into(),
                signature: Signature::default(),
            },
            InspectorAction {
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::CreateNode,
                    target: "comment".into(),
                    granted_by: vec!["review".into()],
                }),
                owner: "review".into(),
                key: "create-node comment".into(),
                node_path: "example.rs/#reset".into(),
                enabled: false,
                supported: false,
                can_change_enabled: false,
                label: "create-node comment".into(),
                signature: Signature::default(),
            },
        ];
        let offers = InstanceActions::Ready(&actions);
        fn fields(contents: &Contents) -> Option<&[Field]> {
            match contents {
                Contents::Fields(fields) => Some(fields),
                _ => None,
            }
        }
        let definitions = TagDefinitions::default();
        for action in &actions {
            let (_, summary, _, contents) =
                action_list(&action.owner, true, true, &offers, &definitions)
                    .expect("offered action");
            assert_eq!(summary.value, action.label);
            let list = fields(&contents).expect("expandable actions");
            assert_eq!(list.len(), 1);
            let (_, label, _, signature) = &list[0];
            assert_eq!(label.value, action.label);
            let arguments = fields(signature).expect("expandable signature");
            assert_eq!(arguments[0].1.value, action.enabled.to_string());
            assert_eq!(
                matches!(arguments[0].3, Contents::ActionEnabled { .. }),
                action.can_change_enabled
            );
            let grant = action.declaration.as_ref().expect("grant");
            assert_eq!(arguments[1].1.value, grant.target);
            assert_eq!(arguments[2].1.name, "granted-by");
            assert_eq!(arguments[2].1.value, grant.granted_by.join(", "));
            assert_eq!(arguments[3].1.name, "arguments");
            if action.supported {
                assert_eq!(arguments[3].1.value, "value (required text): type");
            } else {
                let (_, _, _, catalog) = actions::declared(grant, &definitions, None);
                let catalog = fields(&catalog).expect("catalog signature");
                assert_eq!(arguments[3].1.value, catalog[3].1.value);
                if grant.verb == ActionVerb::SetProperty {
                    assert_eq!(arguments[3].1.value, "value (required text)");
                    assert!(
                        matches!(&arguments[1].3, Contents::Declaration(target) if target == &grant.target)
                    );
                }
            }
        }
        let (_, empty, _, contents) = action_list(
            "rust.fn",
            true,
            true,
            &InstanceActions::Ready(&[]),
            &definitions,
        )
        .expect("declared but no offers");
        assert!(empty.value.is_empty());
        assert!(matches!(contents, Contents::Scalar));
    }
}
