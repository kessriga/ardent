//! A declaration draft belongs to the current viewer subject throughout the edit.

mod catalog;

use ardent_core::config::{self, PropertyEditor};
use ardent_core::properties::{EditKind, EditTarget, PropertyOwner};
use ardent_core::tags::PropertyChoice;
use ardent_core::tags::{
    DeclarationValue, DeclaredType, MemberDefinition, TAG_VIEW, ValueType, local,
};
use crossterm::event::{KeyCode, KeyEvent};
use std::{collections::BTreeMap, io, sync::mpsc};

use super::{Draft, Mode, PropertyCursor, PropertyList};
use crate::inspector::InspectionSubject;
use crate::value_choices::ValueChoices;
use crate::{Browser, Document, Page, Screen};

const LIST_TYPES: &[ValueType] = &[
    ValueType::StringList,
    ValueType::BooleanList,
    ValueType::IntegerList,
    ValueType::NumberList,
    ValueType::TagList,
    ValueType::ReferenceList,
];

fn scalar_names() -> impl Iterator<Item = String> {
    LIST_TYPES
        .iter()
        .map(|kind| kind.choice_kind().type_name().to_owned())
}

#[derive(Default, PartialEq)]
enum Field {
    #[default]
    Name,
    Kind,
    ItemKind,
    Restriction,
    Option,
    TargetTag,
}

#[derive(Default)]
pub(super) struct DeclarationForm {
    field: Field,
    kind: Option<ValueType>,
    options: Vec<DeclarationValue>,
    catalog: BTreeMap<String, PropertyChoice>,
    loading: Option<mpsc::Receiver<io::Result<BTreeMap<String, PropertyChoice>>>>,
    queued: Vec<KeyEvent>,
}

impl Document {
    pub(crate) fn node_is_final(&self, node: usize) -> bool {
        self.declarations
            .range((node, 0)..=(node, usize::MAX))
            .any(|(&(_, row), key)| {
                self.declaration_for_row(key) == "system.tag.final"
                    && self
                        .properties
                        .get(&node)
                        .and_then(|p| p.get(row))
                        .is_some_and(|p| p.value == "true")
            })
    }

    fn has_direct_property(&self, target: &EditTarget, name: &str) -> bool {
        match &target.kind {
            EditKind::AddProperty {
                owner: PropertyOwner::Tag(id),
                ..
            } => self
                .tag_definitions
                .declared_property_definition(&format!("{id}.{name}"))
                .is_some(),
            EditKind::AddProperty {
                owner: PropertyOwner::Node { .. },
                ..
            } => self
                .local_members
                .get(&target.entry)
                .is_some_and(|(_, members)| members.contains_key(name)),
            _ => false,
        }
    }
}

fn member_name(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

impl Page {
    fn declaration_target(&self, cursor: &PropertyCursor) -> Result<EditTarget, String> {
        let doc = &self.document;
        let subject = cursor.inspections.last().map(|entry| &entry.subject);
        let index = match subject {
            Some(InspectionSubject::Node(path)) => doc
                .outline
                .nodes
                .iter()
                .position(|node| node.path == *path)
                .ok_or("The inspected node has moved.")?,
            Some(InspectionSubject::Tag(_)) => self.tree.selected,
            None if cursor.list != PropertyList::Node => self.tree.selected,
            _ => return Err("Open a node or tag's property viewer to add a property.".into()),
        };
        let node = &doc.outline.nodes[index];
        let (owner, entry) = match subject {
            Some(InspectionSubject::Tag(id)) => {
                if !doc.tag_definitions.contains_tag(id) {
                    return Err("The inspected tag is unavailable.".into());
                }
                if doc.tag_definitions.is_final(id) {
                    return Err(format!(
                        "{id} is final and cannot declare another property."
                    ));
                }
                (PropertyOwner::Tag(id.clone()), String::new())
            }
            _ => {
                if doc.node_is_final(index) {
                    return Err(format!(
                        "{} is final and cannot declare another property.",
                        node.path
                    ));
                }
                (
                    PropertyOwner::Node {
                        type_tag: node.type_tag.clone(),
                        fingerprint: node.fingerprint.clone(),
                    },
                    doc.tag_entries.get(&index).cloned().unwrap_or_default(),
                )
            }
        };
        Ok(EditTarget {
            kind: EditKind::AddProperty {
                owner,
                member: MemberDefinition::Type(ValueType::String),
            },
            file: doc.outline.nodes[0].label.clone(),
            node: node.path.clone(),
            plugin: TAG_VIEW.into(),
            entry,
            field: String::new(),
            row_name: String::new(),
            original: doc.action_revision.clone(),
        })
    }

    pub(crate) fn can_add_property(&self, cursor: &PropertyCursor) -> bool {
        !self.source_only && self.declaration_target(cursor).is_ok()
    }

    pub(crate) fn select_added_declaration(&mut self, target: &EditTarget) {
        let Some(mut cursor) = self.cursor.take() else {
            return;
        };
        let request = match &target.kind {
            EditKind::AddProperty {
                owner: PropertyOwner::Tag(id),
                ..
            } => Some(format!("{id}.{}", target.field)),
            EditKind::AddProperty {
                owner: PropertyOwner::Node { .. },
                ..
            } => self
                .document
                .outline
                .nodes
                .iter()
                .position(|n| n.path == target.node)
                .and_then(|i| self.document.tag_entries.get(&i))
                .map(|entry| local::identity(entry, &target.field)),
            _ => None,
        };
        if let Some(key) = request {
            let inspection = cursor.inspections.last();
            let folds = inspection
                .map(|entry| &entry.folds)
                .unwrap_or(&cursor.folds);
            let rows = self.fold_rows(cursor.list, inspection.map(|entry| entry.source()), folds);
            let selected = rows
                .iter()
                .find(|row| row.path == [key.as_str()])
                .map(|row| (row.root, row.path.clone()));
            if let Some((selected, path)) = selected {
                if let Some(entry) = cursor.inspections.last_mut() {
                    entry.folds.selected = path;
                    entry.row = selected;
                } else {
                    cursor.folds.selected = path;
                    cursor.row = selected;
                }
            }
        }
        self.cursor = Some(cursor);
    }

    fn start_declaration(&mut self, preset: PropertyEditor) {
        let Some(mut cursor) = self.cursor.take() else {
            return;
        };
        match self.declaration_target(&cursor) {
            Ok(target) => {
                self.promote_inline_cursor(&mut cursor);
                let mut draft = Draft::new(&target, preset, None);
                draft.text.clear();
                (draft.mode, draft.caret) = Mode::for_field(preset, &draft.text);
                let mut form = DeclarationForm::default();
                if let Err(error) = form.load_catalog(&mut draft, &self.document) {
                    cursor.error = Some(error.to_string());
                    self.cursor = Some(cursor);
                    return;
                }
                draft.add_property = Some(form);
                let (folds, group) = match cursor.inspections.last_mut() {
                    Some(entry) => {
                        let group = match &entry.subject {
                            InspectionSubject::Tag(id) => format!("@group/#{id}"),
                            _ => "@group/entity".into(),
                        };
                        (&mut entry.folds, group)
                    }
                    None => (&mut cursor.folds, "@group/entity".into()),
                };
                folds.set_group_folded(&[group], false);
                cursor.draft = Some(draft);
                cursor.error = None;
            }
            Err(error) => cursor.error = Some(error),
        }
        cursor.error_scroll = 0;
        self.cursor = Some(cursor);
    }

    pub(super) fn restore_declaration_draft(&self, cursor: &mut PropertyCursor) {
        let Some(draft) = cursor.draft.as_ref() else {
            return;
        };
        let EditKind::AddProperty { owner, .. } = &draft.target.kind else {
            return;
        };
        let same_target = self.declaration_target(cursor).is_ok_and(|new| {
            matches!(&new.kind, EditKind::AddProperty {owner: current, ..} if current == owner)
                && new.node == draft.target.node
                && new.entry == draft.target.entry
        });
        if !same_target && !draft.saving() {
            cursor.field_unavailable();
        }
    }
}

impl Browser {
    pub(crate) fn start_add_property(&mut self) {
        if self.is_single_file() {
            return;
        }
        if let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) {
            page.start_declaration(self.property_editor);
        }
    }
}

impl Draft {
    pub(crate) fn editing_property_name(&self) -> bool {
        self.add_property
            .as_ref()
            .is_some_and(|form| form.field == Field::Name)
    }

    pub(super) fn edit_property_name(&mut self, key: KeyCode, doc: &Document) {
        if matches!(key, KeyCode::Up | KeyCode::Down) {
            if let Some(choices) = &mut self.choices {
                choices.navigate(key);
            }
            return;
        }
        self.edit(key);
        if let Some(choices) = &mut self.choices
            && choices.query() != self.text
        {
            choices.set_query(&self.text);
            self.update_property_creation_choice(doc);
        }
    }

    pub(crate) fn declaration_rows(&self) -> Option<Vec<(&'static str, String)>> {
        let form = self.add_property.as_ref()?;
        let mut rows = vec![("system.root.name", self.target.field.clone())];
        if form.field != Field::Name {
            rows.push((
                "system.property.type",
                if form.field == Field::ItemKind {
                    "List".into()
                } else {
                    form.kind
                        .map(|kind| kind.type_name().to_owned())
                        .unwrap_or_default()
                },
            ));
        }
        match form.field {
            Field::ItemKind => rows.push(("item type", String::new())),
            Field::Restriction => rows.push(("restriction", String::new())),
            Field::Option => {
                let kind = form.kind?;
                for option in &form.options {
                    rows.push((
                        "allowed value",
                        kind.choice_kind()
                            .display(&option.clone().into())
                            .unwrap_or_default(),
                    ));
                }
                rows.push(("allowed value", String::new()));
            }
            Field::TargetTag => rows.push(("target tag", String::new())),
            _ => {}
        }
        Some(rows)
    }

    pub(super) fn declaration_hint(&self) -> Option<&'static str> {
        let form = self.add_property.as_ref()?;
        Some(match form.field {
            Field::Option => "Enter add value · Enter on empty save",
            Field::TargetTag => "Enter tag ID · Enter save",
            Field::Restriction => "Ctrl+j/k or ↑/↓ choose · Enter confirm",
            Field::Kind | Field::ItemKind => "Ctrl+j/k or ↑/↓ choose · Enter select",
            Field::Name if form.loading.is_some() => "Loading properties… · Esc cancel",
            Field::Name => "Type a name · ↑/↓ choose · Enter create or copy",
        })
    }

    pub(super) fn update_property_creation_choice(&mut self, doc: &Document) {
        if self
            .add_property
            .as_ref()
            .is_some_and(|form| form.field == Field::Name)
            && let Some(choices) = &mut self.choices
        {
            let name = choices.query().strip_prefix('#').unwrap_or(choices.query());
            choices.offer_creation(
                config::valid_property_name(name)
                    && !choices
                        .values()
                        .iter()
                        .any(|id| id.trim_start_matches(['#', '⁘', '@']) == name)
                    && !doc.has_direct_property(&self.target, name),
            );
        }
    }

    /// True once all declaration fields have been confirmed and this edit can be submitted.
    pub(super) fn advance_declaration(
        &mut self,
        preset: PropertyEditor,
        doc: &Document,
    ) -> Result<bool, String> {
        let Some(form) = &mut self.add_property else {
            return Ok(true);
        };
        let current = self.text.as_str();
        match form.field {
            Field::Name => {
                let choices = self
                    .choices
                    .as_ref()
                    .ok_or("Choose or create a property.")?;
                let selected = choices.value().and_then(|label| form.catalog.get(label));
                let name = choices
                    .selected_creation()
                    .or_else(|| selected.map(|choice| choice.name.as_str()))
                    .ok_or("Choose or create a property.")?;
                if doc.has_direct_property(&self.target, name) {
                    return Err(format!("Property {name} is already declared."));
                }
                self.target.field = name.to_owned();
                self.target.row_name = name.to_owned();
                if let Some(choice) = selected {
                    let EditKind::AddProperty { member, .. } = &mut self.target.kind else {
                        return Ok(false);
                    };
                    *member = choice.member.clone()?;
                    return Ok(true);
                }
                self.choices = Some(ValueChoices::from_values(
                    ValueType::TypeReference,
                    scalar_names()
                        .chain(doc.tag_definitions.plugin_types().map(str::to_owned))
                        .chain(std::iter::once("List".into()))
                        .collect(),
                    "String",
                ));
                form.field = Field::Kind;
            }
            Field::Kind if current == "List" => {
                self.choices = Some(ValueChoices::from_values(
                    ValueType::TypeReference,
                    scalar_names().collect(),
                    "String",
                ));
                form.field = Field::ItemKind;
            }
            Field::Kind
                if doc
                    .tag_definitions
                    .plugin_types()
                    .any(|name| name == current) =>
            {
                let EditKind::AddProperty { member, .. } = &mut self.target.kind else {
                    return Ok(false);
                };
                *member = MemberDefinition::Type(
                    ValueType::from_member_type_name(current).ok_or("Unknown plugin type.")?,
                );
                return Ok(true);
            }
            Field::Kind | Field::ItemKind => {
                let list = LIST_TYPES
                    .iter()
                    .copied()
                    .find(|kind| kind.choice_kind().type_name() == current)
                    .ok_or("Choose a supported value type.")?;
                let kind = if form.field == Field::ItemKind {
                    list
                } else {
                    list.choice_kind()
                };
                form.kind = Some(kind);
                let mut restrictions = vec!["Unrestricted".into(), "Fixed options".into()];
                if kind.choice_kind() == ValueType::Reference {
                    restrictions.push("Target tag".into());
                }
                self.choices = Some(ValueChoices::from_values(
                    ValueType::String,
                    restrictions,
                    "Unrestricted",
                ));
                form.field = Field::Restriction;
            }
            Field::Restriction if current == "Fixed options" => {
                form.field = Field::Option;
                self.choices = None;
            }
            Field::Restriction if current == "Target tag" => {
                form.field = Field::TargetTag;
                self.choices = None;
            }
            Field::Option if !current.is_empty() => {
                let kind = form.kind.ok_or("Choose a value type.")?.choice_kind();
                let value = kind
                    .parse(current)
                    .ok_or("Enter a value of the declared type.")?;
                let key = kind.choice_key(&value);
                if form
                    .options
                    .iter()
                    .any(|option| kind.choice_key(&option.clone().into()) == key)
                {
                    return Err("This option is already in the list.".into());
                }
                form.options.push(DeclarationValue::try_from(value)?);
            }
            _ => {
                let mut kind = DeclaredType::from(form.kind.ok_or("Choose a value type.")?);
                if form.field == Field::TargetTag {
                    if current.trim().is_empty() {
                        return Err("Enter a target tag ID.".into());
                    }
                    kind = kind.with_target_tag(current)?;
                }
                let options = (form.field == Field::Option).then(|| form.options.clone());
                let EditKind::AddProperty { member, .. } = &mut self.target.kind else {
                    return Ok(false);
                };
                *member = MemberDefinition::draft(kind, options);
                return Ok(true);
            }
        }
        self.text = self
            .choices
            .as_ref()
            .and_then(ValueChoices::value)
            .unwrap_or_default()
            .into();
        (self.mode, self.caret) = Mode::for_field(preset, &self.text);
        Ok(false)
    }
}
