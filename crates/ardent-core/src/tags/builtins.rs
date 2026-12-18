use std::sync::LazyLock;

use super::{
    ACTION, ARGUMENT, ActionVerb, COMMAND, DeclarationValue, MemberDefinition, NODE, PROPERTY,
    PROPERTY_BASE, PropertyDefinition, PropertyExpression, ROOT, RULE, SOURCE_RANGE, TAG, TYPE,
    TagExpressions, ValueType, type_entities,
};
use crate::commands::{CREATE, Operation};

pub const NODE_COMMANDS: &[(&str, &str)] = &[(CREATE, "Create")];

pub(crate) const ACTION_CALLS: &[Operation] = &[
    Operation::new(ActionVerb::Workspace, "applyWorkspace(arguments)"),
    Operation::new(ActionVerb::CreateNode, "createNode(arguments)"),
    Operation::new(ActionVerb::SetProperty, "setProperty(arguments)"),
    Operation::new(ActionVerb::AddProperty, "addProperty(arguments)"),
    Operation::new(ActionVerb::AppendListItem, "appendListItem(arguments)"),
    Operation::new(ActionVerb::UnsetValue, "unsetValue(arguments)"),
    Operation::new(ActionVerb::RestoreValue, "restoreValue(arguments)"),
    Operation::new(ActionVerb::DeleteProperty, "deleteProperty(arguments)"),
    Operation::new(ActionVerb::DeleteNode, "deleteNode(arguments)"),
    Operation::new(ActionVerb::MoveNode, "moveNode(arguments)"),
];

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
                "system.property.type",
                MemberDefinition::Type(ValueType::TypeReference),
            ),
            (
                "system.property.inline",
                MemberDefinition::Type(ValueType::Boolean),
            ),
            (
                "system.property.formula",
                MemberDefinition::Type(ValueType::Formula),
            ),
        ],
        _ => &[],
    }
}

pub(super) fn description(id: &str) -> Option<&'static str> {
    Some(match id {
        ROOT => "The common prototype for all nodes.",
        RULE => "A named condition on an entity or action.",
        TAG => "Describes a tag definition.",
        NODE => "Describes an outline node.",
        ARGUMENT => "Describes one input to an action.",
        COMMAND => "Describes a command on a node or property.",
        ACTION => "Describes an action on a node.",
        PROPERTY => "Describes a property declaration.",
        TYPE => "Describes a value type.",
        id if type_entities::BUILTINS.contains_key(id) => "A built-in value type.",
        _ => return None,
    })
}

pub(super) fn properties(owner: &str) -> &'static [(&'static str, &'static str, &'static str)] {
    match owner {
        RULE => &[
            (
                "system.rule.formula",
                "Formula",
                "The Boolean expression that must hold.",
            ),
            (
                "system.rule.message",
                "String",
                "The explanation shown when the condition fails.",
            ),
        ],
        TYPE => &[
            (
                PROPERTY_BASE,
                "Tag",
                "The base for properties of this type.",
            ),
            (
                "system.type.composite",
                "Boolean",
                "Whether values have named fields.",
            ),
            (
                "system.type.fields",
                "List<String>",
                "The fields of a composite value. Optional fields end in ?.",
            ),
            (
                "system.type.functions",
                "List<String>",
                "Functions supplied by the value provider.",
            ),
        ],
        ROOT => &[
            (
                "system.root.base",
                "Tag",
                "The immediate prototype of this entity.",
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
            (
                "system.root.commands",
                "List<Command>",
                "Commands contributed by the base and tags.",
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
                "system.tag.invariants",
                "List<Rule>",
                "Conditions that must hold after an edit.",
            ),
            (
                "system.tag.requires",
                "List<Property>",
                "Properties that must have values on receivers of this tag.",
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
                "system.node.receives",
                "List<Tag>",
                "Types of existing subtrees this parent can receive.",
            ),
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
                "Range",
                "The node’s zero-based byte offsets in the source file, with an exclusive end.",
            ),
        ],
        COMMAND => &[(
            "system.command.arguments",
            "List<Argument>",
            "The command's input parameters in invocation order.",
        )],
        ACTION => &[
            (
                "system.action.preconditions",
                "List<Rule>",
                "Conditions that must hold before invoking the action.",
            ),
            (
                "system.action.call",
                "Operation",
                "One effectful call made when this action executes.",
            ),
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
                "system.property.formula",
                "Formula",
                "The CEL formula supplying this property's value.",
            ),
            (
                "system.property.type",
                "Type",
                "The type of values this property accepts.",
            ),
            (
                "system.property.inline",
                "Boolean",
                "Whether this property appears inline in the outline.",
            ),
            (
                "system.property.value",
                "Value",
                "The local contribution on this entity.",
            ),
            (
                "system.property.default",
                "Value",
                "The explicit default used when a caller requests a starting value.",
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
                "system.argument.type",
                "Type",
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

pub(super) fn expressions(owner: &str) -> Option<&'static TagExpressions> {
    static NODE_FORMULAS: LazyLock<TagExpressions> = LazyLock::new(|| {
        TagExpressions::from([(
            SOURCE_RANGE.to_owned(),
            PropertyExpression::Formula("sourceRange(node)".to_owned()),
        )])
    });
    (owner == NODE).then(|| &*NODE_FORMULAS)
}

fn declared_default(key: &str) -> Option<DeclarationValue> {
    match key {
        PROPERTY_BASE => Some(DeclarationValue::Text(PROPERTY.into())),
        "system.tag.final" => Some(DeclarationValue::Flag(false)),
        "system.root.show-when-empty" => Some(DeclarationValue::Flag(true)),
        _ => None,
    }
}

pub(super) fn default_value(key: &str) -> Option<String> {
    if key == "system.root.show-when-empty" {
        return None;
    }
    let definition = property(key)?;
    definition.kind()?.display(&definition.default?.into())
}

pub(super) fn requirements(owner: &str) -> &'static [&'static str] {
    match owner {
        RULE => &["system.rule.formula", "system.rule.message"],
        ROOT => &["system.root.name"],
        PROPERTY => &["system.property.type", "system.property.inline"],
        ACTION => &["system.action.enabled"],
        _ => &[],
    }
}

pub(super) fn property(key: &str) -> Option<PropertyDefinition> {
    let (owner, _) = key.rsplit_once('.')?;
    let (_, kind, description) = properties(owner).iter().find(|(id, _, _)| *id == key)?;
    Some(PropertyDefinition {
        default: declared_default(key),
        description: Some((*description).into()),
        required: requirements(owner).contains(&key),
        formula: match key {
            "system.tag.final"
            | "system.root.description"
            | "system.property.value"
            | "system.property.formula" => super::FormulaSetting::Cleared,
            SOURCE_RANGE => super::FormulaSetting::Expression("sourceRange(node)".into()),
            "system.root.commands"
            | "system.tag.requires"
            | "system.tag.invariants"
            | "system.action.preconditions" => {
                super::FormulaSetting::Expression(super::formula::UNION.into())
            }
            _ => Default::default(),
        },
        ..PropertyDefinition::new(*kind, false)
    })
}
