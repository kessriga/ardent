use super::{
    ACTION, ARGUMENT, MemberDefinition, NODE, PROPERTY, PropertyDefinition, ROOT, TAG, ValueType,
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
            (
                "property.inherit-value",
                MemberDefinition::Type(ValueType::Boolean),
            ),
        ],
        _ => &[],
    }
}

pub(super) fn description(id: &str) -> Option<&'static str> {
    Some(match id {
        ROOT => "The common prototype for all nodes.",
        TAG => "Describes a tag definition.",
        NODE => "Describes an outline node.",
        ARGUMENT => "Describes one input to an action.",
        ACTION => "Describes an action on a node.",
        PROPERTY => "Describes a property declaration.",
        _ => return None,
    })
}

pub(super) fn properties(owner: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match owner {
        ROOT => &[
            (
                "root.type",
                "Tag",
                "The tag that defines this entity's type.",
            ),
            (
                "root.tags",
                "List<Tag>",
                "Additional tags that contribute properties, children, and actions to this entity.",
            ),
            (
                "root.description",
                "String",
                "A description of this entity.",
            ),
            (
                "root.show-when-empty",
                "Boolean",
                "Whether the outline shows an empty node or an empty inline property.",
            ),
            ("root.name", "String", "The name of this entity."),
        ],
        TAG => &[
            ("tag.color", "Color", "The color of the custom tag's label."),
            (
                "tag.actions",
                "List<Action>",
                "The actions declared by this tag and its prototypes.",
            ),
            (
                "tag.children",
                "List<Node>",
                "The fixed children declared by this tag and its prototypes.",
            ),
            (
                "tag.final",
                "Boolean",
                "Whether this definition is closed to new property and child declarations.",
            ),
        ],
        NODE => &[
            (
                "node.content",
                "String",
                "The source content supplied for this node.",
            ),
            (
                "node.edit-action",
                "Action",
                "The primary source action for nodes with this type.",
            ),
        ],
        ACTION => &[
            (
                "action.enabled",
                "Boolean",
                "Whether this action can run on this node.",
            ),
            (
                "action.granted-by",
                "List<Tag>",
                "The tags that declare this action.",
            ),
            (
                "action.arguments",
                "List<Argument>",
                "The arguments in invocation order.",
            ),
        ],
        PROPERTY => &[
            (
                "property.required",
                "Boolean",
                "Whether this property must have a value on a complete node.",
            ),
            (
                "property.value-type",
                "ValueType",
                "The type of values this property accepts.",
            ),
            (
                "property.inline",
                "Boolean",
                "Whether this property appears inline in the outline.",
            ),
            (
                "property.inherit-value",
                "Boolean",
                "Whether prototypes supply this property's value.",
            ),
            (
                "property.target-tag",
                "Tag",
                "The tag that a reference target must have.",
            ),
            (
                "property.allowed-values",
                "List<Value>",
                "The values permitted in this context.",
            ),
        ],
        ARGUMENT => &[
            (
                "argument.required",
                "Boolean",
                "Whether this argument must be supplied.",
            ),
            (
                "argument.value-type",
                "ValueType",
                "The type of value this argument accepts.",
            ),
            (
                "argument.allowed-values",
                "List<Value>",
                "The values permitted in this context.",
            ),
        ],
        _ => &[],
    }
}

pub(super) fn default_value(key: &str) -> Option<&'static str> {
    match key {
        "tag.final" => Some("false"),
        "property.inherit-value" => Some("true"),
        _ => None,
    }
}

pub(super) fn property(key: &str) -> Option<PropertyDefinition> {
    let (owner, _) = key.rsplit_once('.')?;
    let (_, kind, description) = properties(owner).iter().find(|(id, _, _)| *id == key)?;
    Some(PropertyDefinition {
        description: Some((*description).into()),
        required: matches!(
            key,
            "root.name"
                | "property.value-type"
                | "property.required"
                | "property.inline"
                | "property.inherit-value"
                | "action.enabled"
        ),
        inherit_value: !matches!(key, "tag.final" | "root.description"),
        ..PropertyDefinition::new(*kind, false)
    })
}
