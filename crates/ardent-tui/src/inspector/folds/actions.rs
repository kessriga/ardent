//! Action rows in the tag catalog and on concrete nodes.

use std::collections::{BTreeSet, HashSet};

use ardent_core::actions::{ActionParameter, SiblingPlacement};
use ardent_core::tags::{self, ActionDeclaration, ActionVerb, TagDefinitions};

use super::{ActionOwner, Contents, Field, Items, property};
use crate::instance_actions::InspectorAction;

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
            "move-node" => ActionVerb::MoveNode,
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
        ];
        if let Some(action) = self.instance {
            fields.push((
                "node-path".into(),
                property("node-path", action.node_path.clone()),
                None,
                Contents::NodePath,
            ));
            if let Some(reason) = &action.rejection {
                fields.push(scalar("availability", reason, None));
            } else if !action.supported && action.can_change_enabled {
                fields.push(scalar(
                    "availability",
                    "Clearing the override leaves this action unavailable on this node.",
                    None,
                ));
            }
        }
        fields
    }

    fn value_argument(&self, definitions: &TagDefinitions) -> Field {
        let mut value = self
            .instance
            .and_then(|action| action.signature.arguments.get(1))
            .cloned()
            .unwrap_or_else(|| ActionParameter::property_value(None));
        value.resolve_property(self.target, definitions);
        arguments(vec![argument(&value, None)])
    }

    fn choice(&self, label: &str, definitions: &TagDefinitions) -> Field {
        let (declaration, contents) = match self.verb {
            ActionVerb::SetProperty => {
                let mut details = self.details();
                details.push(self.value_argument(definitions));
                (Some(self.target.to_owned()), Contents::Fields(details))
            }
            _ => (
                None,
                Contents::AllowedType(self.target.to_owned(), self.details()),
            ),
        };
        let id = self.instance.map_or_else(
            || self.target.into(),
            |a| format!("{} on {}", self.target, a.node_path),
        );
        (id, property("", label.to_owned()), declaration, contents)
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
            ActionVerb::SetContents | ActionVerb::DeleteNode | ActionVerb::MoveNode => {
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
    let name = if verb == ActionVerb::SetProperty {
        "set-property"
    } else {
        "create-node"
    };
    let choices: Vec<_> = grants.iter().filter(|g| g.verb == verb).collect();
    let mut tags = Vec::new();
    for tag in choices.iter().flat_map(|g| g.granted_by) {
        if !tags.contains(tag) {
            tags.push(tag.clone());
        }
    }
    let mut fields = root_fields(name, verb.description(), definitions);
    fields.push(enabled(choices.iter().any(|g| g.enabled()), None));
    fields.push(grantors(tags));
    let keys: BTreeSet<_> = choices.iter().map(|g| g.target).collect();
    let labels = tags::label_suffixes(keys.into_iter().map(|key| {
        let label = if verb == ActionVerb::SetProperty {
            key.rsplit('.').next().unwrap_or(key)
        } else {
            key
        };
        (key, label)
    }));
    let mut seen = HashSet::new();
    let references: Vec<_> = choices
        .iter()
        .filter(|g| seen.insert(g.target))
        .map(|g| g.choice(labels[g.target], definitions))
        .collect();
    if let Some(selector) =
        ActionParameter::selector(verb, choices.iter().map(|g| g.target.to_owned()))
    {
        let mut entries = vec![argument(&selector, Some(references))];
        if verb == ActionVerb::SetProperty {
            entries.push(argument(&ActionParameter::property_value(None), None));
        }
        fields.push(arguments(entries));
    }
    let offers: Vec<_> = choices
        .iter()
        .filter_map(|grant| {
            let action = grant.instance?;
            let mut details = grant.details();
            let reference = match grant.verb {
                ActionVerb::SetProperty => Contents::Declaration(grant.target.into()),
                _ => Contents::AllowedType(grant.target.into(), Vec::new()),
            };
            details.push((
                "declaration".into(),
                property("declaration", grant.target.into()),
                (grant.verb == ActionVerb::SetProperty).then(|| grant.target.into()),
                reference,
            ));
            if grant.verb == ActionVerb::SetProperty {
                details.push(grant.value_argument(definitions));
            }
            Some((
                format!("{} on {}", grant.target, action.node_path),
                property("", action.label.clone()),
                None,
                Contents::Fields(details),
            ))
        })
        .collect();
    fields.push(list("offered", Some("action.offered"), offers));
    (
        name.into(),
        property("", format!("@{name}")),
        None,
        Contents::Action(owner.clone(), fields),
    )
}

fn standalone(owner: &ActionOwner, grant: &Grant<'_>, definitions: &TagDefinitions) -> Field {
    let name = match grant.verb {
        ActionVerb::SetContents => "set-contents",
        ActionVerb::MoveNode => "move-node",
        _ => "delete-node",
    };
    let mut fields = root_fields(name, grant.verb.description(), definitions);
    fields.extend(grant.details());
    let inputs = match grant.verb {
        ActionVerb::MoveNode => SiblingPlacement::parameters()
            .iter()
            .map(|parameter| argument(parameter, None))
            .collect(),
        ActionVerb::SetContents => {
            vec![argument(&ActionParameter::required("value", None), None)]
        }
        _ => Vec::new(),
    };
    fields.push(arguments(inputs));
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
    let offers = match grant.instance {
        Some(action) if grant.verb == ActionVerb::MoveNode => action
            .signature
            .placements
            .iter()
            .map(|placement| {
                let label = format!("{} {}", placement.direction.as_str(), placement.sibling);
                (label.clone(), property("", label), None, Contents::Scalar)
            })
            .collect(),
        Some(action) => vec![(
            action.node_path.clone(),
            property("", action.label.clone()),
            None,
            Contents::Fields(grant.details()),
        )],
        None => Vec::new(),
    };
    fields.push(list("offered", Some("action.offered"), offers));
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

fn list(name: &str, declaration: Option<&str>, entries: Vec<Field>) -> Field {
    let labels = entries
        .iter()
        .map(|f| f.1.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut field = scalar(name, &labels, declaration);
    if !entries.is_empty() {
        field.3 = Contents::Fields(entries);
    }
    field
}

fn arguments(entries: Vec<Field>) -> Field {
    let names = entries
        .iter()
        .map(|f| f.0.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut field = list("arguments", Some("action.arguments"), entries);
    field.1.value = names;
    field
}

fn argument(arg: &ActionParameter, references: Option<Vec<Field>>) -> Field {
    let mut fields = vec![
        (
            "type".into(),
            property("type", "argument".into()),
            Some("root.type".into()),
            Contents::Tag("argument".into(), None),
        ),
        scalar("name", &arg.name, Some("root.name")),
    ];
    if let Some(description) = &arg.description {
        fields.push(scalar("description", description, Some("root.description")));
    }
    fields.push(scalar(
        "required",
        &arg.required.to_string(),
        Some("argument.required"),
    ));
    fields.push(scalar(
        "value-type",
        &format!("{:?}", arg.value_type),
        Some("argument.value-type"),
    ));
    if let Some(constraint) = &arg.constraint {
        fields.push(scalar("constraint", constraint, None));
    }
    if let Some(references) = references {
        fields.push(list(
            "allowed-values",
            Some("argument.allowed-values"),
            references,
        ));
    } else if let Some(values) = &arg.allowed_values {
        fields.push(list(
            "allowed-values",
            Some("argument.allowed-values"),
            values
                .iter()
                .filter_map(|v| {
                    let value = arg.value_type.display(v)?;
                    Some((value.clone(), property("", value), None, Contents::Scalar))
                })
                .collect(),
        ));
    }
    (
        arg.name.clone(),
        property("", arg.name.clone()),
        None,
        Contents::Argument(arg.name.clone(), fields),
    )
}
