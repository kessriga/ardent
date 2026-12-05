use super::{
    ACTION, ARGUMENT, MemberDefinition, PROPERTY, PropertyDefinition, ROOT, TAG, ValueType,
};

/// Root identity and tag color have dedicated storage. These inherited values belong to the node.
pub(super) fn node_members(tag: &str) -> &'static [(&'static str, MemberDefinition)] {
    match tag {
        ACTION => &[("action.enabled", MemberDefinition::Type(ValueType::Boolean))],
        PROPERTY => &[
            (
                "property.required",
                MemberDefinition::Type(ValueType::Boolean),
            ),
            (
                "property.value-type",
                MemberDefinition::Type(ValueType::TypeReference),
            ),
            (
                "property.inline",
                MemberDefinition::Type(ValueType::Boolean),
            ),
        ],
        _ => &[],
    }
}

pub(super) fn tag(id: &str) -> Option<(&'static [&'static str], &'static str)> {
    match id {
        ROOT => Some((&[], "The common prototype for all nodes.")),
        TAG => Some((&[ROOT], "Describes a tag definition.")),
        ARGUMENT => Some((&[ROOT], "Describes one input to an action.")),
        ACTION => Some((&[ROOT], "Describes an action on a node.")),
        PROPERTY => Some((&[ROOT], "Describes a property declaration.")),
        _ => None,
    }
}

pub(super) fn property(key: &str) -> Option<PropertyDefinition> {
    let (kind, description) = match key {
        "action.enabled" => ("Boolean", "Whether this action can run on this node."),
        "action.granted-by" => ("List<Tag>", "The tags that declare this action."),
        "action.arguments" => ("List<Argument>", "The arguments in invocation order."),
        "argument.required" => ("Boolean", "Whether this argument must be supplied."),
        "argument.value-type" => ("ValueType", "The type of value this argument accepts."),
        "argument.allowed-values" | "property.allowed-values" => {
            ("List<Value>", "The values permitted in this context.")
        }
        "root.name" => ("String", "The name of this entity."),
        "root.type" => ("Tag", "The tag that defines this entity's type."),
        "root.tags" => (
            "List<Tag>",
            "Additional tags that contribute properties, children, and actions to this entity.",
        ),
        "root.show-when-empty" => (
            "Boolean",
            "Whether the outline shows an empty node or an empty inline property.",
        ),
        "root.description" => ("String", "A description of this entity."),
        "tag.allow-custom-children" => (
            "Boolean",
            "Whether users can add children to this tag definition.",
        ),
        "tag.allow-custom-properties" => (
            "Boolean",
            "Whether users can add properties to this tag definition.",
        ),
        "tag.edit-action" => (
            "Action",
            "The primary source action for nodes with this type.",
        ),
        "tag.color" => ("Color", "The color of the custom tag's label."),
        "property.value-type" => ("ValueType", "The type of values this property accepts."),
        "property.required" => (
            "Boolean",
            "Whether this property must have a value on a complete node.",
        ),
        "property.inline" => (
            "Boolean",
            "Whether this property appears inline in the outline.",
        ),
        _ => return None,
    };
    Some(PropertyDefinition {
        description: Some(description.into()),
        required: key == "root.name",
        ..PropertyDefinition::new(kind, false)
    })
}
