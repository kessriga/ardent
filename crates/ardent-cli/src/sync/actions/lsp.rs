//! Adapt one plugin command to the host's independently resolved write scope and reviewed edit.
mod executable;
mod inputs;
mod replies;
mod scope;

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, TryLockError};
use std::{thread, time::Duration};

use ardent_core::actions::{ActionParameter, WorkspaceActionOffer};
use ardent_core::config::{self, ConfigScope};
use ardent_core::outline::{self, Node};
use ardent_core::structure;
use ardent_core::tags::{ActionDeclaration, ActionVerb, TagDefinitions};
use ardent_core::view::FieldValue;
use ardent_format::{FormatPlugin, LanguageCommand};
use inputs::Inputs;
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

impl Connections {
    /// Retire sessions disabled by a settings reload, even while the browser is idle.
    pub(crate) fn reconcile(&self, root: &Path, config: Option<&config::Config>) {
        if let Ok(mut servers) = self.0.lock() {
            servers.retain(|name, docs| {
                config.is_some_and(|settings| {
                    selected_executable(settings, name, root)
                        .is_ok_and(|path| path == docs.executable)
                })
            });
        }
    }

    fn lock(
        &self,
        active: &dyn Fn() -> bool,
    ) -> io::Result<MutexGuard<'_, BTreeMap<String, Documents>>> {
        loop {
            if !active() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Language server request canceled",
                ));
            }
            match self.0.try_lock() {
                Ok(servers) => return Ok(servers),
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(25)),
                Err(TryLockError::Poisoned(_)) => {
                    return Err(error("Language server session unavailable"));
                }
            }
        }
    }
}

fn selected_executable(
    settings: &config::Config,
    package: &str,
    root: &Path,
) -> io::Result<PathBuf> {
    let preferences = settings
        .language_servers
        .get(package)
        .ok_or_else(|| error("Language server disabled in User Settings"))?;
    let name = preferences
        .executable
        .clone()
        .or_else(|| {
            (package == "rust")
                .then(ardent_format::bundled_rust_server)
                .flatten()
        })
        .ok_or_else(|| error("Choose a language server executable in User Settings"))?;
    executable::resolve(&name, root)
}

fn user_executable(path: &Path, package: &str, root: &Path) -> io::Result<PathBuf> {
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
    selected_executable(&settings, package, root)
}

struct Documents {
    executable: PathBuf,
    session: Session,
    open: BTreeMap<String, OpenDocument>,
    input_revision: String,
    used_index: bool,
}

struct OpenDocument {
    hash: String,
    version: i64,
    incremental_end: Option<Value>,
}

impl Documents {
    fn sync(
        &mut self,
        uri: &str,
        language: &str,
        text: &str,
        active: &dyn Fn() -> bool,
    ) -> io::Result<i64> {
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
                    active,
                )?;
                next
            }
            None => {
                self.session.notify(
                    "textDocument/didOpen",
                    json!({
                        "textDocument":{"uri":uri,"version":1,"languageId":language,"text":text}
                    }),
                    active,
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

    fn close_other_documents(&mut self, keep: &str, active: &dyn Fn() -> bool) -> io::Result<()> {
        let others: Vec<_> = self
            .open
            .keys()
            .filter(|uri| uri.as_str() != keep)
            .cloned()
            .collect();
        for uri in others {
            self.session.notify(
                "textDocument/didClose",
                json!({"textDocument":{"uri":uri}}),
                active,
            )?;
            self.open.remove(&uri);
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Server {
    package: String,
    settings_file: PathBuf,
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
    fn configured(project: &Project, plugin: &FormatPlugin) -> io::Result<Self> {
        let declaration = plugin
            .language_server
            .as_ref()
            .ok_or_else(|| error("No language server declared"))?;
        let path = xdg::config_dir()
            .ok_or_else(|| error("Language server disabled in User Settings"))?
            .join(config::FILE_NAME);
        let root = project.root.canonicalize()?;
        let configured = user_executable(&path, &plugin.name, &root);
        if let Ok(mut servers) = project.language_servers.0.try_lock()
            && servers
                .get(&plugin.name)
                .is_some_and(|docs| configured.as_ref().ok() != Some(&docs.executable))
        {
            servers.remove(&plugin.name);
        }
        Ok(Self {
            package: plugin.name.clone(),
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
        self.connected_at(Query::Discover, None, active, call)
    }

    fn connected_at<T>(
        &self,
        query: Query,
        revision: Option<&str>,
        active: &dyn Fn() -> bool,
        call: impl FnOnce(&mut Documents) -> io::Result<T>,
    ) -> io::Result<T> {
        let mut servers = self.connections.lock(active)?;
        // A selection may outlive the User Settings under which the command was discovered.
        let current = user_executable(&self.settings_file, &self.package, &self.root);
        if current.as_ref().ok() != Some(&self.executable) {
            servers.remove(&self.package);
            current?;
            return Err(error(
                "Language server changed in User Settings. Refresh the selection.",
            ));
        }
        if servers.get_mut(&self.package).is_some_and(|docs| {
            docs.executable != self.executable
                || !docs.session.is_running()
                || revision.is_some_and(|expected| expected != docs.input_revision)
                || matches!(query, Query::Verify)
                || (matches!(query, Query::References) && docs.used_index)
        }) {
            servers.remove(&self.package);
        }
        let docs = match servers.entry(self.package.clone()) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                e.insert(self.start(revision, active)?)
            }
        };
        // Each independent preview and the final authority check must see references outside this project too.
        // Keep the process that negotiated capabilities for the first preview on unchanged inputs.
        if matches!(query, Query::References | Query::Verify) {
            docs.used_index = true;
        }
        call(docs)
    }

    fn start(&self, revision: Option<&str>, active: &dyn Fn() -> bool) -> io::Result<Documents> {
        let input_revision = match revision {
            Some(revision) => revision.to_owned(),
            None => {
                Inputs::new(&self.root, &self.input_files)?.revision(&BTreeMap::new(), active)?
            }
        };
        Ok(Documents {
            executable: self.executable.clone(),
            session: Session::start(&self.executable, &self.root, active)?,
            open: BTreeMap::new(),
            input_revision,
            used_index: false,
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
        server.capability(active)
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
            .connected_at(query, Some(&revision), active, |docs| {
                docs.close_other_documents(&uri, active)?;
                docs.sync(&uri, &self.server.language, text, active)?;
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
    fn revision(
        &self,
        writable: &BTreeMap<String, String>,
        active: &dyn Fn() -> bool,
    ) -> io::Result<String> {
        let outside =
            Inputs::new(&self.server.root, &self.server.input_files)?.outside(writable, active)?;
        let metadata = fs::metadata(&self.server.executable)?;
        Ok(format!(
            "{}:{:?}:{}:{}",
            self.server.executable.display(),
            metadata.modified()?,
            metadata.len(),
            inputs::digest(&outside)?
        ))
    }
    fn fresh_reference_scope(
        &self,
        snapshot: &WorkspaceSnapshot,
        _node: &Node,
        args: &[FieldValue],
        active: &dyn Fn() -> bool,
    ) -> io::Result<Option<Vec<SourceReplacement>>> {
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
    ) -> io::Result<Vec<SourceReplacement>> {
        let name = new_name(args)?;
        self.with_target(Query::References, snapshot, active, |docs, target| {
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
            self.reference_scope(snapshot, docs, target, name, active)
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
        let replacements =
            self.with_target(Query::Rename, snapshot, active, |docs, mut target| {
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
