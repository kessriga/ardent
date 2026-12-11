use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    outline::Outline,
    structure::Structure,
    tags::{FormatTag, TagDefinitions, TagReference},
};
use ardent_format::{FormatPlugin, LanguageServer, ViewPlugin};

mod cache;

use super::source;
use crate::tracked::Walk;

pub(super) enum Sources<'a> {
    Synced(&'a [(String, Option<String>)]),
    Live(&'a Path, &'a dyn Fn() -> bool),
}

pub(super) enum Catalog<'a> {
    Referenced(Option<&'a str>),
    All,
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
                if !tag.tags.iter().any(|reference| reference.id() == id) {
                    tag.tags.push(TagReference::Prototype(id.clone()));
                }
            }
        }
        Ok(())
    }

    pub(crate) fn include_in_document(
        self,
        package: &str,
        formats: &mut BTreeMap<String, FormatTag>,
    ) -> Result<(), String> {
        for (id, tag) in formats.iter_mut() {
            self.check(id, package)?;
            tag.format_plugin.get_or_insert_with(|| package.to_owned());
        }
        self.apply(formats)?;
        formats.extend(self.tags);
        TagDefinitions::include_list_tags(formats)?;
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
    request: Catalog<'_>,
    packages: Packages,
    dir: &Path,
    walk: &Walk,
    sources: Sources,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    let mut required = definitions.referenced_format_tags();
    if let Catalog::Referenced(edited) = request {
        required.extend(edited);
    }
    let catalog = matches!(request, Catalog::All)
        || definitions.needs_tag_catalog()
        || super::views::reference_choices::needs_catalog(dir, definitions)
            .map_err(|error| error.to_string())?;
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
    if packages.formats.iter().any(FormatPlugin::uses_list_tags) {
        TagDefinitions::load_list_tags(&mut schemas)?;
        for id in schemas.keys() {
            views.check(id, "utils")?;
        }
    }
    deferred.retain(|id| !TagDefinitions::is_list_tag(id) && !LanguageServer::is_shared_tag(id));
    for (index, plugin) in packages.formats.iter_mut().enumerate() {
        let mut missing: BTreeSet<_> = required
            .iter()
            .copied()
            .chain(views.applications.keys().map(String::as_str))
            .filter(|id| {
                id.split_once('.')
                    .is_some_and(|(ns, _)| ns == plugin.namespace || ns == plugin.name)
            })
            .collect();
        let shared = views.namespaces.contains(&plugin.namespace);
        let needs_lsp =
            plugin.language_server.is_some() && required.iter().any(|id| id.starts_with("lsp."));
        if missing.is_empty() && !catalog && !shared && !needs_lsp {
            continue;
        }
        let declarations = match sources {
            Sources::Synced(_) => cache::declarations(dir, plugin, errors),
            Sources::Live(..) => plugin.tag_definitions(),
        };
        let mut declarations = match declarations {
            Ok(declarations) => declarations,
            Err(error) => {
                errors.push(format!("format plugin {}: {error}", plugin.name));
                continue;
            }
        };
        // All semantic packages refer to the same bundled protocol declarations.
        if plugin.language_server.is_some() {
            declarations.retain(|id, _| !LanguageServer::is_shared_tag(id));
        }
        deferred.retain(|id| !missing.contains(id));
        // Scanner-only packages declare their implicit kinds through their outlines.
        let collect_kinds = (catalog || shared) && declarations.len() == 1;
        for (id, tag) in &mut declarations {
            views.check(id, &plugin.name)?;
            if let Some(existing) = schemas.get(id) {
                return Err(conflict(
                    id,
                    existing.format_plugin.as_deref().unwrap_or("utils"),
                    &plugin.name,
                ));
            }
            tag.format_plugin = Some(plugin.name.clone());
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
                    schemas.entry(node.type_tag).or_default().format_plugin =
                        Some(plugin.name.clone());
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
    LanguageServer::include_shared_tags(&mut schemas)?;
    definitions.resolve_formats(schemas, deferred.into_iter().map(str::to_owned).collect())
}

pub(crate) fn extend_document(
    definitions: &mut TagDefinitions,
    package: &str,
    mut formats: BTreeMap<String, FormatTag>,
    outline: &Outline,
) -> Result<(), String> {
    for node in &outline.nodes {
        formats.entry(node.type_tag.clone()).or_default();
    }
    // Resolved types already include mixins from enabled views.
    formats.retain(|id, _| !definitions.contains_tag(id));
    for tag in formats.values_mut() {
        tag.format_plugin.get_or_insert_with(|| package.to_owned());
    }
    TagDefinitions::include_list_tags(&mut formats)?;
    definitions.extend_format_metadata(formats);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::tags::{MemberDefinition, TagSource, ValueType};
    use ardent_core::view::{FieldValue, Fields};

    #[test]
    fn view_mixin_survives_document_extension_and_owns_its_property()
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
        assert_eq!(tag.tags, [TagReference::Prototype(mixin.into())]);
        views.include_in_document("company-parser", &mut formats)?;
        let mut resolved = Config::from_yaml("schema: 1\nformats: {markdown: {}}\ntag-definitions: {review: {tags: [markdown.task], color: '#123456'}}\ntag-extensions: {markdown.task: {properties: {note: string}}}\n")?.tag_definitions;
        resolved.resolve_formats(formats, BTreeSet::new())?;
        extend_document(
            &mut resolved,
            "markdown",
            source_types,
            &Outline { nodes: vec![] },
        )?;
        assert_eq!(
            resolved.tag_source(target),
            Some(TagSource::Format("company-parser"))
        );
        assert_eq!(
            resolved.tag_source(mixin),
            Some(TagSource::View("markdown-task"))
        );
        assert_eq!(resolved.tag_source("system.node"), Some(TagSource::Builtin));
        assert_eq!(resolved.tag_source("review"), Some(TagSource::Project));
        for id in ["review", target, mixin] {
            assert!(resolved.assignable_tags().any(|tag| tag == id));
        }
        let fields = Fields::from([(
            "tags".into(),
            FieldValue::Texts(vec!["review".into(), mixin.into()]),
        )]);
        let assigned = resolved.assignment_for_type(Some(target), &fields)?;
        assert_eq!(
            assigned
                .tags
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>(),
            ["review", mixin]
        );
        assert_eq!(resolved.property_view(deadline), Some("markdown-task"));
        let checkbox = resolved.inspect_tag(target).ok_or("missing checkbox")?;
        assert_eq!(checkbox.tags, [mixin]);
        assert!(resolved.required_tags(target)?.is_empty());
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
