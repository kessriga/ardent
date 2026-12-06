use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    outline::Outline,
    structure::Structure,
    tags::{FormatTag, TagApplication, TagDefinitions, TagReference},
};
use ardent_format::{FormatPlugin, ViewPlugin};

mod cache;

use super::source;
use crate::tracked::Walk;

pub(super) enum Sources<'a> {
    Synced(&'a [(String, Option<String>)]),
    Live(&'a Path, &'a dyn Fn() -> bool),
}

#[derive(Default)]
pub(crate) struct ViewDeclarations {
    namespaces: BTreeSet<String>,
    tags: BTreeMap<String, FormatTag>,
    applications: BTreeMap<String, Vec<String>>,
}

impl ViewDeclarations {
    pub(super) fn is_empty(&self) -> bool {
        self.tags.is_empty()
    }

    pub(crate) fn from_views(views: &[ViewPlugin]) -> Result<Self, String> {
        let mut declarations = Self::default();
        for view in views {
            declarations.add(
                &view.name,
                view.tag_definitions().clone(),
                view.tag_applications(),
            )?;
        }
        Ok(declarations)
    }

    pub(super) fn add(
        &mut self,
        package: &str,
        tags: BTreeMap<String, FormatTag>,
        applications: &BTreeMap<String, Vec<String>>,
    ) -> Result<(), String> {
        for (id, mut tag) in tags {
            self.check(&id, package)?;
            if let Some((namespace, _)) = id.split_once('.') {
                self.namespaces.insert(namespace.to_owned());
            }
            tag.view_plugin = Some(package.to_owned());
            self.tags.insert(id, tag);
        }
        for (target, mixins) in applications {
            self.applications
                .entry(target.clone())
                .or_default()
                .extend(mixins.iter().cloned());
        }
        Ok(())
    }

    fn check(&self, id: &str, package: &str) -> Result<(), String> {
        if let Some(owner) = self.tags.get(id).and_then(|tag| tag.view_plugin.as_deref()) {
            return Err(conflict(id, owner, package));
        }
        Ok(())
    }

    fn apply(&self, formats: &mut BTreeMap<String, FormatTag>) -> Result<(), String> {
        for (target, mixins) in &self.applications {
            let Some(tag) = formats.get_mut(target) else {
                if self.tags.contains_key(target) {
                    return Err(format!(
                        "view mixins {mixins:?} cannot apply to the mixin {target:?}"
                    ));
                }
                continue;
            };
            if !tag.is_node {
                return Err(format!(
                    "view mixins {mixins:?} cannot apply to the mixin {target:?}"
                ));
            }
            for id in mixins {
                let required = TagReference::Application(TagApplication {
                    tag: id.clone(),
                    required: true,
                });
                if let Some(existing) = tag.tags.iter_mut().find(|r| r.id() == id) {
                    *existing = required;
                } else {
                    tag.tags.push(required);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn include_in_document(
        self,
        package: &str,
        formats: &mut BTreeMap<String, FormatTag>,
        outline: &Outline,
    ) -> Result<(), String> {
        for node in &outline.nodes {
            formats.entry(node.type_tag.clone()).or_default();
        }
        for id in formats.keys() {
            self.check(id, package)?;
        }
        self.apply(formats)?;
        formats.extend(self.tags);
        Ok(())
    }
}

fn conflict(id: &str, first: &str, second: &str) -> String {
    format!("tag {id:?} is declared by both {first:?} and {second:?}")
}

pub(super) struct Packages<'a> {
    pub formats: &'a mut [FormatPlugin],
    pub views: ViewDeclarations,
}

/// Resolve referenced tags from enabled format components. A scanner-only component declares its kinds by emitting nodes.
pub(super) fn resolve(
    definitions: &mut TagDefinitions,
    edited_format_tag: Option<&str>,
    packages: Packages,
    dir: &Path,
    walk: &Walk,
    sources: Sources,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    let mut required = definitions.referenced_format_tags();
    required.extend(edited_format_tag);
    let catalog = definitions.needs_tag_catalog();
    let views = packages.views;
    let mut format_namespaces = BTreeMap::new();
    for plugin in packages.formats.iter() {
        if let Some(other) = format_namespaces.insert(&plugin.namespace, plugin.name.as_str()) {
            return Err(conflict(
                &format!("{}.file", plugin.namespace),
                other,
                &plugin.name,
            ));
        }
    }
    if required.is_empty() && !catalog && views.tags.is_empty() {
        return Ok(());
    }
    let mut deferred = required.clone();
    deferred.retain(|id| {
        !id.split_once('.')
            .is_some_and(|(ns, _)| views.namespaces.contains(ns))
    });
    let mut schemas = BTreeMap::new();
    for (index, plugin) in packages.formats.iter_mut().enumerate() {
        let mut missing: BTreeSet<_> = required
            .iter()
            .copied()
            .chain(views.applications.keys().map(String::as_str))
            .filter(|id| {
                id.split_once('.')
                    .is_some_and(|(ns, _)| ns == plugin.namespace)
            })
            .collect();
        let shared = views.namespaces.contains(&plugin.namespace);
        if missing.is_empty() && !catalog && !shared {
            continue;
        }
        let declarations = match sources {
            Sources::Synced(_) => cache::declarations(dir, plugin, errors),
            Sources::Live(..) => plugin.tag_definitions(),
        };
        let declarations = match declarations {
            Ok(declarations) => declarations,
            Err(error) => {
                errors.push(format!("format plugin {}: {error}", plugin.name));
                continue;
            }
        };
        deferred.retain(|id| !missing.contains(id));
        // Scanner-only packages declare their implicit kinds through their outlines.
        let collect_kinds = (catalog || shared) && declarations.len() == 1;
        for id in declarations.keys() {
            views.check(id, &plugin.name)?;
        }
        schemas.extend(declarations);
        missing.retain(|id| !schemas.contains_key(*id) && !views.tags.contains_key(*id));
        let mut incomplete = !walk.errors.is_empty();
        for (i, file) in walk.files.iter().enumerate() {
            if missing.is_empty() && !collect_kinds {
                break;
            }
            if file.format != index {
                continue;
            }
            let outline = match sources {
                Sources::Synced(files) if files[i].1.is_some() => {
                    incomplete = true;
                    continue;
                }
                Sources::Synced(_) => {
                    let path = dir.join(layout::structure_path(&file.path));
                    source::open_regular(&path)
                        .and_then(io::read_to_string)
                        .and_then(|yaml| Structure::from_yaml(&yaml).map_err(io::Error::other))
                        .map(|structure| structure.outline)
                }
                Sources::Live(_, active) if !active() => return Err("Planning cancelled".into()),
                Sources::Live(root, _) => source::read_relative(root, Path::new(&file.path))
                    .and_then(|bytes| plugin.outline(&file.path, &bytes).map_err(io::Error::other)),
            };
            let Outline { nodes } = match outline {
                Ok(outline) => outline,
                Err(error) => {
                    errors.push(format!("{}: {error}", file.path));
                    incomplete = true;
                    continue;
                }
            };
            for node in nodes {
                if missing.remove(node.type_tag.as_str()) || collect_kinds {
                    views.check(&node.type_tag, &plugin.name)?;
                    schemas.entry(node.type_tag).or_default();
                }
            }
        }
        // An undiscovered or unreadable file may be the only source of an implicit kind.
        if incomplete {
            deferred.extend(required.iter().copied().filter(|id| missing.contains(*id)));
        } else if let Some(target) = missing
            .iter()
            .find(|id| views.applications.contains_key(**id))
        {
            let mixins = &views.applications[*target];
            return Err(format!(
                "view mixins {mixins:?} apply to unknown type {target:?} in format {:?}",
                plugin.name
            ));
        }
    }
    views.apply(&mut schemas)?;
    schemas.extend(views.tags);
    definitions.resolve_formats(schemas, deferred.into_iter().map(str::to_owned).collect())
}

pub(crate) fn extend_document(
    definitions: &mut TagDefinitions,
    mut formats: BTreeMap<String, FormatTag>,
    outline: &Outline,
) {
    for node in &outline.nodes {
        formats.entry(node.type_tag.clone()).or_default();
    }
    // Resolved types already include required mixins from enabled views.
    formats.retain(|id, _| !definitions.contains_tag(id));
    definitions.extend_format_metadata(formats);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::tags::{MemberDefinition, ValueType};
    use ardent_core::view::{FieldValue, Fields};

    #[test]
    fn required_view_mixin_survives_document_extension_and_owns_its_property()
    -> Result<(), Box<dyn std::error::Error>> {
        let target = "markdown.checkbox";
        let mixin = "markdown.task";
        let deadline = "markdown.task.deadline";
        let mut views = ViewDeclarations::default();
        views.add(
            "markdown-task",
            BTreeMap::from([(
                mixin.into(),
                FormatTag {
                    is_node: false,
                    is_final: false,
                    properties: [("deadline".into(), MemberDefinition::Type(ValueType::String))]
                        .into_iter()
                        .collect(),
                    ..FormatTag::default()
                },
            )]),
            &BTreeMap::from([(target.into(), vec![mixin.into()])]),
        )?;
        let source_types = BTreeMap::from([(target.into(), FormatTag::default())]);
        let mut formats = source_types.clone();
        views.apply(&mut formats)?;
        views.apply(&mut formats)?;
        let tag = &formats[target];
        assert!(
            matches!(tag.tags.as_slice(), [TagReference::Application(application)] if application.tag == mixin && application.required)
        );
        formats.extend(views.tags);
        let mut resolved = Config::from_yaml("schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {tags: [markdown.task], color: '#123456'}}\ntag-extensions: {markdown.task: {properties: {note: string}}}\n")?.tag_definitions;
        resolved.resolve_formats(formats, BTreeSet::new())?;
        extend_document(&mut resolved, source_types, &Outline { nodes: vec![] });
        let checkbox = resolved.inspect_tag(target).ok_or("missing checkbox")?;
        assert_eq!(checkbox.tags, [mixin]);
        assert_eq!(resolved.required_tags(target)?, [mixin]);
        assert!(checkbox.properties.iter().any(|id| id == deadline));
        assert!(
            !resolved
                .writable_instance_members(target, &[])?
                .contains_key(deadline)
        );
        let assigned = vec!["review".to_owned()];
        let members = resolved.writable_instance_members("markdown.paragraph", &assigned)?;
        assert!(!members.contains_key(deadline));
        assert!(members.contains_key("markdown.task.note"));
        assert!(
            resolved
                .assignment_for_type(
                    Some("markdown.paragraph"),
                    &Fields::from([
                        ("tags".into(), FieldValue::Texts(assigned)),
                        (deadline.into(), FieldValue::Text("tomorrow".into())),
                    ])
                )
                .is_err()
        );
        Ok(())
    }
}
