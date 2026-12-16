//! Adapt one plugin command to the host's independently resolved write scope and reviewed edit.
mod bindings;
mod browser;
mod executable;
mod inputs;
pub(super) mod movement;
mod ranges;
mod replies;
mod scope;

pub(crate) use browser::BrowserServers;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::Duration;

use ardent_core::actions::{ActionParameter, WorkspaceActionOffer};
use ardent_core::config::{self, ConfigScope, LanguageServerSettings};
use ardent_core::outline::{self, Node};
use ardent_core::structure;
use ardent_core::tags::{ActionDeclaration, ActionVerb, TagDefinitions};
use ardent_core::view::FieldValue;
use ardent_format::{FormatPlugin, LanguageCommand};
use inputs::{Inputs, Revision};
use serde_json::{Value, json};

use super::lsp_session::{self, Encoding, Indexing, Session};
use super::move_worker::Worker;
use super::workspace::{
    ProviderEdit, SourceReplacement, WorkspaceProvider, WorkspaceRegistration, WorkspaceResolver,
    WorkspaceScope, WorkspaceSnapshot,
};
use super::{Project, Selection};
use crate::xdg;

fn error(message: impl Into<String>) -> io::Error {
    io::Error::other(message.into())
}

#[derive(Clone, Default)]
pub(crate) struct Connections(Arc<Mutex<BTreeMap<String, Arc<Connection>>>>);

struct Connection {
    executable: PathBuf,
    package_revision: String,
    warmup_started: AtomicBool,
    warmup_error: OnceLock<String>,
    retired: Arc<AtomicBool>,
    documents: Mutex<Option<Documents>>,
}

impl Connections {
    /// Retire the connection without waiting for a handshake or a request that uses it.
    pub(crate) fn reconcile(&self, root: &Path, config: Option<&config::Config>) {
        self.retain(|name, connection| {
            config.is_some_and(|settings| {
                selected_executable(settings.language_servers.get(name), name, root)
                    .is_ok_and(|path| path == connection.executable)
            })
        });
    }

    pub(crate) fn reconcile_user(&self, root: &Path, path: &Path) {
        self.retain(|name, connection| {
            user_executable(Some(path), name, root)
                .is_ok_and(|executable| executable == connection.executable)
        });
    }

    fn retain(&self, keep: impl Fn(&str, &Connection) -> bool) {
        let retired = self.0.lock().map(|mut connections| {
            connections
                .extract_if(.., |name, connection| {
                    if keep(name, connection) {
                        return false;
                    }
                    connection.retired.store(true, Ordering::Release);
                    true
                })
                .collect::<Vec<_>>()
        });
        // Idle sessions are reaped after releasing the registry. Busy sessions observe retirement in their I/O waits.
        drop(retired);
    }
}

impl Connection {
    fn lock(&self, active: &dyn Fn() -> bool) -> io::Result<MutexGuard<'_, Option<Documents>>> {
        loop {
            if !active() || ardent_execution::stopping() || ardent_execution::cancelled() {
                return Err(lsp_session::interrupted());
            }
            match self.documents.try_lock() {
                Ok(documents) => return Ok(documents),
                Err(TryLockError::WouldBlock) => {
                    ardent_execution::sleep(Duration::from_millis(25))?
                }
                Err(TryLockError::Poisoned(_)) => {
                    return Err(error("Language server session unavailable"));
                }
            }
        }
    }
}

fn selected_executable(
    preferences: Option<&LanguageServerSettings>,
    package: &str,
    root: &Path,
) -> io::Result<PathBuf> {
    if !preferences.map_or(package == "rust", |settings| settings.enabled) {
        return Err(error("Language server disabled in User Settings"));
    }
    let name = preferences
        .and_then(|settings| settings.executable.clone())
        .or_else(|| {
            (package == "rust")
                .then(ardent_format::bundled_rust_server)
                .flatten()
        })
        .ok_or_else(|| error("Choose a language server executable in User Settings"))?;
    executable::resolve(&name, root)
}

fn user_executable(path: Option<&Path>, package: &str, root: &Path) -> io::Result<PathBuf> {
    if let Some(path) = path {
        match fs::read_to_string(path) {
            Ok(text) => {
                let settings = ConfigScope::User
                    .browse_settings(&text)
                    .map_err(io::Error::other)?;
                return selected_executable(settings.language_servers.get(package), package, root);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    selected_executable(None, package, root)
}

struct Documents {
    worker: Worker,
    session: Session,
    open: BTreeMap<String, OpenDocument>,
    input_revision: Revision,
    used_index: bool,
}

struct OpenDocument {
    hash: String,
    version: i64,
    incremental_end: Option<Value>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DocumentSync {
    Disk,
    OpenClose,
    Full,
    Incremental,
}

impl DocumentSync {
    fn negotiated(capability: &Value) -> Self {
        let change = capability.get("change").unwrap_or(capability).as_u64();
        if capability.is_object() && capability["openClose"] != true {
            return Self::Disk;
        }
        match change {
            Some(1) => Self::Full,
            Some(2) => Self::Incremental,
            _ if capability["openClose"] == true => Self::OpenClose,
            _ => Self::Disk,
        }
    }
}

impl Documents {
    fn sync_overlay(
        &mut self,
        uri: &str,
        language: &str,
        text: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<()> {
        self.sync(uri, language, text, active)?
            .map(|_| ())
            .ok_or_else(|| {
                error("Language server cannot synchronize the reviewed document contents")
            })
    }

    fn sync(
        &mut self,
        uri: &str,
        language: &str,
        text: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<i64>> {
        let sync = DocumentSync::negotiated(&self.session.capabilities["textDocumentSync"]);
        if sync == DocumentSync::Disk {
            return Ok(None);
        }
        let hash = structure::content_hash(text.as_bytes());
        if let Some(open) = self.open.get(uri)
            && open.hash == hash
        {
            return Ok(Some(open.version));
        }
        let version = self.open.get(uri).map_or(1, |open| open.version + 1);
        if sync == DocumentSync::OpenClose && self.open.contains_key(uri) {
            self.close(uri, active)?;
        }
        if let Some(open) = self.open.get(uri) {
            let mut change = json!({"text": text});
            if let Some(end) = &open.incremental_end {
                change["range"] = json!({"start":{"line":0,"character":0},"end":end});
            }
            self.session.notify(
                "textDocument/didChange",
                json!({
                    "textDocument":{"uri":uri,"version":version},"contentChanges":[change]
                }),
                active,
            )?;
        } else {
            self.session.notify(
                "textDocument/didOpen",
                json!({
                    "textDocument":{"uri":uri,"version":version,"languageId":language,"text":text}
                }),
                active,
            )?;
        }
        let incremental_end = (sync == DocumentSync::Incremental)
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
        Ok(Some(version))
    }

    fn close(&mut self, uri: &str, active: &dyn Fn() -> bool) -> io::Result<()> {
        self.session.notify(
            "textDocument/didClose",
            json!({"textDocument":{"uri":uri}}),
            active,
        )?;
        self.open.remove(uri);
        Ok(())
    }

    fn close_other_documents(&mut self, keep: &str, active: &dyn Fn() -> bool) -> io::Result<()> {
        let others: Vec<_> = self
            .open
            .keys()
            .filter(|uri| uri.as_str() != keep)
            .cloned()
            .collect();
        for uri in others {
            self.close(&uri, active)?;
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Server {
    package: String,
    package_revision: String,
    settings_file: Option<PathBuf>,
    input_files: Vec<String>,
    connections: Connections,
    root: PathBuf,
    executable: PathBuf,
    language: String,
}

#[derive(Clone, Copy)]
enum Query {
    Discover,
    References,
    Rename,
    Verify,
}

impl Server {
    fn input_revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        let (outside, _) = Inputs::new(&self.root, &self.input_files)?.outside(writable, active)?;
        let metadata = fs::metadata(&self.executable)?;
        Ok(format!(
            "{}:{:?}:{}:{}",
            self.executable.display(),
            metadata.modified()?,
            metadata.len(),
            inputs::digest(&outside)?
        ))
    }

    fn configured(project: &Project, plugin: &FormatPlugin) -> io::Result<Self> {
        let declaration = plugin
            .language_server
            .as_ref()
            .ok_or_else(|| error("No language server declared"))?;
        let path = xdg::config_dir().map(|dir| dir.join(config::FILE_NAME));
        let root = project.root.canonicalize()?;
        let configured = user_executable(path.as_deref(), &plugin.name, &root);
        Ok(Self {
            package: plugin.name.clone(),
            package_revision: plugin.revision_hash.clone(),
            settings_file: path,
            input_files: [
                plugin.default_files.as_slice(),
                declaration.workspace_files.as_slice(),
            ]
            .concat(),
            connections: project.language_servers.clone(),
            root,
            executable: configured?,
            language: declaration.language.clone(),
        })
    }

    fn connected<T>(
        &self,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents) -> io::Result<T>,
    ) -> io::Result<T> {
        self.connected_at(Query::Discover, None, active, |docs, _| call(docs))
    }

    fn connected_at<T>(
        &self,
        query: Query,
        revision: Option<&Revision>,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents, &dyn Fn() -> bool) -> io::Result<T>,
    ) -> io::Result<T> {
        let connection = self.connection()?;
        let active = || active() && !connection.retired.load(Ordering::Acquire);
        let mut documents = connection.lock(&active)?;
        let mut worker = None;
        if documents.as_mut().is_some_and(|docs| {
            !docs.session.is_running()
                || revision.is_some_and(|expected| expected != &docs.input_revision)
                || matches!(query, Query::Verify)
                || (matches!(query, Query::References)
                    && (docs.used_index
                        || docs.input_revision.incomplete
                        || self.has_enclosing_workspace()))
        }) {
            // A fresh LSP index is required even on an unchanged review. The worker
            // receives complete snapshots and can reuse its own incremental database.
            worker = documents.take().map(|d| d.worker);
        }
        let docs = match &mut *documents {
            Some(docs) => docs,
            empty => empty.insert(self.start(revision, &active, connection.retired.clone())?),
        };
        if let Some(worker) = worker {
            docs.worker = worker;
        }
        // Each independent preview and the final authority check must see references outside this project too.
        // Keep the process that negotiated capabilities for the first preview on unchanged inputs.
        if matches!(query, Query::References | Query::Verify) {
            docs.used_index = true;
        }
        let result = call(docs, &active);
        if !active() {
            docs.worker = Default::default();
            return Err(lsp_session::interrupted());
        }
        if result.as_ref().is_err_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::Interrupted | io::ErrorKind::TimedOut
            )
        }) {
            docs.worker = Default::default();
        }
        result
    }

    /// An enclosing workspace can index sibling crates outside the project's revision and watcher.
    fn has_enclosing_workspace(&self) -> bool {
        self.language == "rust"
            && self.root.ancestors().skip(1).any(|dir| {
                dir.join("Cargo.toml").is_file() || dir.join("rust-project.json").is_file()
            })
    }

    fn connection(&self) -> io::Result<Arc<Connection>> {
        let mut connections = self
            .connections
            .0
            .lock()
            .map_err(|_| error("Language server registry unavailable"))?;
        // A selection may outlive the User Settings under which the command was discovered.
        let current = user_executable(self.settings_file.as_deref(), &self.package, &self.root);
        if connections.get(&self.package).is_some_and(|connection| {
            current.as_ref().ok() != Some(&connection.executable)
                || self.package_revision != connection.package_revision
        }) && let Some(connection) = connections.remove(&self.package)
        {
            connection.retired.store(true, Ordering::Release);
        }
        if current? != self.executable {
            return Err(error(
                "Language server changed in User Settings. Refresh the selection.",
            ));
        }
        Ok(connections
            .entry(self.package.clone())
            .or_insert_with(|| {
                Arc::new(Connection {
                    executable: self.executable.clone(),
                    package_revision: self.package_revision.clone(),
                    warmup_started: AtomicBool::default(),
                    warmup_error: OnceLock::new(),
                    retired: Arc::default(),
                    documents: Mutex::default(),
                })
            })
            .clone())
    }

    fn start(
        &self,
        revision: Option<&Revision>,
        active: &dyn Fn() -> bool,
        retired: Arc<AtomicBool>,
    ) -> io::Result<Documents> {
        let input_revision = match revision {
            Some(revision) => revision.to_owned(),
            None => {
                Inputs::new(&self.root, &self.input_files)?.revision(&BTreeMap::new(), active)?
            }
        };
        if user_executable(self.settings_file.as_deref(), &self.package, &self.root)?
            != self.executable
        {
            return Err(error(
                "Language server changed in User Settings. Refresh the selection.",
            ));
        }
        // Prime in the background only when this index can serve the first preview.
        let indexing = if revision.is_none()
            && !input_revision.incomplete
            && !self.has_enclosing_workspace()
        {
            Indexing::Eager
        } else {
            Indexing::OnDemand
        };
        Ok(Documents {
            worker: Default::default(),
            session: Session::start(&self.executable, &self.root, indexing, active, retired)?,
            open: BTreeMap::new(),
            input_revision,
            used_index: false,
        })
    }

    fn capability(&self, prototype: &str, active: &dyn Fn() -> bool) -> io::Result<()> {
        self.connected(active, |d| {
            check_capabilities(prototype, &d.session.capabilities)
        })
    }

    fn uri(&self, file: &str) -> io::Result<String> {
        lsp_session::file_uri(&self.root.join(file))
    }
}

fn advertised(value: &Value) -> bool {
    value == &Value::Bool(true) || value.is_object()
}

#[cfg(test)]
#[test]
fn semantic_move_requires_definition_and_references_even_with_server_commands() {
    let mut capabilities = serde_json::json!({
        "renameProvider": true, "referencesProvider":true,
        "executeCommandProvider":{"commands":["rust.move"]}
    });
    assert!(check_capabilities("lsp.move", &capabilities).is_err());
    capabilities["definitionProvider"] = serde_json::json!({});
    assert!(check_capabilities("lsp.move", &capabilities).is_ok());
    capabilities["referencesProvider"] = serde_json::json!(false);
    assert!(check_capabilities("lsp.move", &capabilities).is_err());
    assert!(check_capabilities("workspace/executeCommand", &capabilities).is_err());
}

fn check_capabilities(prototype: &str, capabilities: &Value) -> io::Result<()> {
    let required = match prototype {
        "lsp.rename" => ["renameProvider", "referencesProvider"],
        "lsp.move" => ["definitionProvider", "referencesProvider"],
        _ => return Err(error("Unsupported semantic action")),
    };
    for key in required {
        if !advertised(&capabilities[key]) {
            return Err(error(format!("Language server lacks {key}")));
        }
    }
    Ok(())
}

#[derive(Clone)]
pub(super) struct Target {
    server: Result<Server, String>,
    file: String,
    selection: Range<usize>,
    renames: Vec<Arc<Rename>>,
}

impl Target {
    pub(super) fn for_selection(project: &Project, selected: &mut Selection) -> Option<Self> {
        let index = selected.index?;
        let node = selected.outline.nodes.get(index)?;
        let metadata = selected.plugin.language_server.as_ref()?;
        let server = Server::configured(project, &selected.plugin).map_err(|e| e.to_string());
        let lookup = selected.tags.lookup(&selected.file, selected.tag_outline());
        let grants = lookup
            .action_declarations(node, &selected.bytes, &selected.definitions)
            .unwrap_or_default();
        let parent = outline::parent_path(&node.path)
            .and_then(|path| selected.outline.nodes.iter().find(|p| p.path == path));
        let parent_tags = parent
            .and_then(|p| {
                lookup
                    .assigned(p, &selected.bytes, &selected.definitions)
                    .ok()
            })
            .unwrap_or_default();
        let commands = metadata
            .commands
            .iter()
            .filter(|command| {
                granted_rename(
                    command,
                    &grants,
                    parent,
                    &parent_tags,
                    &selected.definitions,
                )
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut renames = Vec::new();
        if let Ok(server) = &server
            && !commands.is_empty()
            && let Some(identifier) = selected
                .plugin
                .property_edits(&selected.bytes, index)
                .into_iter()
                .flatten()
                .find(|edit| {
                    edit.key() == "system.root.name"
                        && node.range.start <= edit.range.start
                        && edit.range.end <= node.range.end
                })
        {
            for command in commands {
                renames.push(Arc::new(Rename {
                    server: server.clone(),
                    file: selected.file.clone(),
                    identifier: identifier.range.clone(),
                    declaration_type: node.type_tag.clone(),
                    command_id: command.id,
                    parameters: command.parameters,
                    plugin: selected.plugin.clone(),
                    index,
                }));
            }
        }
        Some(Self {
            server,
            file: selected.file.clone(),
            selection: node.range.clone(),
            renames,
        })
    }

    pub(super) fn registrations(&self) -> impl Iterator<Item = WorkspaceRegistration> + '_ {
        self.renames.iter().map(|r| WorkspaceRegistration {
            id: r.command_id.clone(),
            resolver: r.clone(),
            provider: r.clone(),
        })
    }

    pub(super) fn check_rename(&self, active: &dyn Fn() -> bool) -> io::Result<()> {
        let server = self.server.as_ref().map_err(|e| error(e.clone()))?;
        if self.renames.is_empty() {
            return Err(error("This node has no granted semantic rename target"));
        }
        server.capability("lsp.rename", active)
    }

    pub(super) fn rename_offer(
        &self,
        offers: Vec<WorkspaceActionOffer>,
    ) -> io::Result<WorkspaceActionOffer> {
        unique_rename(offers, |id| self.renames.iter().any(|r| r.command_id == id))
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
            docs.used_index = true;
            docs.close_other_documents(&uri, active)?;
            docs.sync(&uri, &server.language, text, active)?;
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

fn granted_rename(
    command: &LanguageCommand,
    grants: &[ActionDeclaration],
    parent: Option<&Node>,
    assigned: &[String],
    definitions: &TagDefinitions,
) -> bool {
    command.prototype == "lsp.rename"
        && grants
            .iter()
            .any(|grant| grant.verb == ActionVerb::Workspace && grant.target == command.id)
        && (command.parent_types.is_empty()
            || parent.is_some_and(|p| {
                command
                    .parent_types
                    .iter()
                    .any(|required| definitions.matches_tag(&p.type_tag, assigned, required))
            }))
}

fn unique_rename(
    offers: Vec<WorkspaceActionOffer>,
    eligible: impl Fn(&str) -> bool,
) -> io::Result<WorkspaceActionOffer> {
    let mut enabled = offers.into_iter().filter(|offer| {
        offer.enabled && !offer.granted_by.is_empty() && eligible(offer.id.as_str())
    });
    match (enabled.next(), enabled.next()) {
        (Some(offer), None) => Ok(offer),
        (None, _) => Err(error("No enabled semantic rename grant on this node")),
        _ => Err(error(
            "More than one semantic rename is enabled. Choose its ID in the action picker.",
        )),
    }
}

pub(crate) fn unavailable(
    project: &Project,
    plugin: &FormatPlugin,
    prototype: &str,
) -> Option<String> {
    Server::configured(project, plugin)
        .and_then(|server| {
            let connection = server
                .connections
                .0
                .lock()
                .map_err(|_| error("Language server registry unavailable"))?
                .get(&server.package)
                .filter(|connection| connection.executable == server.executable)
                .cloned()
                .ok_or_else(|| error("Language server has not connected"))?;
            let mut documents = connection
                .documents
                .try_lock()
                .map_err(|_| error("Language server is busy"))?;
            let docs = documents.as_mut().ok_or_else(|| {
                error(
                    connection
                        .warmup_error
                        .get()
                        .map(String::as_str)
                        .unwrap_or("Language server has not connected"),
                )
            })?;
            if !docs.session.is_running() {
                return Err(error("Language server is offline"));
            }
            check_capabilities(prototype, &docs.session.capabilities)
        })
        .err()
        .map(|e| e.to_string())
}

struct Rename {
    declaration_type: String,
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
        query: Query,
        snapshot: &WorkspaceSnapshot,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents, Value) -> io::Result<T>,
    ) -> io::Result<T> {
        let uri = self.server.uri(&self.file)?;
        let bytes = snapshot.source(&self.file)?;
        let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
        let revision = Inputs::new(&self.server.root, &self.server.input_files)?
            .revision(snapshot.files(), active)?;
        self.server
            .connected_at(query, Some(&revision), active, |docs, active| {
                docs.close_other_documents(&uri, active)?;
                if snapshot.relocated().next().is_some() {
                    let sources = ardent_format::patterns::compile(
                        &self.server.root,
                        &self.plugin.default_files,
                    )
                    .map_err(io::Error::other)?;
                    for old in snapshot.relocated().filter(|p| {
                        !snapshot.overlays().contains_key(*p)
                            && sources.matched(p, false).is_ignore()
                    }) {
                        let bytes = snapshot.source(old)?;
                        docs.sync_overlay(
                            &self.server.uri(old)?,
                            &self.server.language,
                            std::str::from_utf8(&bytes).map_err(io::Error::other)?,
                            active,
                        )?;
                    }
                }
                for (file, original) in snapshot.overlays() {
                    let original = std::str::from_utf8(original).map_err(io::Error::other)?;
                    docs.sync_overlay(
                        &self.server.uri(file)?,
                        &self.server.language,
                        original,
                        active,
                    )?;
                }
                if !snapshot.overlays().contains_key(&self.file) {
                    docs.sync(&uri, &self.server.language, text, active)?;
                }
                let pos = docs
                    .session
                    .encoding
                    .position(text, self.identifier.start)?;
                call(docs, json!({"textDocument":{"uri":uri},"position":pos}))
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
    fn revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        self.server.input_revision(writable, active)
    }
    fn fresh_reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        _node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<WorkspaceScope>> {
        let name = new_name(args)?;
        self.with_target(Query::Verify, snapshot, active, |docs, target| {
            self.reference_scope(snapshot, docs, target, name, active)
        })
        .map(Some)
    }

    fn resolve_write_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        _node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<WorkspaceScope> {
        let name = new_name(args)?;
        self.with_target(Query::References, snapshot, active, |docs, target| {
            if docs
                .session
                .capabilities
                .pointer("/renameProvider/prepareProvider")
                == Some(&Value::Bool(true))
            {
                let prepare = docs.session.request("textDocument/prepareRename", target.clone(), active)
                    .map_err(|err| {
                        if self.server.language == "rust"
                            && err.to_string().contains("No references found at position")
                        {
                            error(format!(
                                "The language server could not resolve the identifier in {}. Check that the file belongs to a Cargo target or a rust-project.json crate. ({err})",
                                self.file
                            ))
                        } else {
                            err
                        }
                    })?;
                if prepare.is_null() {
                    return Err(error("Server declined to rename this identifier"));
                }
            }
            self.reference_scope(snapshot, docs, target, name, active)
        })
    }
}

impl WorkspaceProvider for Rename {
    fn supports(&self, _node: &Node, active: &dyn Fn() -> bool) -> bool {
        self.server.capability("lsp.rename", active).is_ok()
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
        scope: &WorkspaceScope,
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
        let (replacements, moves) =
            self.with_target(Query::Rename, snapshot, active, |docs, mut target| {
                target["newName"] = json!(name);
                let edit = docs
                    .session
                    .request("textDocument/rename", target, active)?;
                let ranges = ranges::ReplyRanges::new(&self.server.root, docs.session.encoding)?;
                let changes = replies::document_changes(
                    &edit,
                    &ranges,
                    |uri| docs.open.get(uri).map(|d| d.version),
                    active,
                )?;
                let mut replacements =
                    ranges.resolve(changes.edits(), |file| snapshot.source(file), active)?;
                if self.server.language == "rust"
                    && let Some(bare) = name.strip_prefix("r#")
                {
                    scope::preserve_raw_spelling(
                        &mut replacements,
                        &scope.replacements,
                        name,
                        bare,
                    );
                }
                replacements.retain(|edit| edit.old != edit.new);
                Ok((replacements, changes.moves))
            })?;
        let declaration = replacements
            .iter()
            .find(|edit| edit.file == self.file && edit.range == range)
            .ok_or_else(|| error("The language server did not rename the selected identifier"))?;
        if declaration.new != name {
            return Err(error("The server changed the requested declaration name"));
        }
        candidate.splice(range, declaration.new.bytes());
        let result_path = plugin
            .outline(&self.file, &candidate)
            .map_err(io::Error::other)?
            .nodes
            .get(self.index)
            .ok_or_else(|| error("Renamed declaration no longer has a node path"))?
            .path
            .clone();
        Ok(ProviderEdit {
            moves,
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
