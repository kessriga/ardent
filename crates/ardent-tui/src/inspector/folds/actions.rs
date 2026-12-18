//! Action rows in the tag catalog and on concrete nodes.

use std::collections::{BTreeSet, HashSet};

use ardent_core::actions::{ActionId, ActionParameter, SiblingPlacement};
use ardent_core::tags::{self, ActionDeclaration, ActionVerb, TagDefinitions};

use super::{ActionOwner, Contents, Field, Items, instance_fields, property};
use crate::instance_actions::InspectorAction;

const ACTION_ARGUMENTS: &str = "system.action.arguments";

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
            "unset-value" => ActionVerb::UnsetValue,
            "restore-value" => ActionVerb::RestoreValue,
            "delete-property" => ActionVerb::DeleteProperty,
            "append-list-item" => ActionVerb::AppendListItem,
            "add-property" => ActionVerb::AddProperty,
            "set-property" => ActionVerb::SetProperty,
            "create-node" => ActionVerb::CreateNode,
            "move-node" => ActionVerb::MoveNode,
            "delete-node" => ActionVerb::DeleteNode,
            _ if ActionId::is_workspace_id(name) && target.is_empty() => ActionVerb::Workspace,
            _ => return None,
        };
        let target = if verb == ActionVerb::Workspace {
            name
        } else {
            target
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
            .and_then(|action| action.arguments.get(1))
            .cloned()
            .unwrap_or_else(|| ActionParameter::property_value(None));
        value.resolve_property(self.target, definitions);
        arguments(vec![argument(&value, None, definitions)], ACTION_ARGUMENTS)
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
    verbs: &[ActionVerb],
    definitions: &TagDefinitions,
) -> Vec<Field> {
    rows(
        owner,
        actions.filter_map(Grant::instance).collect(),
        verbs,
        definitions,
    )
}

pub(super) fn declarations(
    tag: &str,
    actions: &[ActionDeclaration],
    definitions: &TagDefinitions,
) -> Vec<Field> {
    rows(
        ActionOwner::Tag(tag.into()),
        actions.iter().map(|a| Grant::declared(a, None)).collect(),
        &definitions.action_verbs(tag, &[]).unwrap_or_default(),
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
    let mut seen = HashSet::new();
    for verb in declared_groups
        .iter()
        .copied()
        .chain(grants.iter().map(|g| g.verb))
    {
        if !seen.insert(verb) {
            continue;
        }
        match verb {
            ActionVerb::SetProperty | ActionVerb::CreateNode => {
                rows.push(group(&owner, verb, &grants, definitions));
            }
            ActionVerb::UnsetValue
            | ActionVerb::RestoreValue
            | ActionVerb::DeleteProperty
            | ActionVerb::AppendListItem
            | ActionVerb::AddProperty
            | ActionVerb::DeleteNode
            | ActionVerb::Workspace
            | ActionVerb::MoveNode => {
                rows.extend(
                    grants
                        .iter()
                        .filter(|g| g.verb == verb)
                        .map(|g| standalone(&owner, g, definitions)),
                );
            }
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
    let action = definitions.action_metadata(verb, name);
    let mut fields = action_values(name, &action);
    fields.extend(preconditions(owner, name, definitions));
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
        .filter(|g| seen.insert((g.target, g.instance.map(|action| &action.node_path))))
        .map(|g| g.choice(labels[g.target], definitions))
        .collect();
    if let Some(selector) =
        ActionParameter::selector(verb, choices.iter().map(|g| g.target.to_owned()))
    {
        let mut entries = vec![argument(&selector, Some(references), definitions)];
        if verb == ActionVerb::SetProperty {
            entries.push(argument(
                &ActionParameter::property_value(None),
                None,
                definitions,
            ));
        }
        fields.push(arguments(entries, ACTION_ARGUMENTS));
    }
    (
        name.into(),
        property("", format!("@{name}")),
        None,
        Contents::Action(
            owner.clone(),
            instance_fields(definitions, action.prototype, fields),
            action.summary.to_owned(),
        ),
    )
}

fn standalone(owner: &ActionOwner, grant: &Grant<'_>, definitions: &TagDefinitions) -> Field {
    let name = match grant.verb {
        ActionVerb::UnsetValue => "unset-value",
        ActionVerb::RestoreValue => "restore-value",
        ActionVerb::DeleteProperty => "delete-property",
        ActionVerb::AppendListItem => "append-list-item",
        ActionVerb::AddProperty => "add-property",
        ActionVerb::Workspace => grant.target,
        ActionVerb::MoveNode => "move-node",
        _ => "delete-node",
    };
    let action = definitions.action_metadata(grant.verb, name);
    let mut fields = action_values(name, &action);
    fields.extend(preconditions(owner, name, definitions));
    if grant.verb == ActionVerb::AddProperty
        && let ActionOwner::Tag(tag) = owner
    {
        fields.push(enabled(!definitions.is_final(tag), None));
        fields.push(grantors(grant.granted_by.to_vec()));
    } else {
        fields.extend(grant.details());
    }
    let inputs = match (grant.verb, grant.instance) {
        (ActionVerb::Workspace, Some(instance))
            if instance.supported || !instance.arguments.is_empty() =>
        {
            parameter_list(&instance.arguments, definitions, ACTION_ARGUMENTS)
        }
        (ActionVerb::Workspace, _) => parameter_list(
            &definitions
                .parameters(action.prototype, ACTION_ARGUMENTS)
                .unwrap_or_default(),
            definitions,
            ACTION_ARGUMENTS,
        ),
        (ActionVerb::MoveNode, _) => parameter_list(
            &SiblingPlacement::parameters(),
            definitions,
            ACTION_ARGUMENTS,
        ),
        _ => arguments(Vec::new(), ACTION_ARGUMENTS),
    };
    fields.push(inputs);
    let label = grant.instance.map_or(name, |a| a.label.as_str());
    let mut key = if grant.target.is_empty() || grant.verb == ActionVerb::Workspace {
        name.to_owned()
    } else {
        format!("{name} {}", grant.target)
    };
    if let Some(instance) = grant.instance {
        key.push_str(" on ");
        key.push_str(&instance.node_path);
    }
    (
        key,
        property("", format!("@{label}")),
        None,
        Contents::Action(
            owner.clone(),
            instance_fields(definitions, action.prototype, fields),
            action.summary.to_owned(),
        ),
    )
}

fn preconditions(owner: &ActionOwner, name: &str, definitions: &TagDefinitions) -> Option<Field> {
    let (base, tags) = match owner {
        ActionOwner::Tag(tag) => (tag, &[][..]),
        ActionOwner::Instance {
            tag, prototypes, ..
        } => prototypes.split_first().unwrap_or((tag, &[])),
    };
    super::rule_field(definitions, base, tags, Some(name))
}

fn action_values(name: &str, action: &tags::ActionMetadata<'_>) -> Vec<Field> {
    let mut fields = vec![scalar("name", name, Some("system.root.name"))];
    if let Some(description) = action.description {
        fields.push(scalar(
            "description",
            description,
            Some("system.root.description"),
        ));
    }
    if let Some(call) = &action.call {
        fields.push(scalar("call", call.call(), Some("system.action.call")));
    }
    fields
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
        Some("system.action.enabled".into()),
        contents,
    )
}

fn grantors(tags: Vec<String>) -> Field {
    (
        "granted-by".into(),
        property("granted-by", tags.join(", ")),
        Some("system.action.granted-by".into()),
        Contents::List(Items::Tags, tags),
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
    let labels = crate::render::list_items(entries.iter().map(|f| &f.1.value));
    let mut field = scalar(name, &labels, declaration);
    if !entries.is_empty() {
        field.3 = Contents::Fields(entries);
    }
    field
}

pub(super) fn parameter_list(
    parameters: &[ActionParameter],
    definitions: &TagDefinitions,
    key: &str,
) -> Field {
    arguments(
        parameters
            .iter()
            .map(|parameter| argument(parameter, None, definitions))
            .collect(),
        key,
    )
}

fn arguments(entries: Vec<Field>, key: &str) -> Field {
    let names = entries
        .iter()
        .map(|f| f.0.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut field = list("arguments", Some(key), entries);
    field.1.value = names;
    field
}

fn argument(
    arg: &ActionParameter,
    references: Option<Vec<Field>>,
    definitions: &TagDefinitions,
) -> Field {
    let mut fields = vec![scalar("name", &arg.name, Some("system.root.name"))];
    if let Some(description) = &arg.description {
        fields.push(scalar(
            "description",
            description,
            Some("system.root.description"),
        ));
    }
    fields.push(scalar(
        "required",
        &arg.required.to_string(),
        Some("system.argument.required"),
    ));
    let mut value_type = scalar(
        "type",
        arg.value_type.type_name(),
        Some("system.argument.type"),
    );
    value_type.3 = super::type_contents(&arg.value_type.into(), None);
    fields.push(value_type);
    if let Some(constraint) = &arg.constraint {
        fields.push(scalar("constraint", constraint, None));
    }
    if let Some(references) = references {
        fields.push(list(
            "allowed-values",
            Some("system.argument.allowed-values"),
            references,
        ));
    } else if let Some(values) = &arg.allowed_values {
        fields.push(list(
            "allowed-values",
            Some("system.argument.allowed-values"),
            values
                .iter()
                .filter_map(|v| {
                    let value = arg.value_type.choice_kind().display(v)?;
                    let contents = if arg.value_type.choice_kind() == tags::ValueType::Tag {
                        Contents::Tag(value.clone())
                    } else {
                        Contents::Scalar
                    };
                    Some((value.clone(), property("", value), None, contents))
                })
                .collect(),
        ));
    }
    (
        arg.name.clone(),
        property("", arg.name.clone()),
        None,
        Contents::Argument(
            arg.name.clone(),
            instance_fields(definitions, "system.argument", fields),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::view::FieldValue;

    #[test]
    fn inspect_inherited_action_arguments_in_invocation_order() -> Result<(), String> {
        use ardent_core::tags::{FormatTag, MemberDefinition, ValueType};

        let mut definitions = TagDefinitions::default();
        let contract = FormatTag {
            type_tag: Some("system.action".into()),
            is_node: false,
            arguments: Some(
                [
                    (
                        "scope".to_owned(),
                        MemberDefinition::Type(ValueType::String),
                    ),
                    (
                        "limit".to_owned(),
                        MemberDefinition::Type(ValueType::Integer),
                    ),
                ]
                .into_iter()
                .collect(),
            ),
            ..Default::default()
        };
        let command = FormatTag {
            type_tag: Some("library.command".into()),
            is_node: false,
            ..Default::default()
        };
        definitions.resolve_formats(
            [
                ("library.command".into(), contract),
                ("plugin.command".into(), command),
            ]
            .into(),
            Default::default(),
        )?;
        let owner = "plugin.command";
        let fields = super::super::tag_fields(
            owner,
            definitions.inspect_tag(owner).ok_or("missing command")?,
            &definitions,
        );
        let args = fields
            .iter()
            .find(|f| f.2.as_deref() == Some("system.action.arguments"))
            .ok_or("missing arguments")?;
        assert_eq!(args.1.value, "scope, limit");
        let Contents::Fields(inputs) = &args.3 else {
            return Err("unexpandable arguments".into());
        };
        for (input, (name, kind)) in inputs
            .iter()
            .zip([("scope", "String"), ("limit", "Integer")])
        {
            let Contents::Argument(id, details) = &input.3 else {
                return Err("uninspectable argument".into());
            };
            assert_eq!(id, name);
            assert!(
                details
                    .iter()
                    .any(|f| f.2.as_deref() == Some("system.argument.type") && f.1.value == kind)
            );
        }
        Ok(())
    }

    #[test]
    fn list_argument_choices_keep_empty_strings_and_commas_distinct() {
        let mut parameter = ActionParameter::required("labels", None);
        parameter.value_type = tags::ValueType::StringList;
        parameter.allowed_values = Some(vec![
            FieldValue::Text(String::new()),
            FieldValue::Text("one,two".into()),
        ]);
        let Contents::Argument(_, fields) =
            argument(&parameter, None, &TagDefinitions::default()).3
        else {
            unreachable!()
        };
        let choices = fields
            .iter()
            .find(|f| f.2.as_deref() == Some("system.argument.allowed-values"))
            .expect("allowed choices");
        assert_eq!(choices.1.value, r#""", "one,two""#);
        assert!(matches!(&choices.3, Contents::Fields(items) if items.len() == 2));
    }
}
