//! Project tag declarations and the authored values of an individual node.

use std::collections::{BTreeMap, BTreeSet};

use ardent_model::{self as model, Visit, WalkError};
use arrayvec::ArrayString;
use cel::Program;
use indexmap::{IndexMap, IndexSet};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::actions::{ActionId, CreateGrant, NodeEditDeclaration};
use crate::commands::Operation;
use crate::config::valid_property_name;
use crate::theme::Rgb;
use crate::view::{FieldValue, Fields, ViewEntry};

mod builtins;
pub(crate) use builtins::ACTION_CALLS;
pub use builtins::NODE_COMMANDS;
mod child_defaults;
mod choice_edit;
pub use choice_edit::{ChoiceEdit, ChoiceRemapError};
mod composite;
mod creation;
mod defaults;
mod definition;
mod edit;
mod extensions;
mod fields;
mod formula;
pub use formula::{FormulaSetting, PropertyInputs};
mod lists;
mod local;
mod member_edit;
mod metadata;
mod resolution;
pub use ardent_model::{Calculation, Contribution, Source};
pub use resolution::{Origin, PropertyBinding, PropertyReceiver, ResolvedProperty};
mod presentation;
pub use presentation::{PresentationSources, PropertyExpression, TagExpressions};
mod project_properties;
mod property_type;
pub use property_type::{DeclaredType, PropertyType, ReferenceType};
mod range;
pub use range::RangeValue;
mod references;
mod requirements;
mod rules;
pub use requirements::{DependencyError, RequiredValueError, RequirementError};
pub use rules::{ResolvedRule, Rule, RuleLists};
mod type_entities;
mod values;
use child_defaults::ChildDefaults;
pub use child_defaults::{ChildDefaultField, DeclarationValue};
pub use composite::{CompositeTypeSettings, IntegerBounds, TypeSetting};
pub use creation::{MAX_DRAFT_NODES, draft_owner_component};
pub use defaults::{DeclarationError, DefaultError};
pub use definition::{MemberDefinition, Members, PropertyChoices, PropertyDefinition};
pub use edit::DeclarationEdit;
pub(crate) use extensions::TagExtension;
pub use metadata::{
    ActionDeclaration, ActionMetadata, DeclarationSource, ShowWhenEmpty, TagMetadata,
};
pub use project_properties::PropertyChoice;
pub use references::TagReference;
pub use type_entities::{PROPERTY_BASE, TYPE};

#[cfg(test)]
mod tests;

pub const TAG_VIEW: &str = "@tags";
pub const DISABLED_ACTIONS: &str = "disabled-actions";

/// Qualified action identities explicitly disabled on one instance.
pub fn disabled_actions(fields: &Fields) -> Result<&[String], AssignmentError> {
    let Some(value) = fields.get(DISABLED_ACTIONS) else {
        return Ok(&[]);
    };
    if let FieldValue::Texts(keys) = value
        && keys.iter().all(|key| {
            matches!(
                key.as_str(),
                "set-content"
                    | "set-contents"
                    | "edit-contents"
                    | "delete-node"
                    | "delete"
                    | "move-node"
            ) || ActionId::is_workspace_id(key)
                || key.split_once(' ').is_some_and(|(verb, name)| {
                    matches!(verb, "set-property" | "set" | "create-node" | "create")
                        && name.contains('.')
                        && name.split('.').all(valid_property_name)
                })
        })
    {
        return Ok(keys);
    }
    Err(AssignmentError::Invalid(
        "disabled-actions must list qualified actions such as set-property system.root.name".into(),
    ))
}
pub const ROOT: &str = "system.root";
pub const TAG: &str = "system.tag";
/// Intrinsic type of an outline node without a more specific format type.
pub const NODE: &str = "system.node";
/// Byte offsets of the node in its source file.
pub const SOURCE_RANGE: &str = "system.node.source-range";
const PROPERTY: &str = "system.property";
pub const RULE: &str = "system.rule";
const ARGUMENT: &str = "system.argument";
pub const COMMAND: &str = "system.command";
const ACTION: &str = "system.action";
const SHOW_WHEN_EMPTY: MemberDefinition = MemberDefinition::Type(ValueType::Boolean);
const DESCRIPTION: MemberDefinition = MemberDefinition::Type(ValueType::String);

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(transparent)]
pub struct TagDefinitions {
    custom: BTreeMap<String, CustomTag>,
    #[serde(skip)]
    pub(crate) extensions: BTreeMap<String, TagExtension>,
    #[serde(skip)]
    formats: BTreeMap<String, FormatTag>,
    #[serde(skip)]
    deferred_tags: BTreeSet<String>,
    #[serde(skip)]
    pub(crate) package_namespaces: BTreeSet<String>,
}

/// One tag application at a declaration site. The same tag may be optional at another site.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TagApplication {
    pub tag: String,
    #[serde(default)]
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormatTag {
    #[serde(flatten)]
    pub rules: RuleLists,
    /// File-root rules to validate in a shared namespace. Each document binds only its own scanner.
    #[serde(skip)]
    pub provider_rules: Vec<RuleLists>,
    /// Explicit declaration base. Structural types and mixins otherwise use their built-in defaults.
    #[serde(rename = "base", default, skip_serializing_if = "Option::is_none")]
    pub type_tag: Option<String>,
    /// Package supplying a format declaration in the resolved catalog.
    #[serde(skip)]
    pub format_plugin: Option<String>,
    /// Provider that owns this value type or its property prototype.
    #[serde(skip)]
    pub value_plugin: Option<String>,
    #[serde(skip)]
    pub intrinsic_default: Option<String>,
    /// Enabled stored view that owns instance values of this declaration's local properties.
    #[serde(skip)]
    pub view_plugin: Option<String>,
    /// Structural types describe outline nodes. Mixins contribute declarations to other types.
    #[serde(
        rename = "is-node",
        default = "default_true",
        skip_serializing_if = "is_true"
    )]
    pub is_node: bool,
    /// Property grants for inspection. Writers separately match the live component's offers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub set_properties: Vec<String>,
    /// Source keywords whose presence represents true on a declared Boolean property.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub boolean_markers: BTreeMap<String, String>,
    /// Primary action shown in the catalog. Writers verify the grant against the live component.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_action: Option<NodeEditDeclaration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<CreateGrant>,
    /// Stable workspace actions the format grants to nodes of this type.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace_actions: Vec<String>,
    /// Verified provider commands, keyed by qualified ID.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub commands: BTreeMap<String, String>,
    /// Ordered argument definitions when this declaration supplies an action signature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arguments: Option<Members>,
    pub show_when_empty: Option<bool>,
    pub empty_spelling: Option<String>,
    pub children: Vec<String>,
    /// Named children whose source layout declares a particular node type.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub child_types: BTreeMap<String, String>,
    #[serde(
        flatten,
        deserialize_with = "references::format_final",
        serialize_with = "references::write_final"
    )]
    pub is_final: bool,
    #[serde(
        flatten,
        deserialize_with = "references::read_tags",
        serialize_with = "references::write_tags"
    )]
    pub tags: Vec<TagReference>,
    pub properties: Members,
    /// Inheritable values supplied by the format declaration.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, DeclarationValue>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub computed: TagExpressions,
    pub description: Option<String>,
}

impl FormatTag {
    fn legacy_content_key(&self, id: &str) -> Option<&'static str> {
        if !self.is_node || self.properties.contains_key("text") {
            return None;
        }
        former_text_property(id)
    }
}

/// The format-local declaration that supplied content in earlier versions of the bundled packages.
/// When a catalog is available, use [`TagDefinitions::legacy_content_key`] to check the loaded declaration.
pub fn former_text_property(type_tag: &str) -> Option<&'static str> {
    [
        "markdown.paragraph.text",
        "markdown.item.text",
        "markdown.checkbox.text",
        "markdown.quote.text",
        "markdown.front_matter.text",
        "rust.doc-comment.text",
    ]
    .into_iter()
    .find(|key| key.strip_suffix(".text") == Some(type_tag))
}

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

impl Default for FormatTag {
    fn default() -> Self {
        Self {
            rules: RuleLists::default(),
            provider_rules: Vec::new(),
            type_tag: None,
            format_plugin: None,
            value_plugin: None,
            intrinsic_default: None,
            view_plugin: None,
            is_node: true,
            is_final: true,
            set_properties: Vec::new(),
            boolean_markers: BTreeMap::new(),
            edit_action: None,
            actions: Vec::new(),
            workspace_actions: Vec::new(),
            commands: BTreeMap::new(),
            arguments: None,
            show_when_empty: None,
            empty_spelling: None,
            children: Vec::new(),
            child_types: BTreeMap::new(),
            tags: Vec::new(),
            properties: Members::default(),
            fields: BTreeMap::new(),
            computed: BTreeMap::new(),
            description: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionVerb {
    Workspace,
    #[serde(alias = "create")]
    CreateNode,
    #[serde(alias = "set")]
    SetProperty,
    #[serde(skip)]
    AddProperty,
    #[serde(skip)]
    AppendListItem,
    #[serde(skip)]
    UnsetValue,
    #[serde(skip)]
    RestoreValue,
    #[serde(skip)]
    DeleteProperty,
    #[serde(skip)]
    DeleteNode,
    #[serde(skip)]
    MoveNode,
}

impl ActionVerb {
    /// The action name is fixed for host actions. Workspace grants name their own action.
    pub fn name(self, target: &str) -> &str {
        match self {
            Self::Workspace => target,
            Self::CreateNode => "create-node",
            Self::SetProperty => "set-property",
            Self::AddProperty => "add-property",
            Self::AppendListItem => "append-list-item",
            Self::UnsetValue => "unset-value",
            Self::RestoreValue => "restore-value",
            Self::DeleteProperty => "delete-property",
            Self::DeleteNode => "delete-node",
            Self::MoveNode => "move-node",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Workspace => "Prepares a plugin action on the project workspace.",
            Self::RestoreValue => {
                "Removes the local value or clear so the property follows its prototype again."
            }
            Self::UnsetValue => {
                "Clears the selected optional property and keeps its value empty on this entity."
            }
            Self::DeleteProperty => {
                "Removes a list item or deletes a property declaration from its owner."
            }
            Self::AddProperty => "Declares a property on the inspected node or tag.",
            Self::AppendListItem => "Appends an item to the selected list.",
            Self::CreateNode => "Creates a child under a node.",
            Self::SetProperty => "Sets a source property on a node.",
            Self::MoveNode => "Moves the node and its descendants before or after a sibling.",
            Self::DeleteNode => crate::actions::DELETE_NODE_DESCRIPTION,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomTag {
    #[serde(default = "default_tag_type", rename = "base")]
    type_tag: String,
    #[serde(default, rename = "child-defaults")]
    child_defaults: ChildDefaults,
    #[serde(default)]
    actions: Vec<(ActionVerb, String)>,
    #[serde(
        default,
        rename = "show-when-empty",
        deserialize_with = "visibility_default"
    )]
    show_when_empty: Option<bool>,
    #[serde(flatten, deserialize_with = "references::read_tags")]
    tags: Vec<TagReference>,
    #[serde(default)]
    color: Option<Rgb>,
    #[serde(default)]
    children: Vec<String>,
    #[serde(flatten, deserialize_with = "references::project_final")]
    is_final: bool,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    properties: Members,
    #[serde(default)]
    computed: TagExpressions,
    #[serde(flatten)]
    values: fields::TagFields,
    #[serde(flatten)]
    rules: RuleLists,
}

fn default_tag_type() -> String {
    TAG.to_owned()
}

/// Presentation order of entries within each source of the tag catalog.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum CatalogKind {
    Action,
    Property,
    Tag,
}

/// Origin shown when grouping the resolved tag catalog.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum TagSource<'a> {
    Builtin,
    Project,
    Format(&'a str),
    View(&'a str),
    Value(&'a str),
}

fn is_format_reference(id: &str, formats: &BTreeSet<&str>) -> bool {
    id.split_once('.')
        .is_some_and(|(ns, local)| formats.contains(ns) && format_segment(local))
}

fn format_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn visibility_default<'de, D: Deserializer<'de>>(input: D) -> Result<Option<bool>, D::Error> {
    match FieldValue::deserialize(input)? {
        FieldValue::Flag(flag) => Ok(Some(flag)),
        _ => Err(D::Error::custom("show-when-empty must be a Boolean")),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ValueType {
    String,
    Boolean,
    Integer,
    BoundedInteger(IntegerBounds),
    Number,
    Range,
    Plugin(ArrayString<60>),
    StringList,
    BooleanList,
    IntegerList,
    BoundedIntegerList(IntegerBounds),
    NumberList,
    TagList,
    ReferenceList,
    PropertyList,
    CommandList,
    Command,
    Formula,
    Operation,
    ActionList,
    Rule,
    RuleList,
    ArgumentList,
    NodeList,
    ValueList,
    Action,
    Argument,
    Node,
    Value,
    Dyn,
    Color,
    TypeReference,
    Tag,
    Reference,
    Property,
    NodePath,
}

impl ValueType {
    pub const TYPE_NAMES: &[&str] = &[
        "String",
        "Boolean",
        "Integer",
        "Number",
        "Range",
        "Type",
        "Tag",
        "Reference",
        "Property",
        "NodePath",
        "Command",
        "List<Property>",
        "List<Command>",
        "Formula",
        "Operation",
        "Action",
        "Argument",
        "Node",
        "Value",
        "List<Node>",
        "List<Value>",
        "Rule",
        "List<Rule>",
        "List<Argument>",
        "List<Action>",
        "List<String>",
        "List<Boolean>",
        "List<Integer>",
        "List<Number>",
        "List<Tag>",
        "List<Reference>",
        "Color",
        "Dyn",
    ];

    pub fn display(self, value: &FieldValue) -> Option<String> {
        if self.item_type().is_some() {
            return self.list_display(value);
        }
        match (self, value) {
            (
                Self::TypeReference
                | Self::Tag
                | Self::Reference
                | Self::Property
                | Self::NodePath
                | Self::Color
                | Self::Action
                | Self::Command
                | Self::Formula
                | Self::Operation
                | Self::Rule
                | Self::Argument
                | Self::Node,
                FieldValue::Text(v),
            ) => self.parse(v).map(|_| v.clone()),
            (
                Self::Value | Self::Dyn,
                FieldValue::Text(_)
                | FieldValue::Flag(_)
                | FieldValue::Integer(_)
                | FieldValue::Unsigned(_),
            ) => serde_json::to_string(value).ok(),
            (Self::Value | Self::Dyn, FieldValue::Number(number)) if number.is_finite() => {
                serde_json::to_string(value).ok()
            }
            (Self::String | Self::Plugin(_), FieldValue::Text(v)) => Some(v.clone()),
            (Self::Range, FieldValue::Text(v)) => {
                v.parse::<RangeValue>().ok().map(|r| r.to_string())
            }
            (Self::Boolean, FieldValue::Flag(v)) => Some(v.to_string()),
            (Self::BoundedInteger(bounds), value) if bounds.contains(value) => {
                Self::Integer.display(value)
            }
            (Self::Integer | Self::Number, FieldValue::Integer(v)) => Some(v.to_string()),
            (Self::Integer | Self::Number, FieldValue::Unsigned(v)) => Some(v.to_string()),
            (Self::Number, FieldValue::Number(v)) if v.fract() == 0.0 => Some(format!("{v:.0}")),
            (Self::Number, FieldValue::Number(v)) if v.is_finite() => Some(v.to_string()),
            _ => None,
        }
    }

    /// Identity of a typed choice, including equivalent integer, float, and signed zero spellings.
    pub fn choice_key(self, value: &FieldValue) -> Option<String> {
        if let (Self::Color, FieldValue::Text(text)) = (self, value) {
            return Rgb::try_from(text.clone()).ok().map(|rgb| rgb.to_string());
        }
        if let (Self::TypeReference, FieldValue::Text(text)) = (self, value) {
            return Self::from_member_type_name(text).map(|kind| kind.type_name().to_owned());
        }
        if self == Self::Number && matches!(value, FieldValue::Number(v) if *v == 0.0) {
            return Some("0".into());
        }
        self.display(value)
    }

    /// Keep the first occurrence of each saved choice when restricting an unrestricted property.
    pub fn distinct_choices(self, values: &[FieldValue]) -> Result<Vec<FieldValue>, String> {
        let mut distinct = Vec::new();
        let mut seen = BTreeSet::new();
        for value in values {
            let key = self
                .choice_key(value)
                .ok_or_else(|| format!("Expected a permitted {} choice.", self.type_name()))?;
            if seen.insert(key) {
                distinct.push(value.clone());
            }
        }
        Ok(distinct)
    }

    /// Parse the wire spelling and enforce the declaration's contextual membership rule.
    pub fn parse_allowed(self, draft: &str, allowed: Option<&[FieldValue]>) -> Option<FieldValue> {
        let value = self.parse(draft)?;
        if let Some(choices) = allowed
            && self.item_type().is_none()
        {
            return self.matching_choice(&value, choices).cloned();
        }
        self.permits(&value, allowed).then_some(value)
    }

    /// Validate typed inputs without replacing them with an equivalent choice such as 3 for 3.0.
    fn permits(self, value: &FieldValue, allowed: Option<&[FieldValue]>) -> bool {
        let Some(choices) = allowed else {
            return true;
        };
        if let Some(item) = self.item_type() {
            return self.list_items(value).is_some_and(|items| {
                items
                    .iter()
                    .all(|v| item.matching_choice(v, choices).is_some())
            });
        }
        self.matching_choice(value, choices).is_some()
    }

    fn matching_choice<'a>(
        self,
        value: &FieldValue,
        choices: &'a [FieldValue],
    ) -> Option<&'a FieldValue> {
        let key = self.choice_key(value)?;
        choices
            .iter()
            .find(|choice| self.choice_key(choice).as_ref() == Some(&key))
    }

    pub fn parse(self, draft: &str) -> Option<FieldValue> {
        match self {
            Self::Reference => crate::view::Reference::path_in_text(draft)
                .map(|_| FieldValue::Text(draft.to_owned())),
            Self::Tag | Self::Property | Self::NodePath if draft.is_empty() => None,
            Self::Property if !draft.contains('.') => None,
            Self::Tag | Self::Property | Self::NodePath | Self::String | Self::Plugin(_) => {
                Some(FieldValue::Text(draft.to_owned()))
            }
            Self::Color => Rgb::try_from(draft.to_owned())
                .ok()
                .map(|_| FieldValue::Text(draft.to_owned())),
            Self::Range => draft
                .parse::<RangeValue>()
                .ok()
                .map(|range| FieldValue::Text(range.to_string())),
            Self::Argument => {
                valid_property_name(draft).then(|| FieldValue::Text(draft.to_owned()))
            }
            Self::Rule | Self::Node => {
                (!draft.trim().is_empty()).then(|| FieldValue::Text(draft.to_owned()))
            }
            Self::Command => ActionId::is_workspace_id(draft.strip_prefix('>')?)
                .then(|| FieldValue::Text(draft.into())),
            Self::Formula => formula::compile(draft)
                .ok()
                .map(|_| FieldValue::Text(draft.into())),
            Self::Operation => Operation::parse(draft).map(|_| FieldValue::Text(draft.into())),
            Self::Action => {
                let action = draft.strip_prefix('@')?;
                let (name, target) = action.split_once(' ').unwrap_or((action, ""));
                ((valid_property_name(name) || ActionId::is_workspace_id(action))
                    && !draft.ends_with(' ')
                    && !target.contains(['\n', '\r']))
                .then(|| FieldValue::Text(draft.to_owned()))
            }
            Self::Value | Self::Dyn => {
                let scalar: FieldValue = serde_json::from_str(draft).ok()?;
                self.display(&scalar).map(|_| scalar)
            }
            Self::Boolean => draft.parse().ok().map(FieldValue::Flag),
            Self::Integer => draft
                .parse()
                .ok()
                .map(FieldValue::Integer)
                .or_else(|| draft.parse().ok().map(FieldValue::Unsigned)),
            Self::BoundedInteger(bounds) => {
                Self::Integer.parse(draft).filter(|v| bounds.contains(v))
            }
            Self::Number => Self::Integer.parse(draft).or_else(|| {
                draft
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .map(FieldValue::Number)
            }),
            Self::StringList
            | Self::BooleanList
            | Self::IntegerList
            | Self::BoundedIntegerList(_)
            | Self::NumberList
            | Self::TagList
            | Self::ReferenceList
            | Self::PropertyList
            | Self::CommandList
            | Self::ActionList
            | Self::RuleList
            | Self::ArgumentList
            | Self::NodeList
            | Self::ValueList => self.list_parse(draft),
            Self::TypeReference => {
                Self::from_member_type_name(draft).map(|_| FieldValue::Text(draft.to_owned()))
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagProperty {
    pub kind: ValueType,
    pub inline: bool,
    pub key: String,
    pub label: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagAssignment {
    pub tags: Vec<(String, Option<Rgb>)>,
    pub properties: Vec<TagProperty>,
    /// Includes inherited declarations whose values have not been set on this node.
    pub member_keys: Vec<String>,
}

#[derive(Debug)]
pub enum AssignmentError {
    Declaration(DeclarationError),
    Invalid(String),
    UnavailableTag(String),
}

impl std::fmt::Display for AssignmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Declaration(error) => error.fmt(f),
            Self::Invalid(reason) => f.write_str(reason),
            Self::UnavailableTag(id) => {
                write!(f, "format tag {id:?} is unavailable")
            }
        }
    }
}

impl std::error::Error for AssignmentError {}

fn declaration_type<'a>(id: &str, format: Option<&'a FormatTag>) -> Option<&'a str> {
    match (id, format) {
        (ROOT, _) => None,
        (TAG, _) => Some(ROOT),
        (id, _) if type_entities::BUILTINS.contains_key(id) => Some(TYPE),
        (_, Some(tag)) => {
            Some(
                tag.type_tag
                    .as_deref()
                    .unwrap_or(if tag.is_node { NODE } else { TAG }),
            )
        }
        _ => Some(TAG),
    }
}

fn format_ancestors<'a>(
    formats: &'a BTreeMap<String, FormatTag>,
    type_tag: &'a str,
) -> impl Iterator<Item = &'a str> {
    let mut pending = vec![type_tag];
    let mut seen = BTreeSet::new();
    std::iter::from_fn(move || {
        while let Some(id) = pending.pop() {
            if seen.insert(id) {
                let format = formats.get(id);
                if format.is_some() || builtins::description(id).is_some() {
                    pending.extend(declaration_type(id, format));
                }
                if let Some(tag) = format {
                    pending.extend(
                        tag.tags
                            .iter()
                            .rev()
                            .filter(|reference| reference.contributes())
                            .map(TagReference::id),
                    );
                }
                return Some(id);
            }
        }
        None
    })
}

#[derive(Clone, Copy)]
enum PrototypeEdges {
    BeforeFormatResolution,
    All,
    Required,
}

impl TagDefinitions {
    fn valid_project_tag_name(&self, id: &str) -> bool {
        !id.starts_with("system.")
            && id.split('.').all(valid_property_name)
            && !id
                .split_once('.')
                .is_some_and(|(namespace, _)| self.package_namespaces.contains(namespace))
    }

    /// Whether a new project declaration can use this name in the current package catalog.
    pub fn can_create_tag(&self, id: &str) -> bool {
        self.valid_project_tag_name(id) && !self.contains_tag(id)
    }

    pub fn is_empty(&self) -> bool {
        self.custom.is_empty() && self.extensions.is_empty()
    }

    pub fn has_required_children(&self) -> bool {
        self.custom.values().any(|tag| !tag.children.is_empty())
            || self.formats.values().any(|tag| !tag.children.is_empty())
            || self
                .extensions
                .values()
                .any(|extension| !extension.children.is_empty())
    }

    /// Format declarations needed by a project tag or extension.
    pub fn referenced_format_tags(&self) -> BTreeSet<&str> {
        self.custom
            .values()
            .flat_map(|tag| &tag.tags)
            .chain(self.extensions.values().flat_map(|e| &e.tags))
            .map(TagReference::id)
            .chain(self.custom.values().map(|tag| tag.type_tag.as_str()))
            .chain(self.extensions.keys().map(String::as_str))
            .chain(self.configured_tag_values())
            .filter(|&id| builtins::description(id).is_none() && !self.custom.contains_key(id))
            .collect()
    }

    /// Attach declarations checked by the format host after project configuration has loaded.
    pub fn resolve_formats(
        &mut self,
        mut formats: BTreeMap<String, FormatTag>,
        mut deferred_tags: BTreeSet<String>,
    ) -> Result<(), DeclarationError> {
        Self::include_list_tags(&mut formats)?;
        deferred_tags.retain(|id| !formats.contains_key(id));
        if let Some(missing) = self
            .referenced_format_tags()
            .into_iter()
            .find(|id| !formats.contains_key(*id) && !deferred_tags.contains(*id))
        {
            return Err(self.tag_reference_error(
                missing,
                format!("unknown format tag reference {missing:?}"),
            ));
        }
        for (id, tag) in &formats {
            if self.custom.contains_key(id) {
                return Err(
                    format!("tag {id:?} is declared by both the project and a plugin").into(),
                );
            }
            if id.starts_with("system.") {
                return Err(format!("{id}: system is reserved for built-in tags").into());
            }
            if let Some(extension) = self.extensions.get(id) {
                if let Some(name) = extension.property_overrides.keys().find(|name| {
                    !(tag.properties.contains_key(*name)
                        || name.as_str() == "text" && tag.legacy_content_key(id).is_some())
                }) {
                    if let Some(owner) = format_ancestors(&formats, id).find(|owner| {
                        formats
                            .get(*owner)
                            .is_some_and(|tag| tag.properties.contains_key(name))
                    }) {
                        return Err(format!(
                            "{id}: {name:?} is declared by {owner}. A property override on {owner} applies to all tags that inherit {owner}.{name}."
                        ).into());
                    }
                    return Err(format!(
                        "{id}: property override {name:?} must name a property declared by the format tag"
                    ).into());
                }
                extension.validate(id, &tag.children, &tag.properties, tag.is_final)?;
            }
        }
        let previous_formats = std::mem::replace(&mut self.formats, formats);
        let previous_deferred = std::mem::replace(&mut self.deferred_tags, deferred_tags);
        let validate = || -> Result<(), DeclarationError> {
            self.validate_creation_declarations()?;
            self.validate_requirements()?;
            self.validate_rules(PrototypeEdges::All)?;
            self.validate_hierarchy(PrototypeEdges::All)?;
            self.validate_expressions()?;
            self.validate_tag_fields()?;
            self.validate_child_defaults()?;
            Ok(())
        };
        if let Err(error) = validate() {
            self.formats = previous_formats;
            self.deferred_tags = previous_deferred;
            return Err(error);
        }
        Ok(())
    }

    /// The former format-owned text declaration whose value is now supplied as `system.node.content`.
    pub fn legacy_content_key(&self, type_tag: &str) -> Option<&'static str> {
        self.formats.get(type_tag)?.legacy_content_key(type_tag)
    }

    /// The old per-type text visibility setting, which takes precedence over the shared content setting.
    pub fn content_visibility_for(&self, type_tag: &str) -> Option<bool> {
        self.legacy_content_key(type_tag)?;
        Some(
            self.extensions
                .get(type_tag)?
                .property_overrides
                .get("text")?
                .show_when_empty,
        )
    }

    pub fn boolean_marker(&self, key: &str) -> Option<&str> {
        let (owner, property) = key.rsplit_once('.')?;
        self.formats
            .get(owner)?
            .boolean_markers
            .get(property)
            .map(String::as_str)
    }

    /// The view plugin that supplies this property, if it has one.
    pub fn property_view(&self, key: &str) -> Option<&str> {
        let (owner, name) = key.rsplit_once('.')?;
        let tag = self.formats.get(owner)?;
        tag.properties.get(name)?;
        tag.view_plugin.as_deref()
    }

    pub fn is_format_member(&self, type_tag: &str, key: &str) -> bool {
        if matches!(
            key,
            "system.root.base" | "system.root.tags" | "system.root.name"
        ) {
            return true;
        }
        if matches!(key, "system.node.content" | SOURCE_RANGE) {
            return self.is_format_type(type_tag, NODE);
        }
        let Some((owner, name)) = key.rsplit_once('.') else {
            return false;
        };
        self.formats
            .get(owner)
            .is_some_and(|tag| tag.view_plugin.is_none() && tag.properties.contains_key(name))
            && self.is_format_type(type_tag, owner)
    }

    /// Whether a scanned node’s type is the declared format type or a descendant of it.
    pub fn is_format_type(&self, type_tag: &str, owner: &str) -> bool {
        format_ancestors(&self.formats, type_tag).any(|id| id == owner)
    }

    fn declaration(&self, id: &str) -> Option<(&[TagReference], &Members)> {
        if let Some(tag) = self.custom.get(id) {
            return Some((&tag.tags, &tag.properties));
        }
        self.formats
            .get(id)
            .map(|tag| (tag.tags.as_slice(), &tag.properties))
    }

    fn supplied_instance_member(
        &self,
        owner: &str,
        name: &str,
        key: &str,
    ) -> Option<&MemberDefinition> {
        self.formats
            .get(owner)
            .and_then(|tag| tag.properties.get(name))
            .or_else(|| {
                builtins::node_members(owner)
                    .iter()
                    .find_map(|(id, member)| (*id == key).then_some(member))
            })
    }

    pub fn assignable_tags(&self) -> impl Iterator<Item = &str> {
        self.tag_names()
    }

    /// Commands take precedence over actions, even while another prototype is unavailable.
    pub fn declaration_marker(&self, id: &str) -> char {
        self.classify_declaration(id).1
    }

    pub fn declaration_label(&self, id: &str) -> String {
        format!("{}{id}", self.declaration_marker(id))
    }

    /// Action membership takes precedence when a declaration also inherits a property.
    pub fn catalog_kind(&self, id: &str) -> CatalogKind {
        self.classify_declaration(id).0
    }

    fn classify_declaration(&self, id: &str) -> (CatalogKind, char) {
        let mut kind = CatalogKind::Tag;
        let mut command = false;
        self.visit_known_prototypes(std::iter::once(id), |parent| match parent {
            COMMAND if parent != id => command = true,
            ACTION => kind = CatalogKind::Action,
            PROPERTY if parent != id && kind == CatalogKind::Tag => kind = CatalogKind::Property,
            _ => {}
        });
        if self
            .formats
            .get(id)
            .is_some_and(|tag| tag.value_plugin.is_some())
        {
            kind = CatalogKind::Tag;
        }
        let marker = if command {
            '>'
        } else if kind == CatalogKind::Action {
            '@'
        } else {
            '#'
        };
        (kind, marker)
    }

    pub fn tag_source(&self, id: &str) -> Option<TagSource<'_>> {
        if builtins::description(id).is_some() {
            return Some(TagSource::Builtin);
        }
        if self.custom.contains_key(id) {
            return Some(TagSource::Project);
        }
        let tag = self.formats.get(id)?;
        tag.view_plugin
            .as_deref()
            .map(TagSource::View)
            .or_else(|| tag.value_plugin.as_deref().map(TagSource::Value))
            .or_else(|| tag.format_plugin.as_deref().map(TagSource::Format))
    }

    /// The tag references available in the resolved project catalog.
    pub fn tag_names(&self) -> impl Iterator<Item = &str> {
        [
            ROOT, TAG, NODE, PROPERTY, ARGUMENT, ACTION, COMMAND, TYPE, RULE,
        ]
        .into_iter()
        .chain(type_entities::BUILTINS.keys().map(String::as_str))
        .chain(
            self.custom
                .keys()
                .chain(self.formats.keys())
                .map(String::as_str),
        )
        .collect::<BTreeSet<_>>()
        .into_iter()
    }

    pub fn contains_tag(&self, id: &str) -> bool {
        builtins::description(id).is_some()
            || self.custom.contains_key(id)
            || self.formats.contains_key(id)
    }

    fn prototype_type(&self, id: &str) -> Option<&str> {
        if let Some(tag) = self.custom.get(id) {
            return Some(self.custom_base(tag));
        }
        if self.contains_tag(id) {
            declaration_type(id, self.formats.get(id))
        } else {
            None
        }
    }

    fn prototype_edges<'a>(&'a self, id: &str, edges: PrototypeEdges) -> Option<Vec<&'a str>> {
        self.contains_tag(id).then(|| {
            self.prototype_type(id)
                .into_iter()
                .chain(
                    self.declared_tag_refs(id)
                        .filter(|reference| {
                            !matches!(edges, PrototypeEdges::Required) || reference.contributes()
                        })
                        .map(TagReference::id),
                )
                .collect()
        })
    }

    pub fn tag_description(&self, id: &str) -> Option<&str> {
        if let Some(description) = builtins::description(id) {
            return Some(description);
        }
        self.custom
            .get(id)
            .and_then(|tag| tag.description.as_deref())
            .or_else(|| self.formats.get(id)?.description.as_deref())
    }

    pub fn property_definition(&self, key: &str) -> Option<PropertyDefinition> {
        Some(self.resolve_member_choices(self.declared_property_definition(key)?))
    }

    pub fn resolve_member_choices(&self, mut definition: PropertyDefinition) -> PropertyDefinition {
        if definition.kind().map(ValueType::choice_kind) == Some(ValueType::Tag) {
            let choices = match definition.choices.declared() {
                None | Some([]) => self
                    .tag_names()
                    .map(|tag| FieldValue::Text(tag.into()))
                    .collect(),
                Some(choices) => choices
                    .iter()
                    .filter(
                        |value| matches!(value, FieldValue::Text(tag) if self.contains_tag(tag)),
                    )
                    .cloned()
                    .collect(),
            };
            definition.choices.resolve(choices);
        }
        definition
    }

    /// Metadata as declared by its owner, before the editor resolves available tag choices.
    pub fn declared_property_definition(&self, key: &str) -> Option<PropertyDefinition> {
        let (owner, name) = key.rsplit_once('.')?;
        let extension = self.extensions.get(owner);
        let mut definition = builtins::property(key).or_else(|| {
            self.declaration(owner)
                .and_then(|(_, members)| members.get(name))
                .or_else(|| extension?.properties.get(name))
                .map(MemberDefinition::property_definition)
        })?;
        if let Some(setting) = extension.and_then(|e| e.property_overrides.get(name)) {
            definition.show_when_empty = Some(setting.show_when_empty);
        }
        definition.required |= ["tag-definitions", "tag-extensions"]
            .iter()
            .any(|s| self.requirements_in(s, owner).iter().any(|k| k == key));
        Some(definition)
    }

    pub(crate) fn validate(
        &mut self,
        namespaces: impl Iterator<Item = String>,
    ) -> Result<(), DeclarationError> {
        for (owner, tag) in &mut self.custom {
            tag.values.migrate_formula()?;
            tag.properties
                .migrate_requirements(owner, &mut tag.values.requires);
            tag.properties
                .migrate_formulas(|name| tag.computed.contains_key(&format!("{owner}.{name}")));
        }
        for (owner, tag) in &mut self.extensions {
            tag.values.migrate_formula()?;
            tag.properties
                .migrate_requirements(owner, &mut tag.values.requires);
            tag.properties.migrate_formulas(|_| false);
        }
        self.package_namespaces = namespaces.collect();
        // Package manifests supply shared list declarations after reading the project configuration.
        if self
            .referenced_format_tags()
            .iter()
            .any(|id| Self::is_list_tag(id))
        {
            self.package_namespaces.insert("utils".into());
        }
        if self.package_namespaces.contains("system") {
            return Err("system is reserved for built-in tags".into());
        }
        // A format can contribute commands that inherit from the shared protocol namespace.
        if self
            .referenced_format_tags()
            .iter()
            .any(|id| id.starts_with("lsp."))
        {
            self.package_namespaces.insert("lsp".into());
        }
        if self.is_empty() {
            return Ok(());
        }
        let formats: BTreeSet<_> = self.package_namespaces.iter().map(String::as_str).collect();
        self.validate_extensions(&formats)?;
        if let Some(tag) = self
            .configured_tag_values()
            .find(|tag| !self.contains_tag(tag) && !is_format_reference(tag, &formats))
        {
            return Err(self.tag_reference_error(tag, format!("unknown tag reference {tag:?}")));
        }
        for (id, tag) in &self.custom {
            if !self.valid_project_tag_name(id) {
                return Err(format!("invalid or reserved tag {id:?}").into());
            }
            if let Some(name) = tag
                .properties
                .keys()
                .find(|name| !valid_property_name(name))
            {
                return Err(format!("{id}: invalid property name {name:?}").into());
            }
            extensions::validate_children(id, &tag.children)?;
            for (verb, target) in &tag.actions {
                match verb {
                    ActionVerb::Workspace if !ActionId::is_workspace_id(target) => {
                        return Err(format!("{id}: invalid workspace action ID {target:?}").into());
                    }
                    ActionVerb::CreateNode if !is_format_reference(target, &formats) => {
                        return Err(format!("{id}: invalid create child type {target:?}").into());
                    }
                    ActionVerb::SetProperty
                        if !matches!(
                            target.as_str(),
                            "system.root.name" | "system.node.content"
                        ) && !target.rsplit_once('.').is_some_and(|(owner, property)| {
                            is_format_reference(owner, &formats) && format_segment(property)
                        }) =>
                    {
                        return Err(format!("{id}: invalid set-property target {target:?}").into());
                    }
                    _ => {}
                }
            }
            for prototype in std::iter::once(tag.type_tag.as_str())
                .chain(self.declared_tag_refs(id).map(TagReference::id))
            {
                if !self.custom.contains_key(prototype)
                    && builtins::description(prototype).is_none()
                    && !is_format_reference(prototype, &formats)
                {
                    return Err(format!("{id}: unknown tag {prototype:?}").into());
                }
            }
        }
        self.validate_hierarchy(PrototypeEdges::BeforeFormatResolution)?;
        self.validate_rules(PrototypeEdges::BeforeFormatResolution)?;
        self.validate_expressions()?;
        self.validate_tag_fields()?;
        self.validate_creation_declarations()?;
        self.validate_requirements()?;
        self.validate_child_defaults()?;
        Ok(())
    }

    fn validate_hierarchy(&self, edges: PrototypeEdges) -> Result<(), String> {
        let ids = self
            .custom
            .keys()
            .chain(self.formats.keys())
            .chain(self.extensions.keys())
            .map(String::as_str);
        self.prototype_routes(ids, edges)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }

    /// Inspect available contributors even before all plugins load. Return whether the walk was complete.
    /// Grants and effective values must use the strict walk instead.
    fn visit_known_prototypes<'a>(
        &'a self,
        ids: impl DoubleEndedIterator<Item = &'a str>,
        mut visit: impl FnMut(&'a str),
    ) -> bool {
        let mut complete = true;
        let Ok(routes) = model::walk(ids, |id| {
            let parents = self.prototype_edges(id, PrototypeEdges::Required);
            complete &= parents.is_some();
            Ok::<_, ()>(parents)
        }) else {
            return false;
        };
        for route in routes {
            visit(route.owner);
        }
        complete
    }

    /// Visit each declaration after its contributing prototypes, once across all roots, preserving assignment order.
    pub fn visit_prototypes<'a>(
        &'a self,
        ids: impl DoubleEndedIterator<Item = &'a str>,
        mut visit: impl FnMut(&'a str),
    ) -> Result<(), AssignmentError> {
        for route in self.prototype_routes(ids, PrototypeEdges::Required)? {
            visit(route.owner);
        }
        Ok(())
    }

    fn prototype_routes<'a>(
        &'a self,
        ids: impl DoubleEndedIterator<Item = &'a str>,
        edges: PrototypeEdges,
    ) -> Result<Vec<Visit<'a>>, AssignmentError> {
        model::walk(ids, |id| {
            if matches!(edges, PrototypeEdges::BeforeFormatResolution) && !self.contains_tag(id) {
                return Ok(None);
            }
            if self.deferred_tags.contains(id) {
                if matches!(edges, PrototypeEdges::All) {
                    return Ok(None);
                }
                return Err(AssignmentError::UnavailableTag(id.into()));
            }
            self.prototype_edges(id, edges)
                .map(Some)
                .ok_or_else(|| AssignmentError::Invalid(format!("unresolved tag {id:?}")))
        })
        .map_err(|e| match e {
            WalkError::Cycle(id) => {
                AssignmentError::Invalid(format!("cyclic tag hierarchy involving {id}"))
            }
            WalkError::Lookup(e) => e,
        })
    }

    fn declared_actions<'a>(&'a self, owner: &str, mut visit: impl FnMut(ActionVerb, &'a str)) {
        if owner == ROOT {
            visit(ActionVerb::SetProperty, "system.root.name");
        } else if owner == TAG {
            visit(ActionVerb::AddProperty, "");
        } else if owner == PROPERTY {
            visit(ActionVerb::UnsetValue, "");
            visit(ActionVerb::RestoreValue, "");
            visit(ActionVerb::DeleteProperty, "");
            visit(ActionVerb::AppendListItem, "");
        } else if owner == NODE {
            visit(ActionVerb::DeleteNode, "subtree");
            visit(ActionVerb::MoveNode, "subtree");
        } else if let Some(tag) = self.custom.get(owner) {
            for (verb, target) in &tag.actions {
                visit(*verb, target);
            }
        } else if let Some(tag) = self.formats.get(owner) {
            for grant in &tag.actions {
                visit(ActionVerb::CreateNode, grant.child_type());
            }
            for id in &tag.workspace_actions {
                visit(ActionVerb::Workspace, id);
            }
            for property in &tag.set_properties {
                visit(ActionVerb::SetProperty, property);
            }
        }
    }

    /// Child types granted by the node's type and assigned tags, including their contributing tags.
    pub fn create_grants(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<BTreeSet<&str>, AssignmentError> {
        let base = Some(type_tag).filter(|id| self.formats.contains_key(*id));
        let roots = base.into_iter().chain(tags.iter().map(String::as_str));
        let mut allowed = BTreeSet::new();
        self.visit_prototypes(roots, |owner| {
            self.declared_actions(owner, |verb, target| {
                if verb == ActionVerb::CreateNode {
                    allowed.insert(target);
                }
            });
        })?;
        Ok(allowed)
    }

    /// Resolve a source property's qualified declaration through the target's effective tags.
    pub fn grants_property(
        &self,
        type_tag: &str,
        tags: &[String],
        key: &str,
    ) -> Result<bool, AssignmentError> {
        if !self.is_format_member(type_tag, key) {
            return Ok(false);
        }
        self.grants_action(type_tag, tags, |verb, target| {
            verb == ActionVerb::SetProperty && target == key
        })
    }

    /// The node prototype grants deletion of the selected source subtree.
    pub fn grants_delete(&self, type_tag: &str) -> Result<bool, AssignmentError> {
        self.grants_action(type_tag, &[], |verb, _| verb == ActionVerb::DeleteNode)
    }

    pub fn grants_move(&self, type_tag: &str) -> Result<bool, AssignmentError> {
        self.grants_action(type_tag, &[], |verb, _| verb == ActionVerb::MoveNode)
    }

    /// Only the receiving prototype can authorize insertion of an existing subtree.
    pub fn accepts_subtree(&self, parent: &str, tags: &[String], child: &str) -> bool {
        matches!(
            self.prototype_field_value(parent, tags, "system.node.receives"),
            Some(FieldValue::Texts(types)) if types.iter().any(|id| id == child)
        )
    }

    fn grants_action(
        &self,
        type_tag: &str,
        tags: &[String],
        matches: impl Fn(ActionVerb, &str) -> bool,
    ) -> Result<bool, AssignmentError> {
        let roots = std::iter::once(type_tag).chain(tags.iter().map(String::as_str));
        for route in self.prototype_routes(roots, PrototypeEdges::Required)? {
            let mut granted = false;
            self.declared_actions(route.owner, |verb, target| {
                granted |= matches(verb, target);
            });
            if granted {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn declared_children(&self, id: &str) -> impl Iterator<Item = &String> {
        self.custom
            .get(id)
            .map(|tag| &tag.children)
            .or_else(|| self.formats.get(id).map(|tag| &tag.children))
            .into_iter()
            .chain(self.extensions.get(id).map(|tag| &tag.children))
            .flatten()
    }

    /// The named children supplied by the node's type, applied tags and their contributing tags.
    pub fn required_children(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<Vec<&str>, AssignmentError> {
        let mut names = IndexSet::new();
        // A scanner-only component can supply a kind without a loaded declaration.
        let type_tag = Some(type_tag).filter(|id| self.contains_tag(id));
        self.visit_prototypes(
            type_tag.into_iter().chain(tags.iter().map(String::as_str)),
            |id| names.extend(self.declared_children(id).map(String::as_str)),
        )?;
        Ok(names.into_iter().collect())
    }

    fn node_members<'a>(
        &'a self,
        type_tag: Option<&str>,
        ids: &[String],
    ) -> Result<IndexMap<String, &'a MemberDefinition>, AssignmentError> {
        let mut members = IndexMap::from([
            ("system.root.description".to_string(), &DESCRIPTION),
            ("system.root.show-when-empty".to_string(), &SHOW_WHEN_EMPTY),
            (
                "system.tag.final".into(),
                &MemberDefinition::Type(ValueType::Boolean),
            ),
        ]);
        let type_tag = type_tag.filter(|id| self.contains_tag(id));
        self.visit_prototypes(type_tag.into_iter(), |id| {
            if id == NODE {
                members.extend(
                    builtins::node_members(id)
                        .iter()
                        .map(|(key, def)| ((*key).to_owned(), def)),
                );
            }
            if let Some(custom) = self.custom.get(id) {
                members.extend(
                    custom
                        .properties
                        .iter()
                        .map(|(name, member)| (format!("{id}.{name}"), member)),
                );
            }
            if let Some(extension) = self.extensions.get(id) {
                members.extend(
                    extension
                        .properties
                        .iter()
                        .map(|(name, member)| (format!("{id}.{name}"), member)),
                );
            }
        })?;
        self.visit_prototypes(ids.iter().map(String::as_str), |id| {
            for (key, declaration) in builtins::node_members(id) {
                members.insert((*key).into(), declaration);
            }
            if let Some((_, properties)) = self.declaration(id) {
                members.extend(
                    properties
                        .iter()
                        .map(|(name, member)| (format!("{id}.{name}"), member)),
                );
            }
            if let Some(extension) = self.extensions.get(id) {
                members.extend(
                    extension
                        .properties
                        .iter()
                        .map(|(name, member)| (format!("{id}.{name}"), member)),
                );
            }
        })?;
        Ok(members)
    }

    fn read_only_computations(&self, owner: &str) -> impl Iterator<Item = &str> {
        self.expressions_on(owner)
            .into_iter()
            .flat_map(|expressions| expressions.keys().map(String::as_str))
            // A node may override its presentation template, including explicitly clearing it.
            .filter(|key| *key != "system.node.label")
    }

    fn computed_instance_members<'a>(
        &'a self,
        type_tag: Option<&'a str>,
        tags: &'a [String],
    ) -> Result<BTreeSet<&'a str>, AssignmentError> {
        let roots = type_tag
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        let mut keys = BTreeSet::new();
        self.visit_prototypes(roots, |id| {
            keys.extend(self.read_only_computations(id));
        })?;
        Ok(keys)
    }

    /// Writable instance fields retain the qualified key of the tag that declared them.
    pub fn writable_instance_members(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<BTreeMap<String, ValueType>, AssignmentError> {
        let computed = self.computed_instance_members(Some(type_tag), tags)?;
        Ok(self
            .node_members(Some(type_tag), tags)?
            .into_iter()
            .filter(|(key, _)| {
                self.property_view(key).is_none()
                    && !self.is_format_member(type_tag, key)
                    && !computed.contains(key.as_str())
            })
            .map(|(key, decl)| (key, decl.settings().0))
            .collect())
    }

    /// Resolve an assignment in display order. Member keys retain the declaring tag through every inheritance path.
    pub fn assignment(&self, fields: &Fields) -> Result<TagAssignment, AssignmentError> {
        self.assignment_for_type(None, fields)
    }

    pub fn assignment_for_type(
        &self,
        type_tag: Option<&str>,
        fields: &Fields,
    ) -> Result<TagAssignment, AssignmentError> {
        self.assignment_with_members(type_tag, fields, &Members::default(), &BTreeSet::new())
    }

    pub fn assignment_for_entry(
        &self,
        type_tag: Option<&str>,
        entry: &ViewEntry,
    ) -> Result<TagAssignment, AssignmentError> {
        if entry.fields.contains_key("tags") && entry.owned_empty.contains("system.root.tags") {
            return Err(AssignmentError::Invalid(
                "tags cannot be both populated and owned-empty".into(),
            ));
        }
        let tags = entry.assigned_tags();
        let required = self.requirements(type_tag.unwrap_or_default(), tags)?;
        for key in &entry.owned_empty {
            if required.contains_key(key)
                || entry.requires.contains(key)
                || self.entry_property_definition(entry, key).is_none()
            {
                return Err(AssignmentError::Invalid(format!("{key} cannot be unset")));
            }
        }
        for key in required.keys().chain(&entry.requires) {
            if let Some(value) = entry.fields.get(key)
                && let Some(mut definition) = self.entry_property_definition(entry, key)
            {
                // The raw contribution is type checked below. A custom formula can turn an
                // empty contribution into a valid required result.
                if self.custom_formula(&definition).is_some() {
                    continue;
                }
                definition.required = true;
                let union = if self.formula(&definition) == Some(formula::UNION) {
                    definition.kind().and_then(|kind| {
                        self.union_value(type_tag.unwrap_or_default(), tags, key, kind, Some(value))
                    })
                } else {
                    None
                };
                if definition
                    .kind()
                    .and_then(|kind| kind.display(union.as_ref().unwrap_or(value)))
                    .and_then(|s| definition.parse(&s))
                    .is_none()
                {
                    return Err(AssignmentError::Invalid(format!(
                        "{key}: invalid required value"
                    )));
                }
            }
        }
        self.assignment_with_members(
            type_tag,
            &entry.fields,
            &entry.properties,
            &entry.owned_empty,
        )
    }

    fn assignment_with_members(
        &self,
        type_tag: Option<&str>,
        fields: &Fields,
        local: &Members,
        owned_empty: &BTreeSet<String>,
    ) -> Result<TagAssignment, AssignmentError> {
        if let Some((key, view)) = fields
            .keys()
            .find_map(|key| self.property_view(key).map(|view| (key, view)))
        {
            return Err(AssignmentError::Invalid(format!(
                "{key} belongs to view {view:?} and cannot be set in @tags.yaml"
            )));
        }
        if let Some(type_tag) = type_tag
            && let Some(key) = fields
                .keys()
                .find(|key| self.is_format_member(type_tag, key))
        {
            return Err(AssignmentError::Invalid(format!(
                "{key} is supplied by the node's base #{type_tag} and cannot be set in @tags.yaml"
            )));
        }
        disabled_actions(fields)?;
        let ids = match fields.get("tags") {
            Some(FieldValue::Texts(ids)) => ids.as_slice(),
            None => &[],
            _ => {
                return Err(AssignmentError::Invalid(
                    "tags must be a list of tag IDs".into(),
                ));
            }
        };
        let mut assignment = TagAssignment::default();
        let mut applied = BTreeSet::new();
        for id in ids {
            if !self.contains_tag(id) {
                return Err(AssignmentError::Invalid(format!("unknown tag {id:?}")));
            }
            if applied.insert(id.as_str()) {
                assignment.tags.push((id.clone(), self.tag_color(id)));
            }
        }
        let computed = self.computed_instance_members(type_tag, ids)?;
        if let Some(key) = fields
            .keys()
            .chain(owned_empty)
            .find(|key| computed.contains(key.as_str()) || self.computed_member(key))
        {
            return Err(AssignmentError::Invalid(format!(
                "{key} is computed and cannot be set in @tags.yaml"
            )));
        }
        let mut declarations = self.node_members(type_tag, ids)?;
        for (name, member) in local.iter() {
            self.validate_member(name, member)
                .map_err(AssignmentError::Declaration)?;
            declarations.insert(format!("@self.{name}"), member);
        }
        for (key, value) in fields {
            if matches!(key.as_str(), "tags" | DISABLED_ACTIONS) || declarations.contains_key(key) {
                continue;
            }
            // An unassigned tag's saved fields remain typed and are hidden until it is applied again.
            let member = self
                .project_property_source(key)
                .map(|(_, member)| member)
                .or_else(|| {
                    let (owner, name) = key.rsplit_once('.')?;
                    self.supplied_instance_member(owner, name, key)
                })
                .ok_or_else(|| {
                    AssignmentError::Invalid(format!("undeclared or read-only property {key:?}"))
                })?;
            self.checked_assignment_value(local, key, member, value)?;
        }
        let mut label_keys: Vec<_> = declarations.keys().cloned().collect();
        label_keys
            .extend(["system.root.base", "system.root.tags", "system.root.name"].map(String::from));
        let labels = distinct_labels(&label_keys);
        for (key, declaration) in &declarations {
            let Some(value) = fields.get(key) else {
                continue;
            };
            let (ty, inline) = declaration.settings();
            let value = self.checked_assignment_value(local, key, declaration, value)?;
            assignment.properties.push(TagProperty {
                kind: ty,
                inline,
                key: key.clone(),
                label: labels[key.as_str()].to_owned(),
                value,
            });
        }
        assignment.member_keys = declarations.into_keys().collect();
        Ok(assignment)
    }

    fn checked_assignment_value(
        &self,
        local: &Members,
        key: &str,
        member: &MemberDefinition,
        value: &FieldValue,
    ) -> Result<String, AssignmentError> {
        let kind = member.settings().0;
        let text = kind.display(value).ok_or_else(|| {
            AssignmentError::Invalid(format!("{key}: expected a permitted {}", kind.type_name()))
        })?;
        self.member_definition(local, key)
            .and_then(|mut definition| {
                // Stored contributions are type checked even when the owner is unassigned.
                definition.required = false;
                definition.parse(&text)
            })
            .ok_or_else(|| {
                AssignmentError::Invalid(format!("{key}: value is outside its declaration"))
            })?;
        Ok(text)
    }

    /// Validate a replacement against the current assignment and its declaration.
    pub fn parse_edit(
        &self,
        fields: &Fields,
        key: &str,
        draft: &str,
    ) -> Result<FieldValue, String> {
        let assignment = self.assignment(fields).map_err(|error| error.to_string())?;
        let ty = assignment
            .properties
            .iter()
            .find(|property| property.key == key)
            .ok_or_else(|| format!("no writable property {key:?}"))?
            .kind;
        let definition = self
            .property_definition(key)
            .ok_or_else(|| format!("unknown declaration {key}"))?;
        definition
            .parse(draft)
            .ok_or_else(|| format!("{key}: expected {ty}"))
    }
}

/// Shortest distinguishing suffixes among the supplied declaration keys.
pub fn distinct_labels(keys: &[String]) -> BTreeMap<&str, &str> {
    label_suffixes(keys.iter().map(|key| {
        let local = key.rsplit('.').next().unwrap_or(key);
        (key.as_str(), local)
    }))
}

/// A legacy provider's local name may itself contain dots. Keep it intact when shortening its path.
pub fn label_suffixes<'a>(
    paths: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<&'a str, &'a str> {
    let paths: Vec<_> = paths.into_iter().collect();
    let suffixes = |path: &'a str, local: &str| {
        path.strip_suffix(local)
            .unwrap_or("")
            .rmatch_indices('.')
            .map(move |(dot, _)| &path[dot + 1..])
            .chain(std::iter::once(path))
    };
    let mut counts = BTreeMap::<&str, usize>::new();
    for &(path, local) in &paths {
        for suffix in suffixes(path, local) {
            *counts.entry(suffix).or_default() += 1;
        }
    }
    paths
        .into_iter()
        .map(|(path, local)| {
            let label = suffixes(path, local)
                .find(|suffix| counts[suffix] == 1)
                .unwrap_or(path);
            (path, label)
        })
        .collect()
}
