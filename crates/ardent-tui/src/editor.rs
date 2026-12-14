//! Select a property's display row while retaining its stored identity across document reloads.

mod add_property;
mod composite;
mod list;
mod property_list;
use ardent_core::view::FieldValue;
use list::ListDraft;
#[cfg(test)]
mod node_tests;
mod preview;
#[cfg(test)]
mod tests;
mod vim;
use preview::PickerPreview;

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Weak};

use ardent_core::actions::{ArgumentEditor, PrimaryAction};
use ardent_core::config::PropertyEditor;
use ardent_core::properties::{
    ChoiceChanges, DeclarationField, EditKind, EditTarget, EditTargets, Property, SaveError,
    SaveResult,
};
use ardent_core::tags::{ChoiceEdit, ChoiceRemapError, TAG_VIEW, ValueType};
use crossterm::event::KeyCode;
use unicode_segmentation::UnicodeSegmentation;

use crate::inspector::{Folds, Inspection};
use crate::keymap::Action;
use crate::render::PropertyValue;
use crate::value_choices::ValueChoices;
use crate::{Browser, Document, Focus, Page, Screen};
use ardent_core::source::BodyText;
use vim::{Mode, Operator};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum PropertyList {
    Node,
    #[default]
    Inline,
    Modal,
}

pub(super) enum SavedDeclaration {
    Renamed(String, String),
    Deleted,
}

#[derive(Default)]
pub(super) struct PropertyCursor {
    pub(super) saved_declaration: Option<SavedDeclaration>,
    pub inspections: Vec<Inspection>,
    pub folds: Folds,
    pub list: PropertyList,
    pub row: usize,
    pub draft: Option<Draft>,
    pub error: Option<String>,
    pub error_scroll: usize,
    pub value: PropertyValue,
}

impl PropertyCursor {
    pub(super) fn inspected_node(&self) -> Option<&str> {
        self.inspections
            .iter()
            .rev()
            .find_map(|entry| {
                entry
                    .folds
                    .selected_child_node()
                    .or_else(|| entry.node_path())
            })
            .or_else(|| self.folds.selected_child_node())
    }

    fn instance_action_path<'a>(&'a self, outline_selection: &'a str) -> Option<&'a str> {
        let (folds, owner) = self
            .inspections
            .iter()
            .rev()
            .find_map(|entry| Some((&entry.folds, entry.node_path()?)))
            .unwrap_or((&self.folds, outline_selection));
        folds
            .instance_action_selected()
            .then(|| folds.selected_action_child().unwrap_or(owner))
    }

    fn start_draft(&mut self, result: io::Result<Draft>) {
        match result {
            Ok(draft) => {
                self.draft = Some(draft);
                self.error = None;
            }
            Err(error) => {
                self.draft = None;
                self.error = Some(error.to_string());
            }
        }
        self.error_scroll = 0;
    }

    fn field_unavailable(&mut self) {
        self.draft = None;
        self.error = Some("The selected field is no longer available.".into());
        self.error_scroll = 0;
    }

    pub(super) fn pages_editor_feedback(&self) -> bool {
        self.error.is_some()
            || self.confirming_change()
            || self
                .draft
                .as_ref()
                .and_then(Draft::replacement_review)
                .is_some()
    }

    pub(super) fn confirming_change(&self) -> bool {
        self.draft
            .as_ref()
            .and_then(Draft::confirmation_question)
            .is_some()
    }
}

/// Keep the same field selected when its first save supplies a stored entry ID.
fn same_field(old: &EditTarget, new: &EditTarget) -> bool {
    matches_field(old, new, std::convert::identity)
}

fn same_row(old: &EditTarget, new: &EditTarget) -> bool {
    // Editing a bound changes the value writer, but the cursor still belongs to the same row.
    matches_field(old, new, ValueType::unconfigured)
}

fn matches_field(old: &EditTarget, new: &EditTarget, kind: fn(ValueType) -> ValueType) -> bool {
    if old.file != new.file
        || old.node != new.node
        || old.plugin != new.plugin
        || old.field != new.field
        || old.row_name != new.row_name
    {
        return false;
    }
    match (&old.kind, &new.kind) {
        (EditKind::AppendDeclaredTag { .. }, EditKind::AppendDeclaredTag { .. }) => old == new,
        (
            EditKind::UnsetTag {
                declaration: was, ..
            },
            EditKind::Tag {
                declaration: now, ..
            }
            | EditKind::UnsetTag {
                declaration: now, ..
            },
        ) => kind(*was) == kind(*now) && (old.entry.is_empty() || old.entry == new.entry),
        (EditKind::UnsetStored { .. }, EditKind::Stored) => {
            old.entry.is_empty() || old.entry == new.entry
        }
        _ => {
            old.entry == new.entry
                && std::mem::discriminant(&old.kind) == std::mem::discriminant(&new.kind)
        }
    }
}

#[derive(Default)]
struct PendingSave(Option<Receiver<SaveResult>>);

impl Drop for PendingSave {
    fn drop(&mut self) {
        if let Some(result) = self.0.take() {
            crate::writes::retain(move || {
                match result
                    .recv()
                    .map_err(|_| io::Error::other("The save worker stopped."))?
                {
                    Ok(_) => Ok(()),
                    Err(SaveError::Rejected(error))
                        if error.kind() == io::ErrorKind::Interrupted =>
                    {
                        Ok(())
                    }
                    Err(error) => Err(crate::writes::diagnostic(error)),
                }
            });
        }
    }
}

pub(super) struct Draft {
    pub(super) hint: Option<String>,
    pub text: String,
    pub caret: usize,
    mode: Mode,
    target: EditTarget,
    list: Option<ListDraft>,
    composite: Option<composite::CompositeDraft>,
    pub(crate) append_path: Option<Vec<String>>,
    ordinary_list: Option<ardent_core::tags::PropertyDefinition>,
    replacement: Option<(usize, String)>,
    reference_repair: Option<String>,
    confirmation: Option<String>,
    add_property: Option<add_property::DeclarationForm>,
    body: Option<BodyText>,
    editor: ArgumentEditor,
    lifetime: Arc<()>,
    picker: Option<PickerPreview>,
    choices: Option<ValueChoices>,
    pending: PendingSave,
}

impl Draft {
    fn new(target: &EditTarget, preset: PropertyEditor, body: Option<BodyText>) -> Self {
        let text = body
            .as_ref()
            .map_or(target.original.as_str(), BodyText::text)
            .to_owned();
        let (mode, caret) = Mode::for_field(preset, &text);
        Self {
            text,
            body,
            caret,
            mode,
            hint: None,
            target: target.clone(),
            editor: match target.kind {
                EditKind::Source { editor, .. } => editor,
                _ => ArgumentEditor::SingleLine,
            },
            lifetime: Arc::new(()),
            add_property: None,
            list: None,
            composite: None,
            append_path: None,
            ordinary_list: None,
            replacement: None,
            reference_repair: None,
            confirmation: None,
            picker: None,
            choices: None,
            pending: PendingSave::default(),
        }
    }

    fn prepare_list_save(&mut self, document: &Document) -> Result<bool, String> {
        let list = self.list.as_ref().ok_or("List editor closed.")?;
        if let EditKind::AssignedTags { tags, .. } = &mut self.target.kind {
            *tags = list.rows().collect();
        }
        if matches!(self.target.kind, EditKind::AppendDeclaredTag { .. }) {
            self.text = list.rows().last().ok_or("Choose a tag to append.")?;
        }
        if let EditKind::FixedChoices {
            member,
            changes: Some(changes),
        } = &mut self.target.kind
        {
            changes.items = list.items().to_vec();
            let plan = ChoiceEdit::new(
                member,
                &changes.baseline,
                &changes.items,
                &changes.replacements,
            )?;
            let mut missing = BTreeMap::new();
            let mut replacements = BTreeMap::new();
            let mut definition = member.property_definition();
            let kind = definition
                .kind()
                .ok_or("Unknown list item type.")?
                .choice_kind();
            for value in &changes.uses.values {
                match plan.remap(value) {
                    Err(ChoiceRemapError::ReplacementRequired(origin)) => {
                        *missing.entry(origin).or_insert(0) += 1
                    }
                    Err(ChoiceRemapError::Invalid(reason)) => return Err(reason),
                    Ok(new) if new != *value => {
                        let old = kind.display(value).ok_or("Invalid original choice.")?;
                        let new = kind.display(&new).ok_or("Invalid replacement choice.")?;
                        *replacements.entry((old, new)).or_insert(0usize) += 1;
                    }
                    Ok(_) => {}
                }
            }
            if let Some((origin, count)) = missing.into_iter().next() {
                let label = kind
                    .display(&changes.baseline[origin])
                    .ok_or("Invalid list item.")?;
                let eligible = if kind == ValueType::Reference {
                    definition.allowed_values = None;
                    Some(
                        document
                            .reference_choices
                            .load(&definition)
                            .map_err(|error| error.to_string())?,
                    )
                } else {
                    None
                };
                let unit = if count == 1 { "use" } else { "uses" };
                self.replacement = Some((
                    origin,
                    format!("Choose a replacement for {label:?} in {count} saved {unit}"),
                ));
                self.choices = Some(
                    ValueChoices::from_values(
                        kind,
                        plan.choices()
                            .iter()
                            .filter(|v| eligible.as_ref().is_none_or(|values| values.contains(v)))
                            .filter_map(|v| kind.display(v))
                            .filter(|v| {
                                !definition.required
                                    || definition.kind().is_some_and(|k| k.item_type().is_some())
                                    || !v.is_empty()
                            })
                            .collect(),
                        "",
                    )
                    .with_declarations(&document.tag_definitions),
                );
                return Ok(false);
            }
            if !replacements.is_empty() {
                let question = replacements
                    .into_iter()
                    .map(|((old, new), count)| {
                        let unit = if count == 1 { "use" } else { "uses" };
                        format!("Replace {old:?} with {new:?} in {count} saved {unit}?")
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                self.confirmation = Some(question);
                self.choices = None;
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn source_value(&self) -> Cow<'_, str> {
        match &self.body {
            Some(body) => Cow::Owned(body.to_source(&self.text)),
            None => Cow::Borrowed(&self.text),
        }
    }

    pub(crate) fn value_choices(&self) -> Option<&ValueChoices> {
        if self.saving()
            || self.target.kind == EditKind::RefreshSource
            || matches!(
                self.picker,
                Some(PickerPreview::Pending(_) | PickerPreview::Ready { .. })
            )
        {
            return None;
        }
        self.choices.as_ref()
    }

    pub(super) fn kind(&self) -> &EditKind {
        &self.target.kind
    }

    pub(super) fn multiline_name(&self) -> Option<&str> {
        (self.choices.is_none() && self.editor == ArgumentEditor::Multiline)
            .then_some(&self.target.row_name)
    }

    pub(super) fn accepts_text(&self) -> bool {
        self.value_choices().is_some()
            || matches!(
                self.mode,
                Mode::Standard | Mode::Insert | Mode::Normal(Some(Operator::Replace))
            )
    }

    pub(super) fn vim_insert(&self) -> bool {
        matches!(self.mode, Mode::Insert)
    }

    pub(super) fn saving(&self) -> bool {
        self.pending.0.is_some()
    }

    pub(super) fn confirmation_question(&self) -> Option<&str> {
        self.confirmation.as_deref()
    }

    pub(super) fn confirmation_title(&self) -> &'static str {
        match self.kind() {
            EditKind::DeleteProperty { .. } => " Confirm deletion ",
            EditKind::ChangeInheritance { .. } => " Confirm inheritance change ",
            _ => " Confirm replacement ",
        }
    }

    fn retry_refresh(&mut self, node_path: String, operation: &str, error: &str) -> String {
        self.target.node = node_path;
        self.target.kind = EditKind::RefreshSource;
        self.picker = None;
        format!("Source saved. Press Enter to retry {operation}. {error}")
    }

    pub(super) fn replacement_review(&self) -> Option<&str> {
        match self.picker.as_ref()? {
            PickerPreview::Ready { review, .. } if !review.is_empty() => Some(review),
            _ => None,
        }
    }

    pub(super) fn preview_status(&self) -> Option<&str> {
        if let Some(warning) = &self.reference_repair {
            return Some(warning);
        }
        if let Some((_, warning)) = &self.replacement {
            return Some(warning);
        }
        match self.picker.as_ref()? {
            PickerPreview::Editing => None,
            PickerPreview::Pending(_) => Some("Previewing property edit…"),
            PickerPreview::Ready { .. } => Some("Press Enter to apply the previewed value."),
        }
    }

    pub(super) fn mode_label(&self) -> Option<&'static str> {
        if self.choices.is_some() && !self.editing_property_name() {
            return None;
        }
        match self.mode {
            Mode::Normal(_) => Some("NORMAL"),
            Mode::Insert => Some("INSERT"),
            Mode::Standard => None,
        }
    }

    pub(super) fn edit_status(&self, width: usize) -> String {
        if self.saving() || self.confirmation_question().is_some() {
            return String::new();
        }
        if let Some((_, hint)) = &self.replacement {
            return hint.clone();
        }
        let escape = match self.mode {
            Mode::Insert if self.choices.is_none() => "Esc normal",
            Mode::Normal(Some(_)) if self.choices.is_none() => "Esc cancel operator",
            _ => "Esc cancel",
        };
        let hints: &[&str] = match self.mode {
            _ if let Some(hint) = self.declaration_hint() => &[hint, escape],
            _ if let Some(picker) = &self.picker => match picker {
                PickerPreview::Editing if self.value_choices().is_some() => {
                    &["Ctrl+j/k or ↑/↓ choose", "Enter preview", escape]
                }
                PickerPreview::Editing => &["Enter preview", escape],
                PickerPreview::Pending(_) => &[escape],
                PickerPreview::Ready { .. } => &["Enter apply", escape],
            },
            _ if self.value_choices().is_some() => {
                &["Ctrl+j/k or ↑/↓ choose", "Enter select", escape]
            }
            Mode::Standard | Mode::Insert if self.multiline_name().is_none() => {
                &["Enter save", escape]
            }
            Mode::Standard => &["Enter save", escape, "Alt+Enter newline"],
            Mode::Insert => &["Enter save", "Alt+Enter newline", escape],
            Mode::Normal(None) => &[escape, "Enter save"],
            Mode::Normal(Some(Operator::Replace)) => &["Type replacement", escape],
            Mode::Normal(Some(_)) => &["w/e/b motion", escape],
        };
        let mut status = self.mode_label().unwrap_or_default().to_owned();
        let next_field = self.composite.as_ref().map(|_| "Tab next field");
        for hint in hints.iter().copied().chain(next_field) {
            let separator = if status.is_empty() { "" } else { " | " };
            if status.len() + separator.len() + hint.len() > width {
                break;
            }
            status.push_str(separator);
            status.push_str(hint);
        }
        status
    }

    // Edits can join the graphemes on either side of the insertion point.
    fn repair_caret(&mut self) {
        if self.caret != 0 && self.caret < self.text.len() {
            self.caret = self
                .text
                .grapheme_indices(true)
                .find(|(i, _)| *i >= self.caret)
                .map_or(self.text.len(), |(i, _)| i);
        }
    }

    fn previous(&self) -> usize {
        self.text[..self.caret]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.caret..]
            .graphemes(true)
            .next()
            .map_or(self.caret, |g| self.caret + g.len())
    }

    fn line_at(&self, offset: usize) -> Range<usize> {
        let start = self.text[..offset].rfind('\n').map_or(0, |i| i + 1);
        let end = self.text[offset..].find('\n').map_or(self.text.len(), |i| {
            let end = offset + i;
            end - usize::from(self.text[..end].ends_with('\r'))
        });
        start..end
    }

    fn move_on_lines(&mut self, key: KeyCode) {
        let current = self.line_at(self.caret);
        let line = match key {
            KeyCode::Home => {
                self.caret = current.start;
                return;
            }
            KeyCode::End => {
                self.caret = current.end;
                return;
            }
            KeyCode::Up if current.start > 0 => self.line_at(current.start - 1),
            KeyCode::Down if current.end < self.text.len() => {
                let next = current.end
                    + if self.text[current.end..].starts_with("\r\n") {
                        2
                    } else {
                        1
                    };
                self.line_at(next)
            }
            _ => return,
        };
        let column = self.text[current.start..self.caret].graphemes(true).count();
        self.caret = self.text[line.clone()]
            .grapheme_indices(true)
            .nth(column)
            .map_or(line.end, |(i, _)| line.start + i);
    }

    fn type_key(&mut self, key: KeyCode) {
        match key {
            KeyCode::Home | KeyCode::End | KeyCode::Up | KeyCode::Down
                if self.multiline_name().is_some() =>
            {
                self.move_on_lines(key)
            }
            KeyCode::Left => self.caret = self.previous(),
            KeyCode::Right => self.caret = self.next(),
            KeyCode::Home => self.caret = 0,
            KeyCode::End => self.caret = self.text.len(),
            KeyCode::Backspace => {
                let start = self.previous();
                self.text.replace_range(start..self.caret, "");
                self.caret = start;
                self.repair_caret();
            }
            KeyCode::Delete => {
                self.text.replace_range(self.caret..self.next(), "");
                self.repair_caret();
            }
            KeyCode::Char('\n') if self.multiline_name().is_some() => {
                let newline = self.body.as_ref().map_or("\n", BodyText::preferred_newline);
                self.text.insert_str(self.caret, newline);
                self.caret += newline.len();
                self.repair_caret();
            }
            KeyCode::Char(c) if !c.is_control() => {
                self.text.insert(self.caret, c);
                self.caret += c.len_utf8();
                self.repair_caret();
            }
            _ => {}
        }
    }
}

impl PropertyCursor {
    pub(super) fn saving_name(&self) -> bool {
        self.draft.as_ref().is_some_and(|draft| {
            draft.target.row_name == "system.root.name"
                && (draft.saving() || draft.target.kind == EditKind::RefreshSource)
        })
    }
}

const EDIT_ACTION: &str = "system.node.edit-action";

fn source_edit_for_action<'a>(
    edits: &'a EditTargets,
    node: usize,
    action: &str,
) -> Option<&'a EditTarget> {
    let key = action.strip_prefix("@set-property ")?;
    edits
        .range((node, 0)..=(node, usize::MAX))
        .map(|(_, target)| target)
        .find(|target| target.row_name == key && matches!(target.kind, EditKind::Source { .. }))
}

impl Document {
    /// Resolve inherited primary actions against the source edits available on each instance.
    pub fn resolve_edit_actions(&mut self) {
        let properties = Arc::make_mut(&mut self.properties);
        for (&(node, row), key) in &self.declarations {
            if key != EDIT_ACTION {
                continue;
            }
            if let Some(property) = properties.get_mut(&node).and_then(|rows| rows.get_mut(row))
                && !property.value.is_empty()
                && source_edit_for_action(&self.edits, node, &property.value).is_none()
            {
                property.value.clear();
            }
        }
    }

    /// The resolved outline action shown in this node’s property viewer.
    pub fn node_edit_action(&self, node: usize) -> Option<&str> {
        let (&(_, row), _) = self
            .declarations
            .range((node, 0)..=(node, usize::MAX))
            .find(|(_, key)| key.as_str() == EDIT_ACTION)?;
        Some(&self.properties.get(&node)?.get(row)?.value)
    }

    pub(crate) fn node_edit_target(&self, node: usize) -> Option<&EditTarget> {
        source_edit_for_action(&self.edits, node, self.node_edit_action(node)?)
    }
}

impl Page {
    fn primary_draft(&self, target: &EditTarget, preset: PropertyEditor) -> io::Result<Draft> {
        let mut draft = self.property_draft(target, preset)?;
        // A per-instance source offer can request multiline input for this value.
        if draft.editor == ArgumentEditor::Multiline {
            return Ok(draft);
        }
        let node = self.tree.selected;
        let doc = &self.document;
        if let Some((_, declaration)) = doc.tag_definitions.edit_action_from(
            &doc.outline.nodes[node].type_tag,
            doc.tags.get(&node).map(Vec::as_slice).unwrap_or_default(),
        ) && matches!(declaration.action, PrimaryAction::SetProperty(ref key) if key == &target.row_name)
        {
            draft.editor = declaration.editor;
        }
        Ok(draft)
    }

    pub(crate) fn promote_inline_cursor(&self, cursor: &mut PropertyCursor) {
        if cursor.list == PropertyList::Inline && cursor.inspections.is_empty() {
            cursor.row = self
                .property_rows(self.tree.selected, PropertyList::Inline)
                .nth(cursor.row)
                .map_or(0, |(index, _)| index);
            cursor.list = PropertyList::Modal;
        }
    }

    fn source_body_for_draft(&self, target: &EditTarget) -> Option<BodyText> {
        if target.row_name != "system.node.content"
            || !matches!(
                target.kind,
                EditKind::Source {
                    editor: ArgumentEditor::Multiline,
                    ..
                }
            )
        {
            return None;
        }
        let index = self
            .document
            .outline
            .nodes
            .iter()
            .position(|node| node.path == target.node)?;
        let body = self.document.body_text(index)?;
        (self.document.bytes.get(body.interior())? == target.original.as_bytes()).then_some(body)
    }

    fn property_draft(&self, target: &EditTarget, preset: PropertyEditor) -> io::Result<Draft> {
        let body = self.source_body_for_draft(target);
        let mut draft = Draft::new(target, preset, body);
        if let Some((key, kind)) = self.choice_declaration(target)
            && let Some(ValueType::Plugin(name)) =
                kind.or_else(|| self.document.definition(&key)?.kind())
        {
            draft.hint = self
                .document
                .value_types
                .get(name.as_str())
                .map(|ty| ty.hint.clone());
        }
        if let EditKind::FixedChoices { member, .. } = &target.kind {
            let uses = self.document.property_uses.load(target)?;
            let def = member.property_definition();
            let kind = def
                .kind()
                .map(ValueType::choice_kind)
                .ok_or_else(|| io::Error::other("Unknown list item type."))?;
            let items = def.allowed_values.unwrap_or_default();
            let baseline = if items.is_empty() {
                kind.distinct_choices(&uses.values)
                    .map_err(io::Error::other)?
            } else {
                items.clone()
            };
            draft.list = Some(ListDraft::new(kind, items).map_err(io::Error::other)?);
            draft.target.kind = EditKind::FixedChoices {
                member: member.clone(),
                changes: Some(Box::new(ChoiceChanges {
                    uses,
                    baseline,
                    ..Default::default()
                })),
            };
        } else if let EditKind::AssignedTags { original, .. }
        | EditKind::AppendDeclaredTag { original, .. } = &target.kind
        {
            draft.list = Some(
                ListDraft::new(
                    ValueType::Tag,
                    original.iter().cloned().map(FieldValue::Text).collect(),
                )
                .map_err(io::Error::other)?,
            );
        } else if let Some((list, definition)) = self.ordinary_list(target)? {
            draft.list = Some(list);
            draft.ordinary_list = Some(definition);
        } else {
            draft.choices = self.edit_choices(target)?;
        }
        Ok(draft)
    }

    fn unset_target(
        &self,
        target: &EditTarget,
        preset: PropertyEditor,
    ) -> io::Result<Option<(Draft, EditTarget)>> {
        if matches!(target.kind, EditKind::FixedChoices { .. }) {
            let mut draft = self.property_draft(target, preset)?;
            draft.text.clear();
            draft.caret = 0;
            let mut operation = draft.target.clone();
            if let EditKind::FixedChoices {
                changes: Some(changes),
                ..
            } = &mut operation.kind
            {
                changes.items.clear();
            }
            return Ok(Some((draft, operation)));
        }
        let mut operation = target.clone();
        let value = match &target.kind {
            EditKind::Declaration { field, .. } | EditKind::LocalDeclaration { field, .. } => {
                match field {
                    DeclarationField::PropertyShowWhenEmpty
                    | DeclarationField::TagShowWhenEmpty => "true",
                    DeclarationField::PropertyDescription | DeclarationField::TagDescription => {
                        operation.kind = EditKind::UnsetValue {
                            declaration: "system.root.description".into(),
                            writer: Box::new(target.kind.clone()),
                        };
                        ""
                    }
                    DeclarationField::TagColor | DeclarationField::ValueTypeSetting { .. } => "",
                    _ => return Ok(None),
                }
            }
            _ => {
                let Some((id, _)) = self.choice_declaration(target) else {
                    return Ok(None);
                };
                let key = self.document.declaration_for_row(&id);
                let Some(definition) = self.document.definition(key).filter(|d| !d.required) else {
                    return Ok(None);
                };
                let value = definition.reset_value(key).map_err(io::Error::other)?;
                let Some(writer) = self.reset_writer(target, key, value) else {
                    return Ok(None);
                };
                operation.kind = writer;
                value.unwrap_or_default()
            }
        };
        let mut draft = Draft::new(target, preset, None);
        draft.text = value.into();
        draft.caret = draft.text.len();
        Ok(Some((draft, operation)))
    }

    fn reset_writer(
        &self,
        target: &EditTarget,
        key: &str,
        value: Option<&str>,
    ) -> Option<EditKind> {
        let own_empty = match target.kind {
            EditKind::AssignedTags { .. } => true,
            EditKind::ChildDefault { .. } => value.is_none_or(str::is_empty),
            EditKind::Source { .. } => {
                let node = self
                    .document
                    .outline
                    .nodes
                    .iter()
                    .position(|node| node.path == target.node)?;
                let native_unset = value.is_none_or(str::is_empty)
                    && self.document.source_unsets.contains(&(node, key.into()));
                if value.is_none() && !native_unset {
                    return None;
                }
                native_unset
            }
            EditKind::Tag { .. }
            | EditKind::UnsetTag { .. }
            | EditKind::TagField { .. }
            | EditKind::Stored
            | EditKind::UnsetStored { .. } => value.is_none(),
            _ => return None,
        };
        let declaration = match target.kind {
            EditKind::Tag { .. } | EditKind::UnsetTag { .. } => target.field.clone(),
            _ => key.to_owned(),
        };
        let writer = Box::new(target.kind.clone());
        Some(if own_empty {
            EditKind::UnsetValue {
                declaration,
                writer,
            }
        } else {
            EditKind::ResetValue {
                declaration,
                writer,
            }
        })
    }

    fn choice_declaration<'a>(
        &'a self,
        target: &'a EditTarget,
    ) -> Option<(Cow<'a, str>, Option<ValueType>)> {
        let doc = &self.document;
        Some(match &target.kind {
            EditKind::ActionEnabled { .. } => {
                ("system.action.enabled".into(), Some(ValueType::Boolean))
            }
            EditKind::Declaration { field, .. } | EditKind::LocalDeclaration { field, .. } => {
                let key = match field {
                    DeclarationField::PropertyRequired => "system.property.required",
                    DeclarationField::PropertyInheritValue => "system.property.inherit-value",
                    DeclarationField::PropertyInline => "system.property.inline",
                    DeclarationField::PropertyShowWhenEmpty
                    | DeclarationField::TagShowWhenEmpty => "system.root.show-when-empty",
                    _ => return None,
                };
                (key.into(), Some(ValueType::Boolean))
            }
            EditKind::TagField { .. } | EditKind::AssignedTags { .. } => {
                (target.field.as_str().into(), None)
            }
            EditKind::ChildDefault { declaration, .. }
            | EditKind::Tag { declaration, .. }
            | EditKind::UnsetTag { declaration, .. } => {
                let key = match target.field.strip_prefix("@self.") {
                    Some(name) => Cow::Owned(format!("@self:{}.{}", target.entry, name)),
                    None => Cow::Borrowed(target.field.as_str()),
                };
                (key, Some(*declaration))
            }
            EditKind::Source { .. } | EditKind::Stored | EditKind::UnsetStored { .. } => {
                let selected = self.tree.selected;
                let node = if doc.outline.nodes[selected].path == target.node {
                    selected
                } else {
                    doc.outline
                        .nodes
                        .iter()
                        .position(|node| node.path == target.node)?
                };
                let (position, _) = doc
                    .edits
                    .range((node, 0)..=(node, usize::MAX))
                    .find(|(_, candidate)| same_field(target, candidate))?;
                (doc.declarations.get(position)?.as_str().into(), None)
            }
            _ => return None,
        })
    }

    fn edit_choices(&self, target: &EditTarget) -> io::Result<Option<ValueChoices>> {
        let doc = &self.document;
        if let EditKind::Declaration { field, .. } | EditKind::LocalDeclaration { field, .. } =
            target.kind
            && !field.is_reference_target()
            && let DeclarationField::ValueTypeSetting { setting, .. } = field
        {
            return doc.edit_value_choices(setting.value_type, None, false, &target.original);
        }
        let Some((key, fallback)) = self.choice_declaration(target) else {
            return Ok(None);
        };
        let definition = doc.definition(&key).map(|d| {
            if d.allowed_values.is_some() {
                doc.tag_definitions.resolve_member_choices(d)
            } else {
                d
            }
        });
        let Some(kind) = definition.as_ref().and_then(|d| d.kind()).or(fallback) else {
            return Ok(None);
        };
        let references;
        let allowed = if kind == ValueType::Reference {
            references = definition
                .as_ref()
                .map(|d| doc.reference_choices.load(d))
                .transpose()?
                .unwrap_or_default();
            Some(references.as_slice())
        } else {
            definition
                .as_ref()
                .and_then(|d| d.allowed_values.as_deref())
        };
        let required = definition.as_ref().is_some_and(|d| d.required);
        let Some(mut choices) =
            doc.edit_value_choices(kind, allowed, required, &target.original)?
        else {
            return Ok(None);
        };
        if matches!(target.kind, EditKind::ChildDefault { local: Some(_), .. })
            && choices.values().is_empty()
        {
            return Ok(Some(ValueChoices::from_values(
                kind,
                vec![String::new()],
                "",
            )));
        }
        if matches!(target.kind, EditKind::ChildDefault { .. }) {
            choices.allow_clear(&target.original);
        }
        Ok(Some(choices))
    }

    pub(super) fn toggle_inline(&mut self) {
        let node = self.tree.selected;
        self.tree.navigate(Action::ToggleProperties);
        let has_rows = self
            .property_rows(node, PropertyList::Inline)
            .next()
            .is_some();
        self.cursor = has_rows.then(PropertyCursor::default);
    }

    pub(super) fn row_target(&self, cursor: &PropertyCursor) -> Option<Cow<'_, EditTarget>> {
        self.selected_property_row(cursor)?.writable_target(self)
    }

    fn read_only_named<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Clone + Iterator<Item = (usize, &'a Property)> {
        let node = self.tree.selected;
        self.properties(node)
            .iter()
            .enumerate()
            .filter(move |(row, property)| {
                property.name == name && !self.document.edits.contains_key(&(node, *row))
            })
    }

    fn restored_read_only_row(&self, previous: &Self, old_row: usize) -> Option<usize> {
        let old = previous.properties(previous.tree.selected).get(old_row)?;
        let mut candidates = self.read_only_named(&old.name);
        if let Some((row, _)) = candidates
            .clone()
            .filter(|(_, property)| property.value == old.value)
            .min_by_key(|(row, _)| row.abs_diff(old_row))
        {
            return Some(row);
        }
        let (row, _) = candidates.next()?;
        (candidates.next().is_none() && previous.read_only_named(&old.name).nth(1).is_none())
            .then_some(row)
    }

    pub(super) fn edit_source_choice(&mut self, property: &str, preset: PropertyEditor) -> bool {
        let node = self.tree.selected;
        let Some(((_, row), target)) = self.document.edits.range((node, 0)..=(node, usize::MAX)).find(|(_, target)| {
            target.row_name == property
                && matches!(&target.kind, EditKind::Source { revision, .. } if revision == &self.document.action_revision)
        }) else {
            return false;
        };
        let mut cursor = PropertyCursor {
            list: PropertyList::Modal,
            ..PropertyCursor::default()
        };
        if let Some(fields) = self.source_field_cursor(target, preset) {
            cursor = fields;
        } else {
            cursor.start_draft(self.property_draft(target, preset));
            self.select_node_property(&mut cursor, *row);
        }
        if let Some(draft) = &mut cursor.draft {
            draft.picker = Some(PickerPreview::Editing);
        }
        self.cursor = Some(cursor);
        true
    }

    pub(super) fn select_saved_property(&mut self, list: PropertyList, key: &str) {
        let node = self.tree.selected;
        if list == PropertyList::Inline && !self.tree.properties_open(node) {
            self.tree.navigate(Action::ToggleProperties);
        }
        let row = self.property_rows(node, list).position(|(index, _)| {
            self.document
                .declarations
                .get(&(node, index))
                .is_some_and(|id| id == key)
        });
        let mut cursor = PropertyCursor {
            list,
            ..PropertyCursor::default()
        };
        if let Some(row) = row {
            self.select_node_property(&mut cursor, row);
        } else {
            cursor.field_unavailable();
        }
        self.cursor = Some(cursor);
    }

    pub(super) fn restore_cursor(&mut self, previous: &mut Page) {
        let Some(mut cursor) = previous.cursor.take() else {
            return;
        };
        if cursor.draft.as_ref().is_some_and(|draft| {
            draft.saving() && matches!(draft.kind(), EditKind::DeleteProperty { .. })
        }) {
            self.cursor = Some(cursor);
            return;
        }
        if cursor
            .draft
            .as_ref()
            .is_some_and(|draft| draft.add_property.is_some())
        {
            self.restore_declaration_draft(&mut cursor);
            self.cursor = Some(cursor);
            return;
        }
        if let Some(draft) = cursor.draft.as_ref()
            && !draft.saving()
            && draft.list.is_none()
            && draft.confirmation.is_none()
            && draft.target.kind != EditKind::RefreshSource
        {
            let error = match self.edit_choices(&draft.target) {
                Err(error) => Some(error.to_string()),
                Ok(choices)
                    if choices.as_ref().map(|c| c.values())
                        != draft.choices.as_ref().map(|c| c.values()) =>
                {
                    Some("Allowed values changed. Reopen the property to choose again.".into())
                }
                Ok(_) => None,
            };
            if error.is_some() {
                cursor.draft = None;
                cursor.error = error;
                cursor.error_scroll = 0;
            }
        }
        if cursor.list == PropertyList::Node || cursor.saving_name() {
            self.cursor = Some(cursor);
            return;
        }
        // A new document obtains instance offers asynchronously. Keep the concrete action path until they arrive.
        if cursor.list == PropertyList::Modal
            && cursor
                .instance_action_path(&self.document.outline.nodes[self.tree.selected].path)
                .is_some()
        {
            cursor.value = PropertyValue::default();
            self.cursor = Some(cursor);
            return;
        }
        let selected = self.tree.selected;
        let concrete = previous.selected_node_property(&cursor);
        let selected_field = concrete.filter(|&(node, _)| node == previous.tree.selected);
        let saved = cursor.saved_declaration.take();
        let deleted = matches!(saved, Some(SavedDeclaration::Deleted));
        let renamed_root = saved.and_then(|change| {
            let SavedDeclaration::Renamed(old, new) = change else {
                return None;
            };
            cursor.follow_declaration_rename(&old, &new);
            let position = concrete?;
            (previous.document.declarations.get(&position) == Some(&old))
                .then_some((position.0, new))
        });
        if let Some((old_node, new_key)) = renamed_root {
            let path = &previous.document.outline.nodes[old_node].path;
            let restored = if cursor.list == PropertyList::Inline {
                self.property_rows(selected, cursor.list)
                    .position(|(index, _)| {
                        self.document.declarations.get(&(selected, index)) == Some(&new_key)
                    })
                    .map(|index| self.select_node_property(&mut cursor, index))
            } else {
                self.restore_child_property(&mut cursor, path, |pos| {
                    self.document.declarations.get(&pos) == Some(&new_key)
                })
            };
            if restored.is_none() {
                cursor.field_unavailable();
            }
        } else if !deleted
            && let Some(position) = concrete.filter(|&(node, _)| node != previous.tree.selected)
        {
            let path = &previous.document.outline.nodes[position.0].path;
            let target = previous.document.edits.get(&position);
            let restored = self.restore_child_property(&mut cursor, path, |new| {
                if let Some(target) = target {
                    return self
                        .document
                        .edits
                        .get(&new)
                        .is_some_and(|field| same_row(target, field));
                }
                previous
                    .document
                    .declarations
                    .get(&position)
                    .is_some_and(|key| self.document.declarations.get(&new) == Some(key))
            });
            if restored.is_none() && target.is_some() {
                cursor.field_unavailable();
            }
        } else if !deleted {
            // An inspected value may have just been hidden inline. Its modal row still anchors the declaration.
            if cursor.list == PropertyList::Inline
                && !cursor.inspections.is_empty()
                && let Some(key) = selected_field
                    .and_then(|position| previous.document.declarations.get(&position))
                && self
                    .properties(selected)
                    .iter()
                    .enumerate()
                    .any(|(i, row)| {
                        self.document.declarations.get(&(selected, i)) == Some(key)
                            && !self.shows_inline(selected, i, row)
                    })
            {
                cursor.list = PropertyList::Modal;
            }
            self.restore_root_row(previous, &mut cursor, selected_field);
        }
        let rows = self.property_rows(selected, cursor.list).count();
        if rows == 0 && cursor.error.is_none() && cursor.list == PropertyList::Inline {
            return;
        }
        cursor.row = cursor.row.min(rows.saturating_sub(1));
        if cursor.list == PropertyList::Modal {
            let visible = self.fold_rows(cursor.list, None, &cursor.folds);
            if let Some(row) = visible.get(cursor.folds.position(&visible, cursor.row)) {
                cursor.value.refresh_text(
                    &row.prefix(&cursor.folds),
                    &row.display_property(&self.document, row.property_template(&self.document)),
                );
                cursor.folds.selected.clone_from(&row.path);
                cursor.row = row.root;
            }
        }
        if !cursor.inspections.is_empty() {
            self.restore_inspections(&mut cursor);
        }
        self.check_property_draft(&mut cursor);
        self.cursor = Some(cursor);
    }

    fn check_property_draft(&self, cursor: &mut PropertyCursor) {
        if let Some(draft) = cursor.draft.as_ref()
            && matches!(draft.kind(), EditKind::DeleteProperty { .. })
        {
            if !draft.saving()
                && self.delete_property_target(cursor).as_ref() != Some(&draft.target)
            {
                cursor.field_unavailable();
            }
            return;
        }
        if let Some(draft) = cursor.draft.as_ref()
            && (draft.composite.is_some()
                || draft
                    .choices
                    .as_ref()
                    .is_some_and(|choices| !choices.kind.value_fields().is_empty()))
        {
            if !draft.saving()
                && !self
                    .row_target(cursor)
                    .is_some_and(|target| *target == draft.target)
            {
                cursor.field_unavailable();
            }
            return;
        }
        if let Some(draft) = cursor.draft.as_ref().filter(|draft| draft.list.is_some()) {
            let owner = if draft.append_path.is_some() {
                self.list_for_append(cursor)
            } else {
                self.list_row(cursor).and_then(|(target, _)| target)
            };
            if !draft.saving()
                && !owner.is_some_and(|target| {
                    same_field(&draft.target, &target) && draft.target.original == target.original
                })
            {
                cursor.field_unavailable();
            }
            return;
        }
        if let Some(draft) = cursor.draft.as_ref()
            && matches!(
                draft.kind(),
                EditKind::Stored
                    | EditKind::UnsetStored { .. }
                    | EditKind::Source { .. }
                    | EditKind::Tag { .. }
                    | EditKind::UnsetTag { .. }
            )
            && !self
                .row_target(cursor)
                .is_some_and(|target| same_field(&draft.target, &target))
        {
            cursor.field_unavailable();
            return;
        }
        if let Some(draft) = cursor.draft.as_ref()
            && matches!(
                draft.target.kind,
                EditKind::Declaration { .. }
                    | EditKind::LocalDeclaration { .. }
                    | EditKind::ChildDefault { .. }
                    | EditKind::TagField { .. }
            )
            && !self.row_target(cursor).is_some_and(|target| {
                let same_subject = match (&target.kind, &draft.target.kind) {
                    (
                        EditKind::Declaration { field: new, .. },
                        EditKind::Declaration { field: old, .. },
                    )
                    | (
                        EditKind::LocalDeclaration { field: new, .. },
                        EditKind::LocalDeclaration { field: old, .. },
                    ) => new == old,
                    (
                        EditKind::TagField { owner: new, .. },
                        EditKind::TagField { owner: old, .. },
                    ) => new == old,
                    (
                        EditKind::ChildDefault {
                            owner,
                            child,
                            declaration,
                            ..
                        },
                        EditKind::ChildDefault {
                            owner: old_owner,
                            child: old_child,
                            declaration: old_type,
                            ..
                        },
                    ) => (owner, child, declaration) == (old_owner, old_child, old_type),
                    _ => false,
                };
                same_subject
                    && target.field == draft.target.field
                    && target.entry == draft.target.entry
            })
        {
            cursor.draft = None;
            cursor.error = Some("The declaration is no longer available for editing.".into());
            cursor.error_scroll = 0;
        }
    }

    pub(crate) fn restore_instance_action_cursor(&mut self) {
        if self
            .cursor
            .as_ref()
            .and_then(|c| {
                c.instance_action_path(&self.document.outline.nodes[self.tree.selected].path)
            })
            .and_then(|path| {
                self.document
                    .outline
                    .nodes
                    .iter()
                    .position(|node| node.path == path)
            })
            .is_some_and(|node| {
                matches!(
                    self.instance_actions(node),
                    crate::instance_actions::InstanceActions::Loading(_)
                )
            })
        {
            return;
        }
        let Some(mut cursor) = self.cursor.take() else {
            return;
        };
        if cursor
            .draft
            .as_ref()
            .is_none_or(|draft| draft.add_property.is_none())
            && cursor.list == PropertyList::Modal
            && cursor
                .instance_action_path(&self.document.outline.nodes[self.tree.selected].path)
                .is_some()
        {
            let rows = self.fold_rows(cursor.list, None, &cursor.folds);
            if let Some(selected) = rows.get(cursor.folds.position(&rows, cursor.row)) {
                cursor.row = selected.root;
                cursor.folds.selected.clone_from(&selected.path);
                cursor.value.refresh_text(
                    &selected.prefix(&cursor.folds),
                    &selected.display_property(
                        &self.document,
                        selected.property_template(&self.document),
                    ),
                );
            }
            if !cursor.inspections.is_empty() {
                self.restore_inspections(&mut cursor);
            }
            self.check_property_draft(&mut cursor);
            if let Some(draft) = cursor.draft.as_ref()
                && matches!(draft.kind(), EditKind::ActionEnabled { .. })
                && !draft.saving()
                && self.row_target(&cursor).as_deref() != Some(&draft.target)
            {
                cursor.field_unavailable();
            }
        }
        self.cursor = Some(cursor);
    }

    fn restore_root_row(
        &self,
        previous: &Self,
        cursor: &mut PropertyCursor,
        selected_field: Option<(usize, usize)>,
    ) {
        let old_row = cursor.row;
        let selected = self.tree.selected;
        if let Some(target) =
            selected_field.and_then(|position| previous.document.edits.get(&position))
        {
            let row = self
                .property_rows(selected, cursor.list)
                .position(|(index, _)| {
                    self.document
                        .edits
                        .get(&(selected, index))
                        .is_some_and(|new| same_row(target, new))
                });
            if let Some(row) = row {
                self.select_node_property(cursor, row);
            } else {
                cursor.field_unavailable();
            }
        } else if let Some(old_index) = selected_field.map(|(_, i)| i).or_else(|| {
            previous
                .property_rows(previous.tree.selected, cursor.list)
                .nth(old_row)
                .map(|(i, _)| i)
        }) && let Some(key) = previous
            .document
            .declarations
            .get(&(previous.tree.selected, old_index))
        {
            if let Some(row) = self
                .property_rows(selected, cursor.list)
                .position(|(index, _)| {
                    self.document.declarations.get(&(selected, index)) == Some(key)
                })
            {
                if selected_field.is_some() {
                    self.select_node_property(cursor, row);
                } else {
                    cursor.row = row;
                }
            } else {
                cursor.error = Some("The selected property is no longer available.".into());
                cursor.error_scroll = 0;
            }
        } else if cursor.list == PropertyList::Modal
            && let Some(row) = self.restored_read_only_row(previous, old_row)
        {
            cursor.row = row;
        }
    }
}

impl Screen {
    fn editor_page_mut(&mut self) -> Option<&mut Page> {
        match self {
            Self::Outline(page) => Some(page),
            Self::Unavailable {
                previous: Some(page),
                ..
            } if page.recovering_source_edit() => Some(page),
            _ => None,
        }
    }
}

impl Page {
    pub(super) fn recovering_source_edit(&self) -> bool {
        self.cursor
            .as_ref()
            .and_then(|c| c.draft.as_ref())
            .is_some_and(|draft| {
                draft.target.kind == EditKind::RefreshSource
                    || (matches!(draft.target.kind, EditKind::Source { .. }) && draft.saving())
            })
    }
}

impl Browser {
    pub(super) fn property_cursor(&self) -> Option<&PropertyCursor> {
        match self.screen()? {
            Screen::Outline(page) => page.cursor.as_ref().filter(|c| {
                self.focus == Focus::Outline
                    || (self.focus == Focus::Source && c.list == PropertyList::Modal)
            }),
            Screen::Unavailable {
                previous: Some(page),
                ..
            } if self.focus == Focus::Outline && page.recovering_source_edit() => {
                page.cursor.as_ref()
            }
            _ => None,
        }
    }

    pub(super) fn typing(&self) -> bool {
        self.property_cursor().is_some_and(|c| c.draft.is_some())
    }

    pub(super) fn cancel_pending_operator(&mut self) {
        if let Some(file) = &mut self.opened
            && let Screen::Outline(page) = &mut file.screen
            && let Some(draft) = page.cursor.as_mut().and_then(|c| c.draft.as_mut())
            && matches!(draft.mode, Mode::Normal(Some(_)))
        {
            draft.mode = Mode::Normal(None);
        }
    }

    pub(super) fn submit_command(
        &mut self,
        target: &EditTarget,
        candidate: String,
        submit: impl FnOnce(&EditTarget, &str, Weak<()>) -> io::Result<Receiver<SaveResult>>,
    ) -> io::Result<()> {
        let cursor = self
            .opened
            .as_mut()
            .and_then(|file| file.screen.editor_page_mut())
            .and_then(|page| page.cursor.as_mut())
            .ok_or_else(|| io::Error::other("Selection changed"))?;
        let mut draft = Draft::new(target, self.property_editor, None);
        draft.pending.0 = Some(submit(target, &candidate, Arc::downgrade(&draft.lifetime))?);
        draft.text = candidate;
        draft.caret = draft.text.len();
        cursor.start_draft(Ok(draft));
        Ok(())
    }

    pub(super) fn poll_save(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> bool {
        let Some(file) = &mut self.opened else {
            return false;
        };
        let Some(page) = file.screen.editor_page_mut() else {
            return false;
        };
        let Some(cursor) = &mut page.cursor else {
            return false;
        };
        let Some(draft) = &mut cursor.draft else {
            return false;
        };
        if let Some(result) = draft.picker.as_mut().and_then(PickerPreview::poll) {
            cursor.error = result.err().map(|error| error.to_string());
            cursor.error_scroll = 0;
            return true;
        }
        let Some(pending) = &draft.pending.0 else {
            return false;
        };
        let result = match pending.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err(io::Error::other("The save worker stopped.").into())
            }
            Ok(result) => result,
        };
        draft.pending.0 = None;
        if let Err(error) = result {
            cursor.error = Some(match error {
                SaveError::Rejected(error) => {
                    if matches!(draft.target.kind, EditKind::Command { .. }) {
                        cursor.draft = None;
                    }
                    error.to_string()
                }
                SaveError::Sync { node_path, error } => {
                    draft.retry_refresh(node_path, "sync", &error)
                }
                SaveError::Reload { node_path, error } => {
                    draft.retry_refresh(node_path, "reload", &error)
                }
            });
            cursor.error_scroll = 0;
        } else {
            if matches!(draft.target.kind, EditKind::RenameProperty { .. })
                && let Some((owner, _)) = draft.target.row_name.rsplit_once('.')
            {
                cursor.saved_declaration = Some(SavedDeclaration::Renamed(
                    draft.target.row_name.clone(),
                    format!("{owner}.{}", draft.text),
                ));
            } else if matches!(draft.target.kind, EditKind::DeleteProperty { .. }) {
                cursor.saved_declaration = Some(SavedDeclaration::Deleted);
            }
            let added = draft.add_property.as_ref().map(|_| draft.target.clone());
            let saved = result.ok().flatten().map(|node| super::SavedSelection {
                node,
                moved_rows: None,
                property: (cursor.list != PropertyList::Node)
                    .then(|| (cursor.list, draft.target.row_name.clone())),
            });
            cursor.draft = None;
            cursor.error = None;
            if cursor.list == PropertyList::Node || saved.is_some() {
                page.saved_selection = saved;
                page.cursor = None;
            }
            page.added_property = added;
            if let Some(opened) = self.opened.take() {
                self.reload(opened, None, load);
            }
        }
        true
    }

    pub(super) fn edit_key(
        &mut self,
        key: KeyCode,
        submit: impl FnOnce(&EditTarget, &str, Weak<()>) -> io::Result<Receiver<SaveResult>>,
    ) -> bool {
        if (self.focus != Focus::Outline && self.property_cursor().is_none())
            || key == KeyCode::BackTab
        {
            return false;
        }
        let Some(file) = &mut self.opened else {
            return false;
        };
        let Some(page) = file.screen.editor_page_mut() else {
            return false;
        };
        let node = page.tree.selected;
        let cursor = page.cursor.take().filter(|cursor| {
            !(cursor.list == PropertyList::Node
                && cursor.draft.is_none()
                && key == KeyCode::Char('e'))
        });
        let Some(mut cursor) = cursor else {
            if key != KeyCode::Char('e') {
                return false;
            }
            let Some(target) = page.document.node_edit_target(node) else {
                return false;
            };
            let mut cursor = PropertyCursor {
                list: PropertyList::Node,
                ..PropertyCursor::default()
            };
            if let Some(fields) = page.source_field_cursor(target, self.property_editor) {
                cursor = fields;
            } else {
                cursor.start_draft(page.primary_draft(target, self.property_editor));
            }
            page.cursor = Some(cursor);
            return true;
        };
        if cursor.error.is_some() && matches!(key, KeyCode::PageUp | KeyCode::PageDown) {
            page.cursor = Some(cursor);
            return false;
        }
        let restriction = match (key, &cursor.draft) {
            (KeyCode::Enter, Some(draft))
                if matches!(draft.kind().writer(), EditKind::ActionEnabled { .. }) =>
            {
                Some(draft.target.node.as_str())
            }
            (KeyCode::Char('x'), None) => {
                cursor.instance_action_path(&page.document.outline.nodes[node].path)
            }
            _ => None,
        };
        if restriction.is_some_and(|path| !page.action_restriction_ready(path)) {
            page.cursor = Some(cursor);
            return true;
        }
        if cursor.list_key(&page.document, key) {
            page.cursor = Some(cursor);
            return true;
        }
        if let Some(draft) = &mut cursor.draft {
            match key {
                _ if draft.saving() => {}
                _ if draft.confirmation.is_some()
                    && !matches!(key, KeyCode::Enter | KeyCode::Esc) => {}
                KeyCode::Tab
                    if let Some(name) = draft.next_composite_field(self.property_editor) =>
                {
                    let folds = cursor
                        .inspections
                        .last_mut()
                        .map_or(&mut cursor.folds, |i| &mut i.folds);
                    if let Some(last) = folds.selected.last_mut() {
                        *last = name;
                    }
                    cursor.error = None;
                }
                KeyCode::Enter => {
                    if draft.list.is_none() && draft.value_choices().is_some() {
                        let Some(value) = draft.choices.as_ref().and_then(|choices| {
                            choices
                                .selected_creation()
                                .or_else(|| choices.value_for(&draft.target.original))
                        }) else {
                            page.cursor = Some(cursor);
                            return true;
                        };
                        if !draft.editing_property_name() {
                            draft.text = value.to_owned();
                            draft.caret = draft.text.len();
                        }
                    }
                    if let Mode::Normal(operator) = &mut draft.mode {
                        *operator = None;
                    }
                    if matches!(
                        draft.target.kind,
                        EditKind::Declaration {
                            field: DeclarationField::PropertyInheritValue,
                            ..
                        }
                    ) && draft.confirmation.take().is_none()
                        && draft.text != draft.target.original
                    {
                        match page.document.property_uses.inheritance(&draft.target) {
                            Ok(effects) => {
                                let count = effects.entities.len();
                                draft.target.kind = EditKind::ChangeInheritance {
                                    writer: Box::new(draft.target.kind.clone()),
                                    effects: Box::new(effects),
                                };
                                if count > 0 && draft.text == "false" {
                                    let noun = if count == 1 { "entity" } else { "entities" };
                                    draft.confirmation = Some(format!(
                                        "Unlink {count} {noun} from {}? Re-enabling inheritance leaves them independent.",
                                        draft.target.field
                                    ));
                                    draft.choices = None;
                                    page.cursor = Some(cursor);
                                    return true;
                                }
                            }
                            Err(err) => {
                                cursor.error = Some(err.to_string());
                                page.cursor = Some(cursor);
                                return true;
                            }
                        }
                    }
                    match draft.advance_declaration(self.property_editor, &page.document) {
                        Ok(true) => {}
                        result => {
                            cursor.error = result.err();
                            cursor.error_scroll = 0;
                            page.cursor = Some(cursor);
                            return true;
                        }
                    }
                    let mut target = draft.target.clone();
                    let value = if let Some(result) = draft.composite_value() {
                        match result {
                            Ok(value) => Cow::Owned(value),
                            Err(error) => {
                                cursor.error = Some(error);
                                page.cursor = Some(cursor);
                                return true;
                            }
                        }
                    } else if draft.ordinary_list.is_some() {
                        match draft.ordinary_list_value() {
                            Ok(value) => Cow::Owned(value),
                            Err(error) => {
                                cursor.error = Some(error);
                                page.cursor = Some(cursor);
                                return true;
                            }
                        }
                    } else {
                        draft.source_value()
                    };
                    match (&draft.picker, &target.kind) {
                        (Some(PickerPreview::Editing), EditKind::Source { .. }) => {
                            let result = self
                                .actions
                                .clone()
                                .ok_or_else(|| {
                                    io::Error::other("source action service unavailable")
                                })
                                .and_then(|host| {
                                    PickerPreview::start(&target, value.into_owned(), host)
                                });
                            match result {
                                Ok(preview) => {
                                    draft.picker = Some(preview);
                                    cursor.error = None;
                                }
                                Err(error) => cursor.error = Some(error.to_string()),
                            }
                            page.cursor = Some(cursor);
                            return true;
                        }
                        (Some(PickerPreview::Pending(_)), _) => {
                            page.cursor = Some(cursor);
                            return true;
                        }
                        (
                            Some(PickerPreview::Ready { digest, .. }),
                            EditKind::Source { revision, .. },
                        ) => {
                            target.kind = EditKind::ReviewedSource {
                                revision: revision.clone(),
                                digest: digest.clone(),
                            }
                        }
                        _ => {}
                    }
                    match submit(&target, &value, Arc::downgrade(&draft.lifetime)) {
                        Ok(pending) => {
                            draft.pending.0 = Some(pending);
                            cursor.error = None;
                        }
                        Err(error) => {
                            cursor.error_scroll = 0;
                            cursor.error = Some(error.to_string());
                        }
                    }
                }
                KeyCode::Esc
                    if draft.target.kind == EditKind::RefreshSource
                        || draft.confirmation.is_some()
                        || draft.choices.is_some()
                        || draft.discard_on_escape() =>
                {
                    if cursor.list == PropertyList::Node {
                        return true;
                    }
                    cursor.draft = None;
                    cursor.error = None;
                }
                KeyCode::Esc => {}
                _ if draft.target.kind == EditKind::RefreshSource => {}
                key if draft.editing_property_name() => {
                    draft.edit_property_name(key, &page.document);
                    cursor.error = None;
                }
                key if draft.choices.is_some() => {
                    if draft
                        .choices
                        .as_mut()
                        .is_some_and(|choices| choices.navigate(key))
                    {
                        if draft.picker.is_some() {
                            draft.picker = Some(PickerPreview::Editing);
                        }
                        cursor.error = None;
                    }
                }
                key => {
                    if draft.picker.is_some() {
                        draft.picker = Some(PickerPreview::Editing);
                        cursor.error = None;
                    }
                    draft.edit(key);
                }
            }
        } else {
            // A removed edit target can leave only its diagnostic. Esc dismisses it.
            if cursor.error.is_some() && page.property_rows(node, cursor.list).next().is_some() {
                cursor.error = None;
            }
            if key == KeyCode::Char('d')
                && let Some(target) = page.delete_property_target(&cursor)
            {
                let mut draft = Draft::new(&target, self.property_editor, None);
                let property = if target.plugin == TAG_VIEW {
                    &target.field
                } else {
                    &target.row_name
                };
                draft.confirmation =
                    Some(format!("Delete property {property} and its saved values?"));
                cursor.start_draft(Ok(draft));
                page.cursor = Some(cursor);
                return true;
            }
            let list_selection = match key {
                KeyCode::Char('a') => page
                    .list_for_append(&cursor)
                    .map(|target| (Some(target), None)),
                KeyCode::Char('e' | 'd') => page.list_row(&cursor),
                _ => None,
            };
            let old_row = cursor.row;
            match key {
                KeyCode::Up => cursor.row = cursor.row.saturating_sub(1),
                KeyCode::Down => {
                    let last = page
                        .property_rows(node, cursor.list)
                        .count()
                        .saturating_sub(1);
                    cursor.row = cursor.row.saturating_add(1).min(last);
                }
                KeyCode::Char('x') => {
                    if let Some(target) = page
                        .selected_property_row(&cursor)
                        .and_then(|row| row.unset_writer(page))
                    {
                        let result = page.unset_target(&target, self.property_editor);
                        match result {
                            Ok(Some((mut draft, operation))) => {
                                match submit(
                                    &operation,
                                    &draft.text,
                                    Arc::downgrade(&draft.lifetime),
                                ) {
                                    Ok(pending) => {
                                        draft.pending.0 = Some(pending);
                                        cursor.draft = Some(draft);
                                    }
                                    Err(err) => cursor.error = Some(err.to_string()),
                                }
                            }
                            Err(err) => cursor.error = Some(err.to_string()),
                            Ok(None) => {}
                        }
                    }
                }
                KeyCode::Char('a' | 'e' | 'd') if let Some((target, index)) = list_selection => {
                    let operation = match (key, index) {
                        (KeyCode::Char('a'), _) => Some(list::ItemEdit::Append),
                        (KeyCode::Char('e'), Some(i)) => Some(list::ItemEdit::Replace(i)),
                        (KeyCode::Char('d'), Some(i)) => Some(list::ItemEdit::Remove(i)),
                        _ => None,
                    };
                    if let (Some(target), Some(operation)) = (target, operation) {
                        let draft = page.list_item_draft(&target, self.property_editor, operation);
                        cursor.start_draft(draft);
                        if cursor.draft.is_some() {
                            if operation == list::ItemEdit::Append {
                                let path = page.open_list_for_insert(&mut cursor);
                                if let Some(draft) = &mut cursor.draft {
                                    draft.append_path = path;
                                }
                            } else if matches!(operation, list::ItemEdit::Remove(_)) {
                                page.cursor = Some(cursor);
                                return self.edit_key(KeyCode::Enter, submit);
                            }
                        }
                    }
                }
                KeyCode::Char('o')
                    if cursor.list != PropertyList::Node || !cursor.inspections.is_empty() =>
                {
                    page.cursor = Some(cursor);
                    self.start_add_property();
                    return true;
                }
                KeyCode::Char('e') => {
                    if let Some(draft) = page.selected_property_draft(&cursor, self.property_editor)
                    {
                        cursor.start_draft(draft);
                    }
                }
                KeyCode::Esc => return true,
                _ => {}
            }
            if cursor.row != old_row {
                cursor.value = PropertyValue::default();
            }
        }
        page.cursor = Some(cursor);
        true
    }
}
