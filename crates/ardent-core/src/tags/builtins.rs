use super::{MemberDefinition, PROPERTY, PropertyDefinition, ROOT, TAG, ValueType};

/// Root identity and tag color have dedicated storage. These inherited values belong to the node.
pub(super) fn node_members(tag: &str) -> &'static [(&'static str, MemberDefinition)] {
    match tag {
        PROPERTY => &[
            (
                "property.value-type",
                MemberDefinition::Type(ValueType::TypeReference),
            ),
            (
                "property.visible",
                MemberDefinition::Type(ValueType::Boolean),
            ),
        ],
        _ => &[],
    }
}

pub(super) fn tag(id: &str) -> Option<(&'static [&'static str], &'static str)> {
    match id {
        ROOT => Some((&[], "The common base of all tags.")),
        TAG => Some((
            &[ROOT],
            "The base of custom tags that can be assigned to nodes.",
        )),
        PROPERTY => Some((&[ROOT], "Describes a property declaration.")),
        _ => None,
    }
}

pub(super) fn property(key: &str) -> Option<PropertyDefinition> {
    let (kind, description) = match key {
        "root.type" => ("Tag", "The tag that defines this entity's type."),
        "root.tags" => (
            "List<Tag>",
            "Additional custom tags assigned to this entity.",
        ),
        "root.show-when-empty" => (
            "Boolean",
            "Whether this node appears in the outline when empty.",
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
        "tag.color" => ("Color", "The color of the custom tag's label."),
        "property.value-type" => ("ValueType", "The type of values this property accepts."),
        "property.visible" => (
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
