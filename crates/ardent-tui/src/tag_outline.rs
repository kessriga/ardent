//! Browse tag definitions with the outline tree and edit a tag at the selected row.
use std::collections::BTreeMap;
use std::io;

use ardent_core::outline::{Node, Outline};
use ardent_core::project_tags::TagCatalog;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::TagSource;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::keymap::{Action, Context};
use crate::value_choices::navigation_key;
use crate::{Browser, Document, Focus, OpenFile, Page, PropertyUses, ReferenceChoices, Screen};

mod draft;
pub(crate) use draft::TagInput;

/// Reserved document identifier for the project tag outline. A file path cannot contain NUL.
pub const TAG_CATALOG: &str = "\0tags";

impl Document {
    pub fn tag_catalog(
        catalog: TagCatalog,
        references: ReferenceChoices,
        uses: PropertyUses,
    ) -> Self {
        let mut groups = BTreeMap::from([
            (TagSource::Builtin, Vec::new()),
            (TagSource::Project, Vec::new()),
        ]);
        for id in catalog.definitions.tag_names() {
            if let Some(source) = catalog.definitions.tag_source(id) {
                groups.entry(source).or_default().push(id);
            }
        }
        let mut outline = Outline::build("ardent", "Tags", &[], &[]);
        outline.nodes[0].fingerprint = TAG_CATALOG.into();
        for (source, ids) in groups {
            let group = match source {
                TagSource::Builtin => "Built-in".into(),
                TagSource::Project => "Project".into(),
                TagSource::Format(name) => format!("Format plugin {name}"),
                TagSource::View(name) => format!("View plugin {name}"),
            };
            let path = format!("Tags#{group}");
            outline.nodes.push(row(path.clone(), group, "group"));
            for id in ids {
                outline
                    .nodes
                    .push(row(format!("{path}/{id}"), format!("#{id}"), "tag"));
            }
        }
        Self {
            outline,
            tag_definitions: catalog.definitions,
            action_revision: catalog.revision,
            reference_choices: references,
            tag_choices: None,
            property_uses: uses,
            node_edits: Default::default(),
            highlights: Default::default(),
            properties: Default::default(),
            empty_strings: Default::default(),
            hidden_empty_nodes: Default::default(),
            names: Default::default(),
            tag_entries: Default::default(),
            local_members: Default::default(),
            tags: Default::default(),
            declarations: Default::default(),
            view_declarations: Default::default(),
            property_definitions: Default::default(),
            source_unsets: Default::default(),
            orphaned_references: Default::default(),
            diagnostics: Vec::new(),
            edits: Default::default(),
            bytes: Vec::new(),
        }
    }

    pub(super) fn is_tag_catalog(&self) -> bool {
        self.outline
            .nodes
            .first()
            .is_some_and(|node| node.type_tag == "ardent.file" && node.fingerprint == TAG_CATALOG)
    }
}

fn row(path: String, label: String, kind: &str) -> Node {
    Node {
        path,
        label,
        kind: kind.into(),
        named_sibling: None,
        type_tag: "tag".into(),
        range: 0..0,
        fingerprint: String::new(),
    }
}

impl Page {
    pub(super) fn catalog_tag(&self) -> Option<&str> {
        self.document.is_tag_catalog().then_some(())?;
        self.document
            .outline
            .nodes
            .get(self.tree.selected)?
            .label
            .strip_prefix('#')
    }

    fn assignment_target(&self) -> io::Result<EditTarget> {
        let node = self.tree.selected;
        self.document
            .edits
            .range((node, 0)..=(node, usize::MAX))
            .map(|(_, target)| target)
            .find(|target| matches!(target.kind, EditKind::AssignedTags { .. }))
            .cloned()
            .ok_or_else(|| io::Error::other("This node has no writable tag assignment."))
    }
}

impl Browser {
    fn toggle_tags(&mut self, load: &impl Fn(&str) -> io::Result<Document>) -> io::Result<()> {
        if self.open_path() == Some(TAG_CATALOG) {
            self.opened = None;
            if let Some(opened) = self.before_tags.take()
                && let Some((_, error)) = self.list.file(&opened.path)
            {
                let error = error.clone();
                self.reload(opened, error.as_deref(), load);
            }
            self.focus = if self.opened.is_some() {
                Focus::Outline
            } else {
                Focus::Explorer
            };
        } else {
            let page = Page::new(load(TAG_CATALOG)?)?;
            self.before_tags = self.opened.replace(OpenFile {
                path: TAG_CATALOG.into(),
                screen: Screen::Outline(page),
            });
            self.focus = Focus::Outline;
            self.last_right = Focus::Outline;
        }
        Ok(())
    }

    pub(super) fn handle_tag_key(
        &mut self,
        event: KeyEvent,
        context: Context,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> bool {
        if self.tag_host.is_none() {
            return false;
        }
        let action = self.keymap.resolve(context, event);
        let catalog = self.open_path() == Some(TAG_CATALOG);
        if self.property_cursor().is_some() || self.dialog.as_ref().is_some_and(|d| !d.minimized) {
            return false;
        }
        let editing =
            matches!(self.screen(),Some(Screen::Outline(page)) if page.tag_input.is_some());
        if !editing
            && (action == Some(Action::BrowseTags)
                || catalog && matches!(event.code, KeyCode::Esc | KeyCode::Char('q')))
        {
            if let Err(e) = self.toggle_tags(load) {
                self.closed_draft_message = Some(e.to_string());
            }
            return true;
        }
        if self.focus != Focus::Outline || (context != Context::Outline && !editing) {
            return false;
        }
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) else {
            return false;
        };
        if !editing && page.create.is_some() {
            return false;
        }
        let edit_action = if catalog {
            matches!(
                action,
                Some(Action::Edit | Action::Delete | Action::CreateChild)
            )
        } else {
            action == Some(Action::AssignTag)
        };
        if !editing && !edit_action {
            return catalog
                && matches!(
                    action,
                    Some(
                        Action::ShowActions
                            | Action::AskAgent
                            | Action::MoveSiblingUp
                            | Action::MoveSiblingDown
                            | Action::FocusSource
                    )
                );
        }
        if editing && event.code == KeyCode::Esc {
            page.tag_input = None;
            return true;
        }
        if let Some(input) = &mut page.tag_input {
            if let Some(key) = navigation_key(event) {
                input.error = None;
                input.edit(key);
                return true;
            }
            if !(event.modifiers - KeyModifiers::SHIFT).is_empty() {
                return true;
            }
            input.error = None;
            if event.code != KeyCode::Enter {
                input.edit(event.code);
                return true;
            }
        }
        let Some(host) = self.tag_host.as_deref() else {
            return true;
        };
        let result = (|| -> io::Result<bool> {
            if let Some(input) = page.tag_input.as_mut() {
                return input.confirm(&page.document, host);
            }
            let target = if !catalog {
                Some(page.assignment_target()?)
            } else {
                None
            };
            let snapshot = if catalog {
                TagCatalog {
                    definitions: page.document.tag_definitions.clone(),
                    revision: page.document.action_revision.clone(),
                }
            } else {
                host.catalog(&|| true)?
            };
            let mut input = TagInput::new(snapshot, target);
            if catalog && let Some(edit @ (Action::Edit | Action::Delete)) = action {
                let name = page
                    .catalog_tag()
                    .ok_or_else(|| io::Error::other("Select a project tag."))?;
                input.edit_definition(name, edit, host)?;
            }
            page.tag_input = Some(Box::new(input));
            Ok(false)
        })();
        match result {
            Ok(true) => {
                let created = page.tag_input.take().map(|input| input.submitted_name());
                if let Some(opened) = self.opened.take() {
                    self.reload(opened, None, load);
                }
                if catalog
                    && let Some(name) = created.filter(|n| !n.is_empty())
                    && let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen)
                {
                    page.tree
                        .reveal(&page.document.outline, &format!("Tags#Project/{name}"));
                }
            }
            Err(e) => {
                if let Some(input) = &mut page.tag_input {
                    input.error = Some(e.to_string())
                } else {
                    self.closed_draft_message = Some(e.to_string())
                }
            }
            Ok(false) => {}
        }
        true
    }
}

#[cfg(test)]
mod tests;
