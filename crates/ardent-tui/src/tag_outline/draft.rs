//! The inline field and its completion list stay local until the host accepts an edit.
use std::collections::BTreeSet;
use std::io;

use ardent_core::actions::DraftProperty;
use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost};
use ardent_core::properties::{EditKind, EditTarget, RequiredInput};
use ardent_core::tags::{TagSource, ValueType};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, text::Line};
use unicode_segmentation::UnicodeSegmentation;

use crate::keymap::Action;
use crate::value_choices::ValueChoices;
use crate::{ReferenceChoices, render};

enum Field {
    Assign(ValueChoices),
    Name(String),
    Type(ValueChoices),
    Property {
        field: Box<DraftProperty>,
        text: String,
        choices: Option<ValueChoices>,
    },
    Rename {
        name: String,
        revision: String,
        text: String,
        caret: usize,
    },
    Delete {
        name: String,
        revision: String,
        uses: usize,
    },
}

pub(crate) struct TagInput {
    catalog: TagCatalog,
    draft: TagDraft,
    target: Option<EditTarget>,
    field: Field,
    pub(crate) confirmation_scroll: usize,
    pub(super) error: Option<String>,
}

impl TagInput {
    pub(super) fn new(catalog: TagCatalog, target: Option<EditTarget>) -> Self {
        let field = if target.is_some() {
            Field::Assign(tag_choices(&catalog, ""))
        } else {
            Field::Name(String::new())
        };
        Self {
            catalog,
            target,
            draft: TagDraft::new(String::new()),
            field,
            error: None,
            confirmation_scroll: 0,
        }
    }

    pub(super) fn submitted_name(self) -> String {
        self.draft.name
    }

    pub(super) fn edit_definition(
        &mut self,
        name: &str,
        action: Action,
        host: &dyn TagHost,
    ) -> io::Result<()> {
        if self.catalog.definitions.tag_source(name) != Some(TagSource::Project) {
            return Err(io::Error::other(
                "Only a project tag can be renamed or deleted.",
            ));
        }
        self.field = match action {
            Action::Delete => {
                let (uses, revision) = host.tag_uses(name)?;
                Field::Delete {
                    name: name.into(),
                    revision,
                    uses,
                }
            }
            Action::Edit => Field::Rename {
                name: name.into(),
                text: name.into(),
                caret: name.len(),
                revision: host.tag_revision(name)?,
            },
            _ => return Err(io::Error::other("Choose a tag edit.")),
        };
        Ok(())
    }

    pub(crate) fn creates_in_project_group(&self) -> bool {
        self.target.is_none()
            && matches!(
                self.field,
                Field::Name(_) | Field::Type(_) | Field::Property { .. }
            )
    }

    pub(crate) fn renaming(&self) -> bool {
        matches!(self.field, Field::Rename { .. })
    }

    pub(crate) fn line(&self, indent: usize, width: usize) -> Line<'static> {
        if let Field::Rename { text, caret, .. } = &self.field {
            let mut line = render::editable_line(
                format!("{}  New tag name: ", " ".repeat(indent)),
                text,
                *caret,
                width,
                |before, _| Line::raw(before),
            );
            if let Some(error) = &self.error {
                line.spans.push(format!("   {error}").into());
            }
            return line;
        }
        Line::raw(format!("{}{}", " ".repeat(indent), self.label()))
    }

    pub(crate) fn deleting(&self) -> bool {
        matches!(self.field, Field::Delete { .. })
    }

    pub(crate) fn label(&self) -> String {
        let label = match &self.field {
            Field::Assign(choices) => format!("Tag: {}", choices.query()),
            Field::Name(text) => format!("New tag: {text}"),
            Field::Type(choices) => {
                let marker = choices
                    .value()
                    .map_or('#', |id| self.catalog.definitions.declaration_marker(id));
                format!(
                    "{marker}{} · base: {}",
                    self.draft.name,
                    choices.field_label()
                )
            }
            Field::Property { field, text, .. }
                if field.value_type.item_type().is_some() && text.is_empty() =>
            {
                format!(
                    "{} · {}: enter a JSON array",
                    self.draft.name, field.declaration
                )
            }
            Field::Property {
                field,
                text,
                choices,
            } => format!(
                "{} · {}: {}",
                self.draft.name,
                field.declaration,
                choices
                    .as_ref()
                    .map(ValueChoices::field_label)
                    .unwrap_or_else(|| text.clone())
            ),
            Field::Rename { text, .. } => format!("New tag name: {text}"),
            Field::Delete { name, uses, .. } => {
                let unit = if *uses == 1 { "place" } else { "places" };
                format!(
                    "Delete {}? Used in {uses} {unit}.",
                    self.catalog.definitions.declaration_label(name)
                )
            }
        };
        match &self.error {
            Some(e) => format!("  {label}   {e}"),
            None => format!("  {label}"),
        }
    }

    pub(crate) fn draw(
        &self,
        frame: &mut Frame<'_>,
        area: Rect,
        row: usize,
        column: usize,
        limit: u16,
        orphans: &BTreeSet<String>,
    ) {
        match &self.field {
            Field::Assign(choices)
            | Field::Type(choices)
            | Field::Property {
                choices: Some(choices),
                ..
            } => render::dropdown::values(frame, area, row, column, choices, orphans, limit),
            _ => {}
        }
    }

    pub(super) fn edit(&mut self, key: KeyCode) {
        match &mut self.field {
            Field::Assign(choices) => {
                choices.navigate(key);
                let name = choices.query().strip_prefix('#').unwrap_or(choices.query());
                choices.offer_creation(self.catalog.definitions.can_create_tag(name));
            }
            Field::Type(choices)
            | Field::Property {
                choices: Some(choices),
                ..
            } => {
                choices.navigate(key);
            }
            Field::Rename { text, caret, .. } => edit_name(text, caret, key),
            Field::Name(text)
            | Field::Property {
                text,
                choices: None,
                ..
            } => match key {
                KeyCode::Backspace => {
                    text.pop();
                }
                KeyCode::Char(c) if !c.is_control() => text.push(c),
                _ => {}
            },
            Field::Delete { .. } => {}
        }
    }

    fn choose_type(&mut self, name: String) -> io::Result<bool> {
        self.draft = TagDraft::new(name);
        self.draft.required_fields(&self.catalog.definitions)?;
        self.field = Field::Type(tag_choices(&self.catalog, "system.tag"));
        Ok(false)
    }

    pub(super) fn confirm(
        &mut self,
        references: &ReferenceChoices,
        host: &dyn TagHost,
    ) -> io::Result<bool> {
        match &self.field {
            Field::Assign(choices) => {
                if let Some(name) = choices.selected_creation() {
                    return self.choose_type(name.to_owned());
                }
                let name = choices
                    .value()
                    .ok_or_else(|| io::Error::other("Choose a tag."))?;
                let target = self
                    .target
                    .as_ref()
                    .ok_or_else(|| io::Error::other("Missing assignment target"))?;
                let result = host.assign_tag(name, target);
                self.draft.name = name.to_owned();
                return self.finish(result);
            }
            Field::Name(name) => {
                return self.choose_type(name.strip_prefix('#').unwrap_or(name).into());
            }
            Field::Rename {
                name,
                revision,
                text,
                ..
            } => {
                let marker = self.catalog.definitions.declaration_marker(name);
                let new_name = text.strip_prefix(marker).unwrap_or(text);
                if new_name != name && !self.catalog.definitions.can_create_tag(new_name) {
                    return Err(io::Error::other(format!(
                        "Invalid, reserved or already used tag name: {new_name}"
                    )));
                }
                host.change_tag(name, Some(new_name), revision)?;
                self.draft.name = new_name.to_owned();
                return Ok(true);
            }
            Field::Delete { name, revision, .. } => {
                if let Err(error) = host.change_tag(name, None, revision) {
                    let (uses, current) = host.tag_uses(name)?;
                    if current != *revision {
                        self.confirmation_scroll = 0;
                        self.field = Field::Delete {
                            name: name.clone(),
                            uses,
                            revision: current,
                        };
                    }
                    return Err(error);
                }
                return Ok(true);
            }
            Field::Type(choices) => {
                self.draft.type_tag = choices
                    .value()
                    .ok_or_else(|| io::Error::other("Choose a base."))?
                    .into();
            }
            Field::Property {
                field,
                text,
                choices,
            } => {
                let value = match choices {
                    Some(choices) => choices
                        .value()
                        .ok_or_else(|| io::Error::other("Choose a value."))?,
                    None => text,
                };
                if field.parse_value(value).is_none() {
                    return Err(io::Error::other(format!(
                        "Invalid value for {}",
                        field.declaration
                    )));
                }
                if let Some(target) = self.target.as_mut()
                    && let EditKind::Initialize { answers, .. } = &mut target.kind
                {
                    answers.insert(field.declaration.clone(), value.to_owned());
                    if self.catalog.definitions.contains_tag(&self.draft.name) {
                        let result = host.assign_tag(&self.draft.name, target);
                        return self.finish(result);
                    }
                } else {
                    self.draft
                        .fields
                        .insert(field.declaration.clone(), value.into());
                }
            }
        }
        let (revision, outstanding) = host.preview_tag(&self.draft, &|| true)?;
        if revision != self.catalog.revision {
            return Err(io::Error::other(
                "The tag catalog changed. Review the draft again.",
            ));
        }
        if let Some(mut field) = outstanding.into_iter().next() {
            if field.value_type == ValueType::Reference {
                let def = self
                    .catalog
                    .definitions
                    .property_definition(&field.declaration)
                    .ok_or_else(|| io::Error::other("Missing declaration"))?;
                field.allowed_values = Some(references.load(&def)?);
            }
            let text = field
                .suggestion
                .clone()
                .filter(|s| field.parse_value(s).is_some())
                .unwrap_or_default();
            let choices =
                ValueChoices::for_creation_field(&field, &self.catalog.definitions, &text);
            self.field = Field::Property {
                field: Box::new(field),
                text,
                choices,
            };
            return Ok(false);
        }
        let result = host.create_tag(
            &self.draft,
            &self.catalog.revision,
            self.target.as_ref(),
            &|| true,
        );
        self.finish(result)
    }

    fn finish(&mut self, result: io::Result<()>) -> io::Result<bool> {
        let Err(error) = result else { return Ok(true) };
        let input = error.downcast::<RequiredInput>()?;
        let target = self
            .target
            .as_mut()
            .ok_or_else(|| io::Error::other("Missing assignment target"))?;
        let field = Box::new(input.field.clone());
        let text = field.suggestion.clone().unwrap_or_default();
        let choices = ValueChoices::for_creation_field(&field, &self.catalog.definitions, &text);
        target.kind.prompt(input);
        self.field = Field::Property {
            field,
            text,
            choices,
        };
        Ok(false)
    }
}

fn tag_choices(catalog: &TagCatalog, current: &str) -> ValueChoices {
    ValueChoices::from_values(
        ValueType::Tag,
        catalog.definitions.tag_names().map(str::to_owned).collect(),
        current,
    )
    .with_declarations(&catalog.definitions)
}

fn edit_name(text: &mut String, caret: &mut usize, key: KeyCode) {
    let previous = text[..*caret]
        .grapheme_indices(true)
        .next_back()
        .map_or(0, |(i, _)| i);
    let next = *caret + text[*caret..].graphemes(true).next().map_or(0, str::len);
    match key {
        KeyCode::Left => *caret = previous,
        KeyCode::Right => *caret = next,
        KeyCode::Home => *caret = 0,
        KeyCode::End => *caret = text.len(),
        KeyCode::Backspace => {
            text.replace_range(previous..*caret, "");
            *caret = previous;
        }
        KeyCode::Delete => {
            text.replace_range(*caret..next, "");
        }
        KeyCode::Char(c) if !c.is_control() => {
            text.insert(*caret, c);
            *caret += c.len_utf8();
        }
        _ => {}
    }
}
