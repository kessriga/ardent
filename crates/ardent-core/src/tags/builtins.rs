use super::{
    ACTION, ARGUMENT, MemberDefinition, NODE, PROPERTY, PropertyDefinition, ROOT, SOURCE_RANGE,
    TAG, ValueType,
};

/// Root identity and tag color have dedicated storage. These inherited values belong to the node.
pub(super) fn node_members(tag: &str) -> &'static [(&'static str, MemberDefinition)] {
    match tag {
        NODE => &[(
            "system.node.label",
            MemberDefinition::Type(ValueType::String),
        )],
        ACTION => &[(
            "system.action.enabled",
            MemberDefinition::Type(ValueType::Boolean),
        )],
        PROPERTY => &[
            (
                "system.property.required",
                MemberDefinition::Type(ValueType::Boolean),
            ),
            (
                "system.property.value-type",
                MemberDefinition::Type(ValueType::TypeReference),
            ),
            (
                "system.property.inline",
                MemberDefinition::Type(ValueType::Boolean),
            ),
            (
                "system.property.inherit-value",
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
                "system.root.type",
                "Tag",
                "The tag that defines this entity's type.",
            ),
            (
                "system.root.tags",
                "List<Tag>",
                "Additional tags that contribute properties, children, and actions to this entity.",
            ),
            (
                "system.root.description",
                "String",
                "A description of this entity.",
            ),
            (
                "system.root.show-when-empty",
                "Boolean",
                "Whether the outline shows an empty node or an empty inline property.",
            ),
            ("system.root.name", "String", "The name of this entity."),
        ],
        TAG => &[
            (
                "system.tag.color",
                "Color",
                "The color of the custom tag's label.",
            ),
            (
                "system.tag.actions",
                "List<Action>",
                "The actions declared by this tag and its prototypes.",
            ),
            (
                "system.tag.children",
                "List<Node>",
                "The fixed children declared by this tag and its prototypes.",
            ),
            (
                "system.tag.final",
                "Boolean",
                "Whether this definition is closed to new property and child declarations.",
            ),
        ],
        NODE => &[
            (
                "system.node.label",
                "String",
                "The template used to present this node in the outline.",
            ),
            (
                "system.node.content",
                "String",
                "The source content supplied for this node.",
            ),
            (
                "system.node.edit-action",
                "Action",
                "The source action opened by the outline edit key. Empty when this node has no primary edit.",
            ),
            (
                SOURCE_RANGE,
                "String",
                "The node’s zero-based byte offsets in the source file, with an exclusive end.",
            ),
        ],
        ACTION => &[
            (
                "system.action.enabled",
                "Boolean",
                "Whether this action can run on this node.",
            ),
            (
                "system.action.granted-by",
                "List<Tag>",
                "The tags that declare this action.",
            ),
            (
                "system.action.arguments",
                "List<Argument>",
                "The arguments in invocation order.",
            ),
        ],
        PROPERTY => &[
            (
                "system.property.template",
                "String",
                "The unexpanded template supplying this property's value.",
            ),
            (
                "system.property.formula",
                "String",
                "The CEL formula supplying this property's value.",
            ),
            (
                "system.property.when",
                "String",
                "The CEL condition that determines whether the template applies.",
            ),
            (
                "system.property.required",
                "Boolean",
                "Whether this property must have a value on a complete node.",
            ),
            (
                "system.property.value-type",
                "ValueType",
                "The type of values this property accepts.",
            ),
            (
                "system.property.inline",
                "Boolean",
                "Whether this property appears inline in the outline.",
            ),
            (
                "system.property.inherit-value",
                "Boolean",
                "Whether prototypes supply this property's value.",
            ),
            (
                "system.property.target-tag",
                "Tag",
                "The tag that a reference target must have.",
            ),
            (
                "system.property.allowed-values",
                "List<Value>",
                "The values permitted in this context.",
            ),
        ],
        ARGUMENT => &[
            (
                "system.argument.required",
                "Boolean",
                "Whether this argument must be supplied.",
            ),
            (
                "system.argument.value-type",
                "ValueType",
                "The type of value this argument accepts.",
            ),
            (
                "system.argument.allowed-values",
                "List<Value>",
                "The values permitted in this context.",
            ),
        ],
        _ => &[],
    }
}

pub(super) fn default_value(key: &str) -> Option<&'static str> {
    match key {
        "system.tag.final" => Some("false"),
        "system.property.inherit-value" => Some("true"),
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
            "system.root.name"
                | "system.property.value-type"
                | "system.property.required"
                | "system.property.inline"
                | "system.property.inherit-value"
                | "system.action.enabled"
        ),
        inherit_value: !matches!(
            key,
            "system.tag.final" | "system.root.description" | SOURCE_RANGE
        ),
        ..PropertyDefinition::new(*kind, false)
    })
}
