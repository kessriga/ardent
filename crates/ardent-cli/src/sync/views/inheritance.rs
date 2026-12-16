//! Recheck the entities reached by a declaration before changing how new entities inherit it.
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config;
use ardent_core::outline::Outline;
use ardent_core::properties::{DeclarationField, EditKind, EditTarget, InheritanceEffects};
use ardent_core::structure;
use ardent_core::tags::{PropertyDefinition, TAG_VIEW, TagDefinitions, ValueType};
use ardent_core::view::{self, Anchor, AnchorIndex, FieldValue, Reference, Status, ViewEntry};
use ardent_format::{MAX_SOURCE_BYTES, ValuePlugins};

use super::defaults::Defaults;
use super::reference_choices::Targets;
use super::{Context, children, files, read_regular, reorder, resolve, tags, view_path};
use crate::sync::{Report, config_references, definition_edit, settings};

fn stale() -> io::Error {
    io::Error::other(
        "The declaration or its inheriting entities changed. Reopen the property to review them.",
    )
}

struct NodeChange {
    entry: Option<usize>,
    anchor: Anchor,
    copy: Option<FieldValue>,
}

#[derive(Default)]
struct Affected {
    effects: InheritanceEffects,
    tags: BTreeMap<String, Option<FieldValue>>,
    nodes: BTreeMap<PathBuf, Vec<NodeChange>>,
}

struct Snapshot {
    text: String,
    files: files::Files,
    affected: Affected,
    context: Context,
}

impl Snapshot {
    fn read(
        root: &Path,
        target: &EditTarget,
        sources: &[(String, Option<String>)],
        resolved: &TagDefinitions,
        providers: &ValuePlugins,
    ) -> io::Result<Self> {
        let field = DeclarationField::PropertyInheritValue;
        let EditKind::Declaration {
            field: edited,
            local,
            ..
        } = target.kind.writer()
        else {
            return Err(stale());
        };
        let text = definition_edit::read_config(&root.join(config::FILE_NAME))?;
        let mut defs = settings::project(root, &text, settings::Read::Browse)
            .map_err(io::Error::other)?
            .tag_definitions;
        defs.use_format_metadata(resolved);
        let setting = defs
            .declaration_edit(&target.field, field)
            .ok_or_else(stale)?;
        if *edited != field
            || target.row_name != field.name()
            || setting.section != target.entry
            || setting.value != target.original
            || setting.local != *local
        {
            return Err(stale());
        }
        let mut errors = Vec::new();
        let (files, unreadable) =
            files::discover_matching(root, Default::default(), &mut errors, tags::is_tag_file)?;
        if !unreadable.is_empty() || sources.iter().any(|(_, error)| error.is_some()) {
            return Err(io::Error::other(
                "Cannot review inheritance with unreadable tag views or source outlines",
            ));
        }
        if files::pending_endpoints(root)?
            .iter()
            .any(|p| tags::is_tag_file(p))
        {
            return Err(io::Error::other(
                "Sync pending tag view moves before changing inheritance",
            ));
        }
        let mut context = Context::read(root, sources)?;
        if context.outlines.len() != sources.len() {
            return Err(stale());
        }
        children::project(root, &mut context, &files, &unreadable, &defs, true)?;
        if context.incomplete_children {
            return Err(stale());
        }
        let key = &target.field;
        let mut affected = Affected::default();
        affected.effects.revisions.insert(
            config::FILE_NAME.into(),
            structure::content_hash(text.as_bytes()),
        );
        for (path, stored) in &files {
            affected.effects.revisions.insert(
                path.to_string_lossy().into_owned(),
                stored.digest.clone().ok_or_else(stale)?,
            );
        }
        affected.project_tags(&defs, key)?;
        let entries = anchored_entries(&context, &files)?;
        let project = root.parent().ok_or_else(stale)?;
        for (source, outline) in context.outlines.iter() {
            let hash = structure::content_hash(&read_regular(project, Path::new(source))?);
            if context.source_hashes.get(source) != Some(&hash) {
                return Err(stale());
            }
            affected
                .effects
                .revisions
                .insert(format!("source:{source}"), hash);
            let path = view_path(source, TAG_VIEW);
            affected.outline(&defs, key, outline, &path, &entries)?;
        }
        affected.effects.entities.sort();
        let definition = defs.property_definition(key).ok_or_else(stale)?;
        if let Some(ValueType::Plugin(id)) = definition.kind() {
            for (entity, value) in affected.copies() {
                let FieldValue::Text(text) = value else {
                    return Err(missing_required(entity, key));
                };
                providers
                    .parse(id.as_str(), text)
                    .map_err(|error| io::Error::other(format!("{entity}: {key}: {error}")))?;
            }
        }
        if definition.required
            && definition.kind().map(ValueType::choice_kind) == Some(ValueType::Reference)
        {
            let targets = Targets::from_files(root, &context, &files, &unreadable, &defs);
            affected.check_references(key, &targets, &definition, &defs)?;
        }
        Ok(Self {
            text,
            files,
            affected,
            context,
        })
    }
}

type Entries<'a> = BTreeMap<String, (usize, &'a ViewEntry)>;

fn anchored_entries<'a>(context: &Context, files: &'a files::Files) -> io::Result<Entries<'a>> {
    let index = context.index();
    let mut entries = BTreeMap::new();
    for (path, stored) in files {
        for (position, entry) in stored.view.entries.iter().enumerate() {
            let mut link = entry.anchor.link.clone();
            let Some(source) = resolve::anchor(&index, &mut link, true) else {
                continue;
            };
            if link.status != Status::Confirmed
                || link != entry.anchor.link
                || *path != view_path(source, TAG_VIEW)
            {
                return Err(io::Error::other(format!(
                    "Sync or confirm the tag assignment on {} before changing inheritance",
                    link.path
                )));
            }
            if entries
                .insert(link.path.clone(), (position, entry))
                .is_some()
            {
                return Err(io::Error::other(tags::duplicate(&link.path)));
            }
        }
    }
    Ok(entries)
}

fn missing_required(entity: &str, key: &str) -> io::Error {
    io::Error::other(format!(
        "{entity} needs a valid local value for required property {key} before inheritance can change"
    ))
}

fn required_copy(
    defs: &TagDefinitions,
    key: &str,
    kind: &str,
    assigned: &[String],
    entity: &str,
) -> io::Result<Option<FieldValue>> {
    let definition = defs.property_definition(key).ok_or_else(stale)?;
    if !definition.required {
        return Ok(None);
    }
    let value = defs
        .prototype_field_value(kind, assigned, key)
        .ok_or_else(|| missing_required(entity, key))?;
    let valid = definition
        .kind()
        .and_then(|kind| kind.display(&value))
        .and_then(|draft| definition.parse(&draft))
        .is_some();
    if !valid {
        return Err(missing_required(entity, key));
    }
    Ok(Some(value))
}

impl Affected {
    fn copies(&self) -> impl Iterator<Item = (&str, &FieldValue)> {
        let tags = self
            .tags
            .iter()
            .filter_map(|(id, copy)| Some((id.as_str(), copy.as_ref()?)));
        let nodes = self
            .nodes
            .values()
            .flatten()
            .filter_map(|n| Some((n.anchor.link.path.as_str(), n.copy.as_ref()?)));
        tags.chain(nodes)
    }

    fn check_references(
        &self,
        key: &str,
        targets: &Targets,
        definition: &PropertyDefinition,
        defs: &TagDefinitions,
    ) -> io::Result<()> {
        for (entity, value) in self.copies() {
            let markers = match value {
                FieldValue::Text(marker) => std::slice::from_ref(marker),
                FieldValue::Texts(markers) => markers.as_slice(),
                _ => return Err(missing_required(entity, key)),
            };
            for marker in markers {
                if !Reference::path_in_text(marker)
                    .is_some_and(|p| targets.accepts(p, definition.value_type.target_tag(), defs))
                {
                    return Err(missing_required(entity, key));
                }
            }
        }
        Ok(())
    }

    fn project_tags(&mut self, defs: &TagDefinitions, key: &str) -> io::Result<()> {
        let (owner, _) = key.rsplit_once('.').ok_or_else(stale)?;
        for tag in defs.tag_names() {
            if tag != owner
                && defs.tag_field_kind(tag, key).is_some()
                && defs.local_tag_field(tag, key).is_none()
                && !defs
                    .owned_empty_tag_fields(tag)
                    .is_some_and(|keys| keys.contains(key))
            {
                self.effects.entities.push(format!("#{tag}"));
                let copy = required_copy(defs, key, tag, &[], &format!("#{tag}"))?;
                self.tags.insert(tag.into(), copy);
            }
        }
        Ok(())
    }

    fn outline(
        &mut self,
        defs: &TagDefinitions,
        key: &str,
        outline: &Outline,
        path: &Path,
        entries: &Entries<'_>,
    ) -> io::Result<()> {
        let mut assigned = BTreeMap::new();
        for (i, node) in outline.nodes.iter().enumerate() {
            if let Some((_, entry)) = entries.get(&node.path) {
                let assignment = tags::assignment(defs, Some(&node.type_tag), entry)
                    .map_err(|why| io::Error::other(format!("{}: {why}", node.path)))?;
                assigned.insert(i, assignment.tags.into_iter().map(|(tag, _)| tag).collect());
            }
        }
        let defaults = Defaults::resolve(defs, outline, &assigned);
        let (owner, _) = key.rsplit_once('.').ok_or_else(stale)?;
        for (i, node) in outline.nodes.iter().enumerate() {
            let entry = entries.get(&node.path);
            let kind = if defs.contains_tag(&node.type_tag) {
                &node.type_tag
            } else {
                "system.root"
            };
            let tags = assigned.get(&i).map(Vec::as_slice).unwrap_or_default();
            if !defs.matches_tag(kind, tags, owner)
                || defaults.value(i, key).is_some()
                || entry
                    .is_some_and(|(_, e)| e.owned_empty.contains(key) || e.fields.contains_key(key))
            {
                continue;
            }
            self.effects.entities.push(node.path.clone());
            self.nodes
                .entry(path.to_path_buf())
                .or_default()
                .push(NodeChange {
                    entry: entry.map(|(position, _)| *position),
                    anchor: Anchor::for_node(node),
                    copy: required_copy(defs, key, kind, tags, &node.path)?,
                });
        }
        Ok(())
    }
}

pub(crate) fn preview(
    root: &Path,
    target: &EditTarget,
    sources: &[(String, Option<String>)],
    defs: &TagDefinitions,
    providers: &ValuePlugins,
) -> io::Result<InheritanceEffects> {
    Ok(Snapshot::read(root, target, sources, defs, providers)?
        .affected
        .effects)
}

pub(in crate::sync) fn commit(
    root: &Path,
    report: &Report,
    target: &EditTarget,
    value: &str,
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let EditKind::ChangeInheritance { effects, .. } = &target.kind else {
        return Err(stale());
    };
    if !report.outlines_complete || !matches!(value, "true" | "false") || value == target.original {
        return Err(stale());
    }
    let snapshot = Snapshot::read(
        root,
        target,
        &report.files,
        &report.tag_definitions,
        &report.values,
    )?;
    if snapshot.affected.effects != **effects {
        return Err(stale());
    }
    let mut edited = definition_edit::inheritance_config(
        root,
        &snapshot.text,
        target,
        value,
        &report.tag_definitions,
        &snapshot.affected.tags,
    )?;
    let index = snapshot.context.index();
    if snapshot.affected.tags.values().any(Option::is_some)
        && report
            .tag_definitions
            .property_definition(&target.field)
            .and_then(|d| d.kind())
            .map(ValueType::choice_kind)
            == Some(ValueType::Reference)
    {
        edited = config_references::resolve_text(&edited, &index, false)?;
    }
    let mut writes = BTreeMap::from([(
        PathBuf::from(config::FILE_NAME),
        (Some(snapshot.text), edited),
    )]);
    let literals = report.tag_definitions.fixed_string_fields();
    let mut views = snapshot.files;
    let mut used = HashSet::new();
    if snapshot
        .affected
        .nodes
        .values()
        .flatten()
        .any(|c| c.entry.is_none())
    {
        let (all, _) = files::discover(root, Default::default(), &mut Vec::new())?;
        used.extend(
            all.into_values()
                .flat_map(|stored| stored.view.entries.into_iter().filter_map(|entry| entry.id)),
        );
    }
    for (path, changes) in snapshot.affected.nodes {
        let stored = views.entry(path.clone()).or_default();
        let original = match &stored.digest {
            Some(hash) => {
                let bytes = read_regular(root, &path)?;
                if structure::content_hash(&bytes) != *hash {
                    return Err(stale());
                }
                Some(String::from_utf8(bytes).map_err(io::Error::other)?)
            }
            None => None,
        };
        detach_nodes(
            &mut stored.view,
            changes,
            &target.field,
            &mut used,
            &index,
            &literals,
        )?;
        writes.insert(
            path,
            (original, files::serialize(&stored.view, MAX_SOURCE_BYTES)?),
        );
    }
    reorder::property::publish(root, writes, active, || {
        if preview(
            root,
            target,
            &report.files,
            &report.tag_definitions,
            &report.values,
        )? != **effects
        {
            return Err(stale());
        }
        Ok(())
    })
}

fn detach_nodes(
    file: &mut view::ViewFile,
    changes: Vec<NodeChange>,
    key: &str,
    used: &mut HashSet<String>,
    index: &AnchorIndex<'_>,
    literals: &BTreeSet<String>,
) -> io::Result<()> {
    let mut additions = Vec::new();
    for changed in changes {
        let entry = if let Some(position) = changed.entry {
            let entry = file.entries.get_mut(position).ok_or_else(stale)?;
            if entry.anchor.link != changed.anchor.link {
                return Err(stale());
            }
            entry
        } else {
            additions.push(ViewEntry {
                id: Some(view::fresh_id(used)),
                created: Some(view::creation_time()),
                anchor: changed.anchor,
                owned_empty: Default::default(),
                properties: Default::default(),
                fields: Default::default(),
                disabled_action_candidates: Default::default(),
                refs: Vec::new(),
            });
            additions.last_mut().ok_or_else(stale)?
        };
        if let Some(copy) = changed.copy {
            entry.fields.insert(key.into(), copy);
            index.update_refs_after_edit(entry, Some(literals));
        } else {
            entry.owned_empty.insert(key.into());
        }
    }
    for entry in additions {
        file.insert_by_id(entry);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardent_core::config::Config;
    use ardent_core::layout;
    use ardent_core::structure::{Stamp, Structure};
    use ardent_core::view::ViewFile;
    use std::error::Error;
    use std::fs;
    use std::time::UNIX_EPOCH;

    const KEY: &str = "review.priority";
    const CONFIG: &str = "schema: 1
tag-definitions:
  review:
    color: '#222222'
    properties:
      priority: integer
    fields:
      review.priority: 3
  linked:
    color: '#123456'
    tags: [review]
  owned:
    color: '#334455'
    tags: [review]
    fields:
      review.priority: 5
";

    fn config(dir: &Path) -> Result<TagDefinitions, Box<dyn Error>> {
        Ok(Config::from_yaml(&fs::read_to_string(dir.join(config::FILE_NAME))?)?.tag_definitions)
    }

    fn source(dir: &Path, path: &str) -> io::Result<Outline> {
        let bytes = path.as_bytes();
        let mut outline = Outline::build("demo", path, bytes, &[]);
        outline.nodes[0].type_tag = "review".into();
        fs::write(dir.parent().ok_or_else(stale)?.join(path), bytes)?;
        let stamp = Stamp {
            size: bytes.len() as u64,
            mtime: UNIX_EPOCH,
            hash: structure::content_hash(bytes),
            format: "demo".into(),
            format_hash: "0".repeat(64),
            format_version: "1".into(),
        };
        let structure = Structure::new(stamp, outline.clone()).to_yaml()?;
        layout::write_atomic(dir, layout::structure_path(path), structure.as_bytes())?;
        Ok(outline)
    }

    fn target(defs: &TagDefinitions) -> io::Result<EditTarget> {
        let field = DeclarationField::PropertyInheritValue;
        let edit = defs.declaration_edit(KEY, field).ok_or_else(stale)?;
        Ok(EditTarget {
            kind: EditKind::Declaration {
                field,
                local: edit.local,
                member: edit.member,
            },
            field: KEY.into(),
            entry: edit.section.into(),
            row_name: field.name().into(),
            original: edit.value,
            node: String::new(),
            file: String::new(),
            plugin: String::new(),
        })
    }

    fn review(dir: &Path, report: &Report) -> io::Result<EditTarget> {
        let mut target = target(&report.tag_definitions)?;
        let effects = preview(
            dir,
            &target,
            &report.files,
            &report.tag_definitions,
            &report.values,
        )?;
        target.kind = EditKind::ChangeInheritance {
            writer: Box::new(target.kind),
            effects: Box::new(effects),
        };
        Ok(target)
    }

    #[test]
    fn preview_and_save_detach_format_types_and_nodes_reached_through_node()
    -> Result<(), Box<dyn Error>> {
        use crate::sync::{self, Project, Run, views};

        let temp = tempfile::tempdir()?;
        let project = Project::new(temp.path());
        let dir = temp.path().join(layout::ARDENT_DIR);
        let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        for name in ["markdown", "rust"] {
            let installed = dir.join("plugins").join(name);
            fs::create_dir_all(&installed)?;
            for file in ["plugin.yaml", "format.wasm"] {
                fs::copy(release.join(name).join(file), installed.join(file))?;
            }
        }
        let config = format!(
            "{CONFIG}formats: {{markdown: {{}}, rust: {{}}}}\ntag-extensions: {{system.node: {{tags: [review]}}}}\n"
        );
        fs::write(dir.join(config::FILE_NAME), config)?;
        fs::write(temp.path().join("notes.md"), "# Heading\n")?;
        fs::write(temp.path().join("lib.rs"), "fn example() {}\n")?;
        let report =
            sync::run_at(&project, Run::Browse { verify: None }).map_err(|why| why.to_string())?;
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        let edit = review(&dir, &report)?;
        let EditKind::ChangeInheritance { effects, .. } = &edit.kind else {
            return Err(stale().into());
        };
        for entity in ["#markdown.file", "#rust.file", "notes.md", "lib.rs"] {
            assert!(
                effects.entities.iter().any(|e| e == entity),
                "{entity} missing from {:?}",
                effects.entities
            );
        }
        views::save_edit(&project, &edit, "false", &|| true)?;
        for source in ["notes.md", "lib.rs"] {
            let saved =
                ViewFile::from_yaml(&fs::read_to_string(dir.join(view_path(source, TAG_VIEW)))?)?;
            assert!(
                saved.entries.iter().any(
                    |entry| entry.anchor.link.path == source && entry.owned_empty.contains(KEY)
                )
            );
        }
        Ok(())
    }

    #[test]
    fn off_on_detaches_only_unowned_entities_and_preserves_a_node_born_while_off()
    -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(layout::ARDENT_DIR);
        fs::create_dir(&dir)?;
        fs::write(dir.join(config::FILE_NAME), CONFIG)?;
        source(&dir, "first.md")?;
        let owned = source(&dir, "owned.md")?;
        let mut view = ViewFile::default();
        detach_nodes(
            &mut view,
            vec![NodeChange {
                entry: None,
                anchor: Anchor::for_node(&owned.nodes[0]),
                copy: None,
            }],
            KEY,
            &mut HashSet::new(),
            &AnchorIndex::new([]),
            &BTreeSet::new(),
        )?;
        view.entries[0].owned_empty.clear();
        view.entries[0]
            .fields
            .insert(KEY.into(), FieldValue::Integer(8));
        let existing = files::serialize(&view, MAX_SOURCE_BYTES)?;
        layout::write_atomic(&dir, "views/owned.md/@tags.yaml", existing.as_bytes())?;
        let mut report = Report {
            files: vec![("first.md".into(), None), ("owned.md".into(), None)],
            tag_definitions: config(&dir)?,
            outlines_complete: true,
            ..Default::default()
        };
        let disable = review(&dir, &report)?;
        let EditKind::ChangeInheritance { effects, .. } = &disable.kind else {
            return Err(stale().into());
        };
        assert_eq!(effects.entities, ["#linked", "first.md"]);
        assert!(commit(&dir, &report, &disable, "false", &|| false).is_err());
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, CONFIG);
        commit(&dir, &report, &disable, "false", &|| true)?;
        report.tag_definitions = config(&dir)?;
        assert!(
            report
                .tag_definitions
                .owned_empty_tag_fields("linked")
                .is_some_and(|s| s.contains(KEY))
        );
        assert_eq!(
            report
                .tag_definitions
                .tag_property_value("review", KEY)
                .as_deref(),
            Some("3")
        );
        assert_eq!(
            report
                .tag_definitions
                .tag_property_value("owned", KEY)
                .as_deref(),
            Some("5")
        );
        assert_eq!(
            fs::read_to_string(dir.join("views/owned.md/@tags.yaml"))?,
            existing
        );
        let empty = fs::read_to_string(dir.join("views/first.md/@tags.yaml"))?;
        assert!(
            ViewFile::from_yaml(&empty)?.entries[0]
                .owned_empty
                .contains(KEY)
        );
        source(&dir, "second.md")?;
        report.files.push(("second.md".into(), None));
        let enable = review(&dir, &report)?;
        let EditKind::ChangeInheritance { effects, .. } = &enable.kind else {
            return Err(stale().into());
        };
        assert_eq!(effects.entities, ["second.md"]);
        commit(&dir, &report, &enable, "true", &|| true)?;
        report.tag_definitions = config(&dir)?;
        assert!(
            ViewFile::from_yaml(&fs::read_to_string(dir.join("views/second.md/@tags.yaml"))?)?
                .entries[0]
                .owned_empty
                .contains(KEY)
        );
        assert_eq!(
            fs::read_to_string(dir.join("views/first.md/@tags.yaml"))?,
            empty
        );
        assert!(
            preview(
                &dir,
                &target(&report.tag_definitions)?,
                &report.files,
                &report.tag_definitions,
                &report.values
            )?
            .entities
            .is_empty()
        );
        Ok(())
    }

    #[test]
    fn required_copies_retain_typed_values_and_reference_identity() -> Result<(), Box<dyn Error>> {
        for (kind, yaml, typed) in [
            ("boolean", "false", FieldValue::Flag(false)),
            ("integer", "0", FieldValue::Integer(0)),
            (
                "reference",
                "'@[record.md]'",
                FieldValue::Text("@[record.md]".into()),
            ),
        ] {
            let project = tempfile::tempdir()?;
            let dir = project.path().join(layout::ARDENT_DIR);
            fs::create_dir(&dir)?;
            let settings = format!(
                "schema: 1\ntag-definitions:\n  review:\n    color: '#222222'\n    properties:\n      priority: {{type: {kind}, required: true}}\n    fields: {{review.priority: {yaml}}}\n  linked:\n    color: '#334455'\n    tags: [review]\n"
            );
            fs::write(dir.join(config::FILE_NAME), settings)?;
            let outline = source(&dir, "record.md")?;
            let mut report = Report {
                files: vec![("record.md".into(), None)],
                tag_definitions: config(&dir)?,
                outlines_complete: true,
                ..Default::default()
            };
            let disable = review(&dir, &report)?;
            let EditKind::ChangeInheritance { effects, .. } = &disable.kind else {
                return Err(stale().into());
            };
            assert_eq!(effects.entities, ["#linked", "record.md"]);
            commit(&dir, &report, &disable, "false", &|| true)?;
            let file = ViewFile::from_yaml(&fs::read_to_string(
                dir.join(view_path("record.md", TAG_VIEW)),
            )?)?;
            let entry = &file.entries[0];
            assert_eq!(entry.fields.get(KEY), Some(&typed));
            assert!(entry.owned_empty.is_empty());
            if kind == "reference" {
                assert_eq!(
                    entry.refs.as_slice(),
                    &[Anchor::for_node(&outline.nodes[0]).link]
                );
                let cfg = Config::from_yaml(&fs::read_to_string(dir.join(config::FILE_NAME))?)?;
                assert_eq!(cfg.refs, entry.refs);
            }
            report.tag_definitions = config(&dir)?;
            assert_eq!(
                report
                    .tag_definitions
                    .configured_property_values(KEY)
                    .find(|(owner, _)| *owner == "linked")
                    .map(|(_, value)| value),
                Some(typed)
            );
            source(&dir, "new.md")?;
            report.files.push(("new.md".into(), None));
            let diagnostic =
                review(&dir, &report).expect_err("new required property has no owned value");
            assert!(diagnostic.to_string().contains("new.md"));
            assert!(diagnostic.to_string().contains(KEY));
            assert!(!dir.join(view_path("new.md", TAG_VIEW)).exists());
        }
        Ok(())
    }

    #[test]
    fn a_missing_required_provider_names_its_affected_entity() -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(layout::ARDENT_DIR);
        fs::create_dir(&dir)?;
        let settings = "schema: 1\ntag-definitions: {review: {color: '#334455', properties: {priority: {type: integer, required: true}}}}\n";
        fs::write(dir.join(config::FILE_NAME), settings)?;
        source(&dir, "missing.md")?;
        let defs = config(&dir)?;
        let why = preview(
            &dir,
            &target(&defs)?,
            &[("missing.md".into(), None)],
            &defs,
            &ValuePlugins::default(),
        )
        .expect_err("required field cannot become empty");
        assert!(why.to_string().contains("missing.md"));
        assert!(why.to_string().contains(KEY));
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, settings);
        Ok(())
    }

    #[test]
    fn named_child_defaults_and_unreached_declarations_are_excluded() -> Result<(), Box<dyn Error>>
    {
        let project = CONFIG.replace(
            "    properties:",
            "    children: [note]\n    child-defaults: {note: {review.priority: 7}}\n    properties:",
        );
        let defs = Config::from_yaml(&project)?.tag_definitions;
        let mut outline = Outline::build("demo", "a.md", b"a", &[]);
        outline.nodes[0].type_tag = "review".into();
        for (name, type_tag) in [
            ("note", "review"),
            ("linked", "review"),
            ("other", "system.node"),
        ] {
            let mut child = outline.nodes[0].clone();
            child.label = name.into();
            child.kind = "item".into();
            child.path = format!("a.md#{name}");
            child.type_tag = type_tag.into();
            outline.nodes.push(child);
        }
        let mut affected = Affected::default();
        affected.outline(
            &defs,
            KEY,
            &outline,
            &view_path("a.md", TAG_VIEW),
            &Entries::default(),
        )?;
        assert_eq!(affected.effects.entities, ["a.md", "a.md#linked"]);
        Ok(())
    }

    #[test]
    fn intervening_source_changes_and_incomplete_scans_leave_the_config_untouched()
    -> Result<(), Box<dyn Error>> {
        let project = tempfile::tempdir()?;
        let dir = project.path().join(layout::ARDENT_DIR);
        fs::create_dir(&dir)?;
        fs::write(dir.join(config::FILE_NAME), CONFIG)?;
        source(&dir, "first.md")?;
        let report = Report {
            files: vec![("first.md".into(), None)],
            tag_definitions: config(&dir)?,
            outlines_complete: true,
            ..Default::default()
        };
        let edit = review(&dir, &report)?;
        fs::write(project.path().join("first.md"), "another revision")?;
        assert!(commit(&dir, &report, &edit, "false", &|| true).is_err());
        assert!(
            preview(
                &dir,
                &edit,
                &[("first.md".into(), Some("unreadable".into()))],
                &report.tag_definitions,
                &report.values
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(dir.join(config::FILE_NAME))?, CONFIG);
        assert!(!dir.join("views/first.md/@tags.yaml").exists());
        Ok(())
    }
}
