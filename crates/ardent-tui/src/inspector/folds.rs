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
use super::{ActionOwner, InspectionRows};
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
    group: Option<Vec<String>>,
    pub root: usize,
    pub path: Vec<String>,
    pub declaration: Option<String>,
    pub node_property: Option<(usize, usize)>,
    contents: Contents,
    tag_leaf: bool,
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
            Some(key)
                if doc.tag_definitions.contains_tag(&field.value)
                    && doc.definition(key).and_then(|d| d.kind()) == Some(tags::ValueType::Tag) =>
            {
                Contents::Tag(field.value.clone(), None)
            }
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
            group: None,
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

impl Row<'_> {
    pub fn tag_value(&self) -> Option<&str> {
        match &self.contents {
            Contents::Tag(id, _) | Contents::AllowedType(id, _) => Some(id),
            Contents::ChildDefault(_, _, field) if field.kind == tags::ValueType::Tag => {
                field.value.as_deref()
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

    pub(super) fn reference_fields(&self) -> Option<(&str, &[Field])> {
        match &self.contents {
            Contents::AllowedType(id, fields) => Some((id, fields)),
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
        if self.tag_value().is_some() {
            return !self.tag_leaf;
        }
        !matches!(
            self.contents,
            Contents::Scalar
                | Contents::ActionEnabled { .. }
                | Contents::ChildDefault(..)
                | Contents::Definition(..)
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
        let i = self
            .selected
            .iter()
            .position(|key| key.starts_with("@actions/"))?;
        Some(&self.selected[..i])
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
            .filter(|(_, r)| r.section.is_none() && self.selected.starts_with(&r.path))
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

    fn set_group_folded(&mut self, path: &[String], folded: bool) {
        if folded == self.groups_folded {
            self.group_exceptions.remove(path);
        } else {
            self.group_exceptions.insert(path.to_vec());
        }
    }

    fn enclosing_groups<'a>(
        rows: &'a [Row<'_>],
        index: usize,
    ) -> impl Iterator<Item = &'a [String]> {
        let path = &rows[index].path;
        let mut depths = BTreeSet::new();
        rows[..=index].iter().rev().filter_map(move |row| {
            let depth = row.path.len() - 1;
            (row.section.is_some() && path.starts_with(&row.path[..depth]) && depths.insert(depth))
                .then_some(row.path.as_slice())
        })
    }

    fn toggle_groups(&mut self, rows: &[Row<'_>], selected: usize, action: Action) -> bool {
        if action == Action::ToggleGroup {
            let Some(group) = rows.get(selected).and_then(|row| row.group.as_ref()) else {
                return false;
            };
            if !group.last().is_some_and(|id| id.starts_with("@group/")) {
                return false;
            }
            self.set_group_folded(group, !self.group_folded(group));
        } else {
            let mut headers = rows.iter().filter(|row| row.section.is_some()).peekable();
            if headers.peek().is_none() {
                return false;
            }
            self.groups_folded = headers.any(|row| !self.group_folded(&row.path));
            self.group_exceptions.clear();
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
            Action::Unfold => rows[index + 1..]
                .iter()
                .take_while(|r| r.path.starts_with(&row.path))
                .position(|r| r.section.is_none())
                .map(|i| index + 1 + i),
            Action::Next => rows[index + 1..]
                .iter()
                .position(|r| r.section.is_none())
                .map(|i| index + 1 + i),
            Action::Previous => rows[..index].iter().rposition(|r| r.section.is_none()),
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
            Some(
                InspectionRows::Action(entity, fields) | InspectionRows::Property(entity, fields),
            ) => {
                projection.entity(entity, fields.to_vec(), None, &[], &mut Vec::new());
            }
            Some(InspectionRows::Child(owner, child)) => {
                let fields = child_fields(owner, child, &self.document.tag_definitions);
                projection.entity(child, fields, None, &[], &mut Vec::new());
            }
            Some(InspectionRows::Tag(id)) => projection.tag(id, None, &[], &mut Vec::new()),
            None if list == PropertyList::Modal => {
                projection.sections(self.tree.selected, None, &[])
            }
            None => {
                for (root, (index, field)) in
                    self.property_rows(self.tree.selected, list).enumerate()
                {
                    projection.rows.push(Row::from_node(
                        &self.document,
                        root,
                        self.tree.selected,
                        index,
                        field,
                        &[],
                    ));
                }
            }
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
                if let Some(index) = rows.iter().position(|r| r.path == row.path) {
                    for group in Folds::enclosing_groups(&rows, index) {
                        cursor.folds.set_group_folded(group, false);
                    }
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
        if matches!(action, Action::ToggleGroup | Action::ToggleGroups) {
            let index = folds.position(&rows, *root);
            if folds.toggle_groups(&rows, index, action) {
                let visible = self.fold_rows(cursor.list, metadata, folds);
                let by_path: BTreeMap<_, _> = visible
                    .iter()
                    .filter(|row| row.section.is_none())
                    .map(|row| (row.path.as_slice(), row))
                    .collect();
                if let Some(row) = rows[index..]
                    .iter()
                    .chain(rows[..index].iter().rev())
                    .find_map(|row| by_path.get(row.path.as_slice()))
                {
                    folds.move_to(root, row);
                }
                *value = Default::default();
            }
        } else if folds.navigate(root, &rows, action) {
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
            self.entity(
                &format!("#{id}"),
                tag_fields(id, meta, schema),
                root,
                path,
                ancestors,
            );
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
        let kind = fields
            .iter()
            .find(|f| f.2.as_deref() == Some("root.type"))
            .map(|f| f.1.value.as_str());
        let tags = fields
            .iter()
            .find_map(|f| match (&f.3, f.2.as_deref()) {
                (Contents::List(_, ids), Some("root.tags")) => Some(ids.as_slice()),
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
        self.group_rows(start, path, root, entity, own, &direct);
    }

    fn field(&mut self, root: usize, parent: &[String], field: Field, ancestors: &mut Vec<String>) {
        let (id, field, declaration, contents) = field;
        let mut path = parent.to_vec();
        path.push(id);
        self.append(
            Row {
                root,
                path,
                section: None,
                group: None,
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
            if self.page.properties(node).is_empty() {
                row.contents = Contents::Scalar;
            }
            self.rows.push(row);
            if open {
                self.sections(node, Some(root), &path);
            }
            return;
        }

        let fields = match &mut row.contents {
            Contents::Action(_, fields) | Contents::Argument(_, fields) if open => fields.clone(),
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
        let entity = match &row.contents {
            Contents::Action(_, _) => Some(row.property.value.clone()),
            Contents::Argument(name, _) => Some(name.clone()),
            Contents::Declaration(key) => Some(key.clone()),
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
    let kind = definition.kind();
    let allowed = definition.allowed_values.as_ref().map(|values| {
        values
            .iter()
            .filter_map(|v| kind?.display(v))
            .collect::<Vec<_>>()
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
        (
            "property.allowed-values",
            allowed.as_ref().map(|values| values.join(", ")),
        ),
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
        let contents = if key == "property.allowed-values" && kind == Some(tags::ValueType::Tag) {
            Contents::List(Items::Tags(None), allowed.clone().unwrap_or_default())
        } else {
            metadata_contents(&field, Some(key), owner)
        };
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
