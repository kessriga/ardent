//! Browse tag definitions with the outline tree and edit a tag at the selected row.
use std::collections::BTreeMap;
use std::io;

use ardent_core::outline::{Node, Outline};
use ardent_core::project_tags::TagCatalog;
use ardent_core::properties::{EditKind, EditTarget};
use ardent_core::tags::CatalogKind;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::editor::SavedDeclaration;
use crate::keymap::{Action, Context};
use crate::value_choices::navigation_key;
use crate::{Browser, Document, Focus, OpenFile, Page, PropertyUses, ReferenceChoices, Screen};

mod draft;
pub(crate) use draft::TagInput;

/// Reserved document identifier for the project tag outline. A file path cannot contain NUL.
pub const TAG_CATALOG: &str = "\0tags";
const PROJECT_GROUP: &str = "Tags#project";

pub(super) enum CatalogEntry<'a> {
    Tag(&'a str),
    Property(&'a str),
}

type TagResult = io::Result<(Box<TagInput>, io::Result<bool>)>;

pub(super) struct PendingTag {
    job: Option<ardent_execution::Job<TagResult>>,
    pub(super) keys: Vec<KeyEvent>,
}

impl Drop for PendingTag {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            crate::writes::retain(move || {
                let (_, outcome) = job.join()??;
                outcome.map(|_| ())
            });
        }
    }
}

pub(super) struct PendingCatalog {
    target: Option<EditTarget>,
    keys: Vec<KeyEvent>,
}

impl Document {
    pub fn tag_catalog(
        catalog: TagCatalog,
        references: ReferenceChoices,
        uses: PropertyUses,
    ) -> Self {
        let mut groups = BTreeMap::from([("system", Vec::new()), ("project", Vec::new())]);
        for id in catalog.definitions.tag_names() {
            groups
                .entry(namespace(id))
                .or_default()
                .push((catalog.definitions.catalog_kind(id), id));
        }
        let mut outline = Outline::build("ardent", "Tags", &[], &[]);
        outline.nodes[0].fingerprint = TAG_CATALOG.into();
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_by_key(|(name, _)| match *name {
            "system" => 0,
            "project" => 1,
            _ => 2,
        });
        for (name, mut entries) in groups {
            let path = format!("Tags#{name}");
            outline.nodes.push(row(path.clone(), name.into(), "group"));
            entries.sort_unstable();
            for (kind, id) in entries {
                let marker = match kind {
                    CatalogKind::Action => '@',
                    CatalogKind::Property => '⁘',
                    CatalogKind::Tag => '#',
                };
                let tag_path = format!("{path}/{id}");
                outline
                    .nodes
                    .push(row(tag_path.clone(), format!("{marker}{id}"), "tag"));
                for key in catalog.definitions.declared_property_keys(id) {
                    let name = key.rsplit('.').next().unwrap_or(&key);
                    outline.nodes.push(row(
                        format!("{tag_path}/{key}"),
                        format!("⁘{name}"),
                        "property",
                    ));
                }
            }
        }
        Self {
            invariant_failures: Default::default(),
            requirement_errors: Default::default(),
            tag_results: catalog.results,
            tag_definitions: catalog.definitions,
            action_revision: catalog.revision,
            reference_choices: references,
            property_uses: uses,
            ..Self::read_only(outline, Vec::new())
        }
    }

    pub(super) fn is_tag_catalog(&self) -> bool {
        self.outline
            .nodes
            .first()
            .is_some_and(|node| node.type_tag == "ardent.file" && node.fingerprint == TAG_CATALOG)
    }
}

fn namespace(id: &str) -> &str {
    id.split_once('.')
        .map_or("project", |(namespace, _)| namespace)
}

pub(super) fn row(path: String, label: String, kind: &str) -> Node {
    Node {
        path,
        label,
        kind: kind.into(),
        named_sibling: None,
        type_tag: "system.tag".into(),
        range: 0..0,
        fingerprint: String::new(),
    }
}

impl Page {
    pub(super) fn catalog_entry(&self) -> Option<CatalogEntry<'_>> {
        self.document.is_declaration_catalog().then_some(())?;
        let row = self.document.outline.nodes.get(self.tree.selected)?;
        let (_, id) = row.path.rsplit_once('/')?;
        match row.kind.as_str() {
            "tag" => Some(CatalogEntry::Tag(id)),
            "property" => Some(CatalogEntry::Property(id)),
            _ => None,
        }
    }

    pub(super) fn catalog_tag(&self) -> Option<&str> {
        match self.catalog_entry()? {
            CatalogEntry::Tag(id) => Some(id),
            CatalogEntry::Property(_) => None,
        }
    }

    /// Follow a renamed leaf, or return to its owner when its declaration disappears.
    pub(super) fn restore_missing_catalog_property(&mut self, previous: &mut Page) -> bool {
        let Some(CatalogEntry::Property(key)) = previous.catalog_entry() else {
            return false;
        };
        let old_path = &previous.document.outline.nodes[previous.tree.selected].path;
        if self.document.outline.nodes[self.tree.selected].path == *old_path {
            return false;
        }
        let Some((parent, _)) = old_path.rsplit_once('/') else {
            return false;
        };
        if let Some(SavedDeclaration::Renamed(old, new)) = previous
            .cursor
            .as_ref()
            .and_then(|c| c.saved_declaration.as_ref())
            && old == key
            && self
                .tree
                .reveal(&self.document.outline, &format!("{parent}/{new}"))
        {
            self.restore_cursor(previous);
        } else {
            self.tree.reveal(&self.document.outline, parent);
        }
        true
    }

    fn tag_draft(&self) -> Box<TagInput> {
        let snapshot = TagCatalog {
            results: Default::default(),
            definitions: self.document.tag_definitions.clone(),
            revision: self.document.action_revision.clone(),
        };
        Box::new(TagInput::new(snapshot, None))
    }

    fn edit_tag_draft(&mut self, event: KeyEvent) -> bool {
        let Some(input) = &mut self.tag_input else {
            return false;
        };
        if event.code == KeyCode::Esc {
            self.tag_input = None;
        } else if let Some(key) = navigation_key(event) {
            input.error = None;
            input.edit(key);
        } else if (event.modifiers - KeyModifiers::SHIFT).is_empty() {
            input.error = None;
            if event.code == KeyCode::Enter {
                return false;
            }
            input.edit(event.code);
        }
        true
    }

    fn assign_from(&mut self, doc: Document, target: EditTarget) {
        let catalog = TagCatalog {
            results: Default::default(),
            definitions: doc.tag_definitions,
            revision: doc.action_revision,
        };
        self.tag_input = Some(Box::new(TagInput::new(catalog, Some(target))));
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
    pub(super) fn renaming_tag(&self) -> bool {
        matches!(self.screen(), Some(Screen::Outline(page)) if page.tag_input.as_ref().is_some_and(|input| input.renaming()))
    }

    pub(super) fn reading_tag_choices(&self) -> bool {
        self.pending_catalog
            .as_ref()
            .is_some_and(|request| request.target.is_some())
    }

    pub(super) fn tag_catalog_ready(
        &mut self,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> Vec<KeyEvent> {
        let pending = self.pending_catalog.take();
        if self.open_path() == Some(TAG_CATALOG) {
            if let Some(file) = self.opened.take() {
                self.reload(file, None, load);
            }
            return pending
                .filter(|_| matches!(self.screen(), Some(Screen::Outline(_))))
                .map_or_else(Vec::new, |request| request.keys);
        }
        let Some(PendingCatalog {
            target: Some(target),
            keys,
        }) = pending
        else {
            return Vec::new();
        };
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return Vec::new();
        };
        if page.assignment_target().ok().as_ref() != Some(&target) {
            self.closed_draft_message =
                Some("The selected node changed. Reopen tag assignment.".into());
            return Vec::new();
        }
        match load(TAG_CATALOG) {
            Ok(doc) => {
                page.assign_from(doc, target);
                keys
            }
            Err(err) => {
                self.closed_draft_message = Some(err.to_string());
                Vec::new()
            }
        }
    }

    pub(super) fn toggle_catalog(
        &mut self,
        path: &'static str,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> io::Result<()> {
        self.cancel_settings();
        self.cancel_pending_open();
        if self.open_path() == Some(path) {
            self.opened = None;
            let (origin, previous) = self
                .before_catalog
                .take()
                .unwrap_or((Focus::Explorer, None));
            if let Some(opened) = previous
                && let Some((_, error)) = self.list.file(&opened.path)
            {
                let error = error.clone();
                self.reload(opened, error.as_deref(), load);
            }
            self.focus = if self.opened.is_some() {
                origin
            } else {
                Focus::Explorer
            };
        } else {
            let screen = match load(path) {
                Ok(doc) => Screen::Outline(Page::new(doc)?),
                Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                    self.pending_catalog = (path == TAG_CATALOG).then_some(PendingCatalog {
                        target: None,
                        keys: Vec::new(),
                    });
                    Screen::Unavailable {
                        message: err.to_string(),
                        scroll: 0,
                        previous: None,
                    }
                }
                Err(err) => return Err(err),
            };
            if self.before_catalog.is_none() {
                self.before_catalog = Some((self.focus, self.opened.take()));
            }
            self.opened = Some(OpenFile {
                path: path.into(),
                screen,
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
        if let Some(request) = &mut self.pending_catalog {
            let opening = request.target.is_none();
            if event.code == KeyCode::Esc
                || opening
                    && request.keys.is_empty()
                    && (event.code == KeyCode::Char('q') || action == Some(Action::BrowseTags))
            {
                self.pending_catalog = None;
                if opening && let Err(err) = self.toggle_catalog(TAG_CATALOG, load) {
                    self.closed_draft_message = Some(err.to_string());
                }
            } else {
                request.keys.push(event);
            }
            return true;
        }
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
            if let Err(error) = self.toggle_catalog(TAG_CATALOG, load) {
                self.closed_draft_message = Some(error.to_string());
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
                            | Action::SemanticRename
                            | Action::ComposeAgent
                            | Action::AskAgent
                            | Action::MoveSiblingUp
                            | Action::MoveSiblingDown
                            | Action::FocusSource
                    )
                );
        }
        if page.edit_tag_draft(event) {
            return true;
        }
        let result = if !editing && action == Some(Action::CreateChild) {
            page.tree.reveal(&page.document.outline, PROJECT_GROUP);
            page.tree.navigate(Action::Unfold);
            page.tag_input = Some(page.tag_draft());
            Ok(false)
        } else if !editing && !catalog {
            self.start_assignment(load)
        } else {
            self.submit_tag(action)
        };
        self.finish_tag(result, load);
        true
    }

    fn start_assignment(
        &mut self,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> io::Result<bool> {
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) else {
            return Ok(false);
        };
        let target = page.assignment_target()?;
        match load(TAG_CATALOG) {
            Ok(doc) => page.assign_from(doc, target),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => {
                self.pending_catalog = Some(PendingCatalog {
                    target: Some(target),
                    keys: Vec::new(),
                });
            }
            Err(err) => return Err(err),
        }
        Ok(false)
    }

    fn submit_tag(&mut self, action: Option<Action>) -> io::Result<bool> {
        let Some(host) = self.tag_host.clone() else {
            return Ok(false);
        };
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) else {
            return Ok(false);
        };
        let admission = self
            .loader
            .as_ref()
            .map(|_| ardent_execution::reserve())
            .transpose()?;
        let references = page.document.reference_choices.clone();
        let (mut input, edit) = if let Some(input) = page.tag_input.take() {
            (input, None)
        } else {
            let Some(edit @ (Action::Edit | Action::Delete)) = action else {
                return Ok(false);
            };
            let name = page
                .catalog_tag()
                .ok_or_else(|| io::Error::other("Select a project tag."))?;
            (page.tag_draft(), Some((name.to_owned(), edit)))
        };
        let run = move || {
            let host = ardent_execution::acquire(&host)?;
            let result = if let Some((name, edit)) = edit {
                input.edit_definition(&name, edit, host.as_ref())?;
                Ok(false)
            } else {
                input.confirm(&references, host.as_ref())
            };
            Ok((input, result))
        };
        if let Some(admission) = admission {
            self.pending_tag = Some(PendingTag {
                job: Some(admission.spawn(run)),
                keys: Vec::new(),
            });
            return Ok(false);
        }
        let (input, result) = run()?;
        page.tag_input = Some(input);
        result
    }

    pub(super) fn poll_tag(
        &mut self,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) -> Option<Vec<KeyEvent>> {
        if !self.pending_tag.as_ref()?.job.as_ref()?.is_finished() {
            return None;
        }
        let mut pending = self.pending_tag.take()?;
        let result = pending
            .job
            .take()?
            .join()
            .and_then(|r| r)
            .and_then(|(input, result)| {
                if let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) {
                    page.tag_input = Some(input);
                }
                result
            });
        let replay = result.is_ok();
        self.finish_tag(result, load);
        Some(if replay {
            std::mem::take(&mut pending.keys)
        } else {
            Vec::new()
        })
    }

    fn finish_tag(
        &mut self,
        result: io::Result<bool>,
        load: &impl Fn(&str) -> io::Result<Document>,
    ) {
        let catalog = self.open_path() == Some(TAG_CATALOG);
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|f| &mut f.screen) else {
            return;
        };
        match result {
            Ok(true) => {
                let submitted = page.tag_input.take().map(|input| input.submitted_name());
                if catalog && let Some(name) = submitted.filter(|n| !n.is_empty()) {
                    page.select_created(format!("Tags#{}/{name}", namespace(&name)));
                }
                if let Some(opened) = self.opened.take() {
                    self.reload(opened, None, load);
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
    }
}

#[cfg(test)]
pub(super) mod tests;
