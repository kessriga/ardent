//! Lay out inherited properties under the first direct type or tag that supplies them.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::tags::{ActionVerb, TagDefinitions};

use super::{Contents, Field, Projection, Row, actions, property};
use crate::Document;
use crate::instance_actions::InstanceActions;

/// A declaration appears under the first direct prototype that supplies it.
pub(super) struct DirectGroups {
    tags: Vec<String>,
    properties: BTreeMap<String, String>,
}

impl DirectGroups {
    pub(super) fn new(schema: &TagDefinitions, kind: Option<&str>, tags: &[String]) -> Self {
        let mut direct = Vec::new();
        let mut properties = BTreeMap::new();
        for tag in kind.into_iter().chain(tags.iter().map(String::as_str)) {
            if direct.iter().any(|id| id == tag) {
                continue;
            }
            direct.push(tag.to_owned());
            for key in schema.property_keys(tag, &[]).unwrap_or_default() {
                if key.rsplit_once('.').is_some_and(|(owner, _)| owner == tag) {
                    properties.insert(key, tag.to_owned());
                } else {
                    properties.entry(key).or_insert_with(|| tag.to_owned());
                }
            }
        }
        Self {
            tags: direct,
            properties,
        }
    }

    fn source(&self, key: &str, name: &str, own: &str) -> String {
        if key
            .rsplit_once('.')
            .is_some_and(|(owner, _)| owner == "system.root")
        {
            return "#system.root".into();
        }
        if let Some(group) = self.properties.get(key) {
            return format!("#{group}");
        }
        if key.starts_with('@') {
            return external_source(key, name, own);
        }
        match key.rsplit_once('.') {
            Some((tag, _)) if self.tags.iter().any(|id| id == tag) => format!("#{tag}"),
            _ => own.to_owned(),
        }
    }
}

impl<'a> Projection<'a, '_> {
    pub(super) fn group_rows(
        &mut self,
        start: usize,
        path: &[String],
        entity: &str,
        own: &str,
        direct: &DirectGroups,
    ) {
        let mut order: Vec<String> = direct.tags.iter().map(|tag| format!("#{tag}")).collect();
        let mut groups = BTreeMap::<String, Vec<Row<'a>>>::new();
        let mut source = String::new();
        for row in self.rows.drain(start..) {
            if row.path.len() == path.len() + 1 {
                source = if let Some(tag) = row.path.last().and_then(|id| {
                    id.strip_prefix("@children/")
                        .or_else(|| id.strip_prefix("@actions/"))
                }) {
                    format!("#{tag}")
                } else if let Some(key) = &row.declaration {
                    direct.source(key, &row.property.name, own)
                } else {
                    own.to_owned()
                };
                if !order.contains(&source) {
                    order.push(source.clone());
                }
            }
            groups.entry(source.clone()).or_default().push(row);
        }
        // Unqualified rows belong to the inspected entity and follow its ancestors.
        order.sort_by_key(|name| {
            if name == "#system.root" {
                0
            } else if name == own {
                2
            } else {
                1
            }
        });
        if !groups.contains_key("#system.root") {
            order.retain(|label| label != "#system.root");
        }
        for (i, label) in order.into_iter().enumerate() {
            if i != 0 && path.is_empty() {
                let key = if label.is_empty() { "entity" } else { &label };
                let header = vec![format!("@group/{key}")];
                let folded = self.folds.group_folded(&header);
                self.rows.push(Row {
                    root: usize::MAX,
                    path: header,
                    section: Some(if label.is_empty() {
                        entity.to_owned()
                    } else {
                        label.clone()
                    }),
                    property: Cow::Owned(property("", String::new())),
                    ordinary_list: None,
                    declaration: None,
                    contents: Contents::Scalar,
                    node_property: None,
                    tag_leaf: false,
                });
                if folded {
                    continue;
                }
            }
            if let Some(rows) = groups.remove(&label) {
                self.rows.extend(rows);
            }
        }
    }

    pub(super) fn sections(&mut self, node: usize, outer_root: Option<usize>, path: &[String]) {
        let doc = &self.page.document;
        let item = &doc.outline.nodes[node];
        let schema = &doc.tag_definitions;
        let properties = self.page.properties(node);
        let assigned = doc.tags.get(&node).map(Vec::as_slice).unwrap_or_default();
        let direct = DirectGroups::new(schema, Some(&item.type_tag), assigned);
        let start = self.rows.len();
        for (i, field) in properties.iter().enumerate() {
            let row = Row::from_node(doc, outer_root.unwrap_or(i), node, i, field, path);
            self.append(row, &mut Vec::new());
        }
        let mut index = properties.len();
        let offers = self.page.instance_actions(node);
        let mut claimed = BTreeSet::new();
        let mut named = None;
        for tag in &direct.tags {
            if let Ok(children) = schema.required_children(tag, &[]) {
                let mut indices = Vec::new();
                let mut has_children = false;
                for child in children.into_iter().filter(|name| claimed.insert(*name)) {
                    has_children = true;
                    let named = named.get_or_insert_with(|| {
                        doc.outline
                            .named_children(node, self.page.tree.direct_children(node))
                    });
                    indices.extend(named.get(child).into_iter().flatten().copied());
                }
                if has_children {
                    indices.sort_unstable();
                    self.field(
                        outer_root.unwrap_or(index),
                        path,
                        children_field(doc, tag, indices),
                        &mut Vec::new(),
                    );
                    index += 1;
                }
            }
            let is_type = tag == &item.type_tag;
            let declared = schema.action_declarations(tag, &[]).is_ok_and(|actions| {
                actions.iter().any(|a| {
                    (!self.page.source_only
                        || matches!(a.verb, ActionVerb::SetProperty | ActionVerb::SetContents))
                        && (is_type
                            || a.granted_by.iter().any(|owner| {
                                !matches!(
                                    owner.as_str(),
                                    "system.root" | "system.node" | "system.tag"
                                )
                            }))
                })
            });
            if let Some(field) = action_list(
                &item.path,
                tag,
                is_type && !self.page.source_only,
                declared,
                &offers,
                schema,
            ) {
                self.field(outer_root.unwrap_or(index), path, field, &mut Vec::new());
                index += 1;
            }
        }
        if claimed.is_empty()
            && let Some(tag) = direct.properties.get("system.tag.children")
        {
            self.field(
                outer_root.unwrap_or(index),
                path,
                children_field(doc, tag, Vec::new()),
                &mut Vec::new(),
            );
        }
        self.group_rows(start, path, &item.label, "", &direct);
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
    } else if key.starts_with("@node/") || key.starts_with("@self:") {
        entity.into()
    } else if key.starts_with("@computed.") {
        "Computed".into()
    } else {
        key.rsplit_once('.')
            .map_or_else(|| entity.into(), |(owner, _)| format!("#{owner}"))
    }
}

fn children_field(doc: &Document, tag: &str, children: Vec<usize>) -> Field {
    let labels = crate::render::list_items(children.iter().map(|&i| &doc.outline.nodes[i].label));
    let contents = if children.is_empty() {
        Contents::Scalar
    } else {
        Contents::Children(children)
    };
    (
        format!("@children/{tag}"),
        property("children", labels),
        Some("system.tag.children".into()),
        contents,
    )
}

pub(super) fn action_list(
    node: &str,
    tag: &str,
    include_declared_groups: bool,
    declared: bool,
    offers: &InstanceActions<'_>,
    definitions: &TagDefinitions,
) -> Option<Field> {
    let (summary, contents) = match offers {
        InstanceActions::Loading(None) if declared => ("Loading…".into(), Contents::LiteralText),
        InstanceActions::Failed if include_declared_groups || declared => {
            ("Unavailable".to_owned(), Contents::LiteralText)
        }
        InstanceActions::Ready(actions) | InstanceActions::Loading(Some(actions)) => {
            let verbs = if include_declared_groups {
                definitions.action_verbs(tag, &[]).unwrap_or_default()
            } else {
                Vec::new()
            };
            let fields = actions::instances(
                super::ActionOwner::Instance {
                    node: node.into(),
                    tag: tag.into(),
                },
                actions
                    .iter()
                    .filter(|action| action.contributors.iter().any(|id| id == tag)),
                &verbs,
                definitions,
            );
            if fields.is_empty() && !declared {
                return None;
            }
            let summary = crate::render::list_items(fields.iter().map(|(_, p, _, _)| &p.value));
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
        Some("system.tag.actions".into()),
        contents,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instance_actions::{InspectorAction, Signature};
    use ardent_core::actions::ActionParameter;
    use ardent_core::tags::{ActionDeclaration, ActionVerb};

    #[test]
    fn action_lookup_statuses_have_no_expandable_items() -> std::io::Result<()> {
        let doc = crate::tests::editing_document("")?;
        for offers in [InstanceActions::Loading(None), InstanceActions::Failed] {
            let (_, _, declaration, contents) = action_list(
                "system.node",
                "system.root",
                true,
                true,
                &offers,
                &doc.tag_definitions,
            )
            .expect("action lookup status");
            assert!(
                super::super::lists::ordinary_kind(&doc, declaration.as_deref(), &contents)
                    .is_none()
            );
        }
        Ok(())
    }

    fn description(field: &super::super::Field) -> &str {
        let Contents::Argument(_, fields) = &field.3 else {
            unreachable!()
        };
        &fields
            .iter()
            .find(|f| f.2.as_deref() == Some("system.root.description"))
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
                .map(|tag| {
                    (
                        tag.into(),
                        ardent_core::tags::FormatTag {
                            is_node: tag == "rust.fn",
                            ..Default::default()
                        },
                    )
                })
                .into(),
        );
        for action in &actions {
            let grant = action.declaration.as_ref().expect("grant");
            let (_, summary, _, contents) = action_list(
                &action.node_path,
                &action.contributors[0],
                action.contributors[0] == "rust.fn",
                true,
                &offers,
                &definitions,
            )
            .expect("offered action");
            let Contents::Fields(rows) = contents else {
                return Err("expected action list".into());
            };
            let verb = if grant.verb == ActionVerb::SetProperty {
                "@set-property"
            } else {
                "@create-node"
            };
            let selected = rows
                .iter()
                .find(|f| f.1.value == verb)
                .expect("offered action");
            assert!(summary.value.split(", ").any(|name| name == verb));
            let Contents::Action(_, fields) = &selected.3 else {
                return Err("expected action".into());
            };
            let arguments = fields
                .iter()
                .find(|f| f.2.as_deref() == Some("system.action.arguments"))
                .expect("arguments");
            let Contents::Fields(inputs) = &arguments.3 else {
                return Err("expected inputs".into());
            };
            let Contents::Argument(_, selector) = &inputs[0].3 else {
                return Err("expected selector".into());
            };
            let choices = selector
                .iter()
                .find(|f| f.2.as_deref() == Some("system.argument.allowed-values"))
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
            assert!(fields.iter().all(|f| f.0 != "offered"));
            let arguments = details
                .iter()
                .find(|f| f.2.as_deref() == Some("system.action.arguments"));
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
        assert!(
            empty.value.contains("@set-property") && empty.value.contains("@create-node"),
            "{}",
            empty.value
        );
        let Contents::Fields(groups) = contents else {
            return Err("expected inherited selectors".into());
        };
        for verb in ["@set-property", "@create-node"] {
            let group = groups
                .iter()
                .find(|f| f.1.value == verb)
                .expect("inherited action");
            let Contents::Action(_, fields) = &group.3 else {
                return Err("expected selector action".into());
            };
            assert!(
                fields
                    .iter()
                    .any(|f| f.0 == "system.action.enabled" && f.1.value == "false")
            );
            assert!(
                fields
                    .iter()
                    .any(|f| f.0 == "system.action.granted-by" && f.1.value.is_empty())
            );
        }
        Ok(())
    }
}
