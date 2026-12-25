//! The inline field and its completion list stay local until the host accepts an edit.
use std::collections::BTreeSet;
use std::io;

use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost};
use ardent_core::properties::EditTarget;
use ardent_core::tags::{TagSource, ValueType};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, text::Line};
use unicode_segmentation::UnicodeSegmentation;

use crate::keymap::Action;
use crate::render;
use crate::value_choices::ValueChoices;

enum Field {
    Assign(ValueChoices),
    Name(String),
    Type(ValueChoices),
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
        self.target.is_none() && matches!(self.field, Field::Name(_) | Field::Type(_))
    }

    pub(crate) fn renaming(&self) -> bool {
        matches!(self.field, Field::Rename { .. })
    }

    pub(crate) fn line(&self, width: usize) -> Line<'static> {
        if let Field::Rename { text, caret, .. } = &self.field {
            let mut line = render::editable_line(
                "  New tag name: ".into(),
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
        Line::raw(self.label())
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
            Field::Assign(choices) | Field::Type(choices) => {
                render::dropdown::values(frame, area, row, column, choices, orphans, limit)
            }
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
            Field::Type(choices) => {
                choices.navigate(key);
            }
            Field::Rename { text, caret, .. } => edit_name(text, caret, key),
            Field::Name(text) => match key {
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
        self.draft.check_identity(&self.catalog.definitions)?;
        self.field = Field::Type(tag_choices(&self.catalog, "system.tag"));
        Ok(false)
    }

    pub(super) fn confirm(&mut self, host: &dyn TagHost) -> io::Result<bool> {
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
                return result.map(|()| true);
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
        }
        let review = host.preview_tag(&self.draft, &|| true)?;
        if review.catalog_revision() != self.catalog.revision {
            return Err(io::Error::other(
                "The tag catalog changed. Review the draft again.",
            ));
        }
        let result = host.create_tag(&review, self.target.as_ref(), &|| true);
        result.map(|()| true)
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
