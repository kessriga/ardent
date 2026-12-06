//! Inspect a property declaration while retaining the cursor in its enclosing list.

use std::borrow::Cow;
use std::ops::Range;

use ardent_core::properties::EditKind;
use ardent_core::tags::{PropertyDefinition, TagDefinitions};
use ardent_core::theme::Rgb;

#[cfg(test)]
mod declaration_edit_tests;
mod folds;
pub(crate) use folds::Folds;

use crate::editor::{PropertyCursor, PropertyList};
use crate::render::PropertyValue;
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
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum ActionOwner {
    Tag(String),
    Instance { node: String, tag: String },
}

#[derive(PartialEq, Eq)]
pub(crate) enum InspectionSubject {
    Argument(String),
    Action {
        label: String,
        owner: ActionOwner,
        key: String,
    },
    Property(String),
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
            Self::Property(key) => InspectionRows::Property(key, fields),
            Self::Tag(id) => InspectionRows::Tag(id),
            Self::Child { owner, child } => InspectionRows::Child(owner, child),
        }
    }

    pub(crate) fn title(&self) -> Cow<'_, str> {
        match self {
            Self::Action { label: key, .. }
            | Self::Argument(key)
            | Self::Property(key)
            | Self::Tag(key) => Cow::Borrowed(key),
            Self::Child { owner, child } => Cow::Owned(format!("{owner} → {child}")),
        }
    }

    fn opened_with(&self) -> InspectionKind {
        match self {
            Self::Action { .. } | Self::Argument(_) | Self::Property(_) | Self::Child { .. } => {
                InspectionKind::Property
            }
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
    pub subject: InspectionSubject,
    origin: InspectionOrigin,
    pub folds: Folds,
    fields: Vec<folds::Field>,
    pub row: usize,
    pub value: PropertyValue,
}

impl Inspection {
    pub(crate) fn source(&self) -> InspectionRows<'_> {
        self.subject.source(&self.fields)
    }

    pub(crate) fn title_tag_color(
        &self,
        definitions: &TagDefinitions,
    ) -> Option<(Range<usize>, Rgb)> {
        match &self.subject {
            InspectionSubject::Action { .. } | InspectionSubject::Argument(_) => None,
            InspectionSubject::Property(key) => definitions.property_owner_color(key, key),
            InspectionSubject::Tag(id) | InspectionSubject::Child { owner: id, .. } => {
                Some((0..id.len(), definitions.tag_color(id)?))
            }
        }
    }
}

impl Document {
    pub(super) fn definition(&self, key: &str) -> Option<PropertyDefinition> {
        self.property_definitions
            .get(key)
            .cloned()
            .or_else(|| self.tag_definitions.property_definition(key))
    }

    /// Return the declaration as displayed on this row. Legacy providers set visibility per row.
    pub fn property_definition(
        &self,
        node: usize,
        row: usize,
    ) -> Option<(&str, PropertyDefinition)> {
        let key = self.declarations.get(&(node, row))?;
        let property = self.properties.get(&node)?.get(row)?;
        let definition = self.definition(key).unwrap_or_else(|| {
            let kind = match self.edits.get(&(node, row)).map(|edit| &edit.kind) {
                Some(EditKind::Formula) => "Dyn",
                _ => "String",
            };
            PropertyDefinition::new(kind, property.inline)
        });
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
            (InspectionKind::Property, _) if let Some((name, properties)) = row.argument() => (
                InspectionSubject::Argument(name.to_owned()),
                properties.to_vec(),
            ),
            (InspectionKind::Property, _) if let Some(id) = row.allowed_type() => {
                self.document.tag_definitions.inspect_tag(id)?;
                (InspectionSubject::Tag(id.into()), Vec::new())
            }
            (InspectionKind::Property, Some((owner, child))) => (
                InspectionSubject::Child {
                    owner: owner.into(),
                    child: child.into(),
                },
                Vec::new(),
            ),
            (InspectionKind::Property, None) => {
                let key = row.declaration.as_deref()?;
                let definition = if let Some((node, index)) = row.node_property {
                    self.document.property_definition(node, index)?.1
                } else {
                    self.document.definition(key)?
                };
                (
                    InspectionSubject::Property(key.into()),
                    folds::property_fields(definition, key, &self.document.tag_definitions),
                )
            }
            (InspectionKind::Tag, _) => {
                let tag = row.tag_value()?;
                self.document.tag_definitions.inspect_tag(tag)?;
                (InspectionSubject::Tag(tag.into()), Vec::new())
            }
        };
        let origin = match (row.node_property, &row.declaration) {
            (Some((node, _)), Some(key)) => InspectionOrigin::NodeProperty {
                node: self.document.outline.nodes.get(node)?.path.clone(),
                key: key.clone(),
            },
            _ => InspectionOrigin::Fold(row.path.clone()),
        };
        Some(Inspection {
            subject,
            origin,
            folds: Folds::default(),
            fields,
            row: 0,
            value: PropertyValue::default(),
        })
    }

    pub(super) fn show_properties(&mut self) {
        if self.cursor.is_none() {
            self.cursor = Some(PropertyCursor {
                list: PropertyList::Modal,
                ..PropertyCursor::default()
            });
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
                        &selected.property,
                        selected.declaration.as_deref(),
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
    use crossterm::event::KeyCode::{BackTab, Char, Down, Esc, PageDown, PageUp, Tab};

    use super::*;
    use crate::keymap::Keymap;
    use crate::render::snapshot;
    use crate::tests::{editing_document, files};
    use crate::{Browser, Focus};

    #[test]
    fn folds_follow_tag_values_and_lists_while_p_inspects_the_selected_declaration() {
        use ardent_core::config::Config;
        use ardent_core::tags::FormatTag;
        use ardent_core::theme::Rgb;
        use crossterm::event::KeyCode::{Left, Right};
        use std::sync::Arc;

        let removed = Cell::new(false);
        let load = |_: &str| {
            let mut doc = editing_document("tomorrow")?;
            doc.tag_definitions = Config::from_yaml(
                "schema: 1\ntag-definitions:\n  urgent: {color: '#ff0000'}\n  review: {color: '#123456', description: Read this, children: [notes], properties: {reviewer: string}}",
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
                name: "type".into(),
                value: "rust.fn".into(),
                inline: false,
            };
            rows[1] = Property {
                name: "tags".into(),
                value: "#urgent #review".into(),
                inline: false,
            };
            doc.declarations.insert((1, 0), "root.type".into());
            doc.declarations.insert((1, 1), "root.tags".into());
            if !removed.get() {
                doc.tags.insert(
                    1,
                    vec![
                        ("urgent".into(), Rgb(0xff, 0, 0)),
                        ("review".into(), Rgb(0x12, 0x34, 0x56)),
                    ],
                );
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
        assert!(!values.contains("final:"), "{values}");
        press(&mut browser, Char('t'));
        assert_eq!(screen(&browser), values);
        press(&mut browser, Char('g'));
        let definition = screen(&browser);
        for text in [
            "#rust.fn properties",
            "type: #tag",
            "tags: #rust.vis-item",
            "final: true",
            "children: generic-params, params, where, body",
            "properties:",
        ] {
            assert!(definition.contains(text), "{definition}");
        }
        // Following type references terminates at the root.
        press(&mut browser, Char('g'));
        let tag = screen(&browser);
        assert!(
            tag.contains("#tag properties") && tag.contains("type: #root"),
            "{tag}"
        );
        press(&mut browser, Char('g'));
        let root = screen(&browser);
        assert!(root.contains("#root properties"), "{root}");
        assert!(!root.contains("type: "), "{root}");
        press(&mut browser, Char('g'));
        assert_eq!(screen(&browser), root);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), tag);
        press(&mut browser, Esc);
        press(&mut browser, Char('p'));
        assert!(screen(&browser).contains("┌─⁘root.type properties─"));
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), definition);
        press(&mut browser, Esc);
        assert_eq!(screen(&browser), values);
        press(&mut browser, Char('p'));
        assert!(screen(&browser).contains("┌─⁘root.type properties─"));
        press(&mut browser, Esc);
        for key in [Left, Down, Right, Right, Down] {
            press(&mut browser, key);
        }
        let tags = screen(&browser);
        assert!(
            tags.contains("⚬ #urgent") && tags.contains(">   ⚬ #review"),
            "{tags}"
        );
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
        let declarations = catalog
            .iter()
            .find(|row| row.property.name == "properties")
            .expect("declaration list");
        assert!(
            declarations
                .property
                .value
                .split(", ")
                .any(|key| key == "review.reviewer")
        );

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
        press(&mut browser, Down);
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
                    name: "type".into(),
                    value: "rust.fn".into(),
                    inline: false,
                }],
            );
            doc.declarations.insert((1, 0), "root.type".into());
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
            open.contains("> ▾ type: #rust.fn") && open.contains("actions: Loading…"),
            "{open}"
        );
        browser.key(Char('t'), 5, false, &load);
        assert!(screen(&browser).contains("#rust.fn properties"));
        available.set(false);
        browser.refresh(files(None), &load);
        let missing = screen(&browser);
        assert!(
            missing.contains("> ⚬ type: #rust.fn") && !missing.contains("#rust.fn properties"),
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
    fn inspection_returns_to_the_same_copy_of_an_editable_value_after_refresh() {
        use ardent_core::tags::ValueType;
        use ardent_core::view::FieldValue;
        use std::sync::Arc;

        for (steps, expected) in [
            (1, vec!["root.type", "root.description"]),
            (2, vec!["root.description"]),
        ] {
            let reordered = Cell::new(false);
            let load = |_: &str| {
                let mut doc = editing_document("authored description")?;
                let rows = Arc::make_mut(&mut doc.properties)
                    .get_mut(&1)
                    .expect("properties");
                rows[0] = Property {
                    name: "type".into(),
                    value: "markdown.paragraph".into(),
                    inline: false,
                };
                if !reordered.get() {
                    rows.remove(1);
                }
                let index = rows.len() - 1;
                rows[index].name = "description".into();
                doc.declarations.insert((1, 0), "root.type".into());
                doc.declarations
                    .insert((1, index), "root.description".into());
                let mut edit = doc.edits.remove(&(1, 2)).expect("stored edit");
                edit.field = "root.description".into();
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
            for _ in 0..steps {
                press(&mut browser, Down);
            }
            assert_eq!(
                browser.property_cursor().expect("viewer").folds.selected,
                expected
            );
            press(&mut browser, Char('p'));
            reordered.set(true);
            browser.refresh(files(None), &load);
            assert_eq!(
                browser
                    .property_cursor()
                    .and_then(|c| c.inspections.last())
                    .map(|e| e.subject.title())
                    .as_deref(),
                Some("root.description")
            );
            press(&mut browser, Esc);
            assert_eq!(
                browser.property_cursor().expect("viewer").folds.selected,
                expected
            );
            press(&mut browser, Char('e'));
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
            doc.declarations.insert((1, 0), "root.description".into());
            doc.declarations.insert((1, 1), "root.name".into());
            doc.declarations.insert((1, 2), "task.deadline".into());
            doc.property_definitions.insert(
                "task.deadline".into(),
                PropertyDefinition {
                    value_type: "String".into(),
                    required: false,
                    inline: true,
                    show_when_empty: None,
                    description: Some("When the task is due.".into()),
                    allowed_values: None,
                },
            );
            Ok(doc)
        };
        for (start, row) in [(Char('v'), 2), (Tab, 1)] {
            let mut browser = Browser::new(files(None));
            browser.keymap = Keymap::new(&prefs).expect("valid bindings");
            browser.enter(&load);
            let press = |browser: &mut Browser, key| browser.key(key, 5, false, &load);
            press(&mut browser, Down);
            press(&mut browser, start);
            for _ in 0..row {
                press(&mut browser, Down);
            }
            let select_value_type = |browser: &mut Browser| {
                let inspection = browser
                    .property_cursor()
                    .expect("viewer")
                    .inspections
                    .last()
                    .expect("property");
                let offset = inspection
                    .fields
                    .iter()
                    .position(|f| f.2.as_deref() == Some("property.value-type"))
                    .expect("value-type");
                for _ in 0..offset {
                    press(browser, Down);
                }
            };
            let before = snapshot(&browser, 70, 18).0;
            if start == Char('v') {
                assert!(
                    before
                        .iter()
                        .any(|line| line.contains("┌─passage properties─"))
                );
            }
            press(&mut browser, Char('v'));
            let inspected = snapshot(&browser, 80, 36).0.join("\n");
            assert!(inspected.contains("┌─⁘task.deadline properties─"));
            assert!(!inspected.contains('›'));
            let mut below = inspected.as_str();
            for text in [
                "task.deadline",
                "type: #property",
                "When the task is due.",
                "final: true",
                "value-type: String",
                "inline: true",
            ] {
                below = below
                    .split_once(text)
                    .expect("metadata in inheritance order")
                    .1;
            }
            select_value_type(&mut browser);
            press(&mut browser, Char('v'));
            let nested = snapshot(&browser, 70, 18).0.join("\n");
            assert!(nested.contains("┌─⁘property.value-type properties─"));
            assert!(!nested.contains('›'));
            select_value_type(&mut browser);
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
                    .contains("> ⚬ value-type: String")
            );
            press(&mut browser, Esc);
            assert_eq!(snapshot(&browser, 70, 18).0, before);
            press(&mut browser, Char('e'));
            assert!(browser.typing());
        }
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
        for _ in 0..20 {
            if !page.more {
                break;
            }
            browser.key(PageDown, page.page_height, page.more, &load);
            page = screen(&browser).1;
        }
        let last = screen(&browser).0;
        assert!(!page.more && last.join("\n").contains("END"), "{last:?}");
        browser.key(Char('p'), 0, false, &load);
        assert!(screen(&browser).0.join("\n").contains("root.description"));
        browser.key(Esc, 0, false, &load);
        assert_eq!(screen(&browser).0, last);
        let wide = |browser: &Browser| snapshot(browser, 90, 8);
        let (last_wide, page_wide) = wide(&browser);
        assert!(last_wide.join("\n").contains("END"));
        browser.handle_key(PageUp.into(), &page_wide, &load, |_, _, _| {
            Err(io::Error::other("unexpected edit"))
        });
        assert!(!wide(&browser).0.join("\n").contains("END"));
        for _ in 0..20 {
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
                .contains("root.description")
        );
        state.set(1);
        browser.refresh(files(None), &load);
        assert!(
            snapshot(&browser, 70, 18)
                .0
                .join("\n")
                .contains("root.description")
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
