//! Visible rows of a property value tree. Paths keep folds on their owning declarations across refreshes.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use ardent_core::actions::PrimaryAction;
use ardent_core::outline;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, Property};
use ardent_core::tags::{self, ChildDefaultField, PropertyDefinition, TagDefinitions, TagMetadata};

mod actions;
mod colors;
mod sections;
mod values;
use super::{ActionOwner, InspectionRows};
use crate::editor::{PropertyCursor, PropertyList};
use crate::keymap::Action;
use crate::{Document, Page};
use values::NodeGroups;

#[derive(Default)]
pub(crate) struct Folds {
    opened: BTreeSet<Vec<String>>,
    pub(crate) selected: Vec<String>,
}

pub(crate) struct Row<'a> {
    pub property: Cow<'a, Property>,
    pub section: Option<String>,
    pub root: usize,
    pub path: Vec<String>,
    pub declaration: Option<String>,
    pub node_property: Option<(usize, usize)>,
    contents: Contents,
}

#[derive(Clone)]
pub(crate) enum Contents {
    Action(ActionOwner, Vec<Field>),
    Argument(String, Vec<Field>),
    AllowedType(String, Vec<Field>),
    Scalar,
    NodePath,
    ActionEnabled { key: String, node_path: String },
    Fields(Vec<Field>),
    Definition(String, DeclarationField),
    DeclaredChild(String, String),
    ChildDefault(String, String, ChildDefaultField),
    TagLeaf(String, Option<usize>),
    Children(Vec<usize>),
    Tag(String, Option<usize>),
    Node(usize),
    List(Items, Vec<String>),
    Declaration(String),
}

#[derive(Clone)]
pub(crate) enum Items {
    Tags(Option<usize>),
    DeclaredTags(BTreeMap<String, bool>),
    Properties,
    Children(String),
}

impl Items {
    fn field(&self, id: &str) -> Field {
        let (name, declaration, contents) = match self {
            Self::DeclaredTags(requirements) => {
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
                    None => Contents::Tag(id.into(), None),
                };
                return (id.into(), property("", format!("#{id}")), None, contents);
            }
            Self::Tags(owner) => {
                return (
                    id.into(),
                    property("", format!("#{id}")),
                    None,
                    Contents::Tag(id.into(), *owner),
                );
            }
            Self::Properties => ("", Some(id.into()), Contents::Declaration(id.into())),
            Self::Children(owner) => ("", None, Contents::DeclaredChild(owner.clone(), id.into())),
        };
        (id.into(), property(name, id.into()), declaration, contents)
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
        let declaration = doc.declarations.get(&(node, index)).cloned();
        let contents = match declaration.as_deref() {
            Some("root.type") => Contents::Tag(field.value.clone(), Some(node)),
            Some("root.tags") => Contents::List(
                Items::Tags(Some(node)),
                doc.tags
                    .get(&node)
                    .into_iter()
                    .flatten()
                    .map(|(tag, _)| tag.clone())
                    .collect(),
            ),
            _ => Contents::Scalar,
        };
        let mut path = parent_path.to_vec();
        path.push(
            declaration
                .clone()
                .unwrap_or_else(|| format!("{index}/{}", field.name)),
        );
        Self {
            section: None,
            property: Cow::Borrowed(field),
            root,
            path,
            declaration,
            node_property: Some((node, index)),
            contents,
        }
    }
}

impl Row<'_> {
    pub fn tag_value(&self) -> Option<&str> {
        match &self.contents {
            Contents::Tag(id, _) | Contents::TagLeaf(id, _) | Contents::AllowedType(id, _) => {
                Some(id)
            }
            _ => None,
        }
    }

    pub(super) fn declared_child(&self) -> Option<(&str, &str)> {
        match &self.contents {
            Contents::DeclaredChild(owner, child) => Some((owner, child)),
            _ => None,
        }
    }

    pub(crate) fn description(&self, doc: &Document) -> Option<Cow<'_, str>> {
        let fields = match &self.contents {
            Contents::Action(_, fields) | Contents::Argument(_, fields) => fields,
            Contents::Declaration(key) => return doc.definition(key)?.description.map(Cow::Owned),
            _ => return None,
        };
        fields.iter().find_map(|(_, property, key, _)| {
            (key.as_deref() == Some("root.description"))
                .then_some(Cow::Borrowed(property.value.as_str()))
        })
    }

    pub(super) fn action_fields(&self) -> Option<(&ActionOwner, &[Field])> {
        match &self.contents {
            Contents::Action(owner, fields) => Some((owner, fields)),
            _ => None,
        }
    }

    pub(super) fn argument(&self) -> Option<(&str, &[Field])> {
        match &self.contents {
            Contents::Argument(name, fields) => Some((name, fields)),
            _ => None,
        }
    }

    pub(super) fn allowed_type(&self) -> Option<&str> {
        match &self.contents {
            Contents::AllowedType(id, _) => Some(id),
            _ => None,
        }
    }

    pub fn edit_target<'d>(&self, doc: &'d Document) -> Option<&'d EditTarget> {
        doc.edits.get(&self.node_property?)
    }

    pub(crate) fn can_edit_action_enabled(&self) -> bool {
        matches!(self.contents, Contents::ActionEnabled { .. })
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
            row_name: "action.enabled".into(),
            original: self.property.value.clone(),
        })
    }

    pub(crate) fn declaration_owner(&self) -> Option<(&str, DeclarationField)> {
        let Contents::Definition(owner, field) = &self.contents else {
            return None;
        };
        Some((owner, *field))
    }

    pub(crate) fn declaration_edit_target(
        &self,
        doc: &Document,
        selected: usize,
    ) -> Option<EditTarget> {
        let (kind, section, key, row_name, original) = match &self.contents {
            Contents::Definition(key, field) => {
                let edit = doc.tag_definitions.declaration_edit(key, *field)?;
                (
                    EditKind::Declaration {
                        field: *field,
                        local: edit.local,
                    },
                    edit.section,
                    key,
                    field.name(),
                    edit.value,
                )
            }
            Contents::ChildDefault(owner, child, field) => (
                EditKind::ChildDefault {
                    owner: owner.clone(),
                    child: child.clone(),
                    declaration: field.kind,
                    local: field.local.clone(),
                },
                field.section,
                &field.key,
                field.key.as_str(),
                field.value.clone().unwrap_or_default(),
            ),
            _ => return None,
        };
        Some(EditTarget {
            kind,
            file: doc.outline.nodes.first()?.label.clone(),
            node: doc.outline.nodes.get(selected)?.path.clone(),
            plugin: String::new(),
            entry: section.into(),
            field: key.clone(),
            row_name: row_name.into(),
            original,
        })
    }

    fn expandable(&self) -> bool {
        !matches!(
            self.contents,
            Contents::Scalar
                | Contents::ActionEnabled { .. }
                | Contents::ChildDefault(..)
                | Contents::Definition(..)
                | Contents::TagLeaf(..)
        )
    }

    pub(crate) fn is_list_summary(&self) -> bool {
        matches!(
            self.contents,
            Contents::List(..) | Contents::Children(_) | Contents::Fields(_)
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
        format!(
            "{}{marker} ",
            "  ".repeat(self.path.len().saturating_sub(1))
        )
    }
}

impl Folds {
    pub(crate) fn instance_action_selected(&self) -> bool {
        self.action_parent().is_some()
    }

    fn action_parent(&self) -> Option<&[String]> {
        self.selected.iter().enumerate().find_map(|(i, key)| {
            let parent = &self.selected[..i];
            (key.starts_with("@actions/")
                && (parent.is_empty()
                    || matches!(parent, [.., field] if field == "root.type")
                    || matches!(parent, [.., field, _] if field == "root.tags")))
            .then_some(parent)
        })
    }

    pub(crate) fn selected_action_child(&self) -> Option<&str> {
        Self::tag_child(self.action_parent()?)
    }

    pub(crate) fn opened_action_children(&self) -> impl Iterator<Item = &str> {
        self.opened.iter().filter_map(|path| {
            let child = Self::tag_child(path)?;
            (1..path.len())
                .all(|n| self.opened.contains(&path[..n]))
                .then_some(child)
        })
    }

    fn tag_child(path: &[String]) -> Option<&str> {
        match path {
            [.., child, key] if key == "root.type" => Some(child),
            [.., child, key, _] if key == "root.tags" => Some(child),
            _ => None,
        }
    }

    pub fn position(&self, rows: &[Row<'_>], root: usize) -> usize {
        rows.iter()
            .rposition(|r| r.root == root && self.selected.starts_with(&r.path))
            .or_else(|| {
                rows.iter()
                    .rposition(|r| self.selected.starts_with(&r.path))
            })
            .or_else(|| rows.iter().position(|r| r.root == root))
            .unwrap_or_default()
    }

    fn move_to(&mut self, root: &mut usize, row: &Row<'_>) {
        *root = row.root;
        self.selected = row.path.clone();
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
            Action::Next => index.checked_add(1),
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

impl Page {
    pub(crate) fn fold_rows<'a>(
        &'a self,
        list: PropertyList,
        inspection: Option<InspectionRows<'a>>,
        folds: &Folds,
    ) -> Vec<Row<'a>> {
        let mut projection = Projection {
            page: self,
            folds,
            rows: Vec::new(),
        };
        match inspection {
            Some(InspectionRows::Action(_, fields) | InspectionRows::Property(_, fields)) => {
                for (root, field) in fields.iter().enumerate() {
                    projection.field(root, &[], field.clone(), None, &mut Vec::new());
                }
            }
            Some(InspectionRows::Child(owner, child)) => {
                for (root, field) in child_fields(owner, child, &self.document.tag_definitions)
                    .into_iter()
                    .enumerate()
                {
                    projection.field(root, &[], field, None, &mut Vec::new());
                }
            }
            Some(InspectionRows::Tag(id)) => {
                if let Some(metadata) = self.document.tag_definitions.inspect_tag(id) {
                    for (root, field) in tag_fields(id, metadata, &self.document.tag_definitions)
                        .into_iter()
                        .enumerate()
                    {
                        projection.field(root, &[], field, None, &mut vec![id.to_owned()]);
                    }
                }
            }
            None if list == PropertyList::Modal => projection.sections(self.tree.selected),
            None => {
                for (root, (index, field)) in
                    self.property_rows(self.tree.selected, list).enumerate()
                {
                    let row =
                        Row::from_node(&self.document, root, self.tree.selected, index, field, &[]);
                    projection.rows.push(row);
                }
            }
        }
        let entity = match inspection {
            Some(InspectionRows::Action(label, _)) => Some(Cow::Borrowed(label)),
            Some(InspectionRows::Tag(id)) => Some(Cow::Owned(format!("#{id}"))),
            Some(InspectionRows::Property(key, _)) => Some(Cow::Borrowed(key)),
            Some(InspectionRows::Child(_, child)) => Some(Cow::Borrowed(child)),
            None => None,
        };
        if let Some(entity) = entity {
            projection.group_inspection(&entity);
        }
        projection.rows
    }

    pub(crate) fn selected_node_property(&self, cursor: &PropertyCursor) -> Option<(usize, usize)> {
        if cursor.list == PropertyList::Inline {
            let (index, _) = self
                .property_rows(self.tree.selected, cursor.list)
                .nth(cursor.row)?;
            return Some((self.tree.selected, index));
        }
        let rows = self.fold_rows(cursor.list, None, &cursor.folds);
        rows.get(cursor.folds.position(&rows, cursor.row))?
            .node_property
    }

    /// Reveal the same concrete property even if a different assigned tag now contributes it.
    pub(crate) fn select_node_property(&self, cursor: &mut PropertyCursor, index: usize) {
        if cursor.list == PropertyList::Inline {
            cursor.row = index;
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
        mut path: Vec<String>,
    ) {
        // A flat child property follows its concrete node path. A grouped copy follows a tag header.
        let grouped = matches!(cursor.folds.selected.as_slice(), [.., parent, _] if parent != &self.document.outline.nodes[node].path);
        let owner = if grouped {
            NodeGroups::new(self, node).owner_path(&mut path, |group| group.values.contains(&index))
        } else {
            None
        };
        let root = outer_root.or(owner).unwrap_or(index);
        if let Some(field) = self.properties(node).get(index) {
            for length in 1..=path.len() {
                cursor.folds.opened.insert(path[..length].to_vec());
            }
            let row = Row::from_node(&self.document, root, node, index, field, &path);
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
            if parent == self.tree.selected
                && cursor
                    .folds
                    .selected
                    .first()
                    .is_some_and(|key| key.starts_with("@children/"))
            {
                let rows = self.fold_rows(PropertyList::Modal, None, &Folds::default());
                let section = rows.iter().find(|r| matches!(&r.contents, Contents::Children(indices) if indices.contains(&child)))?;
                outer_root = Some(section.root);
                path.clone_from(&section.path);
            } else {
                let groups = NodeGroups::new(self, parent);
                let root = groups.owner_path(&mut path, |group| group.children.contains(&child))?;
                outer_root.get_or_insert(root);
                path.push("children".into());
            }
            path.push(child_path.to_owned());
            parent = child;
        }
        let index =
            (0..self.properties(parent).len()).find(|&index| matching_row((parent, index)))?;
        self.reveal_value(cursor, parent, index, outer_root, path);
        Some(())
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
        if folds.navigate(root, &rows, action) {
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
    fn node(&mut self, node: usize, root: usize, path: &[String]) {
        let groups = NodeGroups::new(self.page, node);
        for (index, field) in self.page.properties(node).iter().enumerate() {
            let row = Row::from_node(&self.page.document, root, node, index, field, path);
            self.append(row, Some(&groups), &mut Vec::new());
        }
    }

    fn field(
        &mut self,
        root: usize,
        parent: &[String],
        field: Field,
        groups: Option<&NodeGroups>,
        ancestors: &mut Vec<String>,
    ) {
        let (id, field, declaration, contents) = field;
        let mut path = parent.to_vec();
        path.push(id);
        self.append(
            Row {
                root,
                path,
                section: None,
                property: Cow::Owned(field),
                declaration,
                contents,
                node_property: None,
            },
            groups,
            ancestors,
        );
    }

    fn append(
        &mut self,
        mut row: Row<'a>,
        groups: Option<&NodeGroups>,
        ancestors: &mut Vec<String>,
    ) {
        let doc = &self.page.document;
        let open = self.folds.opened.contains(&row.path);
        let path = row.path.clone();
        let root = row.root;
        match &row.contents {
            Contents::Tag(id, Some(node)) => {
                let node = *node;
                let group = groups.and_then(|groups| groups.tags.get(id));
                let has_members = group.is_some_and(|g| {
                    !g.values.is_empty() || !g.children.is_empty() || g.declares_actions
                });
                let action_list = if open || !has_members {
                    sections::action_list(
                        &doc.outline.nodes[node].path,
                        id,
                        id == &doc.outline.nodes[node].type_tag,
                        group.is_some_and(|g| g.declares_actions),
                        &self.page.instance_actions(node),
                        &doc.tag_definitions,
                    )
                } else {
                    None
                };
                let Some(group) = group.filter(|_| has_members || action_list.is_some()) else {
                    row.contents = Contents::TagLeaf(id.clone(), Some(node));
                    self.rows.push(row);
                    return;
                };
                self.rows.push(row);
                if open {
                    for &index in &group.values {
                        let field = &self.page.properties(node)[index];
                        self.rows
                            .push(Row::from_node(doc, root, node, index, field, &path));
                    }
                    if !group.children.is_empty() {
                        let labels = group
                            .children
                            .iter()
                            .map(|&i| doc.outline.nodes[i].label.as_str())
                            .collect::<Vec<_>>()
                            .join(", ");
                        self.field(
                            root,
                            &path,
                            (
                                "children".into(),
                                property("children", labels),
                                None,
                                Contents::Children(group.children.clone()),
                            ),
                            groups,
                            ancestors,
                        );
                    }
                    if let Some(field) = action_list {
                        self.field(root, &path, field, groups, ancestors);
                    }
                }
                return;
            }
            Contents::Node(node) => {
                let node = *node;
                if self.page.properties(node).is_empty() {
                    row.contents = Contents::Scalar;
                }
                self.rows.push(row);
                if open {
                    self.node(node, root, &path);
                }
                return;
            }
            _ => {}
        }
        let mut new_ancestor = false;
        let fields = match &mut row.contents {
            Contents::Action(_, fields) | Contents::Argument(_, fields) if open => fields.clone(),
            Contents::AllowedType(_, fields) | Contents::Fields(fields) if open => {
                std::mem::take(fields)
            }
            Contents::Tag(id, None)
                if !ancestors.contains(id) && doc.tag_definitions.contains_tag(id) =>
            {
                if open {
                    if let Some(metadata) = doc.tag_definitions.inspect_tag(id) {
                        ancestors.push(id.clone());
                        new_ancestor = true;
                        tag_fields(id, metadata, &doc.tag_definitions)
                    } else {
                        vec![]
                    }
                } else {
                    vec![]
                }
            }
            Contents::Tag(id, node) => {
                row.contents = Contents::TagLeaf(id.clone(), *node);
                vec![]
            }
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
            Contents::List(kind, entries) if !entries.is_empty() => {
                if open {
                    entries.iter().map(|id| kind.field(id)).collect()
                } else {
                    vec![]
                }
            }
            Contents::List(..) => {
                row.contents = Contents::Scalar;
                vec![]
            }
            Contents::DeclaredChild(owner, child) if open => {
                child_fields(owner, child, &doc.tag_definitions)
            }
            Contents::Declaration(key) => {
                if let Some(definition) = doc.definition(key) {
                    if open {
                        property_fields(definition, key, &doc.tag_definitions)
                    } else {
                        vec![]
                    }
                } else {
                    row.contents = Contents::Scalar;
                    vec![]
                }
            }
            _ => vec![],
        };
        self.rows.push(row);
        for field in fields {
            self.field(root, &path, field, groups, ancestors);
        }
        if new_ancestor {
            ancestors.pop();
        }
    }
}

pub(super) type Field = (String, Property, Option<String>, Contents);

fn property(name: &str, value: String) -> Property {
    Property {
        name: name.into(),
        value,
        inline: false,
    }
}

pub(super) fn property_fields(
    definition: PropertyDefinition,
    owner: &str,
    definitions: &TagDefinitions,
) -> Vec<Field> {
    let allowed = definition.allowed_values.as_ref().map(|values| {
        let kind = definition.kind();
        values
            .iter()
            .filter_map(|value| kind?.display(value))
            .collect::<Vec<_>>()
            .join(", ")
    });
    let description = definition.description.or_else(|| {
        definitions
            .project_property_source(owner)
            .map(|_| String::new())
    });
    let bindings = [
        ("root.description", description),
        ("property.value-type", Some(definition.value_type)),
        ("property.inline", Some(definition.inline.to_string())),
        ("property.required", Some(definition.required.to_string())),
        ("property.allowed-values", allowed),
        (
            "root.show-when-empty",
            Some(
                definition
                    .show_when_empty
                    .unwrap_or_else(|| definitions.show_when_empty("property"))
                    .to_string(),
            ),
        ),
        (
            "root.name",
            Some(owner.rsplit('.').next().unwrap_or(owner).to_owned()),
        ),
    ]
    .into_iter()
    .filter_map(|(key, value)| {
        let field = property(key, value?);
        let contents = metadata_contents(&field, Some(key), owner);
        Some((key.into(), field, Some(key.into()), contents))
    })
    .collect();
    instance_fields(definitions, "property", bindings)
}

fn metadata_contents(field: &Property, key: Option<&str>, owner: &str) -> Contents {
    match key {
        Some("root.type") => Contents::Tag(field.value.clone(), None),
        Some("root.show-when-empty") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyShowWhenEmpty)
        }
        Some("property.inline") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyInline)
        }
        Some("root.description") => {
            Contents::Definition(owner.into(), DeclarationField::PropertyDescription)
        }
        _ => Contents::Scalar,
    }
}

fn child_fields(owner: &str, child: &str, definitions: &TagDefinitions) -> Vec<Field> {
    let Some(fields) = definitions.child_default_fields(owner, child) else {
        return Vec::new();
    };
    let keys: Vec<_> = fields.iter().map(|field| field.key.clone()).collect();
    let labels = tags::distinct_labels(&keys);
    fields
        .into_iter()
        .map(|field| {
            let key = field.key.clone();
            let value = property(
                labels[key.as_str()],
                field.value.clone().unwrap_or_default(),
            );
            (
                key.clone(),
                value,
                Some(key),
                Contents::ChildDefault(owner.into(), child.into(), field),
            )
        })
        .collect()
}

/// Bind contextual values and interactions to the declarations inherited through type and tags.
fn instance_fields(
    definitions: &TagDefinitions,
    type_tag: &str,
    bindings: Vec<Field>,
) -> Vec<Field> {
    let tags = definitions
        .required_tags(type_tag)
        .unwrap_or_default()
        .into_iter()
        .map(|(id, _)| id)
        .collect::<Vec<_>>();
    let keys = definitions
        .property_keys(type_tag, &tags)
        .unwrap_or_default();
    entity_fields(definitions, Some(type_tag), &tags, &keys, bindings)
}

fn entity_fields(
    definitions: &TagDefinitions,
    type_tag: Option<&str>,
    tags: &[String],
    keys: &[String],
    bindings: Vec<Field>,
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
        // An absent allowed-values constraint permits any value of the argument's type.
        if key == "argument.allowed-values" || key == "property.allowed-values" {
            continue;
        }
        let (value, contents) = match key.as_str() {
            "root.type" => {
                let Some(id) = type_tag else { continue };
                (id.to_owned(), Contents::Tag(id.to_owned(), None))
            }
            "root.tags" => (
                tags.iter()
                    .map(|id| format!("#{id}"))
                    .collect::<Vec<_>>()
                    .join(" "),
                Contents::List(Items::Tags(None), tags.to_vec()),
            ),
            _ => (
                type_tag
                    .and_then(|id| definitions.prototype_value(id, key))
                    .unwrap_or_default(),
                Contents::Scalar,
            ),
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

fn tag_fields(owner: &str, meta: TagMetadata, definitions: &TagDefinitions) -> Vec<Field> {
    let edit_label = match meta.edit_action.as_ref().map(|edit| &edit.action) {
        Some(PrimaryAction::SetProperty(key)) => {
            let labels = tags::distinct_labels(&meta.properties);
            format!(
                "@set-property {}",
                labels.get(key.as_str()).copied().unwrap_or(key)
            )
        }
        Some(PrimaryAction::SetContents) => "@set-contents".into(),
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
            Some("root.description"),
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
        Some("root.tags"),
        Contents::List(
            Items::DeclaredTags(
                definitions
                    .tag_applications(owner)
                    .into_iter()
                    .map(|edge| (edge.tag.clone(), edge.required))
                    .collect(),
            ),
            meta.tags,
        ),
    );
    if let Some(color) = meta.color {
        add(
            "color",
            color.to_string(),
            Some("tag.color"),
            Contents::Definition(owner.into(), DeclarationField::TagColor),
        );
    }
    add(
        "final",
        meta.is_final.to_string(),
        Some("tag.final"),
        Contents::Scalar,
    );
    add(
        "show-when-empty",
        meta.show_when_empty.to_string(),
        Some("root.show-when-empty"),
        Contents::Definition(owner.into(), DeclarationField::TagShowWhenEmpty),
    );
    add(
        "children",
        meta.children.join(", "),
        None,
        Contents::List(Items::Children(owner.into()), meta.children),
    );
    let keys = meta.properties;
    add(
        "properties",
        keys.join(", "),
        None,
        Contents::List(Items::Properties, keys.clone()),
    );
    let actions = actions::declarations(ActionOwner::Tag(owner.into()), &meta.actions, definitions);
    let summary = actions
        .iter()
        .map(|(_, p, _, _)| p.value.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let contents = if actions.is_empty() {
        Contents::Scalar
    } else {
        Contents::Fields(actions)
    };
    add("actions", summary, None, contents);
    add(
        "edit-action",
        edit_label,
        Some("tag.edit-action"),
        Contents::Scalar,
    );
    add(
        "name",
        owner.to_owned(),
        Some("root.name"),
        Contents::Scalar,
    );
    entity_fields(definitions, type_tag.as_deref(), &tag_ids, &keys, fields)
}

#[cfg(test)]
mod tests;
