use super::{ACTION, MemberDefinition, PROPERTY, PropertyDefinition, ROOT, TAG, ValueType};

/// Root identity and tag color have dedicated storage. These inherited values belong to the node.
pub(super) fn node_members(tag: &str) -> &'static [(&'static str, MemberDefinition)] {
    match tag {
        ACTION => &[("action.enabled", MemberDefinition::Type(ValueType::Boolean))],
        PROPERTY => &[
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
        ACTION => Some((&[ROOT], "Describes an action on a node.")),
        "@action.set-property" => Some((&[ACTION], "Sets a source property on a node.")),
        "@action.create-node" => Some((&[ACTION], "Creates a child under a node.")),
        PROPERTY => Some((&[ROOT], "Describes a property declaration.")),
        _ => None,
    }
}

pub(super) fn property(key: &str) -> Option<PropertyDefinition> {
    let (kind, description) = match key {
        "action.enabled" => ("Boolean", "Whether this action can run on this node."),
        "action.granted-by" => ("List<Tag>", "The tags that declare this action."),
        "action.arguments" => ("List<String>", "Argument names in invocation order."),
        "@action.set-property.allowed-properties" => (
            "List<Property>",
            "The property declarations this action permits setting.",
        ),
        "@action.create-node.allowed-types" => {
            ("List<Tag>", "The child types this action permits creating.")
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
        "property.inline" => (
            "Boolean",
            "Whether this property appears inline in the outline.",
        ),
        _ => return None,
    };
    Some(PropertyDefinition {
        description: Some(description.into()),
        ..PropertyDefinition::new(kind, false)
    })
}
