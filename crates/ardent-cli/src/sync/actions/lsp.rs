//! Adapt one plugin command to the host's independently resolved write scope and reviewed edit.
mod executable;
mod replies;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ardent_core::actions::ActionParameter;
use ardent_core::config::{self, ConfigScope};
use ardent_core::outline::{self, Node};
use ardent_core::structure;
use ardent_core::view::FieldValue;
use ardent_format::FormatPlugin;
use serde_json::{Value, json};

use super::lsp_session::{self, Encoding, Session};
use super::workspace::{
    ProviderEdit, SourceReplacement, WorkspaceProvider, WorkspaceRegistration, WorkspaceResolver,
    WorkspaceSnapshot,
};
use super::{Project, Selection};
use crate::xdg;

fn error(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

#[derive(Clone, Default)]
pub(crate) struct Connections(Arc<Mutex<BTreeMap<String, Documents>>>);

struct Documents {
    executable: PathBuf,
    session: Session,
    open: BTreeMap<String, OpenDocument>,
    snapshot: Option<String>,
}

struct OpenDocument {
    hash: String,
    version: i64,
    incremental_end: Option<Value>,
}

impl Documents {
    fn sync(&mut self, uri: &str, language: &str, text: &str) -> io::Result<i64> {
        let hash = structure::content_hash(text.as_bytes());
        let version = match self.open.get(uri) {
            Some(open) if open.hash == hash => return Ok(open.version),
            Some(open) => {
                let next = open.version + 1;
                let mut change = json!({"text": text});
                if let Some(end) = &open.incremental_end {
                    change["range"] = json!({"start":{"line":0,"character":0},"end":end});
                }
                self.session.notify(
                    "textDocument/didChange",
                    json!({
                        "textDocument":{"uri":uri,"version":next},"contentChanges":[change]
                    }),
                )?;
                next
            }
            None => {
                self.session.notify(
                    "textDocument/didOpen",
                    json!({
                        "textDocument":{"uri":uri,"version":1,"languageId":language,"text":text}
                    }),
                )?;
                1
            }
        };
        let sync = &self.session.capabilities["textDocumentSync"];
        let incremental_end = (sync.get("change").unwrap_or(sync).as_u64() == Some(2))
            .then(|| self.session.encoding.position(text, text.len()))
            .transpose()?;
        self.open.insert(
            uri.into(),
            OpenDocument {
                hash,
                version,
                incremental_end,
            },
        );
        Ok(version)
    }

    fn close_other_documents(&mut self, keep: &str) -> io::Result<()> {
        let others: Vec<_> = self
            .open
            .keys()
            .filter(|uri| uri.as_str() != keep)
            .cloned()
            .collect();
        for uri in others {
            self.session
                .notify("textDocument/didClose", json!({"textDocument":{"uri":uri}}))?;
            self.open.remove(&uri);
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Server {
    package: String,
    connections: Connections,
    root: PathBuf,
    executable: PathBuf,
    language: String,
}

impl Server {
    fn configured(project: &Project, plugin: &FormatPlugin) -> io::Result<Self> {
        let declaration = plugin
            .language_server
            .as_ref()
            .ok_or_else(|| error("No language server declared"))?;
        let path = xdg::config_dir()
            .ok_or_else(|| error("Language server disabled in User Settings"))?
            .join(config::FILE_NAME);
        let text = fs::read_to_string(path).map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                error("Language server disabled in User Settings")
            } else {
                e
            }
        })?;
        let settings = ConfigScope::User
            .browse_settings(&text)
            .map_err(io::Error::other)?;
        let preferences = settings
            .language_servers
            .get(&plugin.name)
            .ok_or_else(|| error("Language server disabled in User Settings"))?;
        let executable = preferences
            .executable
            .clone()
            .or_else(|| {
                (plugin.name == "rust")
                    .then(ardent_format::bundled_rust_server)
                    .flatten()
            })
            .ok_or_else(|| error("Choose a language server executable in User Settings"))?;
        let root = project.root.canonicalize()?;
        let executable = executable::resolve(&executable, &root)?;
        Ok(Self {
            package: plugin.name.clone(),
            connections: project.language_servers.clone(),
            root,
            executable,
            language: declaration.language.clone(),
        })
    }

    fn connected<T>(
        &self,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut servers = self
            .connections
            .0
            .lock()
            .map_err(|_| error("Language server session unavailable"))?;
        if servers
            .get_mut(&self.package)
            .is_some_and(|d| d.executable != self.executable || !d.session.is_running())
        {
            servers.remove(&self.package);
        }
        let docs = match servers.entry(self.package.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => e.insert(self.start(active)?),
        };
        call(docs)
    }

    fn start(&self, active: &dyn Fn() -> bool) -> io::Result<Documents> {
        Ok(Documents {
            executable: self.executable.clone(),
            session: Session::start(&self.executable, &self.root, active)?,
            open: BTreeMap::new(),
            snapshot: None,
        })
    }

    fn capability(&self, active: &dyn Fn() -> bool) -> io::Result<()> {
        self.connected(active, |d| {
            for capability in ["renameProvider", "referencesProvider"] {
                if !advertised(&d.session.capabilities[capability]) {
                    return Err(error(format!("Language server lacks {capability}")));
                }
            }
            Ok(())
        })
    }

    fn uri(&self, file: &str) -> io::Result<String> {
        lsp_session::file_uri(&self.root.join(file))
    }
}

fn advertised(value: &Value) -> bool {
    value == &Value::Bool(true) || value.is_object()
}

#[derive(Clone)]
pub(super) struct Target {
    server: Result<Server, String>,
    file: String,
    selection: Range<usize>,
    rename: Option<Arc<Rename>>,
}

impl Target {
    pub(super) fn for_selection(
        project: &Project,
        plugin: &mut FormatPlugin,
        outline: &outline::Outline,
        index: usize,
        file: &str,
        bytes: &[u8],
    ) -> Option<Self> {
        let node = outline.nodes.get(index)?;
        let metadata = plugin.language_server.as_ref()?;
        let command = metadata
            .commands
            .iter()
            .find(|c| c.prototype == "lsp.rename" && c.owner_types.contains(&node.type_tag))
            .cloned();
        let server = Server::configured(project, plugin).map_err(|e| e.to_string());
        let rename = (|| {
            let server = server.as_ref().ok()?.clone();
            let command = command?;
            let parent = outline::parent_path(&node.path)?;
            if !command.parent_types.is_empty()
                && !outline
                    .nodes
                    .iter()
                    .any(|p| p.path == parent && command.parent_types.contains(&p.type_tag))
            {
                return None;
            }
            let identifier =
                plugin
                    .property_edits(bytes, index)
                    .ok()?
                    .into_iter()
                    .find(|edit| {
                        edit.key() == "system.root.name"
                            && node.range.start <= edit.range.start
                            && edit.range.end <= node.range.end
                    })?;
            Some(Arc::new(Rename {
                server,
                file: file.to_owned(),
                identifier: identifier.range,
                command_id: command.id,
                parameters: command.parameters,
                plugin: plugin.clone(),
                index,
            }))
        })();
        Some(Self {
            server,
            file: file.to_owned(),
            selection: node.range.clone(),
            rename,
        })
    }

    pub(super) fn registration(&self) -> Option<WorkspaceRegistration> {
        let r = self.rename.as_ref()?;
        Some(WorkspaceRegistration {
            id: r.command_id.clone(),
            resolver: r.clone(),
            provider: r.clone(),
        })
    }

    pub(super) fn rename_id(&self, active: &dyn Fn() -> bool) -> io::Result<&str> {
        let server = self.server.as_ref().map_err(|e| error(e.clone()))?;
        let rename = self
            .rename
            .as_ref()
            .ok_or_else(|| error("This node has no semantic rename target"))?;
        server.capability(active)?;
        Ok(&rename.command_id)
    }

    pub(super) fn refactorings(
        &self,
        bytes: &[u8],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<String>> {
        let Ok(server) = &self.server else {
            return Ok(Vec::new());
        };
        let uri = server.uri(&self.file)?;
        let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
        server.connected(active, |docs| {
            if !advertised(&docs.session.capabilities["codeActionProvider"]) {
                return Ok(Vec::new());
            }
            docs.snapshot = None;
            docs.close_other_documents(&uri)?;
            docs.sync(&uri, &server.language, text)?;
            let encoding = docs.session.encoding;
            let range = json!({
                "start": encoding.position(text, self.selection.start)?,
                "end": encoding.position(text, self.selection.end)?,
            });
            let params = json!({
                "textDocument": {"uri": uri},
                "range": range,
                "context": {"diagnostics": [], "only": ["refactor"]},
            });
            let actions = docs
                .session
                .request("textDocument/codeAction", params, active)?;
            replies::refactoring_titles(&actions)
        })
    }
}

pub(crate) fn unavailable(project: &Project, plugin: &FormatPlugin) -> Option<String> {
    Server::configured(project, plugin)
        .and_then(|server| {
            let mut sessions = server
                .connections
                .0
                .try_lock()
                .map_err(|_| error("Language server is busy"))?;
            let docs = sessions
                .get_mut(&server.package)
                .filter(|docs| docs.executable == server.executable)
                .ok_or_else(|| error("Language server has not connected"))?;
            if !docs.session.is_running() {
                return Err(error("Language server is offline"));
            }
            if ["renameProvider", "referencesProvider"]
                .iter()
                .all(|key| advertised(&docs.session.capabilities[*key]))
            {
                Ok(())
            } else {
                Err(error("Server does not support semantic rename"))
            }
        })
        .err()
        .map(|e| e.to_string())
}

struct Rename {
    plugin: FormatPlugin,
    index: usize,
    server: Server,
    command_id: String,
    parameters: Vec<ActionParameter>,
    file: String,
    identifier: Range<usize>,
}

impl Rename {
    fn with_target<T>(
        &self,
        snapshot: &WorkspaceSnapshot,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents, Value) -> io::Result<T>,
    ) -> io::Result<T> {
        let uri = self.server.uri(&self.file)?;
        let bytes = snapshot.source(&self.file)?;
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        self.server.connected(active, |docs| {
            // Closed callers and Cargo metadata can change while the server is idle.
            // Tie its semantic index to the same full project revision TASK-39 will approve.
            let revision = structure::content_hash(&serde_json::to_vec(&(
                &self.plugin.revision_hash,
                snapshot.files(),
            ))?);
            if docs.snapshot.as_ref() != Some(&revision) {
                *docs = self.server.start(active)?;
                let patterns =
                    ardent_format::patterns::compile(&self.server.root, &self.plugin.default_files)
                        .map_err(io::Error::other)?;
                for path in snapshot
                    .files()
                    .keys()
                    .filter(|path| patterns.matched(path, false).is_ignore() || *path == &self.file)
                {
                    if !active() {
                        return Err(io::Error::new(
                            io::ErrorKind::Interrupted,
                            "Rename cancelled",
                        ));
                    }
                    let source = snapshot.source(path)?;
                    let text = std::str::from_utf8(&source).map_err(io::Error::other)?;
                    docs.sync(&self.server.uri(path)?, &self.server.language, text)?;
                }
                docs.snapshot = Some(revision);
            }
            let pos = docs
                .session
                .encoding
                .position(text, self.identifier.start)?;
            call(docs, json!({"textDocument":{"uri":uri},"position":pos}))
        })
    }

    fn replacement(
        &self,
        snapshot: &WorkspaceSnapshot,
        uri: &str,
        range: &Value,
        new: &str,
        encoding: &Encoding,
    ) -> io::Result<SourceReplacement> {
        let path = lsp_session::uri_path(uri)?;
        let root = lsp_session::uri_path(&lsp_session::file_uri(&self.server.root)?)?;
        let relative = path.strip_prefix(root).map_err(|_| {
            error(format!(
                "{} is outside the project write policy",
                path.display()
            ))
        })?;
        if relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(error(format!(
                "{} is outside the project write policy",
                path.display()
            )));
        }
        let file =
            crate::tracked::source_path(relative).ok_or_else(|| error("Invalid file path"))?;
        let bytes = snapshot.source(&file)?;
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        let range = encoding.byte(text, &range["start"])?..encoding.byte(text, &range["end"])?;
        let old = text
            .get(range.clone())
            .ok_or_else(|| error(format!("Invalid range in {file}")))?;
        Ok(SourceReplacement {
            file,
            range,
            old: old.to_owned(),
            new: new.to_owned(),
        })
    }
}

fn new_name(arguments: &[FieldValue]) -> io::Result<&str> {
    match arguments {
        [FieldValue::Text(name)] if !name.is_empty() => Ok(name),
        _ => Err(error("Expected a nonempty new-name string")),
    }
}

impl WorkspaceResolver for Rename {
    fn revision(&self) -> io::Result<String> {
        let metadata = fs::metadata(&self.server.executable)?;
        Ok(format!(
            "{}:{:?}:{}",
            self.server.executable.display(),
            metadata.modified()?,
            metadata.len()
        ))
    }
    fn resolve_write_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        _node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Vec<SourceReplacement>> {
        let name = new_name(args)?;
        self.with_target(snapshot, active, |docs, mut target| {
            if docs
                .session
                .capabilities
                .pointer("/renameProvider/prepareProvider")
                == Some(&Value::Bool(true))
            {
                let prepare =
                    docs.session
                        .request("textDocument/prepareRename", target.clone(), active)?;
                if prepare.is_null() {
                    return Err(error("Server declined to rename this identifier"));
                }
            }
            target["context"] = json!({"includeDeclaration":true});
            let references = docs
                .session
                .request("textDocument/references", target, active)?;
            let mut locations = references
                .as_array()
                .ok_or_else(|| error("No resolved references for rename"))?
                .iter()
                .map(|r| {
                    self.replacement(
                        snapshot,
                        r["uri"]
                            .as_str()
                            .ok_or_else(|| error("Invalid reference URI"))?,
                        &r["range"],
                        name,
                        &docs.session.encoding,
                    )
                })
                .collect::<io::Result<Vec<_>>>()?;
            if !locations
                .iter()
                .any(|r| r.file == self.file && r.range == self.identifier)
            {
                let bytes = snapshot.source(&self.file)?;
                let old = std::str::from_utf8(
                    bytes
                        .get(self.identifier.clone())
                        .ok_or_else(|| error("Invalid declaration span"))?,
                )
                .map_err(io::Error::other)?;
                locations.push(SourceReplacement {
                    file: self.file.clone(),
                    range: self.identifier.clone(),
                    old: old.to_owned(),
                    new: name.to_owned(),
                });
            }
            Ok(locations)
        })
    }
}

impl WorkspaceProvider for Rename {
    fn supports(&self, _node: &Node, active: &dyn Fn() -> bool) -> bool {
        self.server.capability(active).is_ok()
    }
    fn parameters(&self) -> Vec<ActionParameter> {
        self.parameters.clone()
    }
    fn result(&self) -> &str {
        "Renamed declaration"
    }
    fn prepare(
        &self,
        snapshot: &WorkspaceSnapshot,
        _node: &Node,
        args: &[FieldValue],
        _scope: &[SourceReplacement],
        active: &dyn Fn() -> bool,
    ) -> io::Result<ProviderEdit> {
        let name = new_name(args)?;
        let mut candidate = snapshot.source(&self.file)?.into_owned();
        let mut plugin = self.plugin.clone();
        let (range, new) = plugin
            .prepare_property(&candidate, self.index, "system.root.name", name)
            .map_err(io::Error::other)?;
        if range != self.identifier || new != name.as_bytes() {
            return Err(error(
                "The new name does not replace exactly the selected identifier",
            ));
        }
        candidate.splice(range, new);
        let result_path = plugin
            .outline(&self.file, &candidate)
            .map_err(io::Error::other)?
            .nodes
            .get(self.index)
            .ok_or_else(|| error("Renamed declaration no longer has a node path"))?
            .path
            .clone();
        let replacements = self.with_target(snapshot, active, |docs, mut target| {
            target["newName"] = json!(name);
            let edit = docs
                .session
                .request("textDocument/rename", target, active)?;
            replies::text_edits(&edit, |uri| docs.open.get(uri).map(|d| d.version))?
                .into_iter()
                .map(|edit| {
                    self.replacement(
                        snapshot,
                        edit.uri,
                        edit.range,
                        edit.new_text,
                        &docs.session.encoding,
                    )
                })
                .collect::<io::Result<Vec<_>>>()
        })?;
        Ok(ProviderEdit {
            result_path,
            replacements,
        })
    }
}

impl Selection {
    pub(super) fn lsp_target(&self) -> io::Result<&Target> {
        self.language_target
            .as_ref()
            .ok_or_else(|| error("This format has no semantic command for the selection"))
    }
}
