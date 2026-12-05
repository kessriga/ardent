//! Effective tag declarations used for outline presentation and property inspection.

use std::collections::BTreeMap;
use std::ops::Range;

use indexmap::{IndexMap, IndexSet};

use super::{
    ACTION, ARGUMENT, ActionVerb, AssignmentError, FormatTag, PROPERTY, ROOT, TAG, TagDefinitions,
};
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
    /// Additional prototypes declared on this definition, in contribution order.
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub color: Option<Rgb>,
    pub allow_custom_children: bool,
    pub allow_custom_properties: bool,
    pub show_when_empty: bool,
    pub edit_action: Option<NodeEditDeclaration>,
    pub children: Vec<String>,
    pub actions: Vec<ActionDeclaration>,
    /// Qualified property declarations in inheritance order.
    pub properties: Vec<String>,
}

impl TagDefinitions {
    pub fn tag_color(&self, id: &str) -> Option<Rgb> {
        self.custom.get(id).map(|tag| tag.color)
    }

    pub fn has_required_tag_applications(&self) -> bool {
        self.custom
            .values()
            .map(|tag| &tag.tag_applications)
            .chain(self.formats.values().map(|tag| &tag.tag_applications))
            .chain(self.extensions.values().map(|tag| &tag.tag_applications))
            .flatten()
            .any(|edge| edge.required)
    }

    /// Additional custom tags this type or authored tag applies to its instances, including inherited requirements.
    pub fn required_tags(&self, owner: &str) -> Result<Vec<(String, Rgb)>, AssignmentError> {
        let mut tags = IndexMap::new();
        if self.contains_tag(owner) {
            self.visit_prototypes(std::iter::once(owner), |id| {
                for edge in self
                    .tag_applications(id)
                    .into_iter()
                    .filter(|edge| edge.required)
                {
                    if let Some(color) = self.tag_color(&edge.tag) {
                        tags.insert(edge.tag.clone(), color);
                    }
                }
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
            if id == ROOT {
                action = Some((
                    ROOT,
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

    pub fn inspect_tag(&self, id: &str) -> Option<TagMetadata> {
        let type_tag = match id {
            ROOT => None,
            TAG => Some(ROOT.into()),
            _ => Some(TAG.into()),
        };
        let tags = self
            .declaration(id)
            .map(|(tags, _)| tags.to_vec())
            .unwrap_or_default();
        let mut properties = IndexSet::new();
        let mut children = IndexSet::new();
        self.visit_prototypes(std::iter::once(id), |owner| {
            let builtins: &[&str] = match owner {
                ROOT => &[
                    "root.type",
                    "root.tags",
                    "root.description",
                    "root.show-when-empty",
                    "root.name",
                ],
                TAG => &[
                    "tag.color",
                    "tag.edit-action",
                    "tag.allow-custom-children",
                    "tag.allow-custom-properties",
                ],
                ACTION => &["action.enabled", "action.granted-by", "action.arguments"],
                PROPERTY => &[
                    "property.required",
                    "property.value-type",
                    "property.inline",
                    "property.allowed-values",
                ],
                ARGUMENT => &[
                    "argument.required",
                    "argument.value-type",
                    "argument.allowed-values",
                ],
                _ => &[],
            };
            properties.extend(builtins.iter().copied().map(String::from));
            children.extend(self.declared_children(owner).cloned());
            if let Some((_, members)) = self.declaration(owner) {
                properties.extend(members.keys().map(|name| format!("{owner}.{name}")));
            }
            if let Some(extension) = self.extensions.get(owner) {
                properties.extend(
                    extension
                        .properties
                        .keys()
                        .map(|name| format!("{owner}.{name}")),
                );
            }
        })
        .ok()?;
        let (allow_custom_children, allow_custom_properties) = self
            .custom
            .get(id)
            .map(|tag| (tag.allow_custom_children, tag.allow_custom_properties))
            .or_else(|| {
                self.formats
                    .get(id)
                    .map(|tag| (tag.allow_custom_children, tag.allow_custom_properties))
            })
            .unwrap_or_default();
        Some(TagMetadata {
            type_tag,
            tags,
            description: self.tag_description(id).map(String::from),
            color: self.custom.get(id).map(|tag| tag.color),
            allow_custom_children,
            allow_custom_properties,
            show_when_empty: self.show_when_empty(id),
            edit_action: self.edit_action(id),
            children: children.into_iter().collect(),
            actions: self.action_declarations(id, &[]).ok()?,
            properties: properties.into_iter().collect(),
        })
    }
}
