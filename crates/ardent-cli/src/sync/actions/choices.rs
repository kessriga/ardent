//! Bind each declared choice to the target and format signature observed under the project lock.
use std::collections::HashMap;
use std::io;

use ardent_core::actions::{ActionChoice, ActionParameter, AvailableActions, InspectedActions};
use ardent_core::tags::{ActionDeclaration, ActionVerb};

use super::{Project, Selection};

impl Project {
    pub(crate) fn agent_action_choices(
        &self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        self.inspect(
            path,
            None,
            Some(active),
            super::try_project_lock,
            |selection| selection.choices(path, active),
        )
    }
}

impl Selection {
    pub(super) fn inspected(
        &mut self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<InspectedActions> {
        let disabled = std::mem::take(&mut self.disabled_actions);
        let supported = self.collect_offers(path, active)?;
        Ok(InspectedActions {
            supported,
            disabled,
        })
    }

    pub(super) fn choices(
        &mut self,
        path: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        let inspected = self.inspected(path, active)?;
        let mut by_node = HashMap::<String, HashMap<(ActionVerb, String), ActionChoice>>::new();
        for choice in inspected.choices(path) {
            let key = (choice.declaration.verb, choice.declaration.target.clone());
            by_node
                .entry(choice.node_path.clone())
                .or_default()
                .insert(key, choice);
        }
        let mut choices = Vec::new();
        let outline = self.tag_outline();
        let assignments = self.tags.lookup(&self.file, outline);
        for node in &outline.nodes {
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
                .assigned(node, &self.bytes, &self.definitions)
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
        for choice in &mut choices {
            if choice.declaration.verb == ActionVerb::SetProperty
                && let Some(value) = choice.arguments.get_mut(1)
            {
                value.resolve_property(&choice.declaration.target, &self.definitions);
            }
        }
        Ok((inspected.into_available(path), choices))
    }
}

fn unavailable(path: &str, declaration: ActionDeclaration) -> Option<ActionChoice> {
    let mut arguments = vec![ActionParameter::selector(
        declaration.verb,
        [declaration.target.clone()],
    )?];
    if declaration.verb == ActionVerb::SetProperty {
        arguments.push(ActionParameter::property_value(None));
    }
    Some(ActionChoice {
        node_path: path.to_owned(),
        declaration,
        enabled: false,
        arguments,
    })
}
