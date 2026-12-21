//! Effective tag declarations used for outline presentation and property inspection.

use ardent_model::{Choice, Contribution};
use std::collections::BTreeMap;
use std::ops::Range;

use indexmap::{IndexMap, IndexSet};

use super::{
    ActionVerb, AssignmentError, DeclarationError, DeclarationValue, FormatTag, MemberDefinition,
    Members, NODE, PropertyExpression, PrototypeEdges, ROOT, TAG, TagDefinitions, builtins,
};
use super::{PropertyBinding, PropertyDefinition, ValueType};
use crate::actions::{ActionParameter, ArgumentEditor, NodeEditDeclaration, PrimaryAction};
use crate::commands::{CommandId, Operation};
use crate::outline::{self, Node};
use crate::theme::Rgb;
use crate::view::FieldValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationSource {
    Core,
    Format,
    Project,
}

/// Effective empty-node visibility and the tag supplying it, before per-node overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowWhenEmpty<'a> {
    pub value: bool,
    pub owner: &'a str,
    pub source: DeclarationSource,
}

type ActionChoices<'catalog, 'instance> = IndexMap<(ActionVerb, &'catalog str), Choice<'instance>>;

/// A source action granted by the inspected tag or its contributing tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionDeclaration {
    pub verb: ActionVerb,
    pub target: String,
    pub granted_by: Vec<String>,
}

/// The summary labels an action choice even when the instance has no description of its own.
pub struct ActionMetadata<'a> {
    pub prototype: &'a str,
    pub summary: &'a str,
    pub description: Option<&'a str>,
    pub call: Option<Operation>,
}

/// The definition inspected when a reader follows a tag value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagMetadata {
    /// The definition's immediate base. The root has none.
    pub type_tag: Option<String>,
    /// Tag references declared on this definition, including optional applications, in declaration order.
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub color: Option<Rgb>,
    pub is_final: bool,
    pub show_when_empty: bool,
    pub edit_action: Option<NodeEditDeclaration>,
    pub children: Vec<String>,
    pub actions: Vec<ActionDeclaration>,
    /// Qualified property declarations in inheritance order.
    pub properties: Vec<String>,
}

/// Keep the rich signature while resolving the ordinary list value of system.action.arguments.
pub(super) enum PrototypeField<'a> {
    Value(FieldValue),
    Arguments(&'a Members),
}

impl TagDefinitions {
    /// Membership follows the same graph as declarations. A grant is checked separately.
    pub fn commands(&self, base: &str, tags: &[String]) -> BTreeMap<CommandId, String> {
        self.command_union(base, tags).1
    }

    pub(super) fn commands_on<'a>(
        &'a self,
        owner: &'a str,
    ) -> impl Iterator<Item = (CommandId, &'a str)> {
        let builtins = builtins::NODE_COMMANDS
            .iter()
            .copied()
            .filter(move |_| owner == NODE);
        let provided = self.formats.get(owner).into_iter().flat_map(|tag| {
            tag.commands
                .iter()
                .map(|(key, title)| (key.as_str(), title.as_str()))
        });
        builtins
            .chain(provided)
            .filter_map(|(key, title)| Some((CommandId::new(key)?, title)))
    }

    pub(super) fn command_union(
        &self,
        base: &str,
        tags: &[String],
    ) -> (Option<FieldValue>, BTreeMap<CommandId, String>) {
        let mut titles = BTreeMap::new();
        let mut lists = Vec::new();
        let roots = std::iter::once(base).chain(tags.iter().map(String::as_str));
        if self
            .visit_prototypes(roots, |owner| {
                let mut ids = Vec::new();
                for (id, title) in self.commands_on(owner) {
                    ids.push(id.to_string());
                    titles.insert(id, title.to_owned());
                }
                if !ids.is_empty() {
                    lists.push(FieldValue::Texts(ids));
                }
            })
            .is_err()
        {
            return Default::default();
        }
        let values = super::formula::union_lists(ValueType::CommandList, lists);
        (values, titles)
    }

    /// A tag can inspect its own field even when instances may not inherit its value.
    pub fn tag_property_value(&self, owner: &str, key: &str) -> Option<String> {
        let value = self.tag_property(owner, key).effective.ok()??;
        self.display_field(key, &value)
    }

    pub fn local_tag_field_value(&self, owner: &str, key: &str) -> Option<&DeclarationValue> {
        self.tag_fields(owner)?.fields.get(key)
    }

    pub fn local_tag_field(&self, owner: &str, key: &str) -> Option<String> {
        let value = self.local_tag_field_value(owner, key)?;
        self.declared_property_definition(key)?
            .kind()?
            .display(&value.value())
    }

    /// The value supplied by a node's base and assigned tags when its own bindings and named defaults are absent.
    pub fn prototype_value(&self, type_tag: &str, tags: &[String], key: &str) -> Option<String> {
        let value = self.prototype_field_value(type_tag, tags, key)?;
        self.display_field(key, &value)
    }

    fn display_field(&self, key: &str, value: &FieldValue) -> Option<String> {
        if matches!(key, "system.tag.color" | "system.property.formula") {
            return ValueType::String.display(value);
        }
        self.declared_property_definition(key)?
            .kind()?
            .display(value)
    }

    /// Initial text for an instance label override and the CEL source or condition to recheck on save.
    /// Call only when neither the instance nor its defaults supplies a literal label.
    pub fn computed_label_for_edit(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> (String, Option<String>) {
        let mut expression = None;
        let roots = Some(type_tag)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        self.visit_known_prototypes(roots, |id| {
            if let Some(label) = self
                .expressions_on(id)
                .and_then(|rules| rules.get("system.node.label"))
            {
                expression = Some(label);
            }
        });
        match expression {
            Some(PropertyExpression::Template(text)) => (text.clone(), None),
            Some(PropertyExpression::Formula(text)) => (String::new(), Some(text.clone())),
            Some(PropertyExpression::ConditionalTemplate { when, template }) => {
                (template.clone(), Some(when.clone()))
            }
            _ => (String::new(), None),
        }
    }

    /// The typed value supplied by the last provider in prototype order.
    pub fn prototype_field_value(
        &self,
        type_tag: &str,
        tags: &[String],
        key: &str,
    ) -> Option<FieldValue> {
        self.resolve_property(type_tag, tags, key, PropertyBinding::default())
            .effective
            .ok()
            .flatten()
    }

    pub(super) fn inherited_field(
        &self,
        type_tag: &str,
        tags: &[String],
        key: &str,
        definition: Option<&PropertyDefinition>,
    ) -> Option<FieldValue> {
        if self.formula(definition?).is_none() {
            return builtins::default_value(key);
        }
        match key {
            "system.node.edit-action" => {
                self.edit_action_from(type_tag, tags)
                    .map(|(_, edit)| match edit.action {
                        PrimaryAction::SetProperty(key) => {
                            FieldValue::Text(format!("@set-property {key}"))
                        }
                    })
            }
            "system.root.show-when-empty" => {
                Some(FieldValue::Flag(self.visibility_from(type_tag, tags).value))
            }
            _ => self.replacement_value(type_tag, tags, key),
        }
        .or_else(|| builtins::default_value(key))
    }

    pub fn replacement_value(
        &self,
        type_tag: &str,
        tags: &[String],
        key: &str,
    ) -> Option<FieldValue> {
        if key == "system.tag.requires" {
            return Some(FieldValue::Texts(
                self.requirements(type_tag, tags)
                    .ok()?
                    .into_keys()
                    .collect(),
            ));
        }
        if key == "system.root.commands" {
            return self.command_union(type_tag, tags).0;
        }
        Some(match self.prototype_field(type_tag, tags, key)? {
            PrototypeField::Value(value) => value,
            PrototypeField::Arguments(members) => {
                FieldValue::Texts(members.keys().cloned().collect())
            }
        })
    }

    /// Resolve the argument contract on the inspected action or command.
    pub fn parameters(&self, owner: &str, key: &str) -> Option<Vec<ActionParameter>> {
        match self.prototype_field(owner, &[], key)? {
            PrototypeField::Arguments(members) => Some(members.action_parameters()),
            PrototypeField::Value(_) => None,
        }
    }

    fn prototype_field(
        &self,
        type_tag: &str,
        tags: &[String],
        key: &str,
    ) -> Option<PrototypeField<'_>> {
        if matches!(key, "system.action.arguments" | "system.command.arguments")
            && !self.matches_tag(type_tag, tags, key.strip_suffix(".arguments")?)
        {
            return None;
        }
        let roots = Some(type_tag)
            .filter(|id| self.contains_tag(id))
            .into_iter()
            .chain(tags.iter().map(String::as_str));
        let routes = self
            .prototype_routes(roots, PrototypeEdges::Required)
            .ok()?;
        match routes
            .iter()
            .rev()
            .find_map(|route| self.prototype_input(route.owner, key))?
        {
            Contribution::Set(value) => Some(value),
            Contribution::Clear => None,
        }
    }

    pub(super) fn prototype_input(
        &self,
        owner: &str,
        key: &str,
    ) -> Option<Contribution<PrototypeField<'_>>> {
        let field = |value| Contribution::Set(PrototypeField::Value(value));
        if key == "system.tag.color" {
            return self.custom.get(owner).map(|tag| match tag.color {
                Some(color) => field(FieldValue::Text(color.to_string())),
                None => Contribution::Clear,
            });
        }
        if let Some(tag) = self.tag_fields(owner) {
            if tag.owned_empty.contains(key) {
                return Some(if key == "system.node.label" {
                    field(FieldValue::Text(String::new()))
                } else {
                    Contribution::Clear
                });
            }
            if let Some(value) = tag.fields.get(key) {
                return Some(field(value.value()));
            }
        }
        if self
            .expressions_on(owner)
            .is_some_and(|rules| rules.contains_key(key))
        {
            return Some(Contribution::Clear);
        }
        let format = self
            .formats
            .get(owner)
            .or_else(|| super::type_entities::BUILTINS.get(owner))?;
        if matches!(key, "system.action.arguments" | "system.command.arguments")
            && let Some(signature) = &format.arguments
        {
            return Some(Contribution::Set(PrototypeField::Arguments(signature)));
        }
        format.fields.get(key).map(|value| field(value.value()))
    }

    pub fn tag_color(&self, id: &str) -> Option<Rgb> {
        self.custom.get(id).and_then(|tag| tag.color)
    }

    pub fn has_required_tag_applications(&self) -> bool {
        self.custom
            .keys()
            .chain(self.formats.keys())
            .chain(self.extensions.keys())
            .any(|owner| self.instance_tags(owner).next().is_some())
    }

    pub(super) fn instance_tags<'a>(&'a self, owner: &'a str) -> impl Iterator<Item = &'a str> {
        let local = self
            .declaration(owner)
            .into_iter()
            .flat_map(|(tags, _)| tags)
            .filter(|r| matches!(r, super::TagReference::Application(_)));
        local
            .chain(
                self.extensions
                    .get(owner)
                    .into_iter()
                    .flat_map(|ext| &ext.tags),
            )
            .filter(|r| r.contributes())
            .map(|r| r.id())
    }

    /// Additional tags this type or authored tag applies to its instances, including inherited requirements.
    pub fn required_tags(&self, owner: &str) -> Result<Vec<String>, AssignmentError> {
        let mut tags = IndexSet::new();
        if self.contains_tag(owner) {
            self.visit_prototypes(std::iter::once(owner), |id| {
                tags.extend(self.instance_tags(id).map(str::to_owned));
            })?;
        }
        Ok(tags.into_iter().collect())
    }

    /// The displayed owner in a qualified member name, including a shortened dotted tag ID.
    pub fn property_owner_color(
        &self,
        key: &str,
        display_name: &str,
    ) -> Option<(Range<usize>, Rgb)> {
        let (owner, _) = key.rsplit_once('.')?;
        let color = self.tag_color(owner)?;
        self.project_property_source(key)?;
        let prefix = key.strip_suffix(display_name)?;
        if !prefix.is_empty() && !prefix.ends_with('.') {
            return None;
        }
        let (displayed_owner, _) = display_name.rsplit_once('.')?;
        Some((0..displayed_owner.len(), color))
    }

    /// Include the opened component's declarations alongside those already resolved for the project.
    pub fn extend_format_metadata(&mut self, formats: BTreeMap<String, FormatTag>) {
        self.deferred_tags.retain(|id| !formats.contains_key(id));
        self.formats.extend(formats);
    }

    /// Bind the file root to the selected scanner's children and grants, keeping applied view mixins.
    pub fn bind_document_root(&mut self, package: &str, id: &str, root: &FormatTag) {
        let Some(resolved) = self.formats.get(id) else {
            return;
        };
        let mut local = root.clone();
        local.format_plugin = Some(package.to_owned());
        for edge in &resolved.tags {
            if self
                .formats
                .get(edge.id())
                .is_some_and(|tag| tag.view_plugin.is_some())
                && !local.tags.contains(edge)
            {
                local.tags.push(edge.clone());
            }
        }
        self.formats.insert(id.to_owned(), local);
    }

    /// Reuse the resolved format declarations when comparing project config revisions during a save.
    pub fn use_format_metadata(&mut self, resolved: &Self) {
        self.formats.clone_from(&resolved.formats);
        self.deferred_tags.clone_from(&resolved.deferred_tags);
    }

    /// Validate a candidate project configuration against the already loaded plugin declarations.
    pub fn resolve_with_metadata(&mut self, resolved: &Self) -> Result<(), DeclarationError> {
        self.resolve_formats(resolved.formats.clone(), resolved.deferred_tags.clone())
    }

    /// Primary source edit from the node type and its contributing tags. Per-node discovery verifies applicability.
    pub fn edit_action(&self, type_tag: &str) -> Option<NodeEditDeclaration> {
        self.edit_action_source(type_tag).map(|(_, action)| action)
    }

    /// The tag whose primary edit applies to instances of this type.
    pub fn edit_action_source(&self, type_tag: &str) -> Option<(&str, NodeEditDeclaration)> {
        self.edit_action_from(type_tag, &[])
    }

    /// The primary action and editor inherited from a node's base and assigned tags, in prototype order.
    pub fn edit_action_from(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Option<(&str, NodeEditDeclaration)> {
        let mut action = None;
        let kind = Some(type_tag).filter(|id| self.contains_tag(id));
        self.visit_prototypes(
            kind.into_iter().chain(tags.iter().map(String::as_str)),
            |id| {
                if id == NODE {
                    action = Some((
                        NODE,
                        NodeEditDeclaration {
                            action: PrimaryAction::SetProperty("system.root.name".into()),
                            editor: ArgumentEditor::SingleLine,
                        },
                    ));
                } else if let Some((owner, tag)) = self.formats.get_key_value(id)
                    && let Some(declaration) = &tag.edit_action
                {
                    action = Some((owner.as_str(), declaration.clone()));
                }
            },
        )
        .ok()?;
        action
    }

    /// The visibility of an empty node of this type before per-node overrides.
    pub fn show_when_empty(&self, type_tag: &str) -> bool {
        self.show_when_empty_source(type_tag).value
    }

    pub fn show_when_empty_source<'a>(&'a self, type_tag: &'a str) -> ShowWhenEmpty<'a> {
        self.visibility_from(type_tag, &[])
    }

    pub fn visibility_from<'a>(
        &'a self,
        type_tag: &'a str,
        tags: &'a [String],
    ) -> ShowWhenEmpty<'a> {
        let local = |owner: &'a str| {
            let project = self
                .extensions
                .get(owner)
                .and_then(|tag| tag.show_when_empty)
                .or_else(|| self.custom.get(owner).and_then(|tag| tag.show_when_empty));
            if let Some(value) = project {
                return Some(ShowWhenEmpty {
                    value,
                    owner,
                    source: DeclarationSource::Project,
                });
            }
            self.formats
                .get(owner)?
                .show_when_empty
                .map(|value| ShowWhenEmpty {
                    value,
                    owner,
                    source: DeclarationSource::Format,
                })
        };
        let mut effective = local(ROOT).unwrap_or(ShowWhenEmpty {
            value: true,
            owner: ROOT,
            source: DeclarationSource::Core,
        });
        let kind = Some(type_tag).filter(|id| self.contains_tag(id));
        self.visit_known_prototypes(
            kind.into_iter().chain(tags.iter().map(String::as_str)),
            |id| {
                if let Some(value) = local(id) {
                    effective = value;
                }
            },
        );
        effective
    }

    /// Return the span of written syntax. For a type whose empty form has delimiters or a keyword,
    /// a zero-width scanner range records where the format can insert the missing syntax.
    pub fn written_range(&self, node: &Node) -> Option<Range<usize>> {
        node.source_range().filter(|range| {
            !range.is_empty()
                || self
                    .formats
                    .get(&node.type_tag)
                    .is_none_or(|tag| tag.empty_spelling.is_none())
                || outline::parent_path(&node.path).is_none()
        })
    }

    /// Whether this node's own source range contains more than whitespace and its format's empty spelling.
    pub fn has_source_content(&self, type_tag: &str, source: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(source) else {
            return true;
        };
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let Some(spelling) = self
            .formats
            .get(type_tag)
            .and_then(|tag| tag.empty_spelling.as_deref())
        else {
            return true;
        };
        !text
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq(spelling.chars())
    }

    pub fn action_metadata<'a>(&'a self, verb: ActionVerb, name: &'a str) -> ActionMetadata<'a> {
        let named = verb == ActionVerb::Workspace && self.matches_tag(name, &[], super::ACTION);
        let prototype = if named { name } else { super::ACTION };
        let summary = if named {
            self.tag_description(name)
        } else {
            None
        };
        ActionMetadata {
            prototype,
            summary: summary.unwrap_or_else(|| verb.description()),
            description: (verb != ActionVerb::Workspace).then(|| verb.description()),
            call: self.action_call(verb, name),
        }
    }

    /// Named actions inherit their call. Direct grants of host actions use the built-in definitions.
    pub fn action_call(&self, verb: ActionVerb, target: &str) -> Option<Operation> {
        if verb == ActionVerb::Workspace {
            if !self.matches_tag(target, &[], super::ACTION) {
                return None;
            }
            let call = self.tag_property_value(target, "system.action.call")?;
            return Operation::parse(&call).filter(|op| op.implements(verb));
        }
        builtins::ACTION_CALLS
            .iter()
            .copied()
            .find(|op| op.implements(verb))
    }

    /// Action-list members inherited by this type and its assigned tags, in contribution order.
    /// Use [`Self::action_declarations`] to find the granted targets for a member.
    pub fn action_verbs(
        &self,
        type_tag: &str,
        assigned: &[String],
    ) -> Result<Vec<ActionVerb>, AssignmentError> {
        let mut verbs = IndexSet::new();
        let tags = std::iter::once(type_tag).chain(assigned.iter().map(String::as_str));
        self.visit_prototypes(tags, |owner| {
            self.declared_verbs(owner, |verb| {
                verbs.insert(verb);
            });
        })?;
        Ok(verbs.into_iter().collect())
    }

    pub(super) fn declared_verbs(&self, owner: &str, mut visit: impl FnMut(ActionVerb)) {
        use ActionVerb::{AddProperty, CreateNode, DeleteNode, MoveNode, SetProperty};
        match owner {
            ROOT => {}
            TAG => [SetProperty, AddProperty].into_iter().for_each(visit),
            NODE => [CreateNode, MoveNode, DeleteNode]
                .into_iter()
                .for_each(visit),
            _ => self.declared_actions(owner, |verb, _| visit(verb)),
        }
    }

    /// Effective actions in contribution order, retaining every tag that declared each choice.
    pub fn action_declarations(
        &self,
        type_tag: &str,
        assigned: &[String],
    ) -> Result<Vec<ActionDeclaration>, AssignmentError> {
        let tags = std::iter::once(type_tag).chain(assigned.iter().map(String::as_str));
        let mut actions = ActionChoices::new();
        for route in self.prototype_routes(tags, PrototypeEdges::Required)? {
            self.declared_actions(route.owner, |verb, target| {
                actions
                    .entry((verb, target))
                    .or_default()
                    .grant(route, None);
            });
        }
        Ok(actions
            .into_iter()
            .map(|((verb, target), choice)| ActionDeclaration {
                verb,
                target: target.to_owned(),
                granted_by: choice
                    .grantors
                    .into_iter()
                    .map(|visit| visit.owner.to_owned())
                    .collect(),
            })
            .collect())
    }

    /// Whether this tag is closed to new declarations. Unknown IDs are closed.
    pub fn is_final(&self, id: &str) -> bool {
        self.custom
            .get(id)
            .map(|tag| tag.is_final)
            .or_else(|| self.formats.get(id).map(|tag| tag.is_final))
            .unwrap_or(true)
    }

    /// Map inspected properties to the first direct prototype that supplied each declaration.
    /// While plugins load, an unresolved branch leaves the other routes intact.
    pub fn property_routes(
        &self,
        roots: &[String],
    ) -> Result<BTreeMap<String, String>, AssignmentError> {
        let roots = roots.iter().map(String::as_str);
        let mut routes = BTreeMap::new();
        for route in self.prototype_routes(roots, PrototypeEdges::BeforeFormatResolution)? {
            for key in self.declared_property_keys(route.owner) {
                routes.entry(key).or_insert_with(|| route.via.to_owned());
            }
        }
        Ok(routes)
    }

    /// Qualified property declarations reached through the type and every listed tag.
    pub fn property_keys(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<Vec<String>, AssignmentError> {
        self.properties_through(type_tag, tags, PrototypeEdges::All)
    }

    pub(super) fn properties_through(
        &self,
        type_tag: &str,
        tags: &[String],
        edges: PrototypeEdges,
    ) -> Result<Vec<String>, AssignmentError> {
        let roots = std::iter::once(type_tag).chain(tags.iter().map(String::as_str));
        let mut keys = IndexSet::new();
        for route in self.prototype_routes(roots, edges)? {
            keys.extend(self.declared_property_keys(route.owner));
        }
        Ok(keys.into_iter().collect())
    }

    /// Qualified keys declared directly on this owner, including its project extension.
    pub fn declared_property_keys(&self, owner: &str) -> impl Iterator<Item = String> {
        builtins::properties(owner)
            .iter()
            .map(|(key, _, _)| (*key).to_owned())
            .chain(
                self.declared_members(owner)
                    .map(move |(name, _)| format!("{owner}.{name}")),
            )
    }

    pub(super) fn declared_members(
        &self,
        owner: &str,
    ) -> impl Iterator<Item = (&String, &MemberDefinition)> {
        self.declaration(owner)
            .map(|(_, properties)| properties)
            .into_iter()
            .chain(
                self.extensions
                    .get(owner)
                    .map(|extension| &extension.properties),
            )
            .flat_map(|properties| properties.iter())
    }

    pub fn inspect_tag(&self, id: &str) -> Option<TagMetadata> {
        let type_tag = self.prototype_type(id).map(str::to_owned);
        let tags = self
            .declared_tag_refs(id)
            .map(|r| r.id().to_owned())
            .collect();
        let mut properties = self.property_keys(id, &[]).ok()?;
        // A project tag can declare requirements even when its explicit base is a node type.
        if (self.custom.contains_key(id)
            || self.formats.contains_key(id)
            || self.extensions.contains_key(id))
            && !properties.iter().any(|key| key == "system.tag.requires")
        {
            properties.push("system.tag.requires".into());
        }
        let mut children = IndexSet::new();
        self.visit_prototypes(std::iter::once(id), |owner| {
            children.extend(self.declared_children(owner).cloned());
        })
        .ok()?;
        let is_final = self.is_final(id);
        Some(TagMetadata {
            type_tag,
            tags,
            description: self.tag_description(id).map(String::from),
            color: self.custom.get(id).and_then(|tag| tag.color),
            is_final,
            show_when_empty: self.show_when_empty(id),
            edit_action: self.edit_action(id),
            children: children.into_iter().collect(),
            actions: self.action_declarations(id, &[]).ok()?,
            properties,
        })
    }
}
