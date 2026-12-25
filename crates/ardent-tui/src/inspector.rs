//! Inspect a property declaration while retaining the cursor in its enclosing list.

use std::ops::Range;

use ardent_core::properties::{DeclarationField, EditKind, EditTarget};
use ardent_core::tags::{MemberDefinition, PropertyDefinition, TAG_VIEW, TagDefinitions, local};
use ardent_core::theme::Rgb;

#[cfg(test)]
mod declaration_edit_tests;
#[cfg(test)]
mod expression_tests;
mod folds;
pub(crate) use folds::{Folds, ListControls, Row, append_declaration_rows, append_list_draft_row};

use crate::editor::{PropertyCursor, PropertyList};
use crate::render::PropertyValue;
use crate::tag_outline::CatalogEntry;
use crate::{Document, Page};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum InspectionKind {
    Property,
    Tag,
}

#[derive(Clone, Copy)]
pub(crate) enum InspectionRows<'a> {
    Action(&'a str, &'a [folds::Field]),
    Property(&'a str, &'a [folds::Field]),
    Tag(&'a str),
    Child(&'a str, &'a str),
    Node(&'a str),
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ActionOwner {
    Tag(String),
    Instance {
        node: String,
        tag: String,
        prototypes: Vec<String>,
    },
}

#[derive(PartialEq, Eq)]
pub(crate) enum InspectionSubject {
    Reference(String),
    Argument(String),
    Action {
        label: String,
        owner: ActionOwner,
        key: String,
    },
    Property {
        key: String,
        owned: bool,
    },
    Node(String),
    Tag(String),
    Child {
        owner: String,
        child: String,
    },
}

impl InspectionSubject {
    fn source<'a>(&'a self, fields: &'a [folds::Field]) -> InspectionRows<'a> {
        match self {
            Self::Action { label, .. } | Self::Argument(label) => {
                InspectionRows::Action(label, fields)
            }
            Self::Property { key, .. } | Self::Reference(key) => {
                InspectionRows::Property(key, fields)
            }
            Self::Node(path) => InspectionRows::Node(path),
            Self::Tag(id) => InspectionRows::Tag(id),
            Self::Child { owner, child } => InspectionRows::Child(owner, child),
        }
    }

    fn title(&self, doc: &Document, row: &folds::Row<'_>) -> String {
        match self {
            Self::Property { key, .. }
                if let Some(local) = local::parts(key)
                    .map(|(_, name)| name)
                    .or_else(|| local::name(key)) =>
            {
                row.node_property
                    .and_then(|(node, _)| doc.property_owner_name(node))
                    .map_or_else(|| local.to_owned(), |owner| format!("{owner}.{local}"))
            }
            Self::Action { label: key, .. }
            | Self::Argument(key)
            | Self::Property { key, .. }
            | Self::Tag(key) => key.clone(),
            Self::Node(path) => doc
                .outline
                .nodes
                .iter()
                .position(|node| node.path == *path)
                .map_or_else(String::new, |index| doc.node_label(index).to_owned()),
            Self::Reference(key) => {
                format!("{} reference", doc.tag_definitions.declaration_label(key))
            }
            Self::Child { owner, child } => format!("{owner} → {child}"),
        }
    }

    fn opened_with(&self) -> InspectionKind {
        match self {
            Self::Action { .. }
            | Self::Argument(_)
            | Self::Property { .. }
            | Self::Reference(_)
            | Self::Node(_)
            | Self::Child { .. } => InspectionKind::Property,
            Self::Tag(_) => InspectionKind::Tag,
        }
    }
}

#[derive(PartialEq, Eq)]
enum InspectionOrigin {
    NodeProperty { node: String, key: String },
    Fold(Vec<String>),
}

pub(super) struct Inspection {
    pub title: String,
    pub subject: InspectionSubject,
    origin: InspectionOrigin,
    pub node_property: Option<(usize, usize)>,
    pub folds: Folds,
    fields: Vec<folds::Field>,
    pub row: usize,
    pub value: PropertyValue,
}

impl Inspection {
    pub(crate) fn node_path(&self) -> Option<&str> {
        match &self.subject {
            InspectionSubject::Node(path) => Some(path),
            _ => None,
        }
    }

    pub(crate) fn source(&self) -> InspectionRows<'_> {
        self.subject.source(&self.fields)
    }

    pub(crate) fn title_tag_color(
        &self,
        definitions: &TagDefinitions,
    ) -> Option<(Range<usize>, Rgb)> {
        match &self.subject {
            InspectionSubject::Action { .. }
            | InspectionSubject::Argument(_)
            | InspectionSubject::Reference(_)
            | InspectionSubject::Node(_) => None,
            InspectionSubject::Property { key, .. } => definitions.property_owner_color(key, key),
            InspectionSubject::Tag(id) | InspectionSubject::Child { owner: id, .. } => {
                Some((0..id.len(), definitions.tag_color(id)?))
            }
        }
    }
}

impl PropertyCursor {
    pub(super) fn follow_declaration_rename(&mut self, old: &str, new: &str) {
        let rename = |key: &mut String| {
            if key == old {
                new.clone_into(key);
            }
        };
        self.folds.selected.iter_mut().for_each(rename);
        for inspection in &mut self.inspections {
            if let InspectionSubject::Property { key, .. } = &mut inspection.subject {
                rename(key);
            }
            match &mut inspection.origin {
                InspectionOrigin::NodeProperty { key, .. } => rename(key),
                InspectionOrigin::Fold(path) => path.iter_mut().for_each(rename),
            }
            inspection.folds.selected.iter_mut().for_each(rename);
        }
    }
}

impl Document {
    fn local_declaration(&self, key: &str) -> Option<(usize, &MemberDefinition)> {
        let (entry, name) = local::parts(key)?;
        let (node, members) = self.local_members.get(entry)?;
        Some((*node, members.get(name)?))
    }

    fn local_declaration_target(&self, key: &str, field: DeclarationField) -> Option<EditTarget> {
        let (node, member) = self.local_declaration(key)?;
        let name = key.rsplit_once('.')?.1;
        Some(EditTarget {
            kind: EditKind::LocalDeclaration {
                field,
                member: member.clone(),
            },
            file: self.outline.nodes.first()?.label.clone(),
            node: self.outline.nodes.get(node)?.path.clone(),
            plugin: TAG_VIEW.into(),
            entry: self.tag_entries.get(&node)?.clone(),
            field: name.into(),
            row_name: key.into(),
            original: member.declaration_editor_value(field, &self.tag_definitions),
        })
    }

    fn property_owner_name(&self, node: usize) -> Option<&str> {
        let name = self
            .declarations
            .range((node, 0)..=(node, usize::MAX))
            .find(|(_, key)| self.declaration_for_row(key) == "system.root.name")
            .and_then(|(&(_, row), _)| self.properties.get(&node)?.get(row))
            .map(|property| property.value.as_str())
            .filter(|name| !name.is_empty());
        name.or_else(|| self.outline.nodes.get(node).map(|item| item.label.as_str()))
    }

    pub(super) fn declaration_for_row<'a>(&'a self, key: &'a str) -> &'a str {
        self.view_declarations.get(key).map_or(key, String::as_str)
    }

    pub(super) fn literal_string_value(&self, key: Option<&str>) -> bool {
        key.and_then(|key| self.definition(key))
            .is_some_and(|definition| definition.keeps_reference_markers_literal())
    }

    pub(super) fn definition(&self, key: &str) -> Option<PropertyDefinition> {
        let key = self.declaration_for_row(key);
        self.property_definitions
            .get(key)
            .cloned()
            .or_else(|| self.tag_definitions.declared_property_definition(key))
    }

    /// Return the declaration as displayed on this row. Legacy providers set visibility per row.
    pub fn property_definition(
        &self,
        node: usize,
        row: usize,
    ) -> Option<(&str, PropertyDefinition)> {
        let key = self.declaration_for_row(self.declarations.get(&(node, row))?);
        let property = self.properties.get(&node)?.get(row)?;
        let mut definition = self
            .definition(key)
            .unwrap_or_else(|| PropertyDefinition::new("String", property.inline));
        if local::name(key).is_none()
            && let Some(receiver) = self.outline.nodes.get(node)
            && self
                .tag_definitions
                .declared_property_definition(key)
                .is_some()
        {
            let tags = self.tags.get(&node).map_or(&[][..], Vec::as_slice);
            definition.required = self
                .tag_definitions
                .requirements(&receiver.type_tag, tags)
                .is_ok_and(|set| set.contains_key(key));
        }
        Some((key, definition))
    }
}

impl Page {
    fn selected_inspection(
        &self,
        kind: InspectionKind,
        list: PropertyList,
        source: Option<InspectionRows<'_>>,
        root: usize,
        folds: &Folds,
    ) -> Option<Inspection> {
        if source.is_none() && self.document.is_declaration_catalog() {
            let definitions = &self.document.tag_definitions;
            let (id, subject, fields) = match self.catalog_entry()? {
                CatalogEntry::Tag(id) => (id, InspectionSubject::Tag(id.into()), Vec::new()),
                CatalogEntry::Property(key) => (
                    key,
                    InspectionSubject::Property {
                        key: key.into(),
                        owned: definitions.project_property_source(key).is_some(),
                    },
                    folds::property_fields(
                        definitions.declared_property_definition(key)?,
                        key,
                        definitions,
                        definitions
                            .tag_expression(key.rsplit_once('.')?.0, key)
                            .as_ref(),
                    ),
                ),
            };
            return Some(Inspection {
                title: id.to_owned(),
                subject,
                origin: InspectionOrigin::Fold(vec![id.into()]),
                node_property: None,
                folds: Folds::default(),
                fields,
                row: 0,
                value: PropertyValue::default(),
            });
        }
        let rows = self.fold_rows(list, source, folds);
        let row = rows.get(folds.position(&rows, root))?;
        let (subject, fields) = match (kind, row.declared_child()) {
            (InspectionKind::Property, _)
                if let Some((owner, properties)) = row.action_fields() =>
            {
                (
                    InspectionSubject::Action {
                        label: row.property.value.clone(),
                        owner: owner.clone(),
                        key: row.path.last()?.clone(),
                    },
                    properties.to_vec(),
                )
            }
            (InspectionKind::Property, _) if row.is_value_field() => {
                let (_, path) = row.path.split_last()?;
                let parent = rows.iter().find(|r| r.path == path)?;
                let (key, fields) = row.value_field_details(parent, self)?;
                (InspectionSubject::Property { key, owned: false }, fields)
            }
            (InspectionKind::Property, _) if let Some((name, properties)) = row.argument() => (
                InspectionSubject::Argument(name.to_owned()),
                properties.to_vec(),
            ),
            (InspectionKind::Property, _) if let Some((id, fields)) = row.reference_fields() => {
                (InspectionSubject::Reference(id.into()), fields.to_vec())
            }
            (InspectionKind::Property, Some((owner, child))) => (
                InspectionSubject::Child {
                    owner: owner.into(),
                    child: child.into(),
                },
                Vec::new(),
            ),
            (InspectionKind::Property, _) if let Some(node) = row.child_node() => (
                InspectionSubject::Node(self.document.outline.nodes[node].path.clone()),
                Vec::new(),
            ),
            (InspectionKind::Property, None) if let Some(key) = row.declaration.as_deref() => {
                let definition = if let Some((node, index)) = row.node_property {
                    self.document.property_definition(node, index)?.1
                } else {
                    self.document.definition(key)?
                };
                (
                    InspectionSubject::Property {
                        key: key.into(),
                        owned: row.owned_property_key(&self.document).is_some(),
                    },
                    row.inspection_fields(self, key, definition),
                )
            }
            (InspectionKind::Property, _) => return None,
            (InspectionKind::Tag, _) => {
                let tag = row.inspection_tag(&self.document)?;
                self.document.tag_definitions.inspect_tag(tag)?;
                (InspectionSubject::Tag(tag.into()), Vec::new())
            }
        };
        let origin = match (row.node_property, row.path.last()) {
            (Some((node, _)), Some(key)) => InspectionOrigin::NodeProperty {
                node: self.document.outline.nodes.get(node)?.path.clone(),
                key: key.clone(),
            },
            _ => InspectionOrigin::Fold(row.path.clone()),
        };
        Some(Inspection {
            title: subject.title(&self.document, row),
            subject,
            origin,
            node_property: row.node_property,
            folds: Folds::default(),
            fields,
            row: 0,
            value: PropertyValue::default(),
        })
    }

    pub(super) fn show_properties(&mut self) {
        if self.cursor.is_none() {
            if self.document.is_declaration_catalog() && self.catalog_entry().is_none() {
                return;
            }
            self.inspected_actions.retry_failures();
            self.cursor = Some(PropertyCursor {
                list: PropertyList::Modal,
                ..PropertyCursor::default()
            });
            if self.document.is_declaration_catalog() {
                self.open_inspection(InspectionKind::Tag);
            }
            return;
        }
        self.open_inspection(InspectionKind::Property);
    }

    pub(super) fn show_tag(&mut self) {
        self.open_inspection(InspectionKind::Tag);
    }

    fn open_inspection(&mut self, kind: InspectionKind) {
        let Some(cursor) = &self.cursor else {
            return;
        };
        if cursor.error.is_some() {
            return;
        }
        let (source, root, folds) = match cursor.inspections.last() {
            Some(entry) => (Some(entry.source()), entry.row, &entry.folds),
            None => (None, cursor.row, &cursor.folds),
        };
        let Some(inspection) = self.selected_inspection(kind, cursor.list, source, root, folds)
        else {
            return;
        };
        if cursor
            .inspections
            .iter()
            .any(|entry| entry.subject == inspection.subject)
        {
            return;
        }
        if let Some(cursor) = &mut self.cursor {
            cursor.inspections.push(inspection);
        }
    }

    pub(super) fn restore_inspections(&self, cursor: &mut PropertyCursor) {
        if cursor.error.is_some() && cursor.draft.is_none() {
            cursor.inspections.clear();
            return;
        }
        let mut source = None;
        let mut root = cursor.row;
        let mut folds = &cursor.folds;
        let mut retained = 0;
        for inspection in &mut cursor.inspections {
            let Some(current) = self.selected_inspection(
                inspection.subject.opened_with(),
                cursor.list,
                source,
                root,
                folds,
            ) else {
                break;
            };
            if current.subject != inspection.subject || current.origin != inspection.origin {
                break;
            }
            inspection.title = current.title;
            inspection.node_property = current.node_property;
            inspection.fields = current.fields;
            let metadata = inspection.subject.source(&inspection.fields);
            let rows = self.fold_rows(cursor.list, Some(metadata), &inspection.folds);
            let selected = rows
                .iter()
                .find(|row| row.path == inspection.folds.selected)
                .or_else(|| rows.get(inspection.folds.position(&rows, inspection.row)));
            if let Some(selected) = selected {
                inspection.row = selected.root;
                if !inspection.folds.selected.is_empty()
                    && inspection.folds.selected != selected.path
                {
                    inspection.value = PropertyValue::default();
                } else {
                    inspection.value.refresh_text(
                        &selected.prefix(&inspection.folds),
                        &selected.display_property(
                            &self.document,
                            selected.property_template(&self.document),
                        ),
                    );
                }
                inspection.folds.selected.clone_from(&selected.path);
            }
            retained += 1;
            source = Some(inspection.source());
            root = inspection.row;
            folds = &inspection.folds;
        }
        cursor.inspections.truncate(retained);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io;

    use ardent_core::config::BrowserPreferences;
    use ardent_core::properties::Property;
    use crossterm::event::KeyCode::{BackTab, Char, Down, Esc, PageDown, PageUp, Tab, Up};

    use super::*;
    use crate::keymap::Keymap;
    use crate::render::snapshot;
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus};

    impl Browser {
        pub(crate) fn select_inspector_path(
            &mut self,
            path: &[&str],
            load: &impl Fn(&str) -> io::Result<Document>,
        ) {
            let positions = |browser: &Browser| {
                let Some(crate::Screen::Outline(page)) = browser.screen() else {
                    unreachable!("expected an outline")
                };
                let cursor = page.cursor.as_ref().expect("property viewer");
                let inspection = cursor.inspections.last();
                let (root, folds) = inspection
                    .map(|entry| (entry.row, &entry.folds))
                    .unwrap_or((cursor.row, &cursor.folds));
                let rows = page.fold_rows(cursor.list, inspection.map(Inspection::source), folds);
                let target = rows
                    .iter()
                    .position(|row| row.path == path)
                    .expect("visible inspector path");
                (folds.position(&rows, root), target)
            };
            let (mut current, target) = positions(self);
            while current != target {
                let remaining = current.abs_diff(target);
                self.key(if current < target { Down } else { Up }, 5, false, load);
                current = positions(self).0;
                assert!(
                    current.abs_diff(target) < remaining,
                    "unreachable property {path:?}"
                );
            }
        }
    }

    #[test]
    fn range_field_metadata_opens_the_owner_and_value_type_declarations() {
        use ardent_core::tags::SOURCE_RANGE;
        use crossterm::event::KeyCode::Right;
        use std::sync::Arc;

        let load = |_: &str| {
            let mut doc = editing_document("12..27")?;
            Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node properties")[2]
                .name = "source-range".into();
            doc.declarations.insert((1, 2), SOURCE_RANGE.into());
            doc.edits.clear();
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
        press(&mut browser, Down);
        press(&mut browser, Char('p'));
        browser.select_inspector_path(&[SOURCE_RANGE], &load);
        press(&mut browser, Right);
        browser.select_inspector_path(&[SOURCE_RANGE, "start"], &load);
        press(&mut browser, Char('p'));
        for (row, declaration) in [
            ("property", SOURCE_RANGE),
            ("system.property.type", "system.property.type"),
        ] {
            browser.select_inspector_path(&[row], &load);
            press(&mut browser, Char('p'));
            let shown = snapshot(&browser, 100, 30).0.join("\n");
            assert!(
                shown.contains(&format!("⁘{declaration} properties")),
                "{shown}"
            );
            press(&mut browser, Esc);
        }
    }

    #[test]
    fn folds_follow_tag_values_and_lists_while_p_inspects_the_selected_declaration() {
        use ardent_core::config::Config;
        use ardent_core::tags::FormatTag;
        use crossterm::event::KeyCode::{Left, Right};
        use std::sync::Arc;

        let removed = Cell::new(false);
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.tag_definitions = Config::from_yaml(
                "schema: 1\ntag-definitions:\n  urgent: {color: '#ff0000'}\n  review: {color: '#123456', description: Read this, children: [notes], properties: {reviewer: string, properties: string}}",
            ).expect("review tag").tag_definitions;
            doc.tag_definitions.extend_format_metadata(
                [
                    ("rust.vis-item".into(), FormatTag::default()),
                    (
                        "rust.fn".into(),
                        FormatTag {
                            tags: vec!["rust.vis-item".into()],
                            children: ["generic-params", "params", "where", "body"]
                                .map(String::from)
                                .into(),
                            ..FormatTag::default()
                        },
                    ),
                ]
                .into(),
            );
            let rows = Arc::make_mut(&mut doc.properties)
                .get_mut(&1)
                .expect("node properties");
            rows[0] = Property {
                name: "base".into(),
                value: "rust.fn".into(),
                inline: false,
            };
            rows[1] = Property {
                name: "tags".into(),
                value: "#urgent #review".into(),
                inline: false,
            };
            doc.declarations.insert((1, 0), "system.root.base".into());
            doc.declarations.insert((1, 1), "system.root.tags".into());
            if !removed.get() {
                doc.tags.insert(1, vec!["urgent".into(), "review".into()]);
            } else {
                rows[1].value.clear();
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {properties: {show_tag: g}}}",
        )
        .expect("remap tag definition");
        browser.keymap = Keymap::new(&prefs).expect("valid bindings");
        browser.enter(&load);
        let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
        let screen = |browser: &Browser| snapshot(browser, 104, 35).0.join("\n");
        for key in [Down, Char('p'), Right] {
            press(&mut browser, key);
        }
        let values = screen(&browser);
        assert!(values.contains("final: true"), "{values}");
        press(&mut browser, Char('t'));
        assert_eq!(screen(&browser), values);
        press(&mut browser, Char('g'));
        let definition = screen(&browser);
        for text in [
            "#rust.fn properties",
            "base: #system.node",
            "tags: [#rust.vis-item",
            "final: true",
            "children: [generic-params, params, where, body]",
        ] {
            assert!(definition.contains(text), "{definition}");
        }
        // Following type references terminates at the root.
        press(&mut browser, Char('g'));
        let node = screen(&browser);
        assert!(
            node.contains("#system.node properties") && node.contains("base: #system.tag"),
            "{node}"
        );
        press(&mut browser, Char('g'));
        let tag = screen(&browser);
        assert!(
            tag.contains("#system.tag properties") && tag.contains("base: #system.root"),
            "{tag}"
        );
        press(&mut browser, Char('g'));
        let root = screen(&browser);
        assert!(root.contains("#system.root properties"), "{root}");
        assert!(root.contains("> ⚬ base: "), "{root}");
        assert!(!root.contains("┄ # ┄"), "{root}");
        press(&mut browser, Char('g'));
        assert!(screen(&browser).contains("#system.property properties"));
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), root);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), tag);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), node);
        press(&mut browser, Esc);
        press(&mut browser, Char('p'));
        assert!(screen(&browser).contains("┌─⁘system.root.base properties─"));
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), definition);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), values);
        press(&mut browser, Char('p'));
        assert!(screen(&browser).contains("┌─⁘system.root.base properties─"));
        press(&mut browser, Esc);
        for key in [Left, Down, Right, Right, Down] {
            press(&mut browser, key);
        }
        let tags = screen(&browser);
        assert!(
            tags.contains("├─▸ #urgent") && tags.contains("> └─▸ #review"),
            "{tags}"
        );
        press(&mut browser, Char('p'));
        let reference = screen(&browser);
        assert!(
            reference.contains("#review reference properties"),
            "{reference}"
        );
        assert!(reference.contains("No properties"), "{reference}");
        browser.refresh(files(None), &load);
        assert_eq!(screen(&browser), reference);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), tags);
        press(&mut browser, Char('g'));
        let review = screen(&browser);
        assert!(review.contains("#review properties"), "{review}");
        assert!(review.contains("description: Read this"), "{review}");
        assert!(review.contains("color: #123456"), "{review}");
        let page = browser
            .screen()
            .and_then(|screen| match screen {
                crate::Screen::Outline(page) => Some(page),
                crate::Screen::Unavailable { .. } => None,
            })
            .expect("outline page");
        let cursor = page.cursor.as_ref().expect("property viewer");
        let entry = cursor.inspections.last().expect("review definition");
        let catalog = page.fold_rows(cursor.list, Some(entry.source()), &entry.folds);
        let matching: Vec<_> = catalog
            .iter()
            .filter(|row| row.property.name == "properties")
            .collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(
            matching[0].declaration.as_deref(),
            Some("review.properties")
        );
        browser.select_inspector_path(&["review.properties"], &load);
        press(&mut browser, Char('p'));
        assert!(screen(&browser).contains("⁘review.properties properties"));
        press(&mut browser, Esc);
        browser.select_inspector_path(&["system.root.base"], &load);

        press(&mut browser, Char('e'));
        assert!(!browser.typing());
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), tags);
        press(&mut browser, Char('g'));
        browser.refresh(files(None), &load);
        assert!(screen(&browser).contains("#review properties"));
        removed.set(true);
        browser.refresh(files(None), &load);
        let refreshed = screen(&browser);
        assert!(
            refreshed.contains("> ⚬ tags:") && !refreshed.contains("Read this"),
            "{refreshed}"
        );
        browser.select_inspector_path(&["2/deadline"], &load);
        press(&mut browser, Right);
        press(&mut browser, Char('e'));
        assert!(browser.typing());
    }

    #[test]
    fn tag_inspection_closes_when_the_schema_disappears() {
        use ardent_core::tags::FormatTag;
        use std::sync::Arc;
        let available = Cell::new(true);
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            if available.get() {
                doc.tag_definitions
                    .extend_format_metadata([("rust.fn".into(), FormatTag::default())].into());
            }
            Arc::make_mut(&mut doc.properties).insert(
                1,
                vec![Property {
                    name: "base".into(),
                    value: "rust.fn".into(),
                    inline: false,
                }],
            );
            doc.declarations.insert((1, 0), "system.root.base".into());
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Char('p'), Char('l')] {
            browser.key(key, 5, false, &load);
        }
        let screen = |browser: &Browser| snapshot(browser, 75, 22).0.join("\n");
        let open = screen(&browser);
        assert!(
            open.contains("> ▾ base: #rust.fn") && open.contains("base: #system.node"),
            "{open}"
        );
        browser.key(Char('t'), 5, false, &load);
        assert!(screen(&browser).contains("#rust.fn properties"));
        available.set(false);
        browser.refresh(files(None), &load);
        let missing = screen(&browser);
        assert!(
            missing.contains("> ⚬ base: #rust.fn") && !missing.contains("#rust.fn properties"),
            "{missing}"
        );
        browser.key(Char('t'), 5, false, &load);
        assert_eq!(screen(&browser), missing);
        available.set(true);
        browser.refresh(files(None), &load);
        browser.key(Char('t'), 5, false, &load);
        assert!(screen(&browser).contains("#rust.fn properties"));
    }

    #[test]
    fn inspection_returns_to_the_selected_definition_or_concrete_value_after_refresh() {
        use ardent_core::tags::ValueType;
        use ardent_core::view::FieldValue;
        use std::sync::Arc;

        for expected in [
            vec!["system.root.base", "system.root.description"],
            vec!["system.root.description"],
        ] {
            let reordered = Cell::new(false);
            let load = |_: &str| {
                let mut doc = editing_document("authored description")?;
                doc.tag_definitions.extend_format_metadata(
                    [(
                        "markdown.paragraph".into(),
                        ardent_core::tags::FormatTag {
                            description: Some("prototype description".into()),
                            ..Default::default()
                        },
                    )]
                    .into(),
                );
                let rows = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("properties");
                rows[0] = Property {
                    name: "base".into(),
                    value: "markdown.paragraph".into(),
                    inline: false,
                };
                if !reordered.get() {
                    rows.remove(1);
                }
                let index = rows.len() - 1;
                rows[index].name = "description".into();
                doc.declarations.insert((1, 0), "system.root.base".into());
                doc.declarations
                    .insert((1, index), "system.root.description".into());
                let mut edit = doc.edits.remove(&(1, 2)).expect("stored edit");
                edit.field = "system.root.description".into();
                edit.row_name = "description".into();
                edit.plugin = "@tags".into();
                edit.kind = EditKind::Tag {
                    declaration: ValueType::String,
                    original: FieldValue::Text(edit.original.clone()),
                };
                doc.edits.insert((1, index), edit);
                Ok(doc)
            };
            let mut browser = Browser::new(files(None));
            browser.enter(&load);
            let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
            for key in [Down, Char('p'), Char('l')] {
                press(&mut browser, key);
            }
            browser.select_inspector_path(&expected, &load);
            assert_eq!(
                browser.property_cursor().expect("viewer").folds.selected,
                expected
            );
            press(&mut browser, Char('p'));
            reordered.set(true);
            browser.refresh(files(None), &load);
            assert!(
                browser.property_cursor().and_then(|c| c.inspections.last())
                    .is_some_and(|e| matches!(&e.subject, InspectionSubject::Property { key, .. } if key == "system.root.description"))
            );
            press(&mut browser, Esc);
            assert_eq!(
                browser.property_cursor().expect("viewer").folds.selected,
                expected
            );
            press(&mut browser, Char('e'));
            if expected.len() > 1 {
                assert!(!browser.typing());
                let screen = snapshot(&browser, 90, 32).0.join("\n");
                assert!(
                    screen.contains("> ├─⚬ description: prototype description"),
                    "{screen}"
                );
                continue;
            }
            let draft = browser
                .property_cursor()
                .and_then(|cursor| cursor.draft.as_ref())
                .expect("editable description");
            assert_eq!(draft.text, "authored description");
        }
    }

    #[test]
    fn legacy_property_visibility_belongs_to_the_selected_row() {
        let mut doc = editing_document("tomorrow").expect("test document");
        let properties = std::sync::Arc::make_mut(&mut doc.properties);
        for (node, inline) in [(0, false), (1, true)] {
            properties.insert(
                node,
                vec![Property {
                    name: "flag".into(),
                    value: node.to_string(),
                    inline,
                }],
            );
            doc.declarations
                .insert((node, 0), "probe.entry.flag".into());
        }
        for (node, expected) in [(0, false), (1, true)] {
            let (key, definition) = doc.property_definition(node, 0).expect("legacy property");
            assert_eq!(key, "probe.entry.flag");
            assert_eq!(definition, PropertyDefinition::new("String", expected));
        }
    }

    #[test]
    fn inspect_from_either_list_and_return_to_the_selected_row() {
        let prefs = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {outline: {show_properties: v}}}",
        )
        .expect("valid bindings");
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations
                .insert((1, 0), "system.root.description".into());
            doc.declarations.insert((1, 1), "system.root.name".into());
            doc.declarations.insert((1, 2), "task.deadline".into());
            doc.property_definitions.insert(
                "task.deadline".into(),
                PropertyDefinition {
                    description: Some("When the task is due.".into()),
                    ..PropertyDefinition::new("String", true)
                },
            );
            Ok(doc)
        };
        for start in [Char('v'), Tab] {
            let mut browser = Browser::new(files(None));
            browser.keymap = Keymap::new(&prefs).expect("valid bindings");
            browser.enter(&load);
            let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
            press(&mut browser, Down);
            press(&mut browser, start);
            browser.select_inspector_path(&["task.deadline"], &load);
            let before = snapshot(&browser, 70, 18).0;
            if start == Char('v') {
                assert!(
                    before
                        .iter()
                        .any(|line| line.contains("┌─passage properties─"))
                );
            }
            press(&mut browser, Char('t'));
            assert!(
                snapshot(&browser, 80, 36)
                    .0
                    .join("\n")
                    .contains("┌─#system.property properties─")
            );
            press(&mut browser, Esc);
            press(&mut browser, Char('v'));
            let inspected = snapshot(&browser, 80, 36).0.join("\n");
            assert!(inspected.contains("┌─⁘task.deadline properties─"));
            assert!(!inspected.contains('›'));
            let mut below = inspected.as_str();
            for text in [
                "task.deadline",
                "base: #system.property",
                "When the task is due.",
                "final: false",
                "type: String",
                "inline: true",
            ] {
                below = below
                    .split_once(text)
                    .expect("metadata in inheritance order")
                    .1;
            }
            browser.select_inspector_path(&["system.property.type"], &load);
            press(&mut browser, Char('v'));
            let nested = snapshot(&browser, 70, 18).0.join("\n");
            assert!(nested.contains("┌─⁘system.property.type properties─"));
            assert!(!nested.contains('›'));
            browser.select_inspector_path(&["system.property.type"], &load);
            press(&mut browser, Char('v'));
            press(&mut browser, Char('e'));
            press(&mut browser, BackTab);
            assert_eq!(browser.focus, Focus::Outline);
            assert!(!browser.typing());
            press(&mut browser, Esc);
            assert!(
                snapshot(&browser, 70, 18)
                    .0
                    .join("\n")
                    .contains("> ⚬ type: String")
            );
            press(&mut browser, Esc);
            assert_eq!(snapshot(&browser, 70, 18).0, before);
            press(&mut browser, Char('e'));
            assert!(browser.typing());
        }
    }

    #[test]
    fn inspecting_root_tags_shows_the_declared_restriction() {
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations.insert((1, 1), "system.root.tags".into());
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Tab, Char('p')] {
            browser.key(key, 0, false, &load);
        }
        let screen = snapshot(&browser, 100, 40).0.join("\n");
        assert!(screen.contains("system.root.tags properties"), "{screen}");
        assert!(screen.contains("type: List<Tag>"), "{screen}");
        assert!(screen.contains("allowed-values: []"), "{screen}");
    }

    #[test]
    fn a_long_description_can_be_paged_and_inspected_as_a_declaration() {
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.declarations
                .insert((1, 1), "markdown.checkbox.checked".into());
            doc.property_definitions.insert(
                "markdown.checkbox.checked".into(),
                PropertyDefinition {
                    description: Some(format!("{}END", "long description ".repeat(60))),
                    ..PropertyDefinition::new("Boolean", true)
                },
            );
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Tab, Char('p'), Down, Down] {
            browser.key(key, 0, false, &load);
        }
        let screen = |browser: &Browser| snapshot(browser, 40, 8);
        let (first, mut page) = screen(&browser);
        assert!(page.more);
        assert!(
            first
                .iter()
                .any(|row| row.contains("> ⚬ description:") && row.contains("..."))
        );
        for _ in 0..100 {
            if !page.more {
                break;
            }
            browser.key(PageDown, page.page_height, page.more, &load);
            page = screen(&browser).1;
        }
        let last = screen(&browser).0;
        assert!(!page.more && last.join("\n").contains("END"), "{last:?}");
        browser.key(Char('p'), 0, false, &load);
        assert!(
            screen(&browser)
                .0
                .join("\n")
                .contains("system.root.description")
        );
        browser.key(Esc, 0, false, &load);
        assert_eq!(screen(&browser).0, last);
        let wide = |browser: &Browser| snapshot(browser, 90, 8);
        let (last_wide, page_wide) = wide(&browser);
        assert!(last_wide.join("\n").contains("END"));
        browser.handle_key(PageUp.into(), &page_wide, &load, |_, _, _| {
            Err(io::Error::other("unexpected edit"))
        });
        assert!(!wide(&browser).0.join("\n").contains("END"));
        for _ in 0..100 {
            browser.key(PageUp, page.page_height, false, &load);
        }
        assert_eq!(screen(&browser).0, first);
    }

    #[test]
    fn refresh_updates_metadata_and_closes_an_inspector_whose_row_disappeared() {
        let state = Cell::new(0);
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            if state.get() < 2 {
                let mut definition = PropertyDefinition::new("Boolean", true);
                if state.get() == 0 {
                    definition.description = Some("Checked?".into());
                }
                doc.declarations
                    .insert((1, 1), "markdown.checkbox.checked".into());
                doc.property_definitions
                    .insert("markdown.checkbox.checked".into(), definition);
            }
            Ok(doc)
        };
        let mut browser = Browser::new(files(None));
        browser.enter(&load);
        for key in [Down, Tab, Char('p'), Down, Down, Char('p')] {
            browser.key(key, 5, false, &load);
        }
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("system.root.description")
        );
        state.set(1);
        browser.refresh(files(None), &load);
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("system.root.description")
        );
        browser.key(Esc, 5, false, &load);
        let screen = snapshot(&browser, 70, 18).0.join("\n");
        assert!(
            screen.contains("markdown.checkbox.checked")
                && screen.contains("> ⚬ description:")
                && !screen.contains("Checked?"),
            "{screen}"
        );
        state.set(0);
        browser.refresh(files(None), &load);
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("> ⚬ description: Checked?")
        );
        state.set(2);
        browser.refresh(files(None), &load);
        let cursor = browser.property_cursor().expect("underlying inline cursor");
        assert!(cursor.inspections.is_empty());
        assert!(
            cursor
                .error
                .as_deref()
                .is_some_and(|e| e.contains("no longer available"))
        );
    }
}
