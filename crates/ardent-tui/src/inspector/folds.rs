//! Visible rows of a property value tree. Paths keep folds on their owning declarations across refreshes.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::actions::PrimaryAction;
use ardent_core::outline;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, Property};
use ardent_core::tags::{
    self, ChildDefaultField, PropertyDefinition, PropertyExpression, TagDefinitions, TagMetadata,
    local,
};

mod actions;
mod colors;
mod lists;
pub(crate) use lists::{ListControls, append_list_draft_row};
mod sections;
use super::{ActionOwner, Inspection, InspectionRows, InspectionSubject};
use crate::editor::{PropertyCursor, PropertyList};
use crate::keymap::Action;
use crate::{Document, Page};

#[derive(Default)]
pub(crate) struct Folds {
    opened: BTreeSet<Vec<String>>,
    groups_folded: bool,
    group_exceptions: BTreeSet<Vec<String>>,
    pub(crate) selected: Vec<String>,
}

pub(crate) struct Row<'a> {
    pub property: Cow<'a, Property>,
    pub section: Option<String>,
    pub root: usize,
    pub path: Vec<String>,
    pub declaration: Option<String>,
    pub node_property: Option<(usize, usize)>,
    structured_kind: Option<tags::ValueType>,
    contents: Contents,
    tag_leaf: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalState {
    Missing,
    Cleared,
    Present,
}

#[derive(Clone)]
pub(crate) enum Contents {
    Action(ActionOwner, Vec<Field>, String),
    Argument(String, Vec<Field>),
    AllowedType(String, Vec<Field>),
    Scalar,
    LiteralText,
    ValueField(Option<Box<EditTarget>>),
    LocalValue(tags::ValueType, LocalState, Option<Box<EditTarget>>),
    SuppliedEmpty,
    NodePath,
    ActionEnabled { key: String, node_path: String },
    Fields(Vec<Field>),
    InheritedActions(String),
    Definition(String, DeclarationField),
    ValueType(tags::DeclaredType, Option<String>),
    PropertyName(String),
    FixedChoices(String, tags::ValueType, Vec<String>),
    TagField(String, tags::ValueType),
    TagExpression(PropertyExpression),
    DeclaredChild(String, String),
    ChildDefault(String, String, ChildDefaultField),
    Children(Vec<usize>),
    Tag(String),
    Node(usize),
    List(Items, Vec<String>),
}

#[derive(Clone)]
pub(crate) enum Items {
    Tags,
    DeclaredTags(String, BTreeMap<String, bool>),
    Children(String),
}

impl Items {
    fn field(&self, id: &str, definitions: &TagDefinitions) -> Field {
        let (label, contents) = match self {
            Self::DeclaredTags(_, requirements) => {
                let contents = match requirements.get(id) {
                    Some(required) => Contents::AllowedType(
                        id.into(),
                        vec![(
                            "required".into(),
                            property("required", required.to_string()),
                            None,
                            Contents::Scalar,
                        )],
                    ),
                    None => Contents::Tag(id.into()),
                };
                (definitions.declaration_label(id), contents)
            }
            Self::Tags => (definitions.declaration_label(id), Contents::Tag(id.into())),
            Self::Children(owner) => (id.into(), Contents::DeclaredChild(owner.clone(), id.into())),
        };
        (id.into(), property("", label), None, contents)
    }
}

impl<'a> Row<'a> {
    fn from_node(
        doc: &Document,
        root: usize,
        node: usize,
        index: usize,
        field: &'a Property,
        parent_path: &[String],
    ) -> Self {
        let identity = doc.declarations.get(&(node, index));
        let declaration = identity.map(|id| doc.declaration_for_row(id).to_owned());
        let contents = match declaration.as_deref() {
            Some("system.root.base") => Contents::Tag(field.value.clone()),
            Some("system.root.tags") => Contents::List(
                Items::Tags,
                doc.tags.get(&node).into_iter().flatten().cloned().collect(),
            ),
            Some(key)
                if doc.tag_definitions.contains_tag(&field.value)
                    && doc.definition(key).and_then(|d| d.kind()) == Some(tags::ValueType::Tag) =>
            {
                Contents::Tag(field.value.clone())
            }
            _ => Contents::Scalar,
        };
        let mut path = parent_path.to_vec();
        path.push(
            identity
                .cloned()
                .unwrap_or_else(|| format!("{index}/{}", field.name)),
        );
        let structured_kind = lists::structured_kind(doc, declaration.as_deref(), &contents);
        Self {
            section: None,
            structured_kind,
            property: Cow::Borrowed(field),
            root,
            path,
            declaration,
            node_property: Some((node, index)),
            contents,
            tag_leaf: false,
        }
    }
}

pub(crate) fn append_declaration_rows(
    rows: &mut Vec<Row<'_>>,
    heading: String,
    label: String,
    fields: Vec<(&str, String)>,
) {
    let make = |name, value, path, section| Row {
        root: usize::MAX,
        path: vec![path],
        section,
        property: Cow::Owned(property(name, value)),
        structured_kind: None,
        declaration: None,
        contents: Contents::LiteralText,
        node_property: None,
        tag_leaf: false,
    };
    if !rows.iter().any(|row| row.path == [heading.as_str()]) {
        rows.push(make("", String::new(), heading, Some(label)));
    }
    for (name, value) in fields {
        rows.push(make(name, value, format!("@new/{name}"), None));
    }
}

impl Row<'_> {
    pub(crate) fn supplied_empty_string(&self, doc: &Document) -> bool {
        if !self.property.value.is_empty() {
            return false;
        }
        if let Some(position) = self.node_property {
            return doc.empty_strings.contains(&position);
        }
        match &self.contents {
            Contents::SuppliedEmpty => {
                self.declaration
                    .as_deref()
                    .and_then(|key| doc.definition(key))
                    .and_then(|d| d.kind())
                    == Some(tags::ValueType::String)
            }
            Contents::Definition(owner, DeclarationField::PropertyDefault) => {
                doc.definition(owner).is_some_and(|d| d.default.is_some())
            }
            Contents::TagField(owner, tags::ValueType::String) => {
                self.declaration.as_deref().is_some_and(|key| {
                    matches!(
                        doc.tag_definitions
                            .resolve_tag_property(&doc.tag_results, owner, key)
                            .effective,
                        Ok(Some(_))
                    )
                })
            }
            Contents::LocalValue(tags::ValueType::String, LocalState::Present, _) => true,
            Contents::ChildDefault(_, _, field) => {
                field.kind == tags::ValueType::String && field.value.is_some()
            }
            _ => false,
        }
    }

    pub fn tag_value(&self) -> Option<&str> {
        match &self.contents {
            Contents::Tag(id) | Contents::AllowedType(id, _) => Some(id),
            Contents::TagField(_, tags::ValueType::TypeReference)
                if matches!(
                    tags::ValueType::from_member_type_name(&self.property.value),
                    Some(tags::ValueType::Plugin(_))
                ) =>
            {
                Some(&self.property.value)
            }
            Contents::TagField(_, tags::ValueType::Tag)
            | Contents::Definition(
                _,
                DeclarationField::ValueTypeSetting {
                    setting: tags::ReferenceType::TARGET_TAG,
                    ..
                },
            ) if !self.property.value.is_empty() => Some(&self.property.value),
            Contents::ChildDefault(_, _, field) if field.kind == tags::ValueType::Tag => {
                field.value.as_deref()
            }
            _ => None,
        }
    }

    pub(super) fn inspection_tag<'a>(&'a self, doc: &'a Document) -> Option<&'a str> {
        if let Some(tag) = self.tag_value().filter(|tag| !tag.is_empty()) {
            return Some(tag);
        }
        if matches!(
            self.declaration.as_deref(),
            Some("system.property.type" | "system.argument.type")
        ) {
            let kind = match &self.contents {
                Contents::ValueType(declared, _) => declared.kind(),
                _ => tags::ValueType::from_member_type_name(&self.property.value)?,
            };
            return doc.tag_definitions.type_entity(kind);
        }
        match &self.contents {
            Contents::Action(_, fields, _) | Contents::Argument(_, fields) => field_type(fields),
            Contents::Node(node) => Some(&doc.outline.nodes[*node].type_tag),
            Contents::DeclaredChild(owner, child) => {
                doc.tag_definitions.declared_child_type(owner, child)
            }
            _ if self.section.is_none()
                && (self.declaration.is_some() || !self.property.name.is_empty()) =>
            {
                let kind = self
                    .declaration
                    .as_deref()
                    .and_then(|key| doc.definition(key))
                    .and_then(|d| d.kind());
                Some(doc.tag_definitions.property_base(kind))
            }
            _ => None,
        }
    }

    pub(super) fn child_node(&self) -> Option<usize> {
        match self.contents {
            Contents::Node(node) => Some(node),
            _ => None,
        }
    }

    pub(super) fn declared_child(&self) -> Option<(&str, &str)> {
        match &self.contents {
            Contents::DeclaredChild(owner, child) => Some((owner, child)),
            _ => None,
        }
    }

    pub(crate) fn description(&self) -> Option<&str> {
        let fields = match &self.contents {
            Contents::Action(_, _, summary) => return Some(summary),
            Contents::Argument(_, fields) => fields,
            _ => return None,
        };
        fields.iter().find_map(|(_, property, key, _)| {
            (key.as_deref() == Some("system.root.description")).then_some(property.value.as_str())
        })
    }

    pub(super) fn action_fields(&self) -> Option<(&ActionOwner, &[Field])> {
        match &self.contents {
            Contents::Action(owner, fields, _) => Some((owner, fields)),
            _ => None,
        }
    }

    pub(super) fn argument(&self) -> Option<(&str, &[Field])> {
        match &self.contents {
            Contents::Argument(name, fields) => Some((name, fields)),
            _ => None,
        }
    }

    pub(super) fn value_field_details(
        &self,
        parent: &Self,
        page: &Page,
    ) -> Option<(String, Vec<Field>)> {
        if !self.is_value_field() {
            return None;
        }
        let field = parent
            .composite_kind()?
            .value_fields()
            .iter()
            .find(|f| f.name == self.property.name)?;
        let key = parent.declaration.as_deref()?;
        let owner = parent
            .expression(&page.document)
            .map_or(Contents::LiteralText, Contents::TagExpression);
        let edit = self
            .writable_target(page)
            .map_or_else(String::new, |target| {
                if matches!(target.kind, EditKind::Source { .. }) {
                    format!("@set-property {}", target.row_name)
                } else {
                    "properties.edit (browser)".into()
                }
            });
        Some((
            format!("{key}.{}", field.name),
            vec![
                (
                    "property".into(),
                    property("property", key.into()),
                    Some(key.into()),
                    owner,
                ),
                value_type_field(&field.value_type.into(), None),
                (
                    "edit-action".into(),
                    property("edit-action", edit),
                    None,
                    Contents::LiteralText,
                ),
            ],
        ))
    }

    pub(super) fn reference_fields(&self) -> Option<(&str, &[Field])> {
        match &self.contents {
            Contents::AllowedType(id, fields) => Some((id, fields)),
            Contents::Tag(id) if self.declaration.is_none() => Some((id, &[])),
            _ => None,
        }
    }

    pub fn edit_target<'d>(&self, doc: &'d Document) -> Option<&'d EditTarget> {
        doc.edits.get(&self.node_property?)
    }

    pub(crate) fn writable_target<'p>(&self, page: &'p Page) -> Option<Cow<'p, EditTarget>> {
        if self.composite_kind().is_some() {
            return None;
        }
        if let Contents::ValueField(target) = &self.contents {
            return target.as_deref().cloned().map(Cow::Owned);
        }
        self.value_writer(page)
    }

    pub(crate) fn unset_writer<'p>(&self, page: &'p Page) -> Option<Cow<'p, EditTarget>> {
        if self.is_value_field() {
            return None;
        }
        self.value_writer(page)
    }

    fn value_writer<'p>(&self, page: &'p Page) -> Option<Cow<'p, EditTarget>> {
        if page.source_only {
            return self.edit_target(&page.document).map(Cow::Borrowed);
        }
        if self
            .action_enabled_node()
            .is_some_and(|path| !page.action_restriction_ready(path))
        {
            return None;
        }
        self.action_enabled_target(&page.document)
            .or_else(|| self.declaration_edit_target(&page.document, page.tree.selected))
            .map(Cow::Owned)
            .or_else(|| self.edit_target(&page.document).map(Cow::Borrowed))
    }

    pub(crate) fn action_enabled_node(&self) -> Option<&str> {
        match &self.contents {
            Contents::ActionEnabled { node_path, .. } => Some(node_path),
            _ => None,
        }
    }

    pub(crate) fn action_enabled_target(&self, doc: &Document) -> Option<EditTarget> {
        let Contents::ActionEnabled { key, node_path } = &self.contents else {
            return None;
        };
        Some(EditTarget {
            kind: EditKind::ActionEnabled {
                revision: doc.action_revision.clone(),
            },
            file: doc.outline.nodes.first()?.label.clone(),
            node: node_path.clone(),
            plugin: String::new(),
            entry: String::new(),
            field: key.clone(),
            row_name: "system.action.enabled".into(),
            original: self.property.value.clone(),
        })
    }

    pub(crate) fn owned_property_key(&self, doc: &Document) -> Option<&str> {
        let key = self.declaration.as_deref()?;
        if let Some((node, _)) = self.node_property {
            return doc
                .local_declaration(key)
                .filter(|(owner, _)| *owner == node)
                .map(|_| key);
        }
        let Contents::TagField(owner, _) = &self.contents else {
            return None;
        };
        (key.rsplit_once('.')?.0 == owner
            && doc.tag_definitions.project_property_source(key).is_some())
        .then_some(key)
    }

    pub(crate) fn deletable_property<'r>(
        &'r self,
        doc: &Document,
        inspection: Option<&'r Inspection>,
    ) -> Option<&'r str> {
        if self.path.len() == 1
            && let Some(InspectionSubject::Property { key, owned: true }) =
                inspection.map(|entry| &entry.subject)
        {
            return Some(key);
        }
        self.owned_property_key(doc)
    }

    pub(crate) fn property_template<'d>(&self, doc: &'d Document) -> Option<&'d str> {
        doc.property_template(self.node_property?)
    }

    pub(super) fn inspection_fields(
        &self,
        page: &Page,
        key: &str,
        definition: PropertyDefinition,
    ) -> Vec<Field> {
        let doc = &page.document;
        let kind = definition.kind();
        let expression = self.expression(doc);
        let setting = definition.formula.local();
        let ownership = match setting {
            None if doc.tag_definitions.authored_formula(key).is_none() => "inherited",
            Some("") => "cleared",
            _ => "local",
        };
        let mut fields =
            property_fields(definition, key, &doc.tag_definitions, expression.as_ref());
        for (id, property, declaration, contents) in &mut fields {
            if id == "system.property.formula"
                && (local::parts(key).is_some()
                    || doc.tag_definitions.project_property_source(key).is_some())
            {
                property.name = format!("{ownership} formula");
            }
            if id != "system.property.value" {
                continue;
            }
            let Some(kind) = kind else { continue };
            let local = match &self.contents {
                Contents::TagField(owner, _) => doc
                    .tag_definitions
                    .local_tag_field(owner, key)
                    .map(Some)
                    .or_else(|| {
                        doc.tag_definitions
                            .owned_empty_tag_fields(owner)?
                            .contains(key)
                            .then_some(None)
                    }),
                Contents::Definition(owner, field) => doc
                    .local_declaration(owner)
                    .and_then(|(_, member)| member.local_declaration_value(*field))
                    .or_else(|| doc.tag_definitions.declaration_edit(owner, *field)?.local)
                    .map(|value| {
                        (!(value.is_empty() && *field == DeclarationField::PropertyFormula))
                            .then_some(value)
                    }),
                _ => self
                    .node_property
                    .and_then(|pos| doc.local_values.get(&pos))
                    .map(|local| local.as_ref().and_then(|value| kind.display(value))),
            };
            let state = match &local {
                None => LocalState::Missing,
                Some(None) => {
                    property.name = "cleared value".into();
                    LocalState::Cleared
                }
                Some(Some(_)) => LocalState::Present,
            };
            let target = self.value_writer(page).map(|t| Box::new(t.into_owned()));
            property.value = local.flatten().unwrap_or_default();
            *declaration = None;
            *contents = Contents::LocalValue(kind, state, target);
        }
        fields
    }

    pub(super) fn expression(&self, doc: &Document) -> Option<PropertyExpression> {
        if let Some(position) = self.node_property {
            return doc.expressions.get(&position).cloned();
        }
        match &self.contents {
            Contents::TagExpression(expression) => Some(expression.clone()),
            Contents::TagField(owner, _) => doc
                .tag_definitions
                .tag_expression(owner, self.declaration.as_deref()?),
            _ => None,
        }
    }

    pub(crate) fn declaration_owner(&self) -> Option<(&str, DeclarationField)> {
        match &self.contents {
            Contents::Definition(owner, field) => Some((owner, *field)),
            _ => None,
        }
    }

    pub(crate) fn declaration_edit_target(
        &self,
        doc: &Document,
        selected: usize,
    ) -> Option<EditTarget> {
        if let Contents::LocalValue(_, _, target) = &self.contents {
            return target.as_deref().cloned();
        }
        if let Contents::FixedChoices(key, ..) | Contents::PropertyName(key) = &self.contents {
            return doc.member_edit_target(key, selected, &self.property.value, |member| {
                if matches!(self.contents, Contents::PropertyName(_)) {
                    EditKind::RenameProperty { member }
                } else {
                    EditKind::FixedChoices {
                        member,
                        changes: None,
                    }
                }
            });
        }
        let (kind, section, key, row_name, original) =
            match (self.declaration_owner(), &self.contents) {
                (Some((key, field)), _) if local::parts(key).is_some() => {
                    return doc.local_declaration_target(key, field);
                }
                (Some((key, field)), _) => {
                    let edit = doc.tag_definitions.declaration_edit(key, field)?;
                    (
                        EditKind::Declaration {
                            field,
                            local: edit.local,
                            member: edit.member,
                        },
                        edit.section,
                        key,
                        field.name(),
                        edit.value,
                    )
                }
                (_, Contents::TagField(owner, _)) => {
                    let key = self.declaration.as_ref()?;
                    let declaration = doc.tag_definitions.tag_field_kind(owner, key)?;
                    (
                        EditKind::TagField {
                            owner: owner.clone(),
                            declaration,
                            local: doc
                                .tag_definitions
                                .local_tag_field_value(owner, key)
                                .cloned(),
                        },
                        doc.tag_definitions.tag_field_section(owner)?,
                        key.as_str(),
                        key.as_str(),
                        doc.tag_definitions
                            .tag_property_value(owner, key)
                            .unwrap_or_default(),
                    )
                }
                (_, Contents::ChildDefault(owner, child, field)) => (
                    EditKind::ChildDefault {
                        owner: owner.clone(),
                        child: child.clone(),
                        declaration: field.kind,
                        local: field.local.clone(),
                    },
                    field.section,
                    field.key.as_str(),
                    field.key.as_str(),
                    field.value.clone().unwrap_or_default(),
                ),
                _ => return None,
            };
        let plugin = if matches!(kind, EditKind::TagField { .. }) {
            tags::TAG_VIEW.into()
        } else {
            String::new()
        };
        Some(EditTarget {
            kind,
            file: doc.outline.nodes.first()?.label.clone(),
            node: doc.outline.nodes.get(selected)?.path.clone(),
            plugin,
            entry: section.into(),
            field: key.to_owned(),
            row_name: row_name.into(),
            original,
        })
    }

    pub(crate) fn composite_kind(&self) -> Option<tags::ValueType> {
        self.structured_kind
            .filter(|kind| !kind.value_fields().is_empty())
    }

    pub(crate) fn is_value_field(&self) -> bool {
        matches!(self.contents, Contents::ValueField(_))
    }

    fn expandable(&self) -> bool {
        if self.composite_kind().is_some() {
            return true;
        }
        if self.tag_value().is_some() {
            return !self.tag_leaf;
        }
        if self.structured_kind.is_some() {
            return !matches!(self.property.value.as_str(), "" | "[]");
        }
        if let Contents::FixedChoices(_, _, entries) | Contents::List(_, entries) = &self.contents {
            return !entries.is_empty();
        }
        !matches!(
            self.contents,
            Contents::Scalar
                | Contents::LocalValue(..)
                | Contents::ValueField(_)
                | Contents::LiteralText
                | Contents::SuppliedEmpty
                | Contents::ActionEnabled { .. }
                | Contents::ChildDefault(..)
                | Contents::Definition(..)
                | Contents::PropertyName(_)
                | Contents::TagField(..)
                | Contents::TagExpression(_)
        )
    }

    pub(crate) fn literal_string_value(&self, doc: &Document) -> bool {
        matches!(
            self.contents,
            Contents::LiteralText
                | Contents::TagExpression(_)
                | Contents::FixedChoices(_, tags::ValueType::String, _)
        ) || self.structured_kind == Some(tags::ValueType::StringList)
            || doc.literal_string_value(self.declaration.as_deref())
    }

    pub(crate) fn list_preview(&self, definitions: &TagDefinitions) -> Option<String> {
        if self.property.name.is_empty() || self.declaration.as_deref() == Some("system.root.tags")
        {
            return None;
        }
        let items = match &self.contents {
            Contents::FixedChoices(_, tags::ValueType::String, values) => values
                .iter()
                .map(|value| format!("{value:?}"))
                .collect::<Vec<_>>()
                .join(", "),
            Contents::FixedChoices(_, tags::ValueType::Tag, values)
            | Contents::List(Items::Tags | Items::DeclaredTags(..), values) => {
                crate::render::compact_tag_list(values.iter().map(String::as_str), definitions)
            }
            Contents::FixedChoices(_, _, values) | Contents::List(_, values) => {
                crate::render::list_items(values.iter())
            }
            Contents::Children(_) | Contents::Fields(_) => self.property.value.clone(),
            _ => return None,
        };
        Some(format!("[{items}]"))
    }

    pub(crate) fn is_list_summary(&self) -> bool {
        self.structured_kind
            .and_then(tags::ValueType::item_type)
            .is_some()
            || matches!(
                self.contents,
                Contents::List(..)
                    | Contents::FixedChoices(..)
                    | Contents::Children(_)
                    | Contents::Fields(_)
            )
    }

    pub(crate) fn path_expanded(&self, folds: &Folds) -> Option<bool> {
        matches!(self.contents, Contents::NodePath).then(|| folds.opened.contains(&self.path))
    }

    pub fn nested(&self) -> bool {
        self.path.len() > 1
    }

    pub fn prefix(&self, folds: &Folds) -> String {
        let marker = if !self.expandable() {
            '⚬'
        } else if folds.opened.contains(&self.path) {
            '▾'
        } else {
            '▸'
        };
        format!("{marker} ")
    }
}

impl Folds {
    pub(crate) fn focus_field(&mut self, field: &str) {
        self.opened.insert(self.selected.clone());
        self.selected.push(field.into());
    }

    pub(crate) fn instance_action_selected(&self) -> bool {
        self.action_parent().is_some()
    }

    fn action_parent(&self) -> Option<&[String]> {
        let i = self
            .selected
            .iter()
            .position(|key| key.starts_with("@actions/"))?;
        Some(&self.selected[..i])
    }

    pub(crate) fn selected_child_node(&self) -> Option<&str> {
        self.selected
            .windows(2)
            .rev()
            .find(|pair| pair[0].starts_with("@children/"))
            .map(|pair| pair[1].as_str())
    }

    pub(crate) fn selected_action_child(&self) -> Option<&str> {
        self.action_parent()?.last().map(String::as_str)
    }

    pub(crate) fn opened_action_children(&self) -> impl Iterator<Item = &str> {
        self.opened.iter().filter_map(|path| {
            let [.., section, child] = path.as_slice() else {
                return None;
            };
            (section.starts_with("@children/")
                && (1..path.len()).all(|n| self.opened.contains(&path[..n])))
            .then_some(child.as_str())
        })
    }

    pub fn position(&self, rows: &[Row<'_>], root: usize) -> usize {
        rows.iter()
            .enumerate()
            .filter(|(_, r)| self.selected.starts_with(&r.path))
            .max_by_key(|(_, r)| r.path.len())
            .map(|(i, _)| i)
            .or_else(|| {
                rows.iter()
                    .position(|r| r.root == root && r.section.is_none())
            })
            .or_else(|| rows.iter().position(|r| r.section.is_none()))
            .unwrap_or_default()
    }

    fn move_to(&mut self, root: &mut usize, row: &Row<'_>) {
        *root = row.root;
        self.selected = row.path.clone();
    }

    pub(crate) fn group_folded(&self, path: &[String]) -> bool {
        self.groups_folded ^ self.group_exceptions.contains(path)
    }

    pub(crate) fn set_group_folded(&mut self, path: &[String], folded: bool) {
        if folded == self.groups_folded {
            self.group_exceptions.remove(path);
        } else {
            self.group_exceptions.insert(path.to_vec());
        }
    }

    fn group_heading<'a>(rows: &'a [Row<'_>], index: usize) -> Option<&'a Row<'a>> {
        rows.get(..=index)?
            .iter()
            .rfind(|row| row.section.is_some())
    }

    fn toggle_groups(&mut self, root: &mut usize, rows: &[Row<'_>], action: Action) -> bool {
        let heading = Self::group_heading(rows, self.position(rows, *root));
        if action == Action::ToggleGroup {
            let Some(heading) = heading else {
                return false;
            };
            self.set_group_folded(&heading.path, !self.group_folded(&heading.path));
        } else {
            let mut headers = rows.iter().filter(|row| row.section.is_some()).peekable();
            if headers.peek().is_none() {
                return false;
            }
            self.groups_folded = headers.any(|row| !self.group_folded(&row.path));
            self.group_exceptions.clear();
        }
        if let Some(heading) = heading.filter(|row| self.group_folded(&row.path)) {
            self.move_to(root, heading);
        }
        true
    }

    fn navigate(&mut self, root: &mut usize, rows: &[Row<'_>], action: Action) -> bool {
        let index = self.position(rows, *root);
        let Some(row) = rows.get(index) else {
            return false;
        };
        let next = match action {
            Action::Fold if row.expandable() && self.opened.remove(&row.path) => return true,
            Action::Fold if row.nested() => rows[..index]
                .iter()
                .rposition(|r| r.path == row.path[..row.path.len() - 1]),
            Action::Unfold if !row.expandable() => None,
            Action::Unfold if self.opened.insert(row.path.clone()) => return true,
            Action::Unfold => rows
                .get(index + 1)
                .filter(|child| child.path.starts_with(&row.path))
                .map(|_| index + 1),
            Action::Next => Some(index + 1),
            Action::Previous => index.checked_sub(1),
            _ => None,
        };
        if let Some(row) = next.and_then(|index| rows.get(index)) {
            self.move_to(root, row);
            return true;
        }
        false
    }
}

impl Document {
    fn member_edit_target(
        &self,
        key: &str,
        selected: usize,
        original: &str,
        kind: impl FnOnce(tags::MemberDefinition) -> EditKind,
    ) -> Option<EditTarget> {
        let (node, plugin, entry, field, member) =
            if let Some((node, member)) = self.local_declaration(key) {
                (
                    node,
                    tags::TAG_VIEW,
                    self.tag_entries.get(&node)?.as_str(),
                    key.rsplit_once('.')?.1,
                    member,
                )
            } else {
                let (section, member) = self.tag_definitions.project_property_source(key)?;
                (selected, "", section, key, member)
            };
        Some(EditTarget {
            kind: kind(member.clone()),
            file: self.outline.nodes.first()?.label.clone(),
            node: self.outline.nodes.get(node)?.path.clone(),
            plugin: plugin.into(),
            entry: entry.into(),
            field: field.into(),
            row_name: key.into(),
            original: original.into(),
        })
    }
}

impl Page {
    pub(crate) fn fold_rows<'a>(
        &'a self,
        list: PropertyList,
        inspection: Option<InspectionRows<'_>>,
        folds: &Folds,
    ) -> Vec<Row<'a>> {
        let mut projection = Projection {
            page: self,
            folds,
            rows: Vec::new(),
        };
        match inspection {
            Some(
                InspectionRows::Action(entity, fields) | InspectionRows::Property(entity, fields),
            ) => {
                projection.entity(entity, fields.to_vec(), None, &[], &mut Vec::new());
            }
            Some(InspectionRows::Node(path)) => {
                if let Some(node) = self
                    .document
                    .outline
                    .nodes
                    .iter()
                    .position(|n| n.path == path)
                {
                    projection.sections(node, None, &[]);
                }
            }
            Some(InspectionRows::Child(owner, child)) => {
                let fields = child_fields(owner, child, &self.document.tag_definitions);
                projection.entity(child, fields, None, &[], &mut Vec::new());
            }
            Some(InspectionRows::Tag(id)) => projection.tag(id, None, &[], &mut Vec::new()),
            None if self.document.is_tag_catalog() => {}
            None if list == PropertyList::Modal => {
                projection.sections(self.tree.selected, None, &[])
            }
            None => {
                for (root, (index, field)) in
                    self.property_rows(self.tree.selected, list).enumerate()
                {
                    let row =
                        Row::from_node(&self.document, root, self.tree.selected, index, field, &[]);
                    if row.composite_kind().is_some() {
                        projection.append(row, &mut Vec::new());
                    } else {
                        projection.rows.push(row);
                    }
                }
            }
        }
        projection.rows
    }

    pub(crate) fn inline_owned_property(&self, cursor: &PropertyCursor) -> Option<&str> {
        if self.source_only || cursor.list != PropertyList::Inline || !cursor.inspections.is_empty()
        {
            return None;
        }
        let position = self.selected_node_property(cursor)?;
        let key = self.document.declarations.get(&position)?;
        self.document
            .local_declaration(key)
            .filter(|(node, _)| *node == position.0)
            .map(|_| key.as_str())
    }

    pub(crate) fn delete_property_target(&self, cursor: &PropertyCursor) -> Option<EditTarget> {
        if self.source_only {
            return None;
        }
        let target = |key: &str| {
            self.document.member_edit_target(
                key,
                self.tree.selected,
                key.rsplit_once('.')?.1,
                |member| EditKind::DeleteProperty { member },
            )
        };
        let inspection = cursor.inspections.last();
        if inspection.is_none() && cursor.list != PropertyList::Modal {
            return target(self.inline_owned_property(cursor)?);
        }
        let (root, folds) = inspection.map_or((cursor.row, &cursor.folds), |entry| {
            (entry.row, &entry.folds)
        });
        let rows = self.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
        target(
            rows.get(folds.position(&rows, root))?
                .deletable_property(&self.document, inspection)?,
        )
    }

    pub(crate) fn selected_property_row(&self, cursor: &PropertyCursor) -> Option<Row<'_>> {
        let entry = cursor.inspections.last();
        let (root, folds) = entry.map_or((cursor.row, &cursor.folds), |e| (e.row, &e.folds));
        let rows = self.fold_rows(cursor.list, entry.map(|e| e.source()), folds);
        let index = folds.position(&rows, root);
        rows.into_iter().nth(index)
    }

    pub(crate) fn selected_node_property(&self, cursor: &PropertyCursor) -> Option<(usize, usize)> {
        let rows = self.fold_rows(cursor.list, None, &cursor.folds);
        rows.get(cursor.folds.position(&rows, cursor.row))?
            .node_property
    }

    /// Reveal the same concrete property even if a different assigned tag now contributes it.
    pub(crate) fn select_node_property(&self, cursor: &mut PropertyCursor, index: usize) {
        if cursor.list == PropertyList::Inline {
            cursor.row = index;
            cursor.folds.selected.clear();
            return;
        }
        self.reveal_value(cursor, self.tree.selected, index, None, Vec::new());
    }

    fn reveal_value(
        &self,
        cursor: &mut PropertyCursor,
        node: usize,
        index: usize,
        outer_root: Option<usize>,
        path: Vec<String>,
    ) {
        let root = outer_root.unwrap_or(index);
        if let Some(field) = self.properties(node).get(index) {
            for length in 1..=path.len() {
                cursor.folds.opened.insert(path[..length].to_vec());
            }
            let row = Row::from_node(&self.document, root, node, index, field, &path);
            if cursor.folds.groups_folded || !cursor.folds.group_exceptions.is_empty() {
                let expanded = Folds {
                    opened: cursor.folds.opened.clone(),
                    ..Default::default()
                };
                let rows = self.fold_rows(cursor.list, None, &expanded);
                if let Some(index) = rows.iter().position(|r| r.path == row.path)
                    && let Some(heading) = Folds::group_heading(&rows, index)
                {
                    cursor.folds.set_group_folded(&heading.path, false);
                }
            }
            cursor.folds.move_to(&mut cursor.row, &row);
        }
    }

    /// Follow concrete child paths again when a refresh moves a shared contribution to another tag.
    pub(crate) fn restore_child_property(
        &self,
        cursor: &mut PropertyCursor,
        node_path: &str,
        matching_row: impl Fn((usize, usize)) -> bool,
    ) -> Option<()> {
        let nodes = &self.document.outline.nodes;
        let mut parent = self.tree.selected;
        let mut children = Vec::new();
        let mut current = node_path;
        while current != nodes[parent].path {
            children.push(current);
            current = outline::parent_path(current)?;
        }
        let mut path = Vec::new();
        let mut outer_root = None;
        for child_path in children.into_iter().rev() {
            let child = self
                .tree
                .direct_children(parent)
                .find(|&index| nodes[index].path == child_path)?;
            let mut projection = Projection {
                page: self,
                folds: &Folds::default(),
                rows: Vec::new(),
            };
            projection.sections(parent, outer_root, &path);
            let section = projection.rows.iter().find(
                |r| matches!(&r.contents, Contents::Children(indices) if indices.contains(&child)),
            )?;
            outer_root.get_or_insert(section.root);
            path.clone_from(&section.path);
            path.push(child_path.to_owned());
            parent = child;
        }
        let index =
            (0..self.properties(parent).len()).find(|&index| matching_row((parent, index)))?;
        self.reveal_value(cursor, parent, index, outer_root, path);
        Some(())
    }

    pub(crate) fn inline_field_navigation(&self, action: Action) -> bool {
        if matches!(action, Action::Previous | Action::Next) {
            return true;
        }
        let Some(cursor) = &self.cursor else {
            return false;
        };
        let rows = self.fold_rows(cursor.list, None, &cursor.folds);
        rows.get(cursor.folds.position(&rows, cursor.row))
            .is_some_and(|row| row.composite_kind().is_some() || row.is_value_field())
    }

    pub(crate) fn navigate_property(&mut self, action: Action) {
        let Some(mut cursor) = self.cursor.take() else {
            return;
        };
        let (root, folds, value, metadata) = match cursor.inspections.last_mut() {
            Some(entry) => (
                &mut entry.row,
                &mut entry.folds,
                &mut entry.value,
                Some(entry.subject.source(&entry.fields)),
            ),
            None => (&mut cursor.row, &mut cursor.folds, &mut cursor.value, None),
        };
        let rows = self.fold_rows(cursor.list, metadata, folds);
        let changed = match action {
            Action::ToggleGroup | Action::ToggleGroups => folds.toggle_groups(root, &rows, action),
            _ => folds.navigate(root, &rows, action),
        };
        if changed {
            *value = Default::default();
        }
        self.cursor = Some(cursor);
    }
}

struct Projection<'a, 'f> {
    page: &'a Page,
    folds: &'f Folds,
    rows: Vec<Row<'a>>,
}

impl<'a> Projection<'a, '_> {
    fn tag(&mut self, id: &str, root: Option<usize>, path: &[String], ancestors: &mut Vec<String>) {
        let schema = &self.page.document.tag_definitions;
        if let Some(meta) = schema.inspect_tag(id) {
            ancestors.push(id.to_owned());
            let mut fields = tag_fields(id, meta, schema);
            if let Some(results) = self.page.document.tag_results.get(id) {
                for (key, property, _, _) in &mut fields {
                    if let Some(result) = results.get(key) {
                        property.value = match &result.effective {
                            Ok(value) => value
                                .as_ref()
                                .and_then(|v| {
                                    schema.declared_property_definition(key)?.kind()?.display(v)
                                })
                                .unwrap_or_default(),
                            Err(error) => format!("<error: {error}>"),
                        };
                    }
                }
            }
            self.entity(&format!("#{id}"), fields, root, path, ancestors);
            ancestors.pop();
        }
    }

    fn entity(
        &mut self,
        entity: &str,
        fields: Vec<Field>,
        root: Option<usize>,
        path: &[String],
        ancestors: &mut Vec<String>,
    ) {
        let schema = &self.page.document.tag_definitions;
        let kind = field_type(&fields);
        let tags = fields
            .iter()
            .find_map(|f| match (&f.3, f.2.as_deref()) {
                (Contents::List(_, ids), Some("system.root.tags")) => Some(ids.as_slice()),
                _ => None,
            })
            .unwrap_or_default();
        let direct = sections::DirectGroups::new(schema, kind, tags);
        let start = self.rows.len();
        for (i, field) in fields.into_iter().enumerate() {
            self.field(root.unwrap_or(i), path, field, ancestors);
        }
        let own = if entity
            .strip_prefix('#')
            .is_some_and(|id| ancestors.last().is_some_and(|tag| tag == id))
        {
            entity
        } else {
            ""
        };
        self.group_rows(start, path, &local::display(entity), own, &direct);
    }

    fn field(&mut self, root: usize, parent: &[String], field: Field, ancestors: &mut Vec<String>) {
        let (id, field, declaration, contents) = field;
        let structured_kind =
            lists::structured_kind(&self.page.document, declaration.as_deref(), &contents);
        let mut path = parent.to_vec();
        path.push(id);
        self.append(
            Row {
                root,
                structured_kind,
                path,
                section: None,
                property: Cow::Owned(field),
                declaration,
                contents,
                node_property: None,
                tag_leaf: false,
            },
            ancestors,
        );
    }

    fn append(&mut self, mut row: Row<'a>, ancestors: &mut Vec<String>) {
        let doc = &self.page.document;
        let open = self.folds.opened.contains(&row.path);
        let path = row.path.clone();
        let root = row.root;
        if let Some(id) = row.tag_value().map(str::to_owned) {
            row.tag_leaf = ancestors.contains(&id) || !doc.tag_definitions.contains_tag(&id);
            let expand = open && !row.tag_leaf;
            self.rows.push(row);
            if expand {
                self.tag(&id, Some(root), &path, ancestors);
            }
            return;
        }
        if let Contents::Node(node) = row.contents {
            self.rows.push(row);
            if open {
                self.sections(node, Some(root), &path);
            }
            return;
        }

        // An action can itself inherit actions. Resolve that list only when its property row is visible.
        if let Contents::InheritedActions(owner) = &row.contents {
            let schema = &doc.tag_definitions;
            let grants = schema.action_declarations(owner, &[]).unwrap_or_default();
            let (summary, contents) = declared_actions(owner, &grants, schema);
            row.property.to_mut().value = summary;
            row.contents = contents;
        }
        if let Some(kind) = row.composite_kind() {
            let fields = if open {
                let target = row.value_writer(self.page);
                let wire = target
                    .as_deref()
                    .map_or(row.property.value.as_str(), |t| &t.original);
                let values = kind.field_values(wire).unwrap_or_default();
                kind.value_fields()
                    .iter()
                    .enumerate()
                    .map(|(i, field)| {
                        (
                            field.name.to_owned(),
                            property(field.name, values.get(i).cloned().unwrap_or_default()),
                            None,
                            Contents::ValueField(target.as_deref().cloned().map(Box::new)),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            self.rows.push(row);
            for field in fields {
                self.field(root, &path, field, ancestors);
            }
            return;
        }
        let fields = match &mut row.contents {
            _ if open && let Some(tags::ValueType::Plugin(name)) = row.structured_kind => {
                let ty = &doc.value_types[name.as_str()];
                let values = ty.values.get(&row.property.value);
                ty.fields
                    .iter()
                    .map(|(field, required)| {
                        let label = if *required {
                            format!("{field} (required)")
                        } else {
                            format!("{field} (optional)")
                        };
                        let value = values
                            .and_then(|v| v.get(field))
                            .cloned()
                            .unwrap_or_default();
                        (
                            field.clone(),
                            property(&label, value),
                            None,
                            Contents::ValueField(None),
                        )
                    })
                    .collect()
            }
            _ if open && let Some(kind) = row.structured_kind => {
                lists::ordinary_fields(kind, &row.property.value, &doc.tag_definitions)
            }
            Contents::Action(_, fields, _) | Contents::Argument(_, fields) if open => {
                fields.clone()
            }
            Contents::ValueType(kind, owner) if open => kind
                .setting_fields()
                .iter()
                .map(|&setting| {
                    let contents = owner.as_ref().map_or(Contents::Scalar, |key| {
                        Contents::Definition(
                            key.clone(),
                            DeclarationField::type_setting(kind.kind(), setting),
                        )
                    });
                    (
                        setting.name.into(),
                        property(
                            setting.name,
                            kind.setting_value(setting).unwrap_or_default(),
                        ),
                        None,
                        contents,
                    )
                })
                .collect(),
            Contents::Fields(fields) if open => std::mem::take(fields),
            Contents::Children(nodes) if open => nodes
                .iter()
                .map(|&node| {
                    let child = &doc.outline.nodes[node];
                    (
                        child.path.clone(),
                        property("", child.label.clone()),
                        None,
                        Contents::Node(node),
                    )
                })
                .collect(),
            Contents::FixedChoices(_, kind, entries) if open => lists::item_fields(
                *kind,
                entries.iter().map(String::as_str),
                &doc.tag_definitions,
            ),
            Contents::List(kind, entries) if !entries.is_empty() => {
                if open {
                    entries
                        .iter()
                        .map(|id| kind.field(id, &doc.tag_definitions))
                        .collect()
                } else {
                    vec![]
                }
            }
            Contents::DeclaredChild(owner, child) if open => {
                child_fields(owner, child, &doc.tag_definitions)
            }
            _ => vec![],
        };
        let entity = match &row.contents {
            Contents::Action(..) => Some(row.property.value.clone()),
            Contents::Argument(name, _) => Some(name.clone()),
            Contents::DeclaredChild(_, child) => Some(child.clone()),
            _ => None,
        };
        self.rows.push(row);
        if open && let Some(name) = entity {
            self.entity(&name, fields, Some(root), &path, ancestors);
            return;
        }
        for field in fields {
            self.field(root, &path, field, ancestors);
        }
    }
}

pub(super) type Field = (String, Property, Option<String>, Contents);

fn field_type(fields: &[Field]) -> Option<&str> {
    fields
        .iter()
        .find(|field| field.2.as_deref() == Some("system.root.base"))
        .map(|field| field.1.value.as_str())
        .filter(|id| !id.is_empty())
}

fn property(name: &str, value: String) -> Property {
    Property {
        name: name.into(),
        value,
        inline: false,
    }
}

fn type_contents(value_type: &tags::PropertyType, owner: Option<&str>) -> Contents {
    match value_type.declared() {
        Some(kind) if matches!(kind.kind(), tags::ValueType::Plugin(_)) => {
            Contents::Tag(kind.kind().type_name().to_owned())
        }
        Some(kind) if !kind.setting_fields().is_empty() => {
            Contents::ValueType(kind.clone(), owner.map(str::to_owned))
        }
        _ => Contents::Scalar,
    }
}

fn value_type_field(value_type: &tags::PropertyType, owner: Option<&str>) -> Field {
    let key = "system.property.type";
    (
        key.into(),
        property("type", value_type.to_string()),
        Some(key.into()),
        type_contents(value_type, owner),
    )
}

pub(super) fn property_fields(
    definition: PropertyDefinition,
    owner: &str,
    definitions: &TagDefinitions,
    expression: Option<&PropertyExpression>,
) -> Vec<Field> {
    let declared = definition.kind();
    let base = definitions.property_base(declared);
    let kind = declared.map(tags::ValueType::choice_kind);
    let allowed = definition.choices.allowed().map(|values| {
        values
            .iter()
            .filter_map(|v| kind?.display(v))
            .collect::<Vec<_>>()
    });
    let editable =
        local::parts(owner).is_some() || definitions.project_property_source(owner).is_some();
    let formula = definitions.formula(&definition).map(str::to_owned);
    let description = definition
        .description
        .or_else(|| editable.then(String::new));
    let mut bindings: Vec<_> = [
        ("system.root.description", description),
        (
            "system.property.formula",
            match expression {
                Some(PropertyExpression::Formula(text)) => Some(text.clone()),
                Some(_) => None,
                None => formula.or_else(|| editable.then(String::new)),
            },
        ),
        (
            "system.property.inline",
            Some(definition.inline.to_string()),
        ),
        (
            "system.property.default",
            definition
                .default
                .and_then(|v| declared?.display(&v.into()))
                .or_else(|| editable.then(String::new)),
        ),
        (
            "system.property.allowed-values",
            Some(match allowed.as_deref() {
                None | Some([]) => "[]".into(),
                Some(values) => values.join(", "),
            }),
        ),
        (
            "system.root.show-when-empty",
            Some(
                definition
                    .show_when_empty
                    .unwrap_or_else(|| definitions.show_when_empty(base))
                    .to_string(),
            ),
        ),
        (
            "system.root.name",
            Some(owner.rsplit('.').next().unwrap_or(owner).to_owned()),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| {
        let field = property(key, value?);
        let contents = if key == "system.property.allowed-values"
            && (editable
                || (kind.is_some() && allowed.as_ref().is_some_and(|items| !items.is_empty())))
        {
            Contents::FixedChoices(
                owner.into(),
                kind.unwrap_or(tags::ValueType::String),
                allowed.clone().unwrap_or_default(),
            )
        } else {
            metadata_contents(&field, Some(key), owner)
        };
        Some((key.into(), field, Some(key.into()), contents))
    })
    .collect();
    bindings.push(value_type_field(
        &definition.value_type,
        editable.then_some(owner),
    ));
    instance_fields(definitions, base, bindings)
}

fn metadata_contents(field: &Property, key: Option<&str>, owner: &str) -> Contents {
    match key {
        Some("system.root.name") => Contents::PropertyName(owner.into()),
        Some("system.root.base") => Contents::Tag(field.value.clone()),
        Some("system.root.show-when-empty") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyShowWhenEmpty)
        }
        Some("system.property.inline") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyInline)
        }
        Some("system.property.formula") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyFormula)
        }
        Some("system.property.default") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyDefault)
        }
        Some("system.root.description") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyDescription)
        }
        _ => Contents::Scalar,
    }
}

fn child_fields(owner: &str, child: &str, definitions: &TagDefinitions) -> Vec<Field> {
    let Some(fields) = definitions.child_default_fields(owner, child) else {
        return Vec::new();
    };
    let Some(child_type) = definitions.declared_child_type(owner, child) else {
        return Vec::new();
    };
    let mut keys = vec![String::from("system.root.base")];
    keys.extend(fields.iter().map(|field| field.key.clone()));
    let labels = tags::distinct_labels(&keys);
    let mut defaults = vec![(
        "system.root.base".into(),
        property(labels["system.root.base"], child_type.into()),
        Some("system.root.base".into()),
        Contents::Tag(child_type.into()),
    )];
    for field in fields {
        let key = field.key.clone();
        let value = property(
            labels[key.as_str()],
            field.value.clone().unwrap_or_default(),
        );
        defaults.push((
            key.clone(),
            value,
            Some(key),
            Contents::ChildDefault(owner.into(), child.into(), field),
        ));
    }
    defaults
}

/// Bind contextual values and interactions to the declarations inherited through type and tags.
fn instance_fields(
    definitions: &TagDefinitions,
    type_tag: &str,
    bindings: Vec<Field>,
) -> Vec<Field> {
    let tags = definitions.required_tags(type_tag).unwrap_or_default();
    let keys = definitions
        .property_keys(type_tag, &tags)
        .unwrap_or_default();
    entity_fields(Some(type_tag), &tags, &keys, bindings, |key| {
        (
            definitions.prototype_value(type_tag, &tags, key),
            Contents::Scalar,
        )
    })
}

fn entity_fields(
    type_tag: Option<&str>,
    tags: &[String],
    keys: &[String],
    bindings: Vec<Field>,
    value_for: impl Fn(&str) -> (Option<String>, Contents),
) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut values = BTreeMap::new();
    let mut supplemental = Vec::new();
    for field in bindings {
        if let Some(key) = &field.2 {
            values.insert(key.clone(), field);
        } else {
            supplemental.push(field);
        }
    }
    let labels = tags::label_suffixes(
        keys.iter()
            .map(|key| (key.as_str(), key.rsplit('.').next().unwrap_or(key)))
            .chain(
                supplemental
                    .iter()
                    .map(|field| (field.0.as_str(), field.0.as_str())),
            ),
    );
    for key in keys {
        let label = labels[key.as_str()];
        if let Some(mut field) = values.remove(key) {
            field.0.clone_from(key);
            field.1.name = label.into();
            fields.push(field);
            continue;
        }
        let (value, contents) = match key.as_str() {
            "system.root.base" if let Some(id) = type_tag => {
                (id.to_owned(), Contents::Tag(id.to_owned()))
            }
            "system.root.tags" => (
                tags.iter()
                    .map(|id| format!("#{id}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                Contents::List(Items::Tags, tags.to_vec()),
            ),
            "system.tag.actions" if let Some(owner) = type_tag => {
                (String::new(), Contents::InheritedActions(owner.to_owned()))
            }
            _ => {
                let (value, contents) = value_for(key);
                let contents =
                    if matches!(contents, Contents::Scalar) && value.as_deref() == Some("") {
                        Contents::SuppliedEmpty
                    } else {
                        contents
                    };
                (value.unwrap_or_default(), contents)
            }
        };
        fields.push((
            key.clone(),
            property(label, value),
            Some(key.clone()),
            contents,
        ));
    }
    fields.extend(supplemental);
    fields
}

fn declared_actions(
    owner: &str,
    grants: &[tags::ActionDeclaration],
    definitions: &TagDefinitions,
) -> (String, Contents) {
    let actions = actions::declarations(owner, grants, definitions);
    let summary = crate::render::list_items(actions.iter().map(|(_, p, _, _)| &p.value));
    let contents = if actions.is_empty() {
        Contents::Scalar
    } else {
        Contents::Fields(actions)
    };
    (summary, contents)
}

fn rule_field(
    defs: &TagDefinitions,
    base: &str,
    assigned: &[String],
    action: Option<&str>,
) -> Option<Field> {
    let rules = defs.rules(base, assigned, action).ok()?;
    if rules.is_empty() {
        return None;
    }
    let (label, key) = if action.is_some() {
        ("preconditions", "system.action.preconditions")
    } else {
        ("invariants", "system.tag.invariants")
    };
    let fields: Vec<_> = rules
        .into_iter()
        .map(|entry| {
            let id = entry.id();
            let rule = entry.rule;
            let mut details = vec![
                (
                    "base".into(),
                    property("base", format!("#{}", tags::RULE)),
                    Some("system.root.base".into()),
                    Contents::Tag(tags::RULE.into()),
                ),
                (
                    "owner".into(),
                    property("owner", defs.declaration_label(entry.owner)),
                    None,
                    Contents::Tag(entry.owner.into()),
                ),
            ];
            for (name, decl, text) in [
                ("name", "system.root.name", rule.name.as_str()),
                (
                    "description",
                    "system.root.description",
                    rule.description.as_deref().unwrap_or_default(),
                ),
                ("formula", "system.rule.formula", rule.formula.as_str()),
                ("message", "system.rule.message", rule.message.as_str()),
            ] {
                details.push((
                    name.into(),
                    property(name, text.into()),
                    Some(decl.into()),
                    Contents::LiteralText,
                ));
            }
            let source = if entry.source == tags::DeclarationSource::Project {
                "project"
            } else {
                "plugin"
            };
            (
                id.clone(),
                property(source, id),
                None,
                Contents::Fields(details),
            )
        })
        .collect();
    let summary = crate::render::list_items(fields.iter().map(|(_, p, _, _)| &p.value));
    Some((
        key.into(),
        property(label, summary),
        Some(key.into()),
        Contents::Fields(fields),
    ))
}

fn tag_fields(owner: &str, meta: TagMetadata, definitions: &TagDefinitions) -> Vec<Field> {
    let edit_label = match meta.edit_action.as_ref().map(|edit| &edit.action) {
        Some(PrimaryAction::SetProperty(key)) => {
            let labels = tags::distinct_labels(&meta.properties);
            format!(
                "@set-property {}",
                labels.get(key.as_str()).copied().unwrap_or(key)
            )
        }
        None => String::new(),
    };
    let mut fields = Vec::new();
    let mut add = |name: &str, value, key: Option<&str>, contents| {
        fields.push((
            name.to_owned(),
            property(name, value),
            key.map(str::to_owned),
            contents,
        ));
    };
    let type_tag = meta.type_tag;
    let tag_ids = meta.tags.clone();
    if let Some(description) = meta.description.or_else(|| {
        definitions
            .declaration_edit(owner, DeclarationField::TagDescription)
            .map(|edit| edit.value)
    }) {
        add(
            "description",
            description,
            Some("system.root.description"),
            Contents::Definition(owner.into(), DeclarationField::TagDescription),
        );
    }
    add(
        "tags",
        meta.tags
            .iter()
            .map(|id| format!("#{id}"))
            .collect::<Vec<_>>()
            .join(" "),
        Some("system.root.tags"),
        Contents::List(
            Items::DeclaredTags(
                owner.into(),
                definitions
                    .tag_applications(owner)
                    .into_iter()
                    .map(|edge| (edge.tag.clone(), edge.required))
                    .collect(),
            ),
            meta.tags,
        ),
    );
    if definitions
        .declaration_edit(owner, DeclarationField::TagColor)
        .is_some()
    {
        add(
            "color",
            meta.color
                .map(|color| color.to_string())
                .unwrap_or_default(),
            Some("system.tag.color"),
            Contents::Definition(owner.into(), DeclarationField::TagColor),
        );
    }
    if let Some(edit) = definitions.declaration_edit(owner, DeclarationField::TagRequires) {
        add(
            "requires",
            edit.value,
            Some("system.tag.requires"),
            Contents::Definition(owner.into(), DeclarationField::TagRequires),
        );
    }
    if let Some(edit) = definitions.declaration_edit(owner, DeclarationField::TagRules) {
        add(
            "local rules",
            edit.value,
            None,
            Contents::Definition(owner.into(), DeclarationField::TagRules),
        );
    }
    if let Ok(required) = definitions.requirements(owner, &[]) {
        let contributors = required
            .iter()
            .map(|(key, tags)| format!("{key} (#{})", tags.join(", #")))
            .collect::<Vec<_>>()
            .join(", ");
        add("effective requires", contributors, None, Contents::Scalar);
    }
    add(
        "final",
        meta.is_final.to_string(),
        Some("system.tag.final"),
        Contents::Scalar,
    );
    add(
        "show-when-empty",
        meta.show_when_empty.to_string(),
        Some("system.root.show-when-empty"),
        Contents::Definition(owner.into(), DeclarationField::TagShowWhenEmpty),
    );
    add(
        "children",
        meta.children.join(", "),
        Some("system.tag.children"),
        Contents::List(Items::Children(owner.into()), meta.children),
    );
    if let Some((_, value, _, contents)) = rule_field(definitions, owner, &[], None) {
        add(
            "invariants",
            value.value,
            Some("system.tag.invariants"),
            contents,
        );
    }
    let mut keys = meta.properties;
    let sources = definitions.presentation_sources(owner, &[]).ok();
    // A mixin can supply a node's label without itself being a node.
    if !keys.iter().any(|key| key == "system.node.label")
        && (sources
            .as_ref()
            .is_some_and(|s| s.contains("system.node.label"))
            || definitions
                .tag_property_value(owner, "system.node.label")
                .is_some())
    {
        keys.push("system.node.label".into());
    }
    if definitions.matches_tag(owner, &[], "system.action")
        && let Some((_, value, _, contents)) = rule_field(definitions, owner, &[], Some(owner))
    {
        add(
            "preconditions",
            value.value,
            Some("system.action.preconditions"),
            contents,
        );
    }
    let (summary, contents) = declared_actions(owner, &meta.actions, definitions);
    add("actions", summary, Some("system.tag.actions"), contents);
    add(
        "edit-action",
        edit_label,
        Some("system.node.edit-action"),
        Contents::Scalar,
    );
    add(
        "name",
        owner.to_owned(),
        Some("system.root.name"),
        Contents::Scalar,
    );
    if let Some(key) = keys.iter().find(|key| {
        matches!(
            key.as_str(),
            "system.action.arguments" | "system.command.arguments"
        )
    }) && let Some(parameters) = definitions.parameters(owner, key)
    {
        fields.push(actions::parameter_list(&parameters, definitions, key));
    }
    entity_fields(type_tag.as_deref(), &tag_ids, &keys, fields, |key| {
        let value = definitions.tag_property_value(owner, key);
        let expression = sources.as_ref().and_then(|sources| {
            sources
                .for_field(key, value.as_deref())
                .map(|(expression, _)| expression)
        });
        let shown = value.or_else(|| expression.as_ref().map(|rule| rule.source().to_owned()));
        if key == tags::PROPERTY_BASE
            && let Some(id) = &shown
        {
            let contents = Contents::Tag(id.clone());
            return (shown, contents);
        }
        let contents = match (definitions.tag_field_kind(owner, key), expression) {
            (Some(kind), _) => Contents::TagField(owner.into(), kind),
            (None, Some(expression)) => Contents::TagExpression(expression),
            _ => Contents::Scalar,
        };
        (shown, contents)
    })
}

#[cfg(test)]
mod tests;
