//! Action rows in the tag catalog and on concrete nodes.

use std::collections::{BTreeSet, HashSet};

use ardent_core::actions::{ActionParameter, DELETE_NODE_DESCRIPTION};
use ardent_core::tags::{self, ActionDeclaration, ActionVerb, TagDefinitions};

use super::{ActionOwner, Contents, Field, Items, property};
use crate::instance_actions::{self, InspectorAction};

struct Grant<'a> {
    verb: ActionVerb,
    target: &'a str,
    granted_by: &'a [String],
    instance: Option<&'a InspectorAction>,
}

impl<'a> Grant<'a> {
    fn declared(action: &'a ActionDeclaration, instance: Option<&'a InspectorAction>) -> Self {
        Self {
            verb: action.verb,
            target: &action.target,
            granted_by: &action.granted_by,
            instance,
        }
    }

    fn instance(action: &'a InspectorAction) -> Option<Self> {
        if let Some(declaration) = &action.declaration {
            return Some(Self::declared(declaration, Some(action)));
        }
        // A saved restriction can outlive the project tag that granted the choice.
        let (name, target) = action.key.split_once(' ').unwrap_or((&action.key, ""));
        let verb = match name {
            "set-property" => ActionVerb::SetProperty,
            "create-node" => ActionVerb::CreateNode,
            "delete-node" => ActionVerb::DeleteNode,
            "set-contents" => ActionVerb::SetContents,
            _ => return None,
        };
        Some(Self {
            verb,
            target,
            granted_by: &[],
            instance: Some(action),
        })
    }

    fn enabled(&self) -> bool {
        self.instance.is_none_or(|a| a.enabled)
    }

    fn details(&self) -> Vec<Field> {
        let mut fields = vec![
            enabled(self.enabled(), self.instance),
            grantors(self.granted_by.to_vec()),
            arguments(
                self.verb,
                self.instance
                    .map_or(&[], |a| a.signature.arguments.as_slice()),
            ),
        ];
        if let Some(action) = self.instance {
            fields.push(scalar("node-path", &action.node_path, None));
            if !action.supported && action.can_change_enabled {
                fields.push(scalar(
                    "availability",
                    "Clearing the override leaves this action unavailable on this node.",
                    None,
                ));
            }
        }
        fields
    }

    fn choice(&self, label: &str) -> Field {
        let (declaration, contents) = match self.verb {
            ActionVerb::SetProperty => (
                Some(self.target.to_owned()),
                Contents::Fields(self.details()),
            ),
            _ => (
                None,
                Contents::AllowedType(self.target.to_owned(), self.details()),
            ),
        };
        let id = self.instance.map_or_else(
            || self.target.into(),
            |a| format!("{} on {}", self.target, a.node_path),
        );
        let label = match self.instance.and_then(|a| a.label.split_once(" on ")) {
            Some((_, path)) => format!("{label} on {path}"),
            None => label.into(),
        };
        (id, property("", label), declaration, contents)
    }
}

pub(super) fn instances<'a>(
    owner: ActionOwner,
    actions: impl Iterator<Item = &'a InspectorAction>,
    definitions: &TagDefinitions,
) -> Vec<Field> {
    rows(
        owner,
        actions.filter_map(Grant::instance).collect(),
        &[],
        definitions,
    )
}

pub(super) fn declarations(
    owner: ActionOwner,
    actions: &[ActionDeclaration],
    definitions: &TagDefinitions,
) -> Vec<Field> {
    rows(
        owner,
        actions.iter().map(|a| Grant::declared(a, None)).collect(),
        &[ActionVerb::SetProperty, ActionVerb::CreateNode],
        definitions,
    )
}

fn rows(
    owner: ActionOwner,
    grants: Vec<Grant<'_>>,
    declared_groups: &[ActionVerb],
    definitions: &TagDefinitions,
) -> Vec<Field> {
    let mut rows = Vec::new();
    let mut grouped = HashSet::new();
    for grant in &grants {
        match grant.verb {
            ActionVerb::SetContents | ActionVerb::DeleteNode => {
                rows.push(standalone(&owner, grant, definitions))
            }
            verb if grouped.insert(verb) => rows.push(group(&owner, verb, &grants, definitions)),
            _ => {}
        }
    }
    for &verb in declared_groups {
        if grouped.insert(verb) {
            rows.push(group(&owner, verb, &[], definitions));
        }
    }
    rows
}

fn group(
    owner: &ActionOwner,
    verb: ActionVerb,
    grants: &[Grant<'_>],
    definitions: &TagDefinitions,
) -> Field {
    let (name, list, description) = if verb == ActionVerb::SetProperty {
        (
            "set-property",
            "allowed-properties",
            "Sets a source property on a node.",
        )
    } else {
        (
            "create-node",
            "allowed-types",
            "Creates a child under a node.",
        )
    };
    let choices: Vec<_> = grants.iter().filter(|g| g.verb == verb).collect();
    let mut tags = Vec::new();
    for tag in choices.iter().flat_map(|g| g.granted_by) {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    let mut fields = root_fields(name, description, definitions);
    fields.push(enabled(choices.iter().any(|g| g.enabled()), None));
    fields.push(grantors(tags));
    // Subsequent create arguments depend on the selected child type.
    fields.push(arguments(verb, &[]));
    let keys: BTreeSet<_> = choices.iter().map(|g| g.target).collect();
    let labels = tags::label_suffixes(keys.into_iter().map(|key| {
        let label = if verb == ActionVerb::SetProperty {
            key.rsplit('.').next().unwrap_or(key)
        } else {
            key
        };
        (key, label)
    }));
    let choices: Vec<_> = choices.iter().map(|g| g.choice(labels[g.target])).collect();
    let labels = choices
        .iter()
        .map(|f| f.1.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    fields.push((
        list.into(),
        property(list, labels),
        Some(format!("action.{list}")),
        if choices.is_empty() {
            Contents::Scalar
        } else {
            Contents::Fields(choices)
        },
    ));
    (
        name.into(),
        property("", format!("@{name}")),
        None,
        Contents::Action(owner.clone(), fields),
    )
}

fn standalone(owner: &ActionOwner, grant: &Grant<'_>, definitions: &TagDefinitions) -> Field {
    let (name, description) = match grant.verb {
        ActionVerb::SetContents => (
            "set-contents",
            "Replaces the editable contents of the selected node.",
        ),
        _ => ("delete-node", DELETE_NODE_DESCRIPTION),
    };
    let mut fields = root_fields(name, description, definitions);
    fields.extend(grant.details());
    if grant.verb == ActionVerb::SetContents && !grant.target.is_empty() {
        fields.push((
            "target-type".into(),
            property("target-type", grant.target.into()),
            None,
            Contents::Tag(grant.target.into(), None),
        ));
        if let Some(editor) = grant
            .instance
            .and_then(|a| a.signature.editor)
            .or_else(|| definitions.edit_action(grant.target).map(|a| a.editor))
        {
            fields.push(scalar("editor", editor.as_str(), None));
        }
    }
    let label = grant.instance.map_or(name, |a| a.label.as_str());
    let mut key = format!("{name} {}", grant.target);
    if let Some(instance) = grant.instance {
        key.push_str(" on ");
        key.push_str(&instance.node_path);
    }
    (
        key,
        property("", format!("@{label}")),
        None,
        Contents::Action(owner.clone(), fields),
    )
}

fn root_fields(name: &str, description: &str, definitions: &TagDefinitions) -> Vec<Field> {
    vec![
        (
            "type".into(),
            property("type", "action".into()),
            Some("root.type".into()),
            Contents::Tag("action".into(), None),
        ),
        scalar("name", name, Some("root.name")),
        (
            "tags".into(),
            property("tags", String::new()),
            Some("root.tags".into()),
            Contents::List(Items::Tags(None), vec![]),
        ),
        scalar("description", description, Some("root.description")),
        scalar(
            "show-when-empty",
            &definitions.show_when_empty("action").to_string(),
            Some("root.show-when-empty"),
        ),
    ]
}

fn enabled(value: bool, instance: Option<&InspectorAction>) -> Field {
    let contents = instance
        .filter(|a| a.can_change_enabled)
        .map_or(Contents::Scalar, |a| Contents::ActionEnabled {
            key: a.key.clone(),
            node_path: a.node_path.clone(),
        });
    (
        "enabled".into(),
        property("enabled", value.to_string()),
        Some("action.enabled".into()),
        contents,
    )
}

fn grantors(tags: Vec<String>) -> Field {
    (
        "granted-by".into(),
        property("granted-by", tags.join(", ")),
        Some("action.granted-by".into()),
        Contents::List(Items::Tags(None), tags),
    )
}

fn scalar(name: &str, value: &str, key: Option<&str>) -> Field {
    (
        name.into(),
        property(name, value.into()),
        key.map(str::to_owned),
        Contents::Scalar,
    )
}

fn arguments(verb: ActionVerb, parameters: &[ActionParameter]) -> Field {
    let defaults: &[&str] = match verb {
        ActionVerb::SetProperty => &["property", "value"],
        ActionVerb::CreateNode => &["child-type"],
        ActionVerb::SetContents => &["value"],
        ActionVerb::DeleteNode => &[],
    };
    let arguments: Vec<_> = if parameters.is_empty() {
        defaults
            .iter()
            .map(|&name| (name, name.to_owned()))
            .collect()
    } else {
        parameters
            .iter()
            .map(|arg| (arg.name.as_str(), instance_actions::parameter_label(arg)))
            .collect()
    };
    let names = arguments
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ");
    let entries: Vec<Field> = arguments
        .into_iter()
        .enumerate()
        .map(|(index, (name, label))| {
            (
                format!("{index}/{name}"),
                property("", label),
                None,
                Contents::Scalar,
            )
        })
        .collect();
    (
        "arguments".into(),
        property("arguments", names),
        Some("action.arguments".into()),
        if entries.is_empty() {
            Contents::Scalar
        } else {
            Contents::Fields(entries)
        },
    )
}
