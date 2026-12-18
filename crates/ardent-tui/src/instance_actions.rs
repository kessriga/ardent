//! Effective action signatures for the document revision displayed in the property viewer.

#[cfg(test)]
mod projection_tests;

use ardent_execution::Job;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::{Arc, Weak};

use ardent_core::actions::{ActionParameter, AvailableActions, InspectedActions};
use ardent_core::tags::{ActionDeclaration, ActionVerb};

use crate::{Browser, Document, Page, PropertyList, Screen};

pub(crate) struct InspectorAction {
    pub(crate) declaration: Option<ActionDeclaration>,
    pub(crate) key: String,
    pub(crate) node_path: String,
    pub(crate) enabled: bool,
    pub(crate) can_change_enabled: bool,
    pub(crate) supported: bool,
    pub(crate) rejection: Option<String>,
    pub(crate) contributors: Vec<String>,
    pub(crate) label: String,
    pub(crate) arguments: Vec<ActionParameter>,
}

impl InspectorAction {
    pub(crate) fn explain(target: &str, actions: AvailableActions) -> Vec<Self> {
        let snapshot = InspectedActions {
            supported: actions,
            disabled: BTreeMap::new(),
        };
        let mut entries: Vec<_> = snapshot
            .choices(target)
            .into_iter()
            .map(|choice| {
                let verb = if choice.declaration.verb == ActionVerb::CreateNode {
                    "create-node"
                } else {
                    "set-property"
                };
                Self::offer(
                    target,
                    &choice.node_path,
                    format!("{verb} {}", choice.declaration.target),
                    choice.arguments,
                )
            })
            .collect();
        let actions = snapshot.supported;
        for offer in actions.workspace {
            let mut action = Self::offer(
                target,
                &offer.node_path,
                offer.id.to_string(),
                offer.arguments,
            );
            action.enabled = offer.enabled;
            action.supported = offer.enabled;
            action.can_change_enabled &= offer.enabled;
            entries.push(action);
        }
        if !actions.moves.is_empty() {
            entries.push(Self::offer(target, target, "move-node".into(), Vec::new()));
        }
        if let Some(path) = actions.delete {
            entries.push(Self::offer(target, &path, "delete-node".into(), Vec::new()));
        }
        entries
    }

    fn offer(target: &str, path: &str, key: String, arguments: Vec<ActionParameter>) -> Self {
        let mut label = action_name(&key);
        if path != target {
            let relative = path
                .strip_prefix(target)
                .filter(|suffix| suffix.starts_with(['/', '#']))
                .unwrap_or(path);
            label.push_str(" on ");
            label.push_str(relative);
        }
        Self {
            declaration: None,
            key,
            label,
            arguments,
            enabled: true,
            supported: true,
            rejection: None,
            can_change_enabled: path == target,
            contributors: Vec::new(),
            node_path: path.into(),
        }
    }

    fn unavailable(path: &str, key: String, overridden: bool) -> Self {
        Self {
            declaration: None,
            label: action_name(&key),
            key,
            arguments: Vec::new(),
            supported: false,
            rejection: None,
            enabled: false,
            can_change_enabled: overridden,
            contributors: Vec::new(),
            node_path: path.into(),
        }
    }
}

fn action_name(key: &str) -> String {
    key.strip_prefix("set-property ")
        .and_then(|property| property.rsplit_once('.'))
        .map_or_else(
            || key.to_owned(),
            |(_, local)| format!("set-property {local}"),
        )
}

pub(crate) enum InstanceActions<'a> {
    Loading(Option<&'a [InspectorAction]>),
    Failed,
    Ready(&'a [InspectorAction]),
}

#[derive(Default)]
pub(super) struct Cache {
    entries: BTreeMap<String, Vec<InspectorAction>>,
    failures: BTreeMap<String, String>,
    previous: BTreeMap<String, Vec<InspectorAction>>,
    lifetime: Arc<()>,
}

impl Page {
    pub(crate) fn instance_actions(&self, node: usize) -> InstanceActions<'_> {
        let path = &self.document.outline.nodes[node].path;
        if crate::settings::is_group(path) {
            return InstanceActions::Ready(&[]);
        }
        self.inspected_actions.get(path)
    }

    pub(crate) fn action_restriction_ready(&self, path: &str) -> bool {
        crate::settings::is_group(path)
            || matches!(self.inspected_actions.get(path), InstanceActions::Ready(_))
    }

    fn next_action_subject(&self) -> Option<usize> {
        if self.document.is_declaration_catalog() {
            return None;
        }
        let selected = self.tree.selected;
        if matches!(self.instance_actions(selected), InstanceActions::Loading(_)) {
            return Some(selected);
        }
        let cursor = self.cursor.as_ref()?;
        cursor
            .folds
            .opened_action_children()
            .chain(cursor.inspections.iter().flat_map(|entry| {
                entry
                    .node_path()
                    .into_iter()
                    .chain(entry.folds.opened_action_children())
            }))
            .find_map(|path| {
                if !crate::settings::is_group(path)
                    && matches!(
                        self.inspected_actions.get(path),
                        InstanceActions::Loading(_)
                    )
                {
                    self.document
                        .outline
                        .nodes
                        .iter()
                        .position(|node| node.path == path)
                } else {
                    None
                }
            })
    }
}

impl Cache {
    pub(super) fn retry_failures(&mut self) {
        self.failures.clear();
    }

    pub(super) fn restore_display(&mut self, old: &mut Self, document: &Document) {
        old.previous.append(&mut old.entries);
        if old.previous.is_empty() {
            return;
        }
        for node in &document.outline.nodes {
            if let Some(actions) = old.previous.remove(&node.path) {
                self.previous.insert(node.path.clone(), actions);
            }
        }
    }

    pub(super) fn diagnostics(&self, path: &str) -> impl Iterator<Item = &str> {
        self.failures
            .get(path)
            .map(String::as_str)
            .into_iter()
            .chain(
                self.entries
                    .get(path)
                    .into_iter()
                    .flatten()
                    .filter_map(|action| action.rejection.as_deref()),
            )
    }

    fn get(&self, path: &str) -> InstanceActions<'_> {
        if let Some(actions) = self.entries.get(path) {
            return InstanceActions::Ready(actions);
        }
        if self.failures.contains_key(path) {
            InstanceActions::Failed
        } else {
            InstanceActions::Loading(self.previous.get(path).map(Vec::as_slice))
        }
    }
}

fn describe_instance(
    doc: &Document,
    node: usize,
    mut snapshot: InspectedActions,
) -> Vec<InspectorAction> {
    let selected = &doc.outline.nodes[node];
    let path = &selected.path;
    let blocked = std::mem::take(&mut snapshot.supported.blocked);
    let rejected = std::mem::take(&mut snapshot.supported.rejected_creations);
    let mut own = BTreeMap::new();
    let mut descendants = Vec::new();
    for mut action in InspectorAction::explain(path, snapshot.supported) {
        action.contributors = vec![selected.type_tag.clone()];
        let overridden = snapshot
            .disabled
            .get(&action.node_path)
            .is_some_and(|keys| keys.contains(&action.key));
        action.enabled &= !overridden;
        action.can_change_enabled |= overridden && action.node_path == *path;
        if action.node_path == *path {
            own.insert(action.key.clone(), action);
        } else {
            descendants.push(action);
        }
    }

    let mut overrides = snapshot.disabled.remove(path).unwrap_or_default();
    let mut rows = Vec::new();
    for (contributors, key, declaration) in inherited_grants(doc, node) {
        let overridden = overrides.remove(&key);
        let mut action = own
            .remove(&key)
            .unwrap_or_else(|| InspectorAction::unavailable(path, key, overridden));
        if declaration.verb == ActionVerb::AddProperty {
            action.supported = !doc.node_is_final(node);
            action.enabled = action.supported;
            action.can_change_enabled = false;
        }
        if declaration.verb == ActionVerb::CreateNode {
            action.rejection = rejected
                .get(&declaration.target)
                .map(|reason| format!("{path}: create-node {}: {reason}", declaration.target));
        }
        action.declaration = Some(declaration);
        action.contributors = contributors;
        rows.push(action);
    }
    for key in overrides {
        let mut action = own
            .remove(&key)
            .unwrap_or_else(|| InspectorAction::unavailable(path, key, true));
        action.contributors = vec![selected.type_tag.clone()];
        rows.push(action);
    }
    attach_descendant_grants(doc, &mut descendants);
    rows.extend(own.into_values());
    rows.extend(descendants);
    for action in &mut rows {
        if let Some(reasons) = blocked.get(&action.node_path) {
            if let Some(reason) = reasons.get(&action.key) {
                action.rejection = Some(reason.clone());
                action.enabled = false;
                action.can_change_enabled = false;
            } else if action.key == "move-node" {
                let placements: Vec<_> = reasons
                    .iter()
                    .filter(|(key, _)| key.starts_with("move-node "))
                    .map(|(key, reason)| format!("{key} — {reason}"))
                    .collect();
                if !placements.is_empty() {
                    action.rejection = Some(placements.join(
                        "
",
                    ));
                    action.can_change_enabled &= action.supported;
                }
            }
        }
        if let Some(key) = action.key.strip_prefix("set-property ")
            && let Some(value) = action.arguments.get_mut(1)
        {
            value.resolve_property(key, &doc.tag_definitions);
        }
    }
    rows
}

fn attach_descendant_grants(doc: &Document, descendants: &mut [InspectorAction]) {
    if descendants.is_empty() {
        return;
    }
    let mut targets: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for action in descendants {
        targets
            .entry(action.node_path.clone())
            .or_default()
            .push(action);
    }
    for (index, descendant) in doc.outline.nodes.iter().enumerate() {
        if let Some(actions) = targets.remove(&descendant.path) {
            let mut grants: BTreeMap<_, _> = inherited_grants(doc, index)
                .into_iter()
                .map(|(_, key, declaration)| (key, declaration))
                .collect();
            for action in actions {
                action.declaration = grants.remove(&action.key);
            }
        }
    }
}

/// A choice may appear under several contributing tags but only once in each effective list.
fn inherited_grants(doc: &Document, node: usize) -> Vec<(Vec<String>, String, ActionDeclaration)> {
    let type_tag = &doc.outline.nodes[node].type_tag;
    let routes = std::iter::once(type_tag).chain(doc.tags.get(&node).into_iter().flatten());
    let mut rows: Vec<(Vec<String>, String, ActionDeclaration)> = Vec::new();
    let mut indices = HashMap::<_, usize>::new();
    for tag in routes {
        let Some(metadata) = doc.tag_definitions.inspect_tag(tag) else {
            continue;
        };
        for grant in metadata.actions {
            let identity = (grant.verb, grant.target.clone());
            if let Some(index) = indices.get(&identity) {
                let (contributors, _, existing) = &mut rows[*index];
                // The primary type already contributes the built-in grants.
                if grant.granted_by.iter().any(|owner| {
                    !matches!(owner.as_str(), "system.root" | "system.node" | "system.tag")
                }) && !contributors.contains(tag)
                {
                    contributors.push(tag.to_owned());
                }
                let origins = &mut existing.granted_by;
                for owner in grant.granted_by {
                    if !origins.contains(&owner) {
                        origins.push(owner);
                    }
                }
            } else {
                indices.insert(identity, rows.len());
                let key = match grant.verb {
                    ActionVerb::UnsetValue => "unset-value".into(),
                    ActionVerb::RestoreValue => "restore-value".into(),
                    ActionVerb::DeleteProperty => "delete-property".into(),
                    ActionVerb::AppendListItem => "append-list-item".into(),
                    ActionVerb::AddProperty => "add-property".into(),
                    ActionVerb::Workspace => grant.target.clone(),
                    ActionVerb::MoveNode => "move-node".into(),
                    ActionVerb::DeleteNode => "delete-node".into(),
                    ActionVerb::SetProperty => format!("set-property {}", grant.target),
                    ActionVerb::CreateNode => format!("create-node {}", grant.target),
                };
                rows.push((vec![tag.to_owned()], key, grant));
            }
        }
    }
    rows
}

pub(super) struct Discovery {
    node: usize,
    page: Weak<()>,
    result: Job<io::Result<InspectedActions>>,
}

impl Discovery {
    fn start(
        page: &Page,
        node: usize,
        inspect: impl FnOnce(&str, &str, &dyn Fn() -> bool) -> io::Result<InspectedActions>
        + Send
        + 'static,
    ) -> io::Result<Self> {
        let path = page.document.outline.nodes[node].path.clone();
        let revision = page.document.action_revision.clone();
        let lifetime = Arc::downgrade(&page.inspected_actions.lifetime);
        let result = ardent_execution::spawn(move || {
            inspect(&path, &revision, &|| lifetime.strong_count() > 0)
        })?;
        Ok(Self {
            node,
            page: Arc::downgrade(&page.inspected_actions.lifetime),
            result,
        })
    }

    fn finish(self, page: &mut Page) -> bool {
        if !self
            .page
            .ptr_eq(&Arc::downgrade(&page.inspected_actions.lifetime))
        {
            return false;
        }
        let result = self
            .result
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("Action discovery stopped")));
        let path = page.document.outline.nodes[self.node].path.clone();
        page.inspected_actions.previous.remove(&path);
        match result {
            Ok(available) => {
                let mut actions = describe_instance(&page.document, self.node, available);
                if page.source_only {
                    actions.retain_mut(|action| {
                        action.can_change_enabled = false;
                        action
                            .declaration
                            .as_ref()
                            .is_some_and(|grant| grant.verb == ActionVerb::SetProperty)
                    });
                }
                page.inspected_actions.entries.insert(path, actions);
            }
            Err(error) => {
                page.inspected_actions
                    .failures
                    .insert(path.clone(), format!("{path}: {error}"));
            }
        }
        page.restore_instance_action_cursor();
        true
    }
}

impl Browser {
    pub(super) fn poll_instance_actions(&mut self) -> bool {
        let visible = self.property_cursor().is_some_and(|cursor| {
            cursor.list == PropertyList::Modal
                && (cursor.inspections.is_empty()
                    || cursor.folds.instance_action_selected()
                    || cursor
                        .inspections
                        .iter()
                        .any(|entry| entry.node_path().is_some()))
        });
        let Some(Screen::Outline(page)) = self.opened.as_mut().map(|file| &mut file.screen) else {
            return false;
        };
        if let Some(worker) = self
            .inspector_worker
            .take_if(|job| job.result.is_finished())
            && worker.finish(page)
        {
            return true;
        }
        if !visible {
            return false;
        }
        if self.inspector_worker.is_some() {
            return false;
        }
        let Some(node) = page.next_action_subject() else {
            return false;
        };
        let path = &page.document.outline.nodes[node].path;
        let worker = if let Some(inspect) = self.inspect_source.clone() {
            Discovery::start(page, node, move |path, revision, _| {
                Ok(InspectedActions {
                    supported: inspect(path, revision)?,
                    disabled: BTreeMap::new(),
                })
            })
        } else if let Some(host) = self.actions.clone() {
            Discovery::start(page, node, move |path, revision, active| {
                ardent_execution::acquire(&*host)?.inspect_actions(path, revision, active)
            })
        } else {
            page.inspected_actions.previous.remove(path);
            let snapshot = InspectedActions {
                supported: AvailableActions::default(),
                disabled: BTreeMap::new(),
            };
            let actions = describe_instance(&page.document, node, snapshot);
            page.inspected_actions.entries.insert(path.clone(), actions);
            page.restore_instance_action_cursor();
            return true;
        };
        match worker {
            Ok(worker) => {
                self.inspector_worker = Some(worker);
                false
            }
            Err(error) => {
                page.inspected_actions
                    .failures
                    .insert(path.clone(), format!("{path}: {error}"));
                page.restore_instance_action_cursor();
                true
            }
        }
    }
}

#[cfg(test)]
mod editor_tests;
