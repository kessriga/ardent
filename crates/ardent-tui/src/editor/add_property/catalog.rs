//! Load declarations while the reader can still type or close the property picker.
use std::{
    collections::{BTreeMap, btree_map::Entry},
    io,
    sync::{Arc, mpsc},
};

use super::{DeclarationForm, member_name};
use crate::{Browser, Document, Screen, editor::Draft, value_choices::ValueChoices};
use ardent_core::properties::EditTarget;
use ardent_core::tags::{PropertyChoice, ValueType, local};
use crossterm::event::{KeyCode, KeyEvent};

impl Browser {
    pub(crate) fn queue_property_lookup_key(&mut self, key: KeyEvent) -> bool {
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return false;
        };
        let Some(form) = page
            .cursor
            .as_mut()
            .and_then(|c| c.draft.as_mut())
            .and_then(|d| d.add_property.as_mut())
            .filter(|f| f.loading.is_some())
        else {
            return false;
        };
        if key.code == KeyCode::Esc {
            return false;
        }
        form.queued.push(key);
        true
    }

    pub(crate) fn poll_property_catalog(&mut self) -> Option<Vec<KeyEvent>> {
        let Screen::Outline(page) = &mut self.opened.as_mut()?.screen else {
            return None;
        };
        let cursor = page.cursor.as_mut()?;
        let draft = cursor.draft.as_mut()?;
        let form = draft.add_property.as_mut()?;
        let result = match form.loading.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(io::Error::other("Property lookup stopped."))
            }
        };
        form.loading = None;
        let keys = std::mem::take(&mut form.queued);
        match result {
            Ok(catalog) => {
                draft.choices = Some(form.choices(&page.document, &draft.target, catalog));
                Some(keys)
            }
            Err(error) => {
                cursor.draft = None;
                cursor.error = Some(error.to_string());
                Some(Vec::new())
            }
        }
    }
}

impl DeclarationForm {
    pub(super) fn load_catalog(&mut self, draft: &mut Draft, doc: &Document) -> io::Result<()> {
        let choices = if let Some(load) = doc.property_catalog.clone() {
            let lifetime = Arc::downgrade(&draft.lifetime);
            let (send, receive) = mpsc::channel();
            ardent_execution::spawn(move || {
                let _ = send.send(load(&|| lifetime.strong_count() > 0));
            })?;
            self.loading = Some(receive);
            ValueChoices::from_values(ValueType::Property, Vec::new(), "")
        } else {
            self.choices(doc, &draft.target, doc.tag_definitions.property_catalog())
        };
        draft.choices = Some(choices);
        Ok(())
    }

    fn choices(
        &mut self,
        doc: &Document,
        target: &EditTarget,
        mut catalog: BTreeMap<String, PropertyChoice>,
    ) -> ValueChoices {
        let shared = |key: &str| {
            !key.starts_with('@') && local::parts(key).is_none() && local::name(key).is_none()
        };
        for (key, definition) in &doc.property_definitions {
            if shared(key) {
                catalog.entry(format!("⁘{key}")).or_insert_with(|| {
                    PropertyChoice::from_definition(member_name(key), definition.clone())
                });
            }
        }
        for (&(node, row), id) in &doc.declarations {
            let key = doc.declaration_for_row(id);
            if shared(key)
                && let Entry::Vacant(slot) = catalog.entry(format!("⁘{key}"))
                && let Some((_, definition)) = doc.property_definition(node, row)
            {
                slot.insert(PropertyChoice::from_definition(
                    member_name(key),
                    definition,
                ));
            }
        }
        catalog.retain(|_, property| !doc.has_direct_property(target, &property.name));
        let mut choices =
            ValueChoices::from_values(ValueType::Property, catalog.keys().cloned().collect(), "");
        choices.offer_creation(false);
        choices.set_query("");
        self.catalog = catalog;
        choices
    }
}
