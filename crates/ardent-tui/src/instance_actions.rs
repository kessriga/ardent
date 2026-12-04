//! Effective action signatures for the document revision displayed in the property viewer.

#[cfg(test)]
mod projection_tests;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::{Arc, Mutex, Weak};
use std::thread::{self, JoinHandle};

use ardent_core::actions::{ArgumentEditor, AvailableActions, InspectedActions, SourceActions};
use ardent_core::tags::{ActionDeclaration, ActionVerb};

use crate::{Browser, Document, Page, PropertyList, Screen};

pub(crate) struct InspectorAction {
    pub(crate) declaration: Option<ActionDeclaration>,
    pub(crate) key: String,
    pub(crate) node_path: String,
    pub(crate) enabled: bool,
    pub(crate) can_change_enabled: bool,
    pub(crate) supported: bool,
    pub(crate) owner: String,
    pub(crate) label: String,
    pub(crate) signature: Signature,
}

#[derive(Default)]
pub(crate) struct Signature {
    pub(crate) bound_target: Option<String>,
    pub(crate) arguments: Vec<String>,
    pub(crate) editor: Option<ArgumentEditor>,
}

impl Signature {
    pub(crate) fn lines(&self) -> impl Iterator<Item = Cow<'_, str>> {
        self.bound_target
            .iter()
            .chain(&self.arguments)
            .map(|line| Cow::Borrowed(line.as_str()))
            .chain(
                self.editor
                    .map(|editor| Cow::Owned(format!("editor: {}", editor.as_str()))),
            )
    }
}

impl InspectorAction {
    pub(crate) fn explain(target: &str, actions: AvailableActions) -> Vec<Self> {
        let mut entries = Vec::new();
        for action in actions.create {
            let mut arguments = Vec::new();
            for arg in action.arguments {
                let required = if arg.required { "required" } else { "optional" };
                let constraint = arg.constraint.map(|c| format!(": {c}")).unwrap_or_default();
                arguments.push(format!("{} ({required} text){constraint}", arg.name));
            }
            entries.push(Self::offer(
                target,
                target,
                format!("create-node {}", action.child_type),
                Signature {
                    bound_target: Some(format!(
                        "child_type (required text): {}",
                        action.child_type
                    )),
                    arguments,
                    editor: None,
                },
            ));
        }
        for action in actions.set_property {
            entries.push(Self::offer(
                target,
                &action.node_path,
                format!("set-property {}", action.declaration),
                Signature {
                    bound_target: Some(format!("property (required text): {}", action.property)),
                    arguments: vec![format!("value (required text): {}", action.constraint)],
                    editor: None,
                },
            ));
        }
        for action in actions.node_edits {
            entries.push(Self::offer(
                target,
                &action.node_path,
                action.action.as_str().into(),
                Signature {
                    bound_target: None,
                    arguments: vec!["value (required text)".into()],
                    editor: Some(action.editor),
                },
            ));
        }
        if let Some(path) = actions.delete {
            entries.push(Self::offer(
                target,
                &path,
                "delete-node".into(),
                Signature {
                    bound_target: Some("scope: selected node and all its descendants".into()),
                    ..Default::default()
                },
            ));
        }
        entries
    }

    fn offer(target: &str, path: &str, key: String, signature: Signature) -> Self {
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
            signature,
            enabled: true,
            supported: true,
            can_change_enabled: path == target,
            owner: String::new(),
            node_path: path.into(),
        }
    }

    fn unavailable(path: &str, key: String, overridden: bool) -> Self {
        Self {
            declaration: None,
            label: action_name(&key),
            key,
            signature: Signature::default(),
            supported: false,
            enabled: false,
            can_change_enabled: overridden,
            owner: String::new(),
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
    Loading,
    Failed(&'a str),
    Ready(&'a [InspectorAction]),
}

#[derive(Default)]
pub(super) struct Cache {
    entries: BTreeMap<String, Vec<InspectorAction>>,
    failures: BTreeMap<String, String>,
    lifetime: Arc<()>,
}

impl Page {
    pub(crate) fn instance_actions(&self, node: usize) -> InstanceActions<'_> {
        self.inspected_actions
            .get(&self.document.outline.nodes[node].path)
    }

    fn next_action_subject(&self) -> Option<usize> {
        let selected = self.tree.selected;
        if matches!(self.instance_actions(selected), InstanceActions::Loading) {
            return Some(selected);
        }
        self.cursor
            .as_ref()?
            .folds
            .opened_action_children()
            .find_map(|path| {
                if matches!(self.inspected_actions.get(path), InstanceActions::Loading) {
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
    fn get(&self, path: &str) -> InstanceActions<'_> {
        if let Some(actions) = self.entries.get(path) {
            return InstanceActions::Ready(actions);
        }
        match self.failures.get(path) {
            Some(error) => InstanceActions::Failed(error),
            None => InstanceActions::Loading,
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
    let mut own = BTreeMap::new();
    let mut descendants = Vec::new();
    for mut action in InspectorAction::explain(path, snapshot.supported) {
        action.owner.clone_from(&selected.type_tag);
        action.enabled = snapshot
            .disabled
            .get(&action.node_path)
            .is_none_or(|keys| !keys.contains(&action.key));
        if action.node_path == *path {
            own.insert(action.key.clone(), action);
        } else if action.enabled {
            descendants.push(action);
        }
    }

    let mut overrides = snapshot.disabled.remove(path).unwrap_or_default();
    let mut rows = Vec::new();
    for (owner, key, declaration) in inherited_grants(doc, node) {
        let mut action = if let Some(key) = key {
            let overridden = overrides.remove(&key);
            own.remove(&key)
                .unwrap_or_else(|| InspectorAction::unavailable(path, key, overridden))
        } else {
            let mut action = InspectorAction::unavailable(path, "set-contents".into(), false);
            action.label = format!("set-contents (#{})", declaration.target);
            action
        };
        action.declaration = Some(declaration);
        action.owner = owner;
        rows.push(action);
    }
    for key in overrides {
        let mut action = own
            .remove(&key)
            .unwrap_or_else(|| InspectorAction::unavailable(path, key, true));
        action.owner.clone_from(&selected.type_tag);
        rows.push(action);
    }
    attach_descendant_grants(doc, &mut descendants);
    rows.extend(own.into_values());
    rows.extend(descendants);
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
                .filter_map(|(_, key, declaration)| Some((key?, declaration)))
                .collect();
            for action in actions {
                action.declaration = grants.remove(&action.key);
            }
        }
    }
}

/// Keep the first contribution group and every distinct grantor of the same action.
fn inherited_grants(
    doc: &Document,
    node: usize,
) -> Vec<(String, Option<String>, ActionDeclaration)> {
    let type_tag = &doc.outline.nodes[node].type_tag;
    let edit_owner = doc
        .tag_definitions
        .edit_action_source(type_tag)
        .map(|(owner, _)| owner);
    let routes = std::iter::once(type_tag).chain(
        doc.tags
            .get(&node)
            .into_iter()
            .flatten()
            .map(|(tag, _)| tag),
    );
    let mut rows: Vec<(String, Option<String>, ActionDeclaration)> = Vec::new();
    let mut indices = HashMap::<_, usize>::new();
    for tag in routes {
        let Some(metadata) = doc.tag_definitions.inspect_tag(tag) else {
            continue;
        };
        for grant in metadata.actions {
            let identity = (grant.verb, grant.target.clone());
            if let Some(index) = indices.get(&identity) {
                let origins = &mut rows[*index].2.granted_by;
                for owner in grant.granted_by {
                    if !origins.contains(&owner) {
                        origins.push(owner);
                    }
                }
            } else {
                indices.insert(identity, rows.len());
                let key = match grant.verb {
                    ActionVerb::DeleteNode => Some("delete-node".into()),
                    ActionVerb::SetProperty => Some(format!("set-property {}", grant.target)),
                    ActionVerb::CreateNode => Some(format!("create-node {}", grant.target)),
                    ActionVerb::SetContents => {
                        (edit_owner == Some(grant.target.as_str())).then(|| "set-contents".into())
                    }
                };
                rows.push((tag.to_owned(), key, grant));
            }
        }
    }
    rows
}

pub(super) struct Discovery {
    node: usize,
    page: Weak<()>,
    result: JoinHandle<io::Result<InspectedActions>>,
}

impl Discovery {
    fn start(
        page: &Page,
        node: usize,
        host: Arc<Mutex<dyn SourceActions + Send>>,
    ) -> io::Result<Self> {
        let path = page.document.outline.nodes[node].path.clone();
        let revision = page.document.action_revision.clone();
        let lifetime = Arc::downgrade(&page.inspected_actions.lifetime);
        let result = thread::Builder::new()
            .name("inspect-actions".into())
            .spawn(move || {
                host.lock()
                    .map_err(|_| io::Error::other("Source actions unavailable"))?
                    .inspect_actions(&path, &revision, &|| lifetime.strong_count() > 0)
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
        match result {
            Ok(available) => {
                let actions = describe_instance(&page.document, self.node, available);
                page.inspected_actions.entries.insert(path, actions);
            }
            Err(error) => {
                page.inspected_actions
                    .failures
                    .insert(path, error.to_string());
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
                && (cursor.inspections.is_empty() || cursor.folds.instance_action_selected())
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
            page.inspected_actions.failures.clear();
            return false;
        }
        if self.inspector_worker.is_some() {
            return false;
        }
        let Some(node) = page.next_action_subject() else {
            return false;
        };
        let path = &page.document.outline.nodes[node].path;
        let Some(host) = self.actions.clone() else {
            let snapshot = InspectedActions {
                supported: AvailableActions::default(),
                disabled: BTreeMap::new(),
            };
            let actions = describe_instance(&page.document, node, snapshot);
            page.inspected_actions.entries.insert(path.clone(), actions);
            page.restore_instance_action_cursor();
            return true;
        };
        match Discovery::start(page, node, host) {
            Ok(worker) => {
                self.inspector_worker = Some(worker);
                false
            }
            Err(error) => {
                page.inspected_actions
                    .failures
                    .insert(path.clone(), error.to_string());
                page.restore_instance_action_cursor();
                true
            }
        }
    }
}

#[cfg(test)]
mod editor_tests;
