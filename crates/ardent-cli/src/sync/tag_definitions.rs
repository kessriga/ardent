use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;

use ardent_core::{
    layout,
    outline::Outline,
    structure::Structure,
    tags::{FormatTag, TagDefinitions, TagReference},
};
use ardent_format::{FormatPlugin, LanguageServer, ValuePlugins, ViewPlugin};

mod cache;

use super::source;
use crate::tracked::Walk;

pub(super) enum Sources<'a> {
    Synced(&'a [(String, Option<String>)]),
    Live(&'a Path, &'a dyn Fn() -> bool),
}

pub(super) enum Catalog {
    Referenced(Option<String>),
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

    pub(crate) fn from_plugins(
        views: &[ViewPlugin],
        values: &ValuePlugins,
    ) -> Result<Self, String> {
        let mut declarations = Self::default();
        for view in views {
            declarations.add(
                &view.name,
                view.tag_definitions().clone(),
                view.tag_applications(),
            )?;
        }
        declarations.include_values(values)?;
        Ok(declarations)
    }

    pub(super) fn include_values(&mut self, values: &ValuePlugins) -> Result<(), String> {
        for (id, ty) in values.types() {
            let (package, _) = id
                .split_once('.')
                .ok_or_else(|| format!("invalid type {id:?}"))?;
            self.namespaces.insert(package.to_owned());
            self.check(&id, package)?;
            let base = ty
                .property_base
                .as_ref()
                .map(|local| format!("{package}.{local}"));
            if let Some(base) = &base {
                if self
                    .tags
                    .get(base)
                    .is_some_and(|tag| tag.value_plugin.as_deref() != Some(package))
                {
                    self.check(base, package)?;
                }
                let prototype = self.tags.entry(base.clone()).or_insert_with(|| FormatTag {
                    type_tag: Some("system.property".into()),
                    value_plugin: Some(package.to_owned()),
                    is_node: false,
                    is_final: false,
                    ..FormatTag::default()
                });
                for cmd in values.commands(&id) {
                    prototype
                        .commands
                        .insert(format!("{package}.{}", cmd.name), cmd.title.clone());
                }
            }
            let fields = ty
                .fields
                .iter()
                .map(|field| {
                    if field.required {
                        field.name.clone()
                    } else {
                        format!("{}?", field.name)
                    }
                })
                .collect();
            let mut tag = FormatTag::value_type(base, fields, &ty.operations);
            tag.intrinsic_default = values.intrinsic_default(&id).map(str::to_owned);
            tag.value_plugin = Some(package.to_owned());
            self.tags.insert(id, tag);
        }
        Ok(())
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
        if let Some(owner) = self
            .tags
            .get(id)
            .and_then(|tag| tag.view_plugin.as_deref().or(tag.value_plugin.as_deref()))
        {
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

pub(super) fn shared_scanner_namespaces(formats: &[FormatPlugin]) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    formats
        .iter()
        .filter(|plugin| !seen.insert(plugin.namespace.as_str()))
        .map(|plugin| plugin.namespace.clone())
        .collect()
}

/// Resolve referenced tags from enabled format components. A scanner-only component declares its kinds by emitting nodes.
pub(super) fn resolve(
    definitions: &mut TagDefinitions,
    request: Catalog,
    packages: Packages,
    dir: &Path,
    walk: &Walk,
    sources: Sources,
    errors: &mut Vec<String>,
) -> Result<(), String> {
    let mut required = definitions.referenced_format_tags();
    if let Catalog::Referenced(edited) = &request {
        required.extend(edited.as_deref());
    }
    let catalog = matches!(request, Catalog::All)
        || packages
            .formats
            .iter()
            .any(|plugin| plugin.declares_formulas() || plugin.uses_list_tags())
        || definitions.has_property_formulas()
        || definitions.has_invariants()
        || definitions.has_preconditions()
        || definitions.needs_tag_catalog()
        || super::views::reference_choices::needs_catalog(dir, definitions)
            .map_err(|error| error.to_string())?;
    let views = packages.views;
    let shared_namespaces = shared_scanner_namespaces(packages.formats);
    if required.is_empty() && !catalog && views.tags.is_empty() && shared_namespaces.is_empty() {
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
    let mut root_member_owners = BTreeMap::new();
    let mut unresolved_views = BTreeMap::new();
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
        let shared_scanner = shared_namespaces.contains(&plugin.namespace);
        let shared = views.namespaces.contains(&plugin.namespace) || shared_scanner;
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
        let root_type = format!("{}.file", plugin.namespace);
        let mut known_kinds: BTreeSet<_> = declarations
            .iter()
            .filter(|(_, tag)| tag.is_node)
            .map(|(id, _)| id.clone())
            .collect();
        let collect_kinds = shared_scanner || ((catalog || shared) && known_kinds.len() == 1);
        for (id, tag) in declarations {
            views.check(&id, &plugin.name)?;
            if id == root_type && shared_scanner {
                register_file_root(&mut schemas, &mut root_member_owners, id, tag, &plugin.name)?;
            } else {
                register_format_tag(&mut schemas, id, tag, &plugin.name)?;
            }
        }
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
                if (missing.remove(node.type_tag.as_str()) || collect_kinds)
                    && !known_kinds.contains(&node.type_tag)
                {
                    views.check(&node.type_tag, &plugin.name)?;
                    known_kinds.insert(node.type_tag.clone());
                    register_format_tag(
                        &mut schemas,
                        node.type_tag,
                        FormatTag::default(),
                        &plugin.name,
                    )?;
                }
            }
        }
        // An undiscovered or unreadable file may be the only source of an implicit kind.
        if incomplete {
            deferred.extend(required.iter().copied().filter(|id| missing.contains(*id)));
        } else {
            for target in missing
                .iter()
                .filter(|id| views.applications.contains_key(**id))
            {
                unresolved_views.insert((*target).to_owned(), plugin.name.clone());
            }
        }
    }
    for (target, package) in unresolved_views {
        if !schemas.contains_key(&target) && !deferred.contains(target.as_str()) {
            let mixins = &views.applications[&target];
            return Err(format!(
                "view mixins {mixins:?} apply to unknown type {target:?} in format {package:?}"
            ));
        }
    }
    views.apply(&mut schemas)?;
    schemas.extend(views.tags);
    LanguageServer::include_shared_tags(&mut schemas)?;
    definitions
        .resolve_formats(schemas, deferred.into_iter().map(str::to_owned).collect())
        .map_err(Into::into)
}

fn register_format_tag(
    schemas: &mut BTreeMap<String, FormatTag>,
    id: String,
    mut tag: FormatTag,
    package: &str,
) -> Result<(), String> {
    if let Some(existing) = schemas.get(&id) {
        return Err(conflict(
            &id,
            existing.format_plugin.as_deref().unwrap_or("utils"),
            package,
        ));
    }
    tag.format_plugin = Some(package.to_owned());
    schemas.insert(id, tag);
    Ok(())
}

/// All scanners have a file root. Only its schema for project extensions is shared across documents.
fn register_file_root(
    schemas: &mut BTreeMap<String, FormatTag>,
    member_owners: &mut BTreeMap<String, String>,
    id: String,
    mut tag: FormatTag,
    package: &str,
) -> Result<(), String> {
    for name in tag.properties.keys() {
        member_owners
            .entry(format!("{id}.{name}"))
            .or_insert_with(|| package.to_owned());
    }
    let Some(existing) = schemas.get_mut(&id) else {
        return register_format_tag(schemas, id, tag, package);
    };
    if !existing.is_node {
        return Err(conflict(
            &id,
            existing.format_plugin.as_deref().unwrap_or("utils"),
            package,
        ));
    }
    let mut provider_roots = std::mem::take(&mut existing.provider_roots);
    if existing.format_plugin.is_some() {
        provider_roots.push(existing.clone());
    }
    for (name, member) in tag.properties.iter() {
        if let Some(previous) = existing.properties.insert(name.clone(), member.clone())
            && &previous != member
        {
            let key = format!("{id}.{name}");
            return Err(conflict(&key, &member_owners[&key], package));
        }
    }
    let mut children = std::mem::take(&mut existing.children);
    children.extend(tag.children.iter().cloned());
    children.sort();
    children.dedup();
    let is_final = existing.is_final || tag.is_final;
    tag.format_plugin = Some(package.to_owned());
    provider_roots.push(tag);
    *existing = FormatTag {
        provider_roots,
        properties: std::mem::take(&mut existing.properties),
        children,
        is_final,
        ..Default::default()
    };
    Ok(())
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
    if let Some(root) = outline.nodes.first()
        && let Some(local) = formats.get(&root.type_tag)
    {
        definitions.bind_document_root(package, &root.type_tag, local);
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
    fn shared_root_validates_extensions_against_every_provider()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = |child: &str, final_type, members: &[(&str, ValueType)]| FormatTag {
            children: vec![child.into()],
            is_final: final_type,
            properties: members
                .iter()
                .map(|(key, ty)| ((*key).into(), MemberDefinition::Type(*ty)))
                .collect(),
            ..Default::default()
        };
        let mut schemas = BTreeMap::new();
        let mut owners = BTreeMap::new();
        let id = "shared.file";
        register_file_root(
            &mut schemas,
            &mut owners,
            id.into(),
            root("first", false, &[]),
            "alpha",
        )?;
        register_file_root(
            &mut schemas,
            &mut owners,
            id.into(),
            root("second", false, &[("kind", ValueType::String)]),
            "beta",
        )?;
        assert!(schemas[id].format_plugin.is_none());
        let validate = |schemas: &BTreeMap<String, FormatTag>, child: &str| -> Result<(), String> {
            let text = format!(
                "schema: 1\nformats: {{shared: {{}}}}\ntag-extensions: {{shared.file: {{children: [{child}]}}}}"
            );
            Config::from_yaml(&text)
                .map_err(|error| error.to_string())?
                .tag_definitions
                .resolve_formats(schemas.clone(), BTreeSet::new())
                .map_err(Into::into)
        };
        validate(&schemas, "another")?;
        for child in ["first", "second"] {
            assert!(
                validate(&schemas, child)
                    .expect_err("duplicate child")
                    .contains("already declared")
            );
        }
        register_file_root(
            &mut schemas,
            &mut owners,
            id.into(),
            root("third", true, &[]),
            "gamma",
        )?;
        assert!(
            validate(&schemas, "another")
                .expect_err("final root")
                .contains("final")
        );
        let error = register_file_root(
            &mut schemas,
            &mut owners,
            id.into(),
            root("fourth", false, &[("kind", ValueType::Boolean)]),
            "delta",
        )
        .expect_err("incompatible member");
        assert_eq!(error, conflict("shared.file.kind", "beta", "delta"));
        Ok(())
    }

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
