//! Visible rows of a property value tree. Paths keep folds on their owning declarations across refreshes.
use std::borrow::Cow;
use std::collections::BTreeSet;

use ardent_core::properties::Property;
use ardent_core::tags::TagMetadata;
use ardent_core::theme::Rgb;

use crate::editor::PropertyList;
use crate::keymap::Action;
use crate::{Document, Page};

#[derive(Default)]
pub(crate) struct Folds {
    opened: BTreeSet<Vec<String>>,
    pub(crate) selected: Vec<String>,
}

pub(crate) struct Row<'a> {
    pub property: Cow<'a, Property>,
    pub root: usize,
    pub path: Vec<String>,
    pub declaration: Option<String>,
    pub node_property: Option<(usize, usize)>,
    contents: Contents,
}

enum Contents {
    Scalar,
    Tag(String, Option<usize>),
    Node(usize),
    List(Items, Vec<String>),
    Declaration(String),
}

#[derive(Clone, Copy)]
enum Items {
    Tags(Option<usize>),
    Properties,
    Children(Option<usize>),
}

impl Items {
    fn fields(self, entries: &[String], page: &Page) -> Vec<Field> {
        let mut fields = Vec::new();
        let matches = match self {
            Self::Children(Some(parent)) => page
                .document
                .outline
                .named_children(parent, page.tree.direct_children(parent)),
            _ => Default::default(),
        };
        for id in entries {
            if let Some(children) = matches.get(id.as_str()) {
                fields.extend(children.iter().map(|&index| {
                    let child = &page.document.outline.nodes[index];
                    (
                        child.path.clone(),
                        property("child", child.label.clone()),
                        None,
                        Contents::Node(index),
                    )
                }));
                continue;
            }
            let (name, declaration, contents) = match self {
                Self::Tags(owner) => ("tag", None, Contents::Tag(id.clone(), owner)),
                Self::Properties => (
                    "property",
                    Some(id.clone()),
                    Contents::Declaration(id.clone()),
                ),
                Self::Children(_) => ("child", None, Contents::Scalar),
            };
            fields.push((
                id.clone(),
                property(name, id.clone()),
                declaration,
                contents,
            ));
        }
        fields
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
    pub fn nested(&self) -> bool {
        self.path.len() > 1
    }

    pub fn indent(&self, folds: &Folds) -> String {
        let mut indent = "  ".repeat(self.path.len().saturating_sub(1));
        if !matches!(self.contents, Contents::Scalar) {
            indent.push_str(if folds.opened.contains(&self.path) {
                "▾ "
            } else {
                "▸ "
            });
        }
        indent
    }
}

impl Folds {
    pub fn position(&self, rows: &[Row<'_>], root: usize) -> usize {
        rows.iter()
            .rposition(|r| r.root == root && self.selected.starts_with(&r.path))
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
            Action::Fold if self.opened.remove(&row.path) => return true,
            Action::Fold if row.nested() => rows[..index]
                .iter()
                .rposition(|r| r.path == row.path[..row.path.len() - 1]),
            Action::Unfold if matches!(row.contents, Contents::Scalar) => None,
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

    pub fn selected_nested(&self) -> bool {
        self.selected.len() > 1
    }
}

impl Page {
    pub(crate) fn fold_rows<'a>(
        &'a self,
        list: PropertyList,
        inspection: Option<&'a [Property]>,
        folds: &Folds,
    ) -> Vec<Row<'a>> {
        let node = self.tree.selected;
        let mut rows = Vec::new();
        if let Some(inspection) = inspection {
            for (root, field) in inspection.iter().enumerate() {
                let key = super::metadata_key(&field.name);
                let row = Row {
                    property: Cow::Borrowed(field),
                    root,
                    path: vec![key.unwrap_or(&field.name).into()],
                    declaration: key.map(str::to_owned),
                    node_property: None,
                    contents: metadata_contents(field, key),
                };
                append(row, self, folds, &mut Vec::new(), &mut rows);
            }
        } else {
            for (root, (index, field)) in self.property_rows(node, list).enumerate() {
                let row = Row::from_node(&self.document, root, node, index, field, &[]);
                append(row, self, folds, &mut Vec::new(), &mut rows);
            }
        }
        rows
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
                Some(entry.rows.as_slice()),
            ),
            None => (&mut cursor.row, &mut cursor.folds, &mut cursor.value, None),
        };
        let rows = self.fold_rows(cursor.list, metadata, folds);
        if folds.navigate(root, &rows, action) {
            *value = Default::default();
        }
        self.cursor = Some(cursor);
    }

    pub(crate) fn restore_folds(
        &self,
        list: PropertyList,
        entry: Option<&[Property]>,
        root: usize,
        folds: &Folds,
    ) -> Vec<String> {
        let rows = self.fold_rows(list, entry, folds);
        rows.get(folds.position(&rows, root))
            .map(|row| row.path.clone())
            .unwrap_or_default()
    }
}

fn append<'a>(
    mut row: Row<'a>,
    page: &'a Page,
    folds: &Folds,
    ancestors: &mut Vec<String>,
    rows: &mut Vec<Row<'a>>,
) {
    let doc = &page.document;
    let open = folds.opened.contains(&row.path);
    if let Contents::Node(node) = row.contents {
        let root = row.root;
        let path = row.path.clone();
        let fields = doc
            .properties
            .get(&node)
            .map(Vec::as_slice)
            .unwrap_or_default();
        if fields.is_empty() {
            row.contents = Contents::Scalar;
        }
        rows.push(row);
        if open {
            // Concrete outline children descend strictly. Tag-reference cycles apply within each node.
            for (index, field) in fields.iter().enumerate() {
                let child = Row::from_node(doc, root, node, index, field, &path);
                append(child, page, folds, &mut Vec::new(), rows);
            }
        }
        return;
    }
    let mut tag = false;
    let children = match &row.contents {
        Contents::Tag(id, owner) if !ancestors.contains(id) => {
            if !open && doc.tag_definitions.tag_bases(id).is_some() {
                vec![]
            } else if let Some(metadata) = doc.tag_definitions.inspect_tag(id) {
                ancestors.push(id.clone());
                tag = true;
                tag_fields(metadata, *owner)
            } else {
                row.contents = Contents::Scalar;
                vec![]
            }
        }
        Contents::List(kind, entries) if !entries.is_empty() => {
            if open {
                kind.fields(entries, page)
            } else {
                vec![]
            }
        }
        Contents::Declaration(key) => {
            if let Some(definition) = doc.definition(key) {
                if open {
                    super::metadata(definition)
                        .into_iter()
                        .map(|field| {
                            let key = super::metadata_key(&field.name).map(str::to_owned);
                            let contents = metadata_contents(&field, key.as_deref());
                            (field.name.clone(), field, key, contents)
                        })
                        .collect()
                } else {
                    vec![]
                }
            } else {
                row.contents = Contents::Scalar;
                vec![]
            }
        }
        _ => {
            row.contents = Contents::Scalar;
            vec![]
        }
    };
    let root = row.root;
    let path = row.path.clone();
    rows.push(row);
    for (name, field, declaration, contents) in children {
        let mut path = path.clone();
        path.push(name);
        append(
            Row {
                property: Cow::Owned(field),
                root,
                path,
                declaration,
                node_property: None,
                contents,
            },
            page,
            folds,
            ancestors,
            rows,
        );
    }
    if tag {
        ancestors.pop();
    }
}

type Field = (String, Property, Option<String>, Contents);

fn property(name: &str, value: String) -> Property {
    Property {
        name: name.into(),
        value,
        inline: false,
    }
}

fn metadata_contents(field: &Property, key: Option<&str>) -> Contents {
    if key == Some("root.type") {
        Contents::Tag(field.value.clone(), None)
    } else {
        Contents::Scalar
    }
}

fn tag_fields(meta: TagMetadata, owner: Option<usize>) -> Vec<Field> {
    let mut fields = Vec::new();
    let mut add = |name: &str, value, key: Option<&str>, contents| {
        fields.push((
            name.to_owned(),
            property(name, value),
            key.map(str::to_owned),
            contents,
        ));
    };
    add(
        "type",
        "tag".into(),
        Some("root.type"),
        Contents::Tag("tag".into(), None),
    );
    if let Some(description) = meta.description {
        add(
            "description",
            description,
            Some("root.description"),
            Contents::Scalar,
        );
    }
    add(
        "base",
        meta.bases.join(", "),
        None,
        Contents::List(Items::Tags(None), meta.bases),
    );
    if let Some(Rgb(r, g, b)) = meta.color {
        add(
            "color",
            format!("#{r:02x}{g:02x}{b:02x}"),
            Some("tag.color"),
            Contents::Scalar,
        );
    }
    for (name, key, enabled) in [
        (
            "allow-custom-children",
            "tag.allow-custom-children",
            meta.allow_custom_children,
        ),
        (
            "allow-custom-properties",
            "tag.allow-custom-properties",
            meta.allow_custom_properties,
        ),
        (
            "show-when-empty",
            "root.show-when-empty",
            meta.show_when_empty,
        ),
    ] {
        add(name, enabled.to_string(), Some(key), Contents::Scalar);
    }
    add(
        "children",
        meta.children.join(", "),
        None,
        Contents::List(Items::Children(owner), meta.children),
    );
    add(
        "properties",
        meta.properties.join(", "),
        None,
        Contents::List(Items::Properties, meta.properties),
    );
    fields
}

#[cfg(test)]
mod tests;
