//! An action instance inherits its declaration and specializes it for the selected source node.

use ardent_core::tags::{ActionDeclaration, ActionVerb, TagDefinitions};

use super::{Contents, Field, Items, property};
use crate::instance_actions::InspectorAction;

pub(super) fn instance(action: &InspectorAction, definitions: &TagDefinitions) -> Field {
    if let Some(grant) = &action.declaration {
        return declared(grant, definitions, Some(action));
    }
    let mut fields = vec![enabled_field(Some(action))];
    fields.extend(action.signature.lines().map(|arg| scalar(&arg, "", &arg)));
    append_availability(action, &mut fields);
    instance_field(action, fields)
}

fn instance_field(action: &InspectorAction, fields: Vec<Field>) -> Field {
    let key = match &action.declaration {
        Some(declaration) if declaration.verb == ActionVerb::SetContents => {
            format!("{} {}", action.key, declaration.target)
        }
        _ => action.key.clone(),
    };
    (
        format!("{key} on {}", action.node_path),
        property("", action.label.clone()),
        None,
        Contents::Fields(fields),
    )
}

fn scalar(id: &str, name: &str, value: &str) -> Field {
    (
        id.into(),
        property(name, value.into()),
        None,
        Contents::Scalar,
    )
}

fn enabled_field(instance: Option<&InspectorAction>) -> Field {
    let enabled = instance.is_none_or(|action| action.enabled);
    let contents =
        instance
            .filter(|action| action.can_change_enabled)
            .map_or(Contents::Scalar, |action| Contents::ActionEnabled {
                key: action.key.clone(),
                node_path: action.node_path.clone(),
            });
    (
        "enabled".into(),
        property("enabled", enabled.to_string()),
        Some("action.enabled".into()),
        contents,
    )
}

fn append_availability(action: &InspectorAction, fields: &mut Vec<Field>) {
    if !action.supported && action.can_change_enabled {
        fields.push(scalar(
            "availability",
            "availability",
            "Clearing the override leaves this action unavailable on this node.",
        ));
    }
}

pub(super) fn declared(
    action: &ActionDeclaration,
    definitions: &TagDefinitions,
    instance: Option<&InspectorAction>,
) -> Field {
    let (label, target_name, target_contents) = match action.verb {
        ActionVerb::DeleteNode => ("delete-node".into(), "scope", Contents::Scalar),
        ActionVerb::SetProperty => {
            let name = action.target.rsplit('.').next().unwrap_or(&action.target);
            (
                format!("set-property {name}"),
                "property",
                Contents::Declaration(action.target.clone()),
            )
        }
        ActionVerb::SetContents => (
            "set-contents".into(),
            "type",
            Contents::Tag(action.target.clone(), None),
        ),
        ActionVerb::CreateNode => (
            format!("create-node {}", action.target),
            "child-type",
            Contents::Tag(action.target.clone(), None),
        ),
    };

    let mut fields = vec![
        enabled_field(instance),
        (
            target_name.into(),
            property(target_name, action.target.clone()),
            (action.verb == ActionVerb::SetProperty).then(|| action.target.clone()),
            target_contents,
        ),
        (
            "granted-by".into(),
            property("granted-by", action.granted_by.join(", ")),
            None,
            Contents::List(Items::Tags(None), action.granted_by.clone()),
        ),
        arguments(action.verb, instance),
    ];
    if action.verb == ActionVerb::SetContents
        && let Some(editor) = instance
            .and_then(|instance| instance.signature.editor)
            .or_else(|| {
                definitions
                    .edit_action(&action.target)
                    .map(|edit| edit.editor)
            })
    {
        fields.push(scalar("editor", "editor", editor.as_str()));
    }
    if let Some(instance) = instance {
        append_availability(instance, &mut fields);
        return instance_field(instance, fields);
    }
    (
        format!("{target_name}/{}", action.target),
        property("", label),
        None,
        Contents::Fields(fields),
    )
}

fn arguments(verb: ActionVerb, instance: Option<&InspectorAction>) -> Field {
    let offered = instance
        .filter(|action| action.supported)
        .map(|action| action.signature.arguments.as_slice());
    let summary = match (verb, offered) {
        (ActionVerb::DeleteNode, _) => "none".into(),
        (ActionVerb::CreateNode, Some([])) => "child type".into(),
        (_, Some(args)) if !args.is_empty() => args.join(", "),
        (ActionVerb::CreateNode, _) => {
            "child type, then arguments supplied for the selected node".into()
        }
        (ActionVerb::SetProperty | ActionVerb::SetContents, _) => "value (required text)".into(),
    };
    let contents = match offered {
        Some(args) if args.len() > 1 => {
            Contents::Fields(args.iter().map(|arg| scalar(arg, "", arg)).collect())
        }
        _ => Contents::Scalar,
    };
    (
        "arguments".into(),
        property("arguments", summary),
        None,
        contents,
    )
}
