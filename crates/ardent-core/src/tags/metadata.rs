//! Effective tag declarations used for outline presentation and property inspection.

use std::collections::BTreeMap;
use std::ops::Range;

use indexmap::{IndexMap, IndexSet};

use super::{ActionVerb, AssignmentError, FormatTag, NODE, ROOT, TAG, TagDefinitions};
use crate::actions::{ArgumentEditor, NodeEditDeclaration, PrimaryAction};
use crate::theme::Rgb;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationSource {
    Core,
    Format,
    Project,
}

/// Effective empty-node visibility and the tag supplying it, before per-node overrides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowWhenEmpty<'a> {
    pub value: bool,
    pub owner: &'a str,
    pub source: DeclarationSource,
}

/// A source action granted by the inspected tag or its contributing tags.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionDeclaration {
    pub verb: ActionVerb,
    pub target: String,
    pub granted_by: Vec<String>,
}

/// The definition inspected when a reader follows a tag value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagMetadata {
    /// The structural type of the definition itself. The root has no type.
    pub type_tag: Option<String>,
    /// Tag references declared on this definition, including optional applications, in declaration order.
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub color: Option<Rgb>,
    pub is_final: bool,
    pub show_when_empty: bool,
    pub edit_action: Option<NodeEditDeclaration>,
    pub children: Vec<String>,
    pub actions: Vec<ActionDeclaration>,
    /// Qualified property declarations in inheritance order.
    pub properties: Vec<String>,
}

impl TagDefinitions {
    /// Intrinsic values supplied by the prototype when an entity has no more specific binding.
    pub fn prototype_value(&self, type_tag: &str, key: &str) -> Option<String> {
        match key {
            "tag.final" => Some(self.is_final(type_tag).to_string()),
            "node.edit-action" => self.edit_action(type_tag).map(|edit| match edit.action {
                PrimaryAction::SetProperty(key) => format!("@set-property {key}"),
                PrimaryAction::SetContents => "@set-contents".into(),
            }),
            "root.show-when-empty" => Some(self.show_when_empty(type_tag).to_string()),
            _ => None,
        }
    }

    pub fn tag_color(&self, id: &str) -> Option<Rgb> {
        self.custom.get(id).map(|tag| tag.color)
    }

    pub fn has_required_tag_applications(&self) -> bool {
        self.custom
            .keys()
            .chain(self.formats.keys())
            .chain(self.extensions.keys())
            .any(|owner| self.instance_tags(owner).next().is_some())
    }

    fn instance_tags<'a>(&'a self, owner: &'a str) -> impl Iterator<Item = (&'a str, Rgb)> {
        let local = self
            .declaration(owner)
            .into_iter()
            .flat_map(|(tags, _)| tags)
            .filter(|r| matches!(r, super::TagReference::Application(_)));
        local
            .chain(
                self.extensions
                    .get(owner)
                    .into_iter()
                    .flat_map(|ext| &ext.tags),
            )
            .filter(|r| r.contributes())
            .filter_map(|r| self.tag_color(r.id()).map(|color| (r.id(), color)))
    }

    /// Additional custom tags this type or authored tag applies to its instances, including inherited requirements.
    pub fn required_tags(&self, owner: &str) -> Result<Vec<(String, Rgb)>, AssignmentError> {
        let mut tags = IndexMap::new();
        if self.contains_tag(owner) {
            self.visit_prototypes(std::iter::once(owner), |id| {
                tags.extend(
                    self.instance_tags(id)
                        .map(|(id, color)| (id.to_owned(), color)),
                );
            })?;
        }
        Ok(tags.into_iter().collect())
    }

    /// The displayed owner in a qualified member name, including a shortened dotted tag ID.
    pub fn property_owner_color(
        &self,
        key: &str,
        display_name: &str,
    ) -> Option<(Range<usize>, Rgb)> {
        let (owner, _) = key.rsplit_once('.')?;
        let color = self.tag_color(owner)?;
        self.project_property_source(key)?;
        let prefix = key.strip_suffix(display_name)?;
        if !prefix.is_empty() && !prefix.ends_with('.') {
            return None;
        }
        let (displayed_owner, _) = display_name.rsplit_once('.')?;
        Some((0..displayed_owner.len(), color))
    }

    /// Include the opened component's declarations alongside those already resolved for the project.
    pub fn extend_format_metadata(&mut self, formats: BTreeMap<String, FormatTag>) {
        self.deferred_tags.retain(|id| !formats.contains_key(id));
        self.formats.extend(formats);
    }

    /// Reuse the resolved format declarations when comparing project config revisions during a save.
    pub fn use_format_metadata(&mut self, resolved: &Self) {
        self.formats.clone_from(&resolved.formats);
        self.deferred_tags.clone_from(&resolved.deferred_tags);
    }

    /// Primary source edit from the node type and its contributing tags. Per-node discovery verifies applicability.
    pub fn edit_action(&self, type_tag: &str) -> Option<NodeEditDeclaration> {
        self.edit_action_source(type_tag).map(|(_, action)| action)
    }

    /// The tag whose primary edit applies to instances of this type.
    pub fn edit_action_source(&self, type_tag: &str) -> Option<(&str, NodeEditDeclaration)> {
        let mut action = None;
        self.visit_prototypes(std::iter::once(type_tag), |id| {
            if id == NODE {
                action = Some((
                    NODE,
                    NodeEditDeclaration {
                        action: PrimaryAction::SetProperty("root.name".into()),
                        editor: ArgumentEditor::SingleLine,
                    },
                ));
            } else if let Some((owner, tag)) = self.formats.get_key_value(id)
                && let Some(declaration) = &tag.edit_action
            {
                action = Some((owner.as_str(), declaration.clone()));
            }
        })
        .ok()?;
        action
    }

    /// The visibility of an empty node of this type before per-node overrides.
    pub fn show_when_empty(&self, type_tag: &str) -> bool {
        self.show_when_empty_source(type_tag).value
    }

    pub fn show_when_empty_source<'a>(&'a self, type_tag: &'a str) -> ShowWhenEmpty<'a> {
        let local = |owner: &'a str| {
            let project = self
                .extensions
                .get(owner)
                .and_then(|tag| tag.show_when_empty)
                .or_else(|| self.custom.get(owner).and_then(|tag| tag.show_when_empty));
            if let Some(value) = project {
                return Some(ShowWhenEmpty {
                    value,
                    owner,
                    source: DeclarationSource::Project,
                });
            }
            self.formats
                .get(owner)?
                .show_when_empty
                .map(|value| ShowWhenEmpty {
                    value,
                    owner,
                    source: DeclarationSource::Format,
                })
        };
        if let Some(value) = local(type_tag) {
            return value;
        }
        let mut effective = local(ROOT).unwrap_or(ShowWhenEmpty {
            value: true,
            owner: ROOT,
            source: DeclarationSource::Core,
        });
        let _ = self.visit_prototypes(std::iter::once(type_tag), |id| {
            if let Some(value) = local(id) {
                effective = value;
            }
        });
        effective
    }

    /// Whether this node's own source range contains more than whitespace and its format's empty spelling.
    pub fn has_source_content(&self, type_tag: &str, source: &[u8]) -> bool {
        let Ok(text) = std::str::from_utf8(source) else {
            return true;
        };
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        let Some(spelling) = self
            .formats
            .get(type_tag)
            .and_then(|tag| tag.empty_spelling.as_deref())
        else {
            return true;
        };
        !text
            .chars()
            .filter(|ch| !ch.is_whitespace())
            .eq(spelling.chars())
    }

    /// Action-list members inherited by this type and its assigned tags, in contribution order.
    /// Use [`Self::action_declarations`] to find the granted targets for a member.
    pub fn action_verbs(
        &self,
        type_tag: &str,
        assigned: &[String],
    ) -> Result<Vec<ActionVerb>, AssignmentError> {
        use ActionVerb::{CreateNode, DeleteNode, MoveNode, SetProperty};

        let mut verbs = IndexSet::new();
        let tags = std::iter::once(type_tag).chain(assigned.iter().map(String::as_str));
        self.visit_prototypes(tags, |owner| match owner {
            ROOT => {}
            TAG => {
                verbs.insert(SetProperty);
            }
            NODE => verbs.extend([CreateNode, MoveNode, DeleteNode]),
            _ => self.declared_actions(owner, |verb, _| {
                verbs.insert(verb);
            }),
        })?;
        Ok(verbs.into_iter().collect())
    }

    /// Effective actions in contribution order, retaining every tag that declared each choice.
    pub fn action_declarations(
        &self,
        type_tag: &str,
        assigned: &[String],
    ) -> Result<Vec<ActionDeclaration>, AssignmentError> {
        let mut actions = IndexMap::new();
        let tags = std::iter::once(type_tag).chain(assigned.iter().map(String::as_str));
        self.visit_prototypes(tags, |owner| {
            self.declared_actions(owner, |verb, target| {
                actions
                    .entry((verb, target))
                    .or_insert_with(IndexSet::new)
                    .insert(owner.to_owned());
            });
        })?;
        Ok(actions
            .into_iter()
            .map(|((verb, target), granted_by)| ActionDeclaration {
                verb,
                target: target.to_owned(),
                granted_by: granted_by.into_iter().collect(),
            })
            .collect())
    }

    fn is_final(&self, id: &str) -> bool {
        self.custom
            .get(id)
            .map(|tag| tag.is_final)
            .or_else(|| self.formats.get(id).map(|tag| tag.is_final))
            .unwrap_or(true)
    }

    /// Qualified property declarations reached through the type and every listed tag.
    pub fn property_keys(
        &self,
        type_tag: &str,
        tags: &[String],
    ) -> Result<Vec<String>, AssignmentError> {
        self.properties_through(type_tag, tags, super::PrototypeEdges::All)
    }

    pub(super) fn properties_through(
        &self,
        type_tag: &str,
        tags: &[String],
        edges: super::PrototypeEdges,
    ) -> Result<Vec<String>, AssignmentError> {
        let mut keys = IndexSet::new();
        self.visit_graph(
            std::iter::once(type_tag).chain(tags.iter().map(String::as_str)),
            edges,
            |owner| {
                keys.extend(
                    super::builtins::properties(owner)
                        .iter()
                        .map(|(key, _, _)| (*key).to_owned()),
                );
                for members in self
                    .declaration(owner)
                    .map(|(_, p)| p)
                    .into_iter()
                    .chain(self.extensions.get(owner).map(|ext| &ext.properties))
                {
                    keys.extend(members.keys().map(|name| format!("{owner}.{name}")));
                }
            },
        )?;
        Ok(keys.into_iter().collect())
    }

    pub fn inspect_tag(&self, id: &str) -> Option<TagMetadata> {
        let type_tag = self.prototype_type(id).map(str::to_owned);
        let tags = self
            .declared_tag_refs(id)
            .map(|r| r.id().to_owned())
            .collect();
        let properties = self.property_keys(id, &[]).ok()?;
        let mut children = IndexSet::new();
        self.visit_prototypes(std::iter::once(id), |owner| {
            children.extend(self.declared_children(owner).cloned());
        })
        .ok()?;
        let is_final = self.is_final(id);
        Some(TagMetadata {
            type_tag,
            tags,
            description: self.tag_description(id).map(String::from),
            color: self.custom.get(id).map(|tag| tag.color),
            is_final,
            show_when_empty: self.show_when_empty(id),
            edit_action: self.edit_action(id),
            children: children.into_iter().collect(),
            actions: self.action_declarations(id, &[]).ok()?,
            properties,
        })
    }
}
