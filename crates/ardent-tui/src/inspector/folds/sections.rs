//! Lay out the concrete node's values by contributor without putting dividers in the cursor model.

use std::collections::{BTreeMap, BTreeSet};

use ardent_core::tags::TagDefinitions;

use super::{Contents, Field, NodeGroups, Projection, Row, actions, property};
use crate::Document;
use crate::instance_actions::InstanceActions;

impl<'a> Projection<'a, '_> {
    /// Group the focused entity's properties while keeping each expanded subtree in its own order.
    pub(super) fn group_inspection(&mut self, entity: &str) {
        let mut groups = Vec::<(String, Vec<Row<'a>>)>::new();
        let mut indices = BTreeMap::new();
        let mut current = 0;
        for row in self.rows.drain(..) {
            if row.path.len() == 1 {
                let source = row.declaration.as_deref().map_or_else(
                    || entity.to_owned(),
                    |key| external_source(key, &row.property.name, entity),
                );
                current = *indices.entry(source.clone()).or_insert_with(|| {
                    groups.push((source, Vec::new()));
                    groups.len() - 1
                });
            }
            groups[current].1.push(row);
        }
        groups.sort_by_key(|(label, _)| {
            if label == "#root" {
                0
            } else if label == entity {
                2
            } else {
                1
            }
        });
        for (index, (label, mut fields)) in groups.into_iter().enumerate() {
            if index > 0 {
                fields[0].section = Some(label);
            }
            self.rows.extend(fields);
        }
    }

    pub(super) fn sections(&mut self, node: usize) {
        let doc = &self.page.document;
        let groups = NodeGroups::new(self.page, node);
        let properties = self.page.properties(node);
        let mut remaining: BTreeSet<_> = (0..properties.len()).collect();
        for i in 0..properties.len() {
            if doc.declarations.get(&(node, i)).is_some_and(|key| {
                key.rsplit_once('.')
                    .is_some_and(|(owner, _)| owner == "root")
            }) {
                remaining.remove(&i);
                self.concrete_property(node, i, &groups);
            }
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
                &doc.outline.nodes[node].path,
                tag,
                tag == type_tag,
                declares_actions,
                &offers,
                &doc.tag_definitions,
            ) {
                self.field(list_index, &[], field, None, &mut Vec::new());
                list_index += 1;
            }
            if start > 0
                && tag != "root"
                && let Some(row) = self.rows.get_mut(start)
            {
                row.section = Some(format!("#{tag}"));
            }
        }
        let label = &doc.outline.nodes[node].label;
        let mut external = BTreeMap::<String, Vec<usize>>::new();
        let mut own = Vec::new();
        for i in remaining {
            match doc.declarations.get(&(node, i)) {
                Some(key) if !key.starts_with("@node/") => {
                    let source = external_source(key, &properties[i].name, label);
                    external.entry(source).or_default().push(i);
                }
                _ => own.push(i),
            }
        }
        let own = (!own.is_empty()).then(|| (label.clone(), own));
        for (source, values) in external.into_iter().chain(own) {
            let start = self.rows.len();
            for index in values {
                self.concrete_property(node, index, &groups);
            }
            if start > 0 {
                self.rows[start].section = Some(source);
            }
        }
    }

    fn concrete_property(&mut self, node: usize, index: usize, groups: &NodeGroups) {
        let property = &self.page.properties(node)[index];
        let row = Row::from_node(&self.page.document, index, node, index, property, &[]);
        self.append(row, Some(groups), &mut Vec::new());
    }
}

fn external_source(key: &str, name: &str, entity: &str) -> String {
    if let Some(view) = key.strip_prefix("@view.") {
        let provider = view
            .strip_suffix(name)
            .and_then(|s| s.strip_suffix('.'))
            .and_then(|s| s.split_once('.'))
            .map_or(view, |(_, provider)| provider);
        format!("View {provider}")
    } else if key.starts_with("@node/") {
        entity.into()
    } else if key.starts_with("@computed.") {
        "Computed".into()
    } else {
        key.rsplit_once('.')
            .map_or_else(|| entity.into(), |(owner, _)| format!("#{owner}"))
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
    node: &str,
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
            let fields = actions::instances(
                super::ActionOwner::Instance {
                    node: node.into(),
                    tag: tag.into(),
                },
                actions
                    .iter()
                    .filter(|action| action.contributors.iter().any(|id| id == tag)),
                definitions,
            );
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
    use ardent_core::actions::ActionParameter;
    use ardent_core::tags::{ActionDeclaration, ActionVerb};

    fn description(field: &super::super::Field) -> &str {
        let Contents::Argument(_, fields) = &field.3 else {
            unreachable!()
        };
        &fields
            .iter()
            .find(|f| f.0 == "description")
            .expect("description")
            .1
            .value
    }

    #[test]
    fn actual_action_signatures_fold_under_their_contributing_tag() -> Result<(), String> {
        let actions = [
            InspectorAction {
                rejection: None,
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::SetProperty,
                    target: "rust.fn.return-type".into(),
                    granted_by: vec!["rust.fn".into()],
                }),
                contributors: vec!["rust.fn".into()],
                key: "set-property rust.fn.return-type".into(),
                node_path: "example.rs/#reset".into(),
                enabled: true,
                supported: true,
                can_change_enabled: true,
                label: "set-property return-type".into(),
                signature: Signature {
                    arguments: vec![
                        ActionParameter::required("property", None),
                        ActionParameter::property_value(Some("type".into())),
                    ],
                    ..Signature::default()
                },
            },
            InspectorAction {
                rejection: None,
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::SetProperty,
                    target: "rust.vis-item.visibility".into(),
                    granted_by: vec!["rust.vis-item".into(), "project-grant".into()],
                }),
                contributors: vec!["rust.vis-item".into()],
                key: "set-property rust.vis-item.visibility".into(),
                node_path: "example.rs/#reset".into(),
                enabled: false,
                supported: false,
                can_change_enabled: false,
                label: "set-property visibility".into(),
                signature: Signature::default(),
            },
            InspectorAction {
                rejection: None,
                declaration: Some(ActionDeclaration {
                    verb: ActionVerb::CreateNode,
                    target: "comment".into(),
                    granted_by: vec!["review".into()],
                }),
                contributors: vec!["review".into()],
                key: "create-node comment".into(),
                node_path: "example.rs/#reset".into(),
                enabled: false,
                supported: false,
                can_change_enabled: false,
                label: "create-node comment".into(),
                signature: Signature {
                    arguments: vec![ActionParameter::required(
                        "child-type",
                        Some("comment".into()),
                    )],
                    ..Signature::default()
                },
            },
        ];
        let offers = InstanceActions::Ready(&actions);
        let mut definitions = ardent_core::config::Config::browse_settings(
            "schema: 1
tag-extensions:
  rust.fn: {properties: {return-type: {value-type: string, description: Return type}}}
  rust.vis-item: {properties: {visibility: {value-type: string, description: Visibility modifier}}}
formats: {rust: {}}",
        )
        .map_err(|e| e.to_string())?
        .tag_definitions;
        definitions.extend_format_metadata(
            ["rust.fn", "rust.vis-item"]
                .map(|tag| (tag.into(), ardent_core::tags::FormatTag::default()))
                .into(),
        );
        for action in &actions {
            let grant = action.declaration.as_ref().expect("grant");
            let (_, summary, _, contents) = action_list(
                &action.node_path,
                &action.contributors[0],
                true,
                true,
                &offers,
                &definitions,
            )
            .expect("offered action");
            let Contents::Fields(rows) = contents else {
                return Err("expected action list".into());
            };
            assert_eq!(rows.len(), 1);
            assert_eq!(summary.value, rows[0].1.value);
            let Contents::Action(_, fields) = &rows[0].3 else {
                return Err("expected action".into());
            };
            let arguments = fields
                .iter()
                .find(|f| f.0 == "arguments")
                .expect("arguments");
            let Contents::Fields(inputs) = &arguments.3 else {
                return Err("expected inputs".into());
            };
            let Contents::Argument(_, selector) = &inputs[0].3 else {
                return Err("expected selector".into());
            };
            let choices = selector
                .iter()
                .find(|f| f.0 == "allowed-values")
                .expect("choices");
            let Contents::Fields(entries) = &choices.3 else {
                return Err("expected allowed list".into());
            };
            let [choice] = entries.as_slice() else {
                return Err("expected one choice".into());
            };
            let details = match &choice.3 {
                Contents::Fields(fields) => {
                    assert_eq!(choice.2.as_deref(), Some(grant.target.as_str()));
                    fields
                }
                Contents::AllowedType(target, fields) => {
                    assert_eq!(target, &grant.target);
                    fields
                }
                _ => return Err("expected inspectable choice".into()),
            };
            assert!(details.iter().all(|field| field.0 != "signature"));
            if grant.verb == ActionVerb::SetProperty {
                let group_value = inputs.iter().find(|f| f.0 == "value").expect("value");
                assert_eq!(
                    description(group_value),
                    "The new value of the selected property."
                );
            }
            let offers = fields.iter().find(|f| f.0 == "offered").expect("offered");
            assert_eq!(offers.2.as_deref(), Some("action.offered"));
            let Contents::Fields(offers) = &offers.3 else {
                return Err("expected offers".into());
            };
            let Contents::Fields(offer) = &offers[0].3 else {
                return Err("expected offer".into());
            };
            for fields in [offer, details] {
                let arguments = fields.iter().find(|f| f.0 == "arguments");
                if grant.verb == ActionVerb::SetProperty {
                    let Contents::Fields(inputs) = &arguments.expect("arguments").3 else {
                        return Err("expected concrete arguments".into());
                    };
                    let definition = definitions
                        .property_definition(&grant.target)
                        .expect("declaration");
                    assert_eq!(
                        description(&inputs[0]),
                        definition.description.expect("description")
                    );
                } else {
                    assert!(arguments.is_none());
                }
            }
            assert_eq!(details[0].1.value, action.enabled.to_string());
            assert_eq!(
                matches!(details[0].3, Contents::ActionEnabled { .. }),
                action.can_change_enabled
            );
            assert_eq!(details[1].1.value, grant.granted_by.join(", "));
            assert!(
                details
                    .iter()
                    .any(|f| f.1.name == "node-path" && f.1.value == action.node_path)
            );
        }
        let (_, empty, _, contents) = action_list(
            "example.rs",
            "rust.fn",
            true,
            true,
            &InstanceActions::Ready(&[]),
            &definitions,
        )
        .expect("declared but no offers");
        assert!(empty.value.is_empty());
        assert!(matches!(contents, Contents::Scalar));
        Ok(())
    }
}
