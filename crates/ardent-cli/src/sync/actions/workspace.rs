use std::borrow::Cow;
use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ardent_core::actions::{ActionParameter, ReviewedReplacement};
use ardent_core::config;
use ardent_core::outline::{Node, Outline};
use ardent_core::structure;
use ardent_core::view::FieldValue;
use ardent_format::{MAX_SOURCE_BYTES, patterns};
use serde::{Deserialize, Serialize};

use crate::sync::{Project, settings, source, source_insertion};
use crate::{tracked, xdg};

/// The host chooses the authority that resolves grants for each registered action ID.
#[derive(Clone)]
pub(crate) struct WorkspaceRegistration {
    pub id: String,
    pub resolver: Arc<dyn WorkspaceResolver>,
    pub provider: Arc<dyn WorkspaceProvider>,
}

pub(crate) trait WorkspaceResolver: Send + Sync {
    fn supports_projection(&self) -> bool {
        false
    }
    /// Identify resolution inputs outside the project source snapshot.
    fn revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String>;
    /// Resolve the selected declaration's permitted writes independently of the proposed edit.
    /// A rename adapter obtains declaration and reference locations from its resolver and binds
    /// their new text to the requested name before asking for the rename edit.
    fn resolve_write_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<SourceReplacement>>;
    /// Recheck authority before publication or recovery, including live semantic inputs.
    fn fresh_reference_scope(
        &self,
        _snapshot: &WorkspaceSnapshot,
        _node: &Node,
        _arguments: &[FieldValue],
        _active: &dyn Fn() -> bool,
    ) -> io::Result<Option<Vec<SourceReplacement>>> {
        // A resolver with exhaustive revision inputs needs only the host's revision check.
        Ok(None)
    }
}

pub(crate) trait WorkspaceProvider: Send + Sync {
    fn parameters(&self) -> Vec<ActionParameter>;
    fn result(&self) -> &str;
    fn supports(&self, node: &Node, active: &dyn Fn() -> bool) -> bool;
    fn supports_projection(&self) -> bool {
        false
    }
    fn prepare(
        &self,
        snapshot: &WorkspaceSnapshot,
        node: &Node,
        arguments: &[FieldValue],
        scope: &[SourceReplacement],
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit>;
}

pub(crate) struct ProviderEdit {
    pub result_path: String,
    pub replacements: Vec<SourceReplacement>,
}

#[derive(Clone)]
pub(crate) struct SourceReplacement {
    pub file: String,
    pub range: Range<usize>,
    pub old: String,
    pub new: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkspaceRevisions {
    pub files: BTreeMap<String, String>,
    pub resolver: String,
    pub project_settings: String,
    pub user_settings: Option<String>,
}

pub(crate) struct WorkspaceSnapshot {
    root: PathBuf,
    projected: BTreeMap<String, Vec<u8>>,
    revisions: WorkspaceRevisions,
}

impl WorkspaceSnapshot {
    pub(crate) fn for_resolver(
        project: &Project,
        resolver: &dyn WorkspaceResolver,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        let mut snapshot = Self::capture(project, "", active)?;
        snapshot.revisions.resolver = resolver.revision(snapshot.files(), active)?;
        Ok(snapshot)
    }

    pub(crate) fn capture(
        project: &Project,
        resolver_revision: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Self> {
        let user = xdg::config_dir();
        let (config, project_text) =
            settings::load_snapshot(&project.root, user.as_deref(), settings::Read::Browse)
                .map_err(|error| io::Error::other(error.to_string()))?;
        let exclude =
            patterns::compile(&project.root, config.exclude.as_deref().unwrap_or_default())
                .map_err(io::Error::other)?;
        let files = tracked::project_files(&project.root, exclude, None, active)?;
        if !files.errors.is_empty() {
            return Err(io::Error::other(files.errors.join("\n")));
        }
        let user_settings = match user.map(|dir| std::fs::read(dir.join(config::FILE_NAME))) {
            Some(Ok(bytes)) => Some(structure::content_hash(&bytes)),
            None => None,
            Some(Err(error)) if error.kind() == io::ErrorKind::NotFound => None,
            Some(Err(error)) => return Err(error),
        };
        let mut revisions = BTreeMap::new();
        for path in files.paths {
            let file = source_insertion::open_project_file(&project.root, Path::new(&path))?;
            let revision = source::content_revision(&file, active)?;
            revisions.insert(path, revision);
        }
        Ok(Self {
            root: project.root.clone(),
            projected: BTreeMap::new(),
            revisions: WorkspaceRevisions {
                files: revisions,
                resolver: resolver_revision.to_owned(),
                project_settings: structure::content_hash(project_text.as_bytes()),
                user_settings,
            },
        })
    }

    /// Include in-scope files even when their format is unknown or their contents are binary.
    pub(crate) fn files(&self) -> &BTreeMap<String, String> {
        &self.revisions.files
    }

    /// Read requested bytes on demand and bind them to the snapshot before giving them to a provider.
    pub(crate) fn source(&self, path: &str) -> io::Result<Cow<'_, [u8]>> {
        let revision = self.files().get(path).ok_or_else(|| outside_scope(path))?;
        if let Some(bytes) = self.projected.get(path) {
            return Ok(Cow::Borrowed(bytes));
        }
        let file = source_insertion::open_project_file(&self.root, Path::new(path))?;
        let size = file.metadata()?.len();
        let bytes = source::read(file, size, MAX_SOURCE_BYTES)?;
        if structure::content_hash(&bytes) != *revision {
            return Err(io::Error::other(format!(
                "{path} changed. Preview the action again."
            )));
        }
        Ok(Cow::Owned(bytes))
    }

    pub(crate) fn revisions(&self) -> WorkspaceRevisions {
        self.revisions.clone()
    }

    pub(super) fn overlays(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.projected
    }

    pub(crate) fn project(&mut self, file: &str, bytes: Vec<u8>) -> io::Result<()> {
        let revision = self
            .revisions
            .files
            .get_mut(file)
            .ok_or_else(|| outside_scope(file))?;
        let hash = structure::content_hash(&bytes);
        if *revision == hash {
            return Ok(());
        }
        *revision = hash;
        self.projected.insert(file.to_owned(), bytes);
        Ok(())
    }

    pub(crate) fn prepare(
        &self,
        registration: &WorkspaceRegistration,
        node: &Node,
        arguments: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedWorkspaceEdit> {
        let scope = registration
            .resolver
            .resolve_write_scope(self, node, arguments, active)?;
        let answer = registration
            .provider
            .prepare(self, node, arguments, &scope, active)?;
        if registration.resolver.revision(self.files(), active)? != self.revisions.resolver {
            return Err(io::Error::other(
                "Resolution changed. Preview the action again.",
            ));
        }
        self.validate(answer, &scope, active)
    }

    fn validate(
        &self,
        edit: ProviderEdit,
        scope: &[SourceReplacement],
        active: &dyn Fn() -> bool,
    ) -> io::Result<PreparedWorkspaceEdit> {
        if edit.replacements.is_empty() {
            return Err(io::Error::other("The action has no replacements to review"));
        }
        let result_file = super::source_file(&edit.result_path);
        if !self.files().contains_key(&result_file) {
            return Err(outside_scope(&result_file));
        }
        let mut grouped = BTreeMap::<String, Vec<SourceReplacement>>::new();
        for replacement in edit.replacements {
            grouped
                .entry(replacement.file.clone())
                .or_default()
                .push(replacement);
        }
        let mut files = BTreeMap::new();
        let mut replacements = Vec::new();
        for (file, mut edits) in grouped {
            let before = self.source(&file)?;
            edits.sort_by_key(|edit| (edit.range.start, edit.range.end));
            let mut end = 0;
            let mut last_start = None;
            let mut after = Vec::new();
            for edit in edits {
                check_active(active)?;
                let start = edit.range.start;
                if start < end || last_start == Some(start) {
                    return Err(io::Error::other(format!(
                        "Overlapping or ambiguous replacements in {file}"
                    )));
                }
                if before.get(edit.range.clone()) != Some(edit.old.as_bytes()) {
                    return Err(io::Error::other(format!(
                        "Replacement does not match the reviewed bytes in {file}"
                    )));
                }
                let replacement = ReviewedReplacement::from_range(
                    &file,
                    None,
                    &before,
                    edit.range.clone(),
                    &edit.new,
                )?;
                append(&mut after, &before[end..start])?;
                append(&mut after, edit.new.as_bytes())?;
                replacements.push(replacement);
                last_start = Some(start);
                end = edit.range.end;
            }
            append(&mut after, &before[end..])?;
            files.insert(
                file,
                WorkspaceFile {
                    before: before.into_owned(),
                    after,
                },
            );
        }
        verify_scope(&replacements, scope, active)?;
        Ok(PreparedWorkspaceEdit {
            result_path: edit.result_path,
            files,
            replacements,
            revisions: self.revisions(),
        })
    }
}

/// Require the exact paths, ranges and byte substitutions authorized by the resolver.
pub(super) fn verify_scope(
    replacements: &[ReviewedReplacement],
    scope: &[SourceReplacement],
    active: &dyn Fn() -> bool,
) -> io::Result<()> {
    let mut permitted = BTreeMap::new();
    for r in scope {
        let location = (r.file.as_str(), r.range.start, r.range.end);
        let replacement = (r.old.as_bytes(), r.new.as_bytes());
        if permitted
            .insert(location, replacement)
            .is_some_and(|prior| prior != replacement)
        {
            return Err(io::Error::other(format!(
                "Conflicting action grants in {} at {:?}",
                r.file, r.range
            )));
        }
    }
    for replacement in replacements {
        check_active(active)?;
        let range = replacement.start..replacement.end;
        if permitted.remove(&(replacement.file.as_str(), range.start, range.end))
            != Some((replacement.old.as_bytes(), replacement.new.as_bytes()))
        {
            return Err(io::Error::other(format!(
                "Replacement in {} at {range:?} is outside the action grant",
                replacement.file
            )));
        }
    }
    if let Some(((file, start, end), _)) = permitted.first_key_value() {
        return Err(io::Error::other(format!(
            "The proposed edit omits a resolved replacement in {file} at {start}..{end}"
        )));
    }
    Ok(())
}

pub(super) fn check_active(active: &dyn Fn() -> bool) -> io::Result<()> {
    if active() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Review cancelled",
        ))
    }
}

fn append(candidate: &mut Vec<u8>, bytes: &[u8]) -> io::Result<()> {
    if candidate.len().saturating_add(bytes.len()) > MAX_SOURCE_BYTES {
        return Err(io::Error::other(
            "Edited source exceeds the format size limit",
        ));
    }
    candidate.extend_from_slice(bytes);
    Ok(())
}

fn outside_scope(file: &str) -> io::Error {
    io::Error::other(format!("{file} is outside the project's source scope"))
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct WorkspaceFile {
    #[serde(with = "file_bytes")]
    pub before: Vec<u8>,
    #[serde(with = "file_bytes")]
    pub after: Vec<u8>,
}

mod file_bytes {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use serde::{Deserialize, Deserializer, Serializer, de};

    pub(super) fn serialize<S: Serializer>(bytes: &[u8], out: S) -> Result<S::Ok, S::Error> {
        out.serialize_str(&STANDARD.encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<u8>, D::Error> {
        STANDARD
            .decode(String::deserialize(input)?)
            .map_err(de::Error::custom)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PreparedWorkspaceEdit {
    pub result_path: String,
    pub files: BTreeMap<String, WorkspaceFile>,
    pub replacements: Vec<ReviewedReplacement>,
    pub revisions: WorkspaceRevisions,
}

impl PreparedWorkspaceEdit {
    pub(crate) fn locate(
        &mut self,
        project: &Project,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        for (file, input) in &self.files {
            check_active(active)?;
            let Ok((outline, _)) = project.agent_outline(file, &input.before, active) else {
                continue;
            };
            for replacement in self.replacements.iter_mut().filter(|r| &r.file == file) {
                replacement.node = enclosing_node(&outline, replacement);
            }
        }
        check_active(active)
    }
}

pub(super) fn enclosing_node(
    outline: &Outline,
    replacement: &ReviewedReplacement,
) -> Option<String> {
    outline
        .nodes
        .iter()
        .rev()
        .filter_map(|node| {
            let range = node.source_range()?;
            (range.start <= replacement.start && replacement.end <= range.end)
                .then_some((range.len(), &node.path))
        })
        .min_by_key(|(length, _)| *length)
        .map(|(_, path)| path.clone())
}

#[cfg(test)]
pub(crate) mod tests;
