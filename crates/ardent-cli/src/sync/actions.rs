//! Discover and submit source edits against a freshly verified project snapshot.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::Path;

use ardent_core::actions::{
    ActionChoice, AvailableActions, CreateSignature, Created, InspectedActions, NodeAction,
    PropertyAction, SourceActions,
};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::outline::Outline;
use ardent_core::properties::EditTarget;
use ardent_core::structure;
use ardent_core::tags::TagDefinitions;
use ardent_format::FormatPlugin;

mod choices;
mod deletion;
mod discovery;
mod node_edits;
mod properties;
pub(crate) use properties::{owner_grants, unambiguous};

use super::{Project, Report, Run, source, source_insertion, views};

struct Selection {
    tags: views::ActionTags,
    lock: File,
    file: String,
    bytes: Vec<u8>,
    outline: Outline,
    tag_outline: Option<Outline>,
    index: Option<usize>,
    plugin: FormatPlugin,
    signatures: Vec<CreateSignature>,
    disabled_actions: BTreeMap<String, BTreeSet<String>>,
    definitions: TagDefinitions,
}

impl Selection {
    fn tag_outline(&self) -> &Outline {
        self.tag_outline.as_ref().unwrap_or(&self.outline)
    }

    fn create_offers(&self) -> impl Iterator<Item = &CreateSignature> {
        let disabled = self
            .index
            .and_then(|index| self.disabled_actions.get(&self.outline.nodes[index].path));
        self.signatures.iter().filter(move |signature| {
            disabled
                .is_none_or(|keys| !keys.contains(&format!("create-node {}", signature.child_type)))
        })
    }
}

fn action_revision(plugin: &FormatPlugin, hash: &str) -> String {
    structure::action_revision(hash, &plugin.name, &plugin.format_hash)
}

pub(crate) fn source_file(node_path: &str) -> String {
    let mut file = String::new();
    let mut chars = node_path.chars();
    while let Some(c) = chars.next() {
        match c {
            '#' => break,
            '\\' => file.extend(chars.next()),
            other => file.push(other),
        }
    }
    file
}

fn refresh(project: &Project, file: &str, lock: File) -> io::Result<Report> {
    super::run_with_lock(
        project,
        Run::Browse { verify: Some(file) },
        Some(lock),
        None,
    )
    .map_err(|error| io::Error::other(error.to_string()))
}

fn tracked(report: &Report, file: &str) -> io::Result<()> {
    match report.files.iter().find(|(path, _)| path == file) {
        Some((_, None)) => Ok(()),
        Some((_, Some(error))) => Err(io::Error::other(error.clone())),
        None => Err(io::Error::other(format!("{file}: source is not tracked"))),
    }
}

fn try_project_lock(dir: &Path) -> io::Result<File> {
    let (_, file) =
        super::open_project_lock(dir).map_err(|error| io::Error::other(error.to_string()))?;
    file.try_lock().map_err(|error| match error {
        std::fs::TryLockError::WouldBlock => io::Error::new(
            io::ErrorKind::WouldBlock,
            "Project is busy. Retry after sync.",
        ),
        std::fs::TryLockError::Error(error) => error,
    })?;
    Ok(file)
}

fn project_lock(dir: &Path, revision: Option<&str>) -> io::Result<File> {
    match revision {
        Some(_) => try_project_lock(dir),
        None => super::lock(dir).map_err(|error| io::Error::other(error.to_string())),
    }
}

fn permitted_signatures(
    plugin: &mut FormatPlugin,
    bytes: &[u8],
    index: usize,
    type_tag: &str,
    definitions: &TagDefinitions,
    assigned: impl FnOnce(&TagDefinitions) -> io::Result<Vec<String>>,
) -> io::Result<Vec<CreateSignature>> {
    let mut signatures = plugin
        .create_signatures(bytes, index)
        .map_err(io::Error::other)?;
    if signatures.is_empty() {
        return Ok(signatures);
    }
    let mut grants = definitions
        .create_grants(type_tag, &[])
        .map_err(io::Error::other)?;
    if signatures
        .iter()
        .any(|s| !grants.contains(s.child_type.as_str()))
    {
        match assigned(definitions).and_then(|tags| {
            definitions
                .create_grants(type_tag, &tags)
                .map_err(io::Error::other)
        }) {
            Ok(assigned) => grants.extend(assigned),
            Err(error) if grants.is_empty() => return Err(error),
            Err(_) => {}
        }
    }
    signatures.retain(|signature| grants.contains(signature.child_type.as_str()));
    Ok(signatures)
}

fn refresh_after_edit(project: &Project, file: &str, lock: File) -> io::Result<()> {
    let mut report = refresh(project, file, lock)?;
    tracked(&report, file)?;
    for (path, error) in report.files {
        if let Some(error) = error {
            report.errors.push(format!("{path}: {error}"));
        }
    }
    if report.errors.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(report.errors.join("\n")))
    }
}

impl Project {
    pub(crate) fn agent_outline(
        &self,
        file: &str,
        bytes: &[u8],
        active: &dyn Fn() -> bool,
    ) -> io::Result<(Outline, String)> {
        let (mut plugin, mut definitions) = discovery::format(self, file, Some(active))?;
        let mut outline = plugin.outline(file, bytes).map_err(io::Error::other)?;
        let formats = plugin.tag_definitions().map_err(io::Error::other)?;
        super::tag_definitions::extend_document(&mut definitions, formats, &outline);
        views::children::document(
            &self.root.join(ARDENT_DIR),
            file,
            &mut outline,
            &definitions,
            &self
                .browse_conflicts
                .read()
                .unwrap_or_else(|e| e.into_inner()),
        )?;
        Ok((
            outline,
            action_revision(&plugin, &structure::content_hash(bytes)),
        ))
    }

    fn select(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
    ) -> io::Result<Selection> {
        let dir = self.root.join(ARDENT_DIR);
        let lock = if hosted.is_some() {
            try_project_lock(&dir)?
        } else {
            project_lock(&dir, revision)?
        };
        self.select_locked(parent, revision, hosted, lock)
    }

    fn select_for_inspection(
        &self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Selection> {
        let lock = super::edit_lock(&self.root.join(ARDENT_DIR), active)
            .map_err(|error| io::Error::other(error.to_string()))?;
        self.select_locked(node, Some(revision), None, lock)
    }

    fn select_locked(
        &self,
        parent: &str,
        revision: Option<&str>,
        hosted: Option<&dyn Fn() -> bool>,
        lock: File,
    ) -> io::Result<Selection> {
        let dir = self.root.join(ARDENT_DIR);
        let file = source_file(parent);
        let (mut plugin, mut definitions) = discovery::format(self, &file, hosted)?;
        let bytes = match hosted {
            Some(active) => self.outline_source(&file, active)?,
            None => source::read_relative(&self.root, Path::new(&file))?,
        };
        if revision.is_some_and(|expected| {
            expected != action_revision(&plugin, &structure::content_hash(&bytes))
        }) {
            return Err(io::Error::other(
                "Source changed. Review the action again on the current revision.",
            ));
        }
        let outline = plugin.outline(&file, &bytes).map_err(io::Error::other)?;
        let index = outline.nodes.iter().position(|node| node.path == parent);
        let formats = plugin.tag_definitions().map_err(io::Error::other)?;
        super::tag_definitions::extend_document(&mut definitions, formats, &outline);
        let conflicts = self
            .browse_conflicts
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let tags = views::ActionTags::load(&dir, &file, conflicts)?;
        let tag_outline = tags.compose_local(&outline, &definitions)?;
        let anchors = tag_outline.as_ref().unwrap_or(&outline);
        let signatures = match index {
            Some(index) => {
                let node = &outline.nodes[index];
                permitted_signatures(
                    &mut plugin,
                    &bytes,
                    index,
                    &node.type_tag,
                    &definitions,
                    |definitions| {
                        tags.lookup(&file, anchors)
                            .assigned(node, &bytes, definitions)
                    },
                )?
            }
            None => Vec::new(),
        };
        let disabled_actions = tags.disabled_actions(&file, anchors, &definitions)?;
        Ok(Selection {
            tags,
            disabled_actions,
            lock,
            file,
            bytes,
            outline,
            tag_outline,
            index,
            plugin,
            signatures,
            definitions,
        })
    }

    pub(crate) fn set_action_enabled(
        &self,
        target: &EditTarget,
        revision: &str,
        value: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        let enabled = value
            .parse::<bool>()
            .map_err(|_| io::Error::other("enabled must be true or false"))?;
        let original = target.original.parse::<bool>().map_err(io::Error::other)?;
        let dir = self.root.join(ARDENT_DIR);
        let lock = super::edit_lock(&dir, active).map_err(|e| io::Error::other(e.to_string()))?;
        let mut selected = self.select_locked(&target.node, Some(revision), None, lock)?;
        let index = selected
            .index
            .ok_or_else(|| io::Error::other("The action's target no longer exists."))?;
        let currently_enabled = selected.offered_action(&target.field)?;
        if original != currently_enabled {
            return Err(io::Error::other(
                "Action settings changed. Inspect the action again.",
            ));
        }
        if enabled == original {
            return Ok(());
        }
        views::save_action_enabled(
            &dir,
            &selected.file,
            (selected.tag_outline(), &selected.definitions),
            &selected.outline.nodes[index],
            &target.field,
            enabled,
            active,
        )
    }

    pub(crate) fn discover(
        &self,
        parent: &str,
        revision: Option<&str>,
    ) -> io::Result<Vec<CreateSignature>> {
        Ok(self
            .select(parent, revision, None)?
            .create_offers()
            .cloned()
            .collect())
    }

    pub(crate) fn execute(
        &self,
        parent: &str,
        revision: Option<&str>,
        child_type: &str,
        args: &[String],
    ) -> io::Result<Created> {
        Ok(self.create_at(parent, revision, child_type, args, None)?.0)
    }

    pub(crate) fn create_at(
        &self,
        parent: &str,
        revision: Option<&str>,
        child_type: &str,
        args: &[String],
        hosted: Option<&dyn Fn() -> bool>,
    ) -> io::Result<(Created, String)> {
        let mut selection = self.select(parent, revision, hosted)?;
        let index = selection
            .index
            .filter(|_| {
                selection
                    .create_offers()
                    .any(|s| s.child_type == child_type)
            })
            .ok_or_else(|| {
                io::Error::other(format!(
                    "create-node {child_type} is not permitted on {parent}"
                ))
            })?;
        let insertion = selection
            .plugin
            .prepare_create(&selection.bytes, index, child_type, args)
            .map_err(io::Error::other)?;
        let (node_path, published_revision) = source_insertion::commit(
            &self.root,
            &selection.file,
            &selection.bytes,
            &selection.outline.nodes[index],
            child_type,
            insertion,
            &mut selection.plugin,
        )?;
        let refresh_error = refresh_after_edit(self, &selection.file, selection.lock)
            .err()
            .map(|error| error.to_string());
        Ok((
            Created {
                node_path,
                refresh_error,
            },
            action_revision(&selection.plugin, &published_revision),
        ))
    }
}

impl SourceActions for Project {
    fn available(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<AvailableActions> {
        Ok(self
            .select_for_inspection(node, revision, active)?
            .collect_offers(node, None)?
            .0)
    }

    fn inspect_actions(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<InspectedActions> {
        self.select_for_inspection(node, revision, active)?
            .inspected(node)
    }

    fn action_choices(
        &mut self,
        node: &str,
        revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<(AvailableActions, Vec<ActionChoice>)> {
        self.select_for_inspection(node, revision, active)?
            .choices(node, active)
    }

    fn properties(&mut self, node: &str, revision: &str) -> io::Result<Vec<PropertyAction>> {
        self.discover_properties(node, Some(revision))
    }

    fn set_property(
        &mut self,
        node: &str,
        revision: &str,
        property: &str,
        value: &str,
    ) -> io::Result<Created> {
        Ok(self
            .set_property_at(node, Some(revision), property, value)?
            .0)
    }
    fn edit_node(
        &mut self,
        node: &str,
        revision: &str,
        action: NodeAction,
        value: &str,
    ) -> io::Result<Created> {
        Ok(self
            .edit_node_at(node, Some(revision), action, value, None)?
            .0)
    }

    fn delete(&mut self, node: &str, revision: &str) -> io::Result<Created> {
        self.delete_at(node, Some(revision), None)
            .map(|result| result.0)
    }

    fn refresh(&mut self, node_path: &str) -> io::Result<()> {
        let file = source_file(node_path);
        let lock = try_project_lock(&self.root.join(ARDENT_DIR))?;
        refresh_after_edit(self, &file, lock)
    }

    fn list(&mut self, parent: &str, revision: &str) -> io::Result<Vec<CreateSignature>> {
        self.discover(parent, Some(revision))
    }

    fn create(
        &mut self,
        parent: &str,
        revision: &str,
        child_type: &str,
        arguments: &[String],
    ) -> io::Result<Created> {
        self.execute(parent, Some(revision), child_type, arguments)
    }
}
