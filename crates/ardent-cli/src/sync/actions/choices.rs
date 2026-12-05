//! Bind each declared choice to the target and format signature observed under the project lock.
use std::collections::HashMap;
use std::io;

use ardent_core::actions::{ActionChoice, ActionParameter, AvailableActions, InspectedActions};
use ardent_core::tags::{ActionDeclaration, ActionVerb};

use super::{Project, Selection, views};

impl Project {
    pub(crate) fn agent_action_choices(
        &self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        self.select(path, None, Some(active))?
            .choices(self, path, active)
    }
}

impl Selection {
    pub(super) fn inspected(&mut self, path: &str) -> io::Result<InspectedActions> {
        let disabled = std::mem::take(&mut self.disabled_actions);
        let (supported, _) = self.collect_offers(path, None)?;
        Ok(InspectedActions {
            supported,
            disabled,
        })
    }

    pub(super) fn choices(
        mut self,
        project: &Project,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        let inspected = self.inspected(path)?;
        let conflicts = self.index.is_none().then(|| {
            project
                .browse_conflicts
                .read()
                .unwrap_or_else(|error| error.into_inner())
        });
        if let Some(conflicts) = conflicts.as_deref() {
            views::children::compose_document(
                self.tags.local_view(),
                &mut self.outline,
                &self.definitions,
                conflicts,
            )?;
        }
        let mut by_node = HashMap::<String, HashMap<(ActionVerb, String), ActionChoice>>::new();
        for choice in inspected.choices(path) {
            let key = (choice.declaration.verb, choice.declaration.target.clone());
            by_node
                .entry(choice.node_path.clone())
                .or_default()
                .insert(key, choice);
        }
        let mut choices = Vec::new();
        let assignments = self.tags.lookup(&self.file, &self.outline);
        for node in &self.outline.nodes {
            if !active() {
                return Err(io::Error::other("Action discovery cancelled"));
            }
            let supported = by_node.remove(&node.path);
            if node.path != path && supported.is_none() {
                continue;
            }
            let mut supported = supported.unwrap_or_default();
            // A stale assignment cannot grant an action or revoke an independent type grant.
            let tags = assignments
                .assigned(node, &self.bytes, &self.definitions, conflicts.as_deref())
                .unwrap_or_default();
            for declaration in self
                .definitions
                .action_declarations(&node.type_tag, &tags)
                .map_err(io::Error::other)?
            {
                if let Some(mut choice) =
                    supported.remove(&(declaration.verb, declaration.target.clone()))
                {
                    choice.declaration = declaration;
                    choices.push(choice);
                } else if node.path == path
                    && let Some(choice) = unavailable(path, declaration)
                {
                    choices.push(choice);
                }
            }
        }
        Ok((inspected.into_available(path), choices))
    }
}

fn unavailable(path: &str, declaration: ActionDeclaration) -> Option<ActionChoice> {
    let target = &declaration.target;
    let arguments = match declaration.verb {
        ActionVerb::SetProperty => vec![
            ActionParameter::required("property", Some(target.rsplit('.').next()?.to_owned())),
            ActionParameter::required("value", None),
        ],
        ActionVerb::CreateNode => vec![ActionParameter::required(
            "child-type",
            Some(target.clone()),
        )],
        _ => return None,
    };
    Some(ActionChoice {
        node_path: path.to_owned(),
        declaration,
        enabled: false,
        arguments,
    })
}
