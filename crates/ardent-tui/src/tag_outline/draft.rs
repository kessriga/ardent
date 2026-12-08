//! The inline field and its completion list stay local until the host accepts an edit.
use std::collections::BTreeSet;
use std::io;

use ardent_core::actions::DraftProperty;
use ardent_core::project_tags::{TagCatalog, TagDraft, TagHost};
use ardent_core::properties::EditTarget;
use ardent_core::tags::{TagSource, ValueType};
use crossterm::event::KeyCode;
use ratatui::{Frame, layout::Rect, text::Line};

use crate::keymap::Action;
use crate::value_choices::ValueChoices;
use crate::{Document, render};

enum Field {
    Assign {
        choices: ValueChoices,
        create_selected: bool,
    },
    Name(String),
    Type(ValueChoices),
    Property {
        field: DraftProperty,
        text: String,
        choices: Option<ValueChoices>,
    },
    Rename {
        name: String,
        revision: String,
        text: String,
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
    pub(super) error: Option<String>,
}

impl TagInput {
    pub(super) fn new(catalog: TagCatalog, target: Option<EditTarget>) -> Self {
        let field = if target.is_some() {
            Field::Assign {
                choices: tag_choices(&catalog, ""),
                create_selected: false,
            }
        } else {
            Field::Name(String::new())
        };
        Self {
            catalog,
            target,
            draft: TagDraft::new(String::new()),
            field,
            error: None,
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
        let (uses, revision) = host.tag_uses(name)?;
        self.field = match action {
            Action::Delete => Field::Delete {
                name: name.into(),
                revision,
                uses,
            },
            Action::Edit => Field::Rename {
                name: name.into(),
                text: name.into(),
                revision,
            },
            _ => return Err(io::Error::other("Choose a tag edit.")),
        };
        Ok(())
    }

    fn can_create(&self, choices: &ValueChoices) -> bool {
        let name = choices
            .prefix()
            .strip_prefix('#')
            .unwrap_or(choices.prefix());
        self.catalog.definitions.can_create_tag(name)
    }

    pub(crate) fn label(&self) -> String {
        let label = match &self.field {
            Field::Assign { choices, .. } => format!("Tag: {}", choices.prefix()),
            Field::Name(text) => format!("New tag: {text}"),
            Field::Type(choices) => {
                format!("#{} · type: {}", self.draft.name, choices.field_label())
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
                format!("Delete #{name}? Used in {uses} {unit}. Enter confirms, Esc cancels.")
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
        limit: u16,
        orphans: &BTreeSet<String>,
    ) {
        match &self.field {
            Field::Assign {
                choices,
                create_selected,
            } => {
                let name = choices
                    .prefix()
                    .strip_prefix('#')
                    .unwrap_or(choices.prefix());
                let create = self.can_create(choices);
                let count = choices.suggestions().len();
                let labels = choices
                    .suggestions()
                    .map(|id| Line::raw(format!("#{id}")))
                    .chain(create.then(|| Line::raw(format!("Create #{name}"))))
                    .chain((count == 0 && !create).then(|| Line::raw("No matches")));
                let selected = if *create_selected || count == 0 {
                    count
                } else {
                    choices.selected()
                };
                render::dropdown::draw(frame, area, row, 2, labels, Some(selected), limit);
            }
            Field::Type(choices)
            | Field::Property {
                choices: Some(choices),
                ..
            } => render::dropdown::values(frame, area, row, 2, choices, orphans, limit),
            _ => {}
        }
    }

    pub(super) fn edit(&mut self, key: KeyCode) {
        let can_create =
            matches!(&self.field, Field::Assign {choices,..} if self.can_create(choices));
        match &mut self.field {
            Field::Assign {
                choices,
                create_selected,
            } => {
                let last = choices.suggestions().len().saturating_sub(1);
                match key {
                    KeyCode::Down | KeyCode::End
                        if can_create && (choices.selected() == last || key == KeyCode::End) =>
                    {
                        choices.navigate(KeyCode::End);
                        *create_selected = true
                    }
                    KeyCode::Up if *create_selected => *create_selected = false,
                    _ => {
                        *create_selected = false;
                        choices.navigate(key);
                    }
                }
            }
            Field::Type(choices)
            | Field::Property {
                choices: Some(choices),
                ..
            } => {
                choices.navigate(key);
            }
            Field::Name(text)
            | Field::Rename { text, .. }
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
        self.field = Field::Type(tag_choices(&self.catalog, "tag"));
        Ok(false)
    }

    pub(super) fn confirm(&mut self, doc: &Document, host: &dyn TagHost) -> io::Result<bool> {
        match &self.field {
            Field::Assign {
                choices,
                create_selected,
            } => {
                if self.can_create(choices) && (*create_selected || choices.value().is_none()) {
                    return self.choose_type(
                        choices
                            .prefix()
                            .strip_prefix('#')
                            .unwrap_or(choices.prefix())
                            .to_owned(),
                    );
                }
                let name = choices
                    .value()
                    .ok_or_else(|| io::Error::other("Choose a tag."))?;
                let target = self
                    .target
                    .as_ref()
                    .ok_or_else(|| io::Error::other("Missing assignment target"))?;
                host.assign_tag(name, target)?;
                return Ok(true);
            }
            Field::Name(name) => {
                return self.choose_type(name.strip_prefix('#').unwrap_or(name).into());
            }
            Field::Rename {
                name,
                revision,
                text,
            } => {
                let new_name = text.strip_prefix('#').unwrap_or(text);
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
                    .ok_or_else(|| io::Error::other("Choose a type."))?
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
                self.draft
                    .fields
                    .insert(field.declaration.clone(), value.into());
            }
        }
        if let Some(mut field) = self
            .draft
            .required_fields(&self.catalog.definitions)?
            .into_iter()
            .find(|f| !self.draft.fields.contains_key(&f.declaration))
        {
            if field.value_type == ValueType::Reference {
                let def = self
                    .catalog
                    .definitions
                    .property_definition(&field.declaration)
                    .ok_or_else(|| io::Error::other("Missing declaration"))?;
                field.allowed_values = Some(doc.reference_choices.load(&def)?);
            }
            let choices = ValueChoices::for_creation_field(&field, &self.catalog.definitions, "");
            self.field = Field::Property {
                field,
                text: String::new(),
                choices,
            };
            return Ok(false);
        }
        host.create_tag(
            &self.draft,
            &self.catalog.revision,
            self.target.as_ref(),
            &|| true,
        )?;
        Ok(true)
    }
}

fn tag_choices(catalog: &TagCatalog, current: &str) -> ValueChoices {
    ValueChoices::from_values(
        ValueType::Tag,
        catalog.definitions.tag_names().map(str::to_owned).collect(),
        current,
    )
}
