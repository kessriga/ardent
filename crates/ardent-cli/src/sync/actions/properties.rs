use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::ops::Range;

use ardent_core::actions::ActionId;
use ardent_core::outline::{Node, Outline};
use ardent_core::properties::EditTarget;
use ardent_core::tags::{PropertyDefinition, TagDefinitions};
use ardent_format::{ContentEdit, SourceRows};
use ardent_source as source;

use ardent_core::actions::{
    AvailableActions, Created, PreviewRequest, PropertyAction, PropertyEdit,
};
use ardent_core::outline;
use ardent_format::MAX_SOURCE_BYTES;

use super::source_edit::EditSource;
use super::{PreparedEdit, Project, Selection, discovery, edit_structure, placement};
use crate::browse;
use ardent_core::layout::ARDENT_DIR;

mod marker;

pub(crate) struct Granted {
    owner: usize,
    pub(crate) target: usize,
    pub(crate) edit: PropertyEdit,
    ambiguous_target: bool,
    content: Option<ContentEdit>,
}

impl Granted {
    fn verify_candidate(
        &self,
        before: &mut EditSource<'_>,
        after: &Outline,
        bytes: &[u8],
        inserted: Range<usize>,
        requested: &str,
        remapped: &BTreeMap<String, String>,
    ) -> io::Result<(usize, BTreeSet<String>)> {
        let original = &before.outline.nodes[self.target];
        if self.content.is_some() {
            let displaced = edit_structure::verify_structure(
                before.outline,
                self.target,
                self.edit.range.clone(),
                after,
                inserted.clone(),
                edit_structure::StructureChange::Contents(bytes),
            )?;
            let after_edit = before
                .plugin
                .content_edits(bytes)
                .map_err(io::Error::other)?
                .remove(&self.target);
            let granted = before
                .plugin
                .property_edits(bytes, self.owner)
                .map_err(io::Error::other)?;
            let written = after_edit.filter(|edit| {
                edit.initial == requested && content_range_matches(bytes, &inserted, &edit.range)
            });
            if !granted.iter().any(|edit| {
                edit.target_type == self.edit.target_type
                    && edit.property == self.edit.property
                    && written
                        .as_ref()
                        .is_some_and(|content| content.range == edit.range)
            }) {
                return Err(io::Error::other(
                    "edit did not produce the requested content on its target",
                ));
            }
            return Ok((self.target, displaced));
        }
        if self.edit.property == "system.root.name" {
            let projected = before
                .plugin
                .property_edits(bytes, self.owner)
                .map_err(io::Error::other)?;
            if !projected.iter().any(|edit| {
                edit.target_type == self.edit.target_type
                    && edit.property == self.edit.property
                    && edit.range == inserted
            }) {
                return Err(io::Error::other(
                    "name edit did not produce the requested name span",
                ));
            }
            edit_structure::verify_structure(
                before.outline,
                self.target,
                self.edit.range.clone(),
                after,
                inserted,
                edit_structure::StructureChange::Name(remapped),
            )?;
            let end = placement::subtree_end(before.outline, self.target);
            let displaced = before.outline.nodes[self.target..end]
                .iter()
                .map(|node| node.path.clone())
                .collect();
            return Ok((self.target, displaced));
        }
        let displaced = check_structure(
            before.outline,
            before.bytes,
            self.edit.range.clone(),
            after,
            bytes,
            inserted.clone(),
            &original.path,
        )?;
        let index = after
            .nodes
            .iter()
            .position(|node| node.path == original.path && node.type_tag == original.type_tag)
            .ok_or_else(|| io::Error::other("property edit changed the target node"))?;
        let checkbox = super::bundled_declaration(
            before.plugin,
            &self.edit.key(),
            "markdown",
            "checkbox.checked",
        );
        if checkbox
            || before
                .definitions
                .boolean_marker(&self.edit.key())
                .is_some()
        {
            let edits = before
                .plugin
                .property_edits(bytes, self.owner)
                .map_err(io::Error::other)?;
            if !displaced.is_empty()
                || !displaced_paths(after, &original.path, &inserted).is_empty()
                || !edits.iter().any(|edit| {
                    edit.target_type == self.edit.target_type
                        && edit.property == self.edit.property
                        && if checkbox {
                            edit.range == inserted
                        } else {
                            marker::projects_requested(
                                &edit.range,
                                &after.nodes[index].range,
                                &inserted,
                                requested,
                            )
                        }
                })
            {
                return Err(io::Error::other(
                    "edit did not produce the requested Boolean marker on its target",
                ));
            }
        }
        Ok((index, displaced))
    }
}

/// Resolve the component's edits against the owner's relevant direct children and their current grants.
pub(crate) fn owner_grants<'a>(
    owner: usize,
    edits: impl IntoIterator<Item = PropertyEdit>,
    candidates: impl Iterator<Item = (usize, &'a Node)> + Clone,
    definitions: &TagDefinitions,
    mut assigned: impl FnMut(usize, &Node) -> io::Result<Vec<String>>,
) -> io::Result<Vec<Granted>> {
    let mut grants = Vec::new();
    for edit in edits {
        let key = edit.key();
        let mut matched = candidates.clone().filter(|(_, node)| {
            definitions.is_format_type(&node.type_tag, &edit.target_type)
                && definitions.is_format_member(&node.type_tag, &key)
                && node.range.start <= edit.range.start
                && edit.range.end <= node.range.end
        });
        let Some((target, node)) = matched.next() else {
            continue;
        };
        if !definitions
            .grants_property(&node.type_tag, &[], &key)
            .map_err(io::Error::other)?
            && !definitions
                .grants_property(&node.type_tag, &assigned(target, node)?, &key)
                .map_err(io::Error::other)?
        {
            continue;
        }
        let ambiguous_target = matched.next().is_some();
        grants.push(Granted {
            owner,
            target,
            edit,
            ambiguous_target,
            content: None,
        });
    }
    Ok(grants)
}

pub(crate) fn unambiguous(grants: &[Granted]) -> bool {
    let mut declarations = BTreeSet::new();
    grants.iter().all(|grant| {
        !grant.ambiguous_target && declarations.insert((grant.target, grant.edit.key()))
    })
}

impl Selection {
    pub(crate) fn format_agent_contents(&self, value: &mut String) -> bool {
        let Some(node) = self.index.map(|index| &self.outline.nodes[index]) else {
            return false;
        };
        let Some(body) = source::body_text(node, &self.bytes, &self.definitions) else {
            return false;
        };
        body.format_agent_code(value);
        true
    }
}

impl EditSource<'_> {
    fn property_grants(&mut self) -> io::Result<Vec<Granted>> {
        let Some(selected) = self.index else {
            return Ok(Vec::new());
        };
        let tags = self
            .project_tags
            .map(|(_, tags, outline)| tags.lookup(self.file, outline));
        let nodes = &self.outline.nodes;
        let parent = outline::parent_path(&nodes[selected].path)
            .and_then(|path| nodes.iter().position(|node| node.path == path));
        let mut grants = Vec::new();
        for owner in [Some(selected), parent].into_iter().flatten() {
            let edits = self
                .plugin
                .property_edits(self.bytes, owner)
                .map_err(io::Error::other)?;
            let candidates = nodes.iter().enumerate().filter(|(index, n)| {
                (*index == owner || outline::parent_path(&n.path) == Some(&nodes[owner].path))
                    && (*index == selected || owner == selected)
            });
            grants.extend(owner_grants(
                owner,
                edits,
                candidates,
                self.definitions,
                |_, node| match &tags {
                    Some(tags) => tags.assigned(node, self.bytes, self.definitions),
                    None => Ok(Vec::new()),
                },
            )?);
        }
        if !unambiguous(&grants) {
            return Err(io::Error::other("ambiguous property edit"));
        }
        grants.retain(|grant| {
            let path = &nodes[grant.target].path;
            !self.disabled_actions.get(path).is_some_and(|disabled| {
                disabled.contains(&format!("set-property {}", grant.edit.key()))
            })
        });
        if grants
            .iter()
            .any(|g| g.edit.property == "system.node.content")
        {
            let mut content = self
                .plugin
                .content_edits(self.bytes)
                .map_err(io::Error::other)?;
            for grant in grants
                .iter_mut()
                .filter(|g| g.edit.property == "system.node.content")
            {
                if let Some(edit) = content.remove(&grant.target) {
                    if edit.range != grant.edit.range {
                        return Err(io::Error::other(
                            "content editor differs from its property range",
                        ));
                    }
                    grant.content = Some(edit);
                }
            }
        }
        Ok(grants)
    }
}

impl Project {
    pub(crate) fn discover_properties(
        &self,
        path: &str,
        revision: Option<&str>,
    ) -> io::Result<Vec<PropertyAction>> {
        self.inspect(
            path,
            revision,
            None,
            |dir| super::project_lock(dir, revision),
            Selection::available_properties,
        )
    }

    pub(crate) fn available_actions(
        &self,
        path: &str,
        revision: Option<&str>,
        active: Option<&dyn Fn() -> bool>,
    ) -> io::Result<AvailableActions> {
        self.inspect(
            path,
            revision,
            active,
            |dir| {
                if active.is_some() {
                    super::try_project_lock(dir)
                } else {
                    super::project_lock(dir, revision)
                }
            },
            |selection| selection.collect_offers(path, active.unwrap_or(&|| true)),
        )
    }
}

impl Selection {
    pub(crate) fn available_properties(&mut self) -> io::Result<Vec<PropertyAction>> {
        self.edit_source().available_properties()
    }

    pub(crate) fn collect_offers(
        &mut self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<AvailableActions> {
        let revision = self.action_revision.clone();
        let set_property = self.available_properties()?;
        let creations = self.create_offers(None, active)?;
        Ok(AvailableActions {
            node_path: path.to_owned(),
            revision,
            workspace: self.workspace_offers(active)?,
            set_property,
            moves: self.sibling_placements(active)?,
            delete: self.deletion()?.map(|_| path.to_owned()),
            create: creations.signatures,
            rejected_creations: creations.rejected,
        })
    }
}

impl Selection {
    pub(super) fn offered_action(
        &mut self,
        key: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<bool> {
        if key == "move-node" {
            return Ok(!self.sibling_placements(active)?.is_empty() || !self.relocation.is_empty());
        }
        if key == "delete-node" {
            return Ok(self.deletion()?.is_some());
        }
        if let Some(child) = key.strip_prefix("create-node ") {
            return Ok(!self
                .create_offers(Some(child), active)?
                .signatures
                .is_empty());
        }
        if let Some(declaration) = key.strip_prefix("set-property ") {
            return Ok(self
                .edit_source()
                .property_grants()?
                .iter()
                .any(|grant| Some(grant.target) == self.index && grant.edit.key() == declaration));
        }
        if ActionId::is_workspace_id(key) {
            return Ok(self
                .workspace_offers(active)?
                .iter()
                .any(|offer| offer.id.as_str() == key && offer.enabled));
        }
        Ok(false)
    }
}

impl EditSource<'_> {
    pub(super) fn available_properties(&mut self) -> io::Result<Vec<PropertyAction>> {
        Ok(self
            .property_grants()?
            .into_iter()
            .map(|g| PropertyAction {
                node_path: self.outline.nodes[g.target].path.clone(),
                declaration: g.edit.key(),
                property: g.edit.local_name().to_owned(),
                constraint: g.edit.constraint,
            })
            .collect())
    }
}

impl Project {
    pub(crate) fn set_property_at(
        &self,
        path: &str,
        revision: Option<&str>,
        property: &str,
        value: &str,
    ) -> io::Result<(Created, String)> {
        let selection = self.select(path, revision, None)?;
        self.apply_set(selection, path, property, value, None)
            .map(|(changed, revision, _)| (changed, revision))
    }

    pub(crate) fn unset_source_field(
        &self,
        target: &EditTarget,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Created> {
        let lock =
            crate::sync::edit_lock(&self.root.join(ardent_core::layout::ARDENT_DIR), active)?;
        let selection = self.select_locked(&target.node, Some(revision), None, lock)?;
        selection
            .commit(self, |selected| {
                selected.edit_source().prepare_unset(target, active)
            })
            .map(|(created, _, _)| created)
    }

    pub(crate) fn set_source_field(
        &self,
        target: &EditTarget,
        revision: &str,
        value: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Created> {
        let lock =
            crate::sync::edit_lock(&self.root.join(ardent_core::layout::ARDENT_DIR), active)?;
        let selection = self.select_locked(&target.node, Some(revision), None, lock)?;
        self.apply_set(
            selection,
            &target.node,
            &target.field,
            value,
            Some((&target.row_name, active)),
        )
        .map(|(created, _, _)| created)
    }

    pub(crate) fn set_reviewed_source_field(
        &self,
        target: &EditTarget,
        revision: &str,
        value: &str,
        digest: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Created> {
        let lock =
            crate::sync::edit_lock(&self.root.join(ardent_core::layout::ARDENT_DIR), active)?;
        let selection = self.select_locked(&target.node, Some(revision), None, lock)?;
        selection
            .commit(self, |selected| {
                let index = selected
                    .index
                    .ok_or_else(|| io::Error::other("The edited node no longer exists"))?;
                let local = target.row_name.rsplit_once('.').map(|(_, name)| name);
                if target.plugin != selected.plugin.name
                    || target.file != selected.file
                    || local != Some(target.field.as_str())
                {
                    return Err(io::Error::other(
                        "The source property declaration changed. Reopen it before editing.",
                    ));
                }
                let editor = if target.row_name == "system.node.content" {
                    selected
                        .plugin
                        .content_edits(&selected.bytes)
                        .map_err(io::Error::other)?
                        .remove(&index)
                } else {
                    None
                };
                let current = if let Some(edit) = editor {
                    edit.initial
                } else {
                    let rows = selected
                        .plugin
                        .source_properties(&selected.bytes, &selected.outline)
                        .map_err(io::Error::other)?;
                    property_value(&rows, index, &target.row_name)
                        .or_else(|| {
                            (target.row_name == "system.root.name")
                                .then(|| selected.outline.nodes[index].name())
                        })
                        .unwrap_or_default()
                        .to_owned()
                };
                if current != target.original {
                    return Err(io::Error::other(
                        "The original property value changed. Reopen it before editing.",
                    ));
                }
                let request = PreviewRequest {
                    verb: ActionId::SetProperty,
                    arguments: vec![target.row_name.clone(), value.to_owned()],
                    initialization: vec![],
                    scope: None,
                };
                selected.confirmed_action(&target.node, &request, digest, active)
            })
            .map(|(created, _, _)| created)
    }

    fn apply_set(
        &self,
        selection: Selection,
        path: &str,
        property: &str,
        value: &str,
        reviewed: Option<(&str, &dyn Fn() -> bool)>,
    ) -> io::Result<(Created, String, BTreeSet<String>)> {
        selection.commit(self, |selected| {
            selected
                .edit_source()
                .prepare_property(path, property, value, reviewed)
        })
    }
}

impl EditSource<'_> {
    fn check_source_calculations(
        &self,
        bytes: &[u8],
        outline: &Outline,
        remapped: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let Some((root, tags, _)) = self.project_tags else {
            return Ok(());
        };
        let local = tags.local_view();
        if !self.definitions.has_project_requirements()
            && !local.is_some_and(|view| view.entries.iter().any(|e| !e.requires.is_empty()))
        {
            return Ok(());
        }
        let mut report = discovery::full_catalog(&Project::new(root), active)?;
        discovery::load_required_views(&root.join(ARDENT_DIR), &mut report)?;
        let mut view = local.cloned().unwrap_or_default();
        view.remap_after_deletion(
            remapped,
            None,
            Some(&self.definitions.fixed_string_fields()),
        );
        let candidate = browse::source_candidate(
            root,
            self.file,
            bytes,
            outline.clone(),
            self.plugin,
            &report,
            view,
        )?;
        browse::check_calculations(
            &candidate,
            |_| true,
            remapped,
            || {
                browse::source_candidate(
                    root,
                    self.file,
                    self.bytes,
                    self.outline.clone(),
                    self.plugin,
                    &report,
                    local.cloned().unwrap_or_default(),
                )
            },
        )
    }

    fn source_definition(&self, index: usize, key: &str) -> io::Result<Option<PropertyDefinition>> {
        let node = &self.outline.nodes[index];
        let assigned = match self.project_tags {
            Some((_, tags, outline)) if self.definitions.has_requirement(key) => tags
                .lookup(self.file, outline)
                .assigned(node, self.bytes, self.definitions)?,
            _ => Vec::new(),
        };
        Ok(self
            .definitions
            .property_for(&node.type_tag, &assigned, key))
    }

    pub(super) fn prepare_unset(
        &mut self,
        target: &EditTarget,
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedEdit> {
        let stale =
            || io::Error::other("This source property cannot be unset on the current revision.");
        let index = self.index.ok_or_else(stale)?;
        let key = target.kind.unset_declaration().ok_or_else(stale)?;
        if key != target.row_name
            || target.file != self.file
            || target.plugin != self.plugin.name
            || self
                .source_definition(index, key)?
                .is_none_or(|d| d.required)
        {
            return Err(stale());
        }
        let mut grants = self
            .property_grants()?
            .into_iter()
            .filter(|g| g.target == index && g.edit.key() == key);
        let mut grant = grants.next().ok_or_else(stale)?;
        if grants.next().is_some() {
            return Err(stale());
        }
        let unset = self
            .plugin
            .property_unsets(self.bytes, self.outline)
            .map_err(io::Error::other)?
            .remove(&(index, key.to_owned()))
            .ok_or_else(stale)?;
        let range = unset.removal;
        let value_range = &grant.edit.range;
        if value_range != &unset.value
            || self.bytes.get(value_range.clone()) != Some(target.original.as_bytes())
        {
            return Err(stale());
        }
        let mut bytes = self.bytes.to_vec();
        bytes.drain(range.clone());
        let next = self
            .plugin
            .outline(self.file, &bytes)
            .map_err(io::Error::other)?;
        let expected_displaced = displaced_paths(self.outline, &target.node, value_range);
        grant.edit.range = range.clone();
        let (node, displaced) = grant.verify_candidate(
            self,
            &next,
            &bytes,
            range.start..range.start,
            "",
            &BTreeMap::new(),
        )?;
        if displaced != expected_displaced {
            return Err(stale());
        }
        let rows = self
            .plugin
            .source_properties(&bytes, &next)
            .map_err(io::Error::other)?;
        self.check_source_calculations(&bytes, &next, &BTreeMap::new(), active)?;
        if property_value(&rows, node, key).is_some() || !active() {
            return Err(stale());
        }
        Ok(PreparedEdit {
            creation_rules: None,
            stored: None,
            deleted: None,
            remapped: Default::default(),
            bytes,
            path: target.node.clone(),
            displaced,
        })
    }

    pub(super) fn prepare_property(
        &mut self,
        path: &str,
        property: &str,
        value: &str,
        reviewed: Option<(&str, &dyn Fn() -> bool)>,
    ) -> io::Result<PreparedEdit> {
        let mut matches = self.property_grants()?.into_iter().filter(|grant| {
            Some(grant.target) == self.index
                && (grant.edit.local_name() == property || grant.edit.key() == property)
                && reviewed.is_none_or(|(saved, _)| grant.edit.key() == saved)
        });
        let Some(grant) = matches.next() else {
            if reviewed.is_some() {
                return Err(io::Error::other(
                    "The property declaration changed or is no longer permitted. Reopen it before editing.",
                ));
            }
            return Err(io::Error::other(format!(
                "set-property {property} is not permitted on {path}"
            )));
        };
        if matches.next().is_some() {
            return Err(io::Error::other(format!(
                "set-property {property} is ambiguous on {path}; specify its qualified declaration"
            )));
        }
        let key = grant.edit.key();
        if let Some(definition) = self.source_definition(grant.target, &key)? {
            validate_source_property(&definition, &key, value)?;
        }
        let (range, replacement) = self
            .plugin
            .prepare_property(self.bytes, grant.owner, &grant.edit.property, value)
            .map_err(io::Error::other)?;
        if range != grant.edit.range
            || self.bytes.get(range.clone()).is_none()
            || (self.bytes.len() - range.len()).saturating_add(replacement.len()) > MAX_SOURCE_BYTES
        {
            return Err(io::Error::other(
                "property edit exceeds its permitted source range",
            ));
        }
        let before = self
            .plugin
            .source_properties(self.bytes, self.outline)
            .map_err(io::Error::other)?;
        let current = property_value(&before, grant.target, &key).or_else(|| {
            (key == "system.root.name").then(|| self.outline.nodes[grant.target].name())
        });
        let checkbox =
            super::bundled_declaration(self.plugin, &key, "markdown", "checkbox.checked");
        let raw_content = grant.content.as_ref().is_some_and(|editor| {
            self.bytes[range.clone()] == *editor.initial.as_bytes()
                && replacement == value.as_bytes()
        });
        let matches = if let Some(editor) = &grant.content {
            if !editor.multiline && value.contains(['\n', '\r']) {
                return Err(io::Error::other(
                    "this source property requires one line of text",
                ));
            }
            // Encoded values must round-trip through the source property; raw values preserve the submitted bytes.
            raw_content || current == Some(editor.initial.as_str())
        } else if checkbox {
            marker::declared_boolean(&before, &key)
                && marker::checkbox(
                    self.bytes,
                    self.outline.nodes[grant.target].range.start,
                    range.clone(),
                    current,
                    &replacement,
                    value,
                )
        } else if super::bundled_declaration(self.plugin, &key, "rust", "generic.bound")
            && current.is_none()
        {
            range.is_empty()
                && replacement.strip_prefix(b": ").is_some_and(|text| {
                    text == value.as_bytes() || text.strip_suffix(b" ") == Some(value.as_bytes())
                })
        } else if let Some(token) = self.definitions.boolean_marker(&key) {
            marker::declared_boolean(&before, &key)
                && marker::matches_edit(
                    self.bytes,
                    range.clone(),
                    current,
                    &replacement,
                    value,
                    token,
                )
        } else {
            (key != "system.root.name" || replacement == value.as_bytes())
                && matches_property_edit(
                    &self.bytes[range.clone()],
                    current,
                    &replacement,
                    value.as_bytes(),
                )
        };
        if !matches {
            return Err(io::Error::other(
                "edit would change bytes outside the property value or its delimiter",
            ));
        }
        let inserted = range.start..range.start + replacement.len();
        let mut candidate = self.bytes.to_vec();
        candidate.splice(range.clone(), replacement);
        let outline = self
            .plugin
            .outline(self.file, &candidate)
            .map_err(io::Error::other)?;
        let remapped = if key == "system.root.name" {
            edit_structure::rename_paths(self.outline, &outline, grant.target)
        } else {
            BTreeMap::new()
        };
        let (index, mut displaced) =
            grant.verify_candidate(self, &outline, &candidate, inserted, value, &remapped)?;
        displaced.extend(remapped.keys().cloned());
        let rows = self
            .plugin
            .source_properties(&candidate, &outline)
            .map_err(io::Error::other)?;
        let written = property_value(&rows, index, &key)
            .or_else(|| (key == "system.root.name").then(|| outline.nodes[index].name()));
        if (!raw_content && written != Some(value))
            || (checkbox || self.definitions.boolean_marker(&key).is_some())
                && !marker::declared_boolean(&rows, &key)
        {
            return Err(io::Error::other(
                "edit did not produce the requested source property",
            ));
        }
        if reviewed.is_some_and(|(_, active)| !active()) {
            return Err(io::Error::other("Source edit cancelled"));
        }
        self.check_source_calculations(
            &candidate,
            &outline,
            &remapped,
            reviewed.map(|(_, active)| active).unwrap_or(&|| true),
        )?;
        let path = outline.nodes[index].path.clone();
        Ok(PreparedEdit {
            creation_rules: None,
            stored: None,
            deleted: None,
            remapped,
            bytes: candidate,
            path,
            displaced,
        })
    }
}

// A newly written EOF line break can become the separator outside the next editable value.
fn content_range_matches(bytes: &[u8], inserted: &Range<usize>, next: &Range<usize>) -> bool {
    next == inserted
        || next.start == inserted.start
            && inserted.end == bytes.len()
            && matches!(bytes.get(next.end..), Some(b"\n" | b"\r\n" | b"\r"))
}

fn matches_property_edit(
    original: &[u8],
    current: Option<&str>,
    replacement: &[u8],
    value: &[u8],
) -> bool {
    if let Some(current) = current {
        return original == current.as_bytes()
            && (replacement == value || replacement.strip_suffix(b" ") == Some(value));
    }
    // Missing values can introduce a separator or return arrow. Every other byte must come from the request.
    let payload = replacement.strip_prefix(b" -> ").unwrap_or(replacement);
    original.is_empty() && (payload == value || payload.strip_suffix(b" ") == Some(value))
}

fn validate_source_property(
    definition: &PropertyDefinition,
    key: &str,
    value: &str,
) -> io::Result<()> {
    if definition.required && value.is_empty() {
        return Err(io::Error::other(format!("{key} is required")));
    }
    let constrained = definition
        .kind()
        .is_some_and(|kind| kind != kind.unconfigured());
    if (constrained || definition.choices.allowed().is_some()) && definition.parse(value).is_none()
    {
        return Err(io::Error::other(format!(
            "{value:?} is not an allowed value of {key}"
        )));
    }
    Ok(())
}

pub(super) fn property_value<'a>(rows: &'a SourceRows, index: usize, key: &str) -> Option<&'a str> {
    rows.properties
        .get(&index)?
        .iter()
        .enumerate()
        .find(|(row, _)| {
            rows.declarations
                .get(&(index, *row))
                .is_some_and(|s| s == key)
        })
        .map(|(_, property)| property.value.as_str())
}

// A type may contain outlined declarations, such as a function inside a const expression.
fn displaced_paths(outline: &Outline, path: &str, span: &Range<usize>) -> BTreeSet<String> {
    let mut contained = BTreeSet::new();
    for node in &outline.nodes {
        if node
            .path
            .strip_prefix(path)
            .is_some_and(|s| s.starts_with('/'))
            && ((!node.range.is_empty()
                && span.start <= node.range.start
                && node.range.end <= span.end)
                || outline::parent_path(&node.path).is_some_and(|p| contained.contains(p)))
        {
            contained.insert(node.path.clone());
        }
    }
    contained
}

fn check_structure(
    before: &Outline,
    old: &[u8],
    removed: Range<usize>,
    after: &Outline,
    new: &[u8],
    added: Range<usize>,
    path: &str,
) -> io::Result<BTreeSet<String>> {
    let mut ancestors = std::collections::BTreeSet::new();
    let mut ancestor = Some(path);
    while let Some(node) = ancestor {
        ancestors.insert(node);
        ancestor = outline::parent_path(node);
    }
    let removed_paths = displaced_paths(before, path, &removed);
    let added_paths = displaced_paths(after, path, &added);
    let mut previous = before
        .nodes
        .iter()
        .filter(|n| !removed_paths.contains(&n.path));
    let mut current = after
        .nodes
        .iter()
        .filter(|n| !added_paths.contains(&n.path));
    loop {
        match (previous.next(), current.next()) {
            (None, None) => return Ok(removed_paths),
            (Some(a), Some(b))
                if a.path == b.path
                    && a.type_tag == b.type_tag
                    && (ancestors.contains(a.path.as_str())
                        || old.get(a.range.clone()) == new.get(b.range.clone())) => {}
            _ => {
                return Err(io::Error::other(
                    "property edit changed another outline node",
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rediscovery_can_exclude_only_one_final_line_break() {
        assert!(content_range_matches(b"x\ny\n", &(2..4), &(2..3)));
        assert!(content_range_matches(b"p\r\n", &(0..3), &(0..1)));
        assert!(content_range_matches(b"p\r", &(0..2), &(0..1)));
        assert!(!content_range_matches(b"p\nq", &(0..2), &(0..1)));
        assert!(!content_range_matches(b"p\n\n", &(0..3), &(0..1)));
        assert!(!content_range_matches(b"p!\n", &(0..3), &(0..1)));
        assert!(!content_range_matches(b"p\n", &(0..2), &(1..1)));
    }

    #[test]
    fn source_property_bounds_intersect_with_the_plugin_editor() -> Result<(), String> {
        use ardent_core::tags::ValueType;
        for (kind, accepted, rejected) in [
            (ValueType::Integer, "5", "6"),
            (ValueType::IntegerList, "[1,5]", "[1,6]"),
        ] {
            let maximum = kind.setting_fields()[1];
            let definition = PropertyDefinition::new(kind.with_setting(maximum, "5")?, false);
            assert!(validate_source_property(&definition, "demo.score", accepted).is_ok());
            assert!(validate_source_property(&definition, "demo.score", rejected).is_err());
        }
        let unconfigured = PropertyDefinition::new(ValueType::Integer, false);
        assert!(validate_source_property(&unconfigured, "demo.score", "plugin syntax").is_ok());
        Ok(())
    }

    #[test]
    fn missing_property_accepts_its_delimiter_but_no_other_tokens() {
        assert!(matches_property_edit(
            b"",
            None,
            b"pub(crate) ",
            b"pub(crate)"
        ));
        assert!(matches_property_edit(b"", None, b" -> u32", b"u32"));
        assert!(!matches_property_edit(b"", None, b"pub async ", b"pub"));
        assert!(!matches_property_edit(
            b"",
            None,
            b" -> u32 /* other */",
            b"u32"
        ));
        assert!(!matches_property_edit(b"old", None, b" -> u32", b"u32"));
        assert!(!matches_property_edit(
            b"u8",
            Some("u8"),
            b" -> u32",
            b"u32"
        ));
    }
}
