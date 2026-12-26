use crate::{PropertyUnset, RenameAdjustment, ValuePlugin};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::fmt;
use std::fs;
use std::io::{self, Read};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::str;
use std::sync::Arc;
use tokio::sync::Mutex;

mod language_server;
mod session;
mod view_tags;
pub use language_server::{LanguageCommand, LanguageServer, MoveEngine, bundled_rust_server};
pub use session::FormatSession;
use view_tags::ViewTag;
pub use view_tags::ViewTags;

use crate::{ContentEdit, CreationOffers, SiblingPayloads, SourceRows};
use ardent_core::actions::CreationInputs;
use ardent_core::actions::{CreateSignature, PropertyEdit};
use ardent_core::config::{self, ConfigError};
use ardent_core::highlight::Highlight;
use ardent_core::layout;
use ardent_core::outline::{Outline, ScannedNode};
use ardent_core::properties::{NodeProperties, Property};
use ardent_core::structure;
use ardent_core::tags::{FormatTag, RuleLists, TagDefinitions, TagExpressions, TagReference};
use ardent_core::view::{FieldValue, Fields};
use ardent_core::yaml::{self, ReadError};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use thiserror::Error;
use wasmtime::CacheConfig;

use crate::patterns;
use crate::runtime::view::{self, ViewHost, ViewRuntime};
use crate::runtime::{INTERFACE, Runtime, RuntimeError, TagNamespace};

const MAX_MANIFEST_BYTES: u64 = 1 << 20;
const MAX_COMPONENT_BYTES: u64 = 64 << 20;
const VERIFIED_DIR: &str = "cache/verified";

/// An installed package failed a read or verification. Other formats can still run.
#[derive(Debug, Error)]
pub enum PluginError {
    #[error(transparent)]
    Name(#[from] ConfigError),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("{path}: {source}")]
    Manifest { path: PathBuf, source: ReadError },
    #[error("{path}: {reason}")]
    Invalid { path: PathBuf, reason: String },
    #[error("{path}: {source}")]
    Component { path: PathBuf, source: RuntimeError },
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    Format,
    View,
    Value,
}

impl fmt::Display for PackageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Format => "format",
            Self::View => "view",
            Self::Value => "value",
        })
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum Manifest {
    Format(FormatManifest),
    Value {
        #[serde(rename = "schema")]
        _schema: u32,
        name: String,
        version: String,
        component: String,
        #[serde(default)]
        dependencies: BTreeMap<String, PackageKind>,
    },
    View {
        #[serde(rename = "schema")]
        _schema: u32,
        name: String,
        namespace: Option<String>,
        #[serde(default)]
        tags: BTreeMap<String, ViewTag>,
        version: String,
        component: String,
        #[serde(default)]
        writable_fields: BTreeMap<String, EditType>,
        #[serde(default)]
        dependencies: BTreeMap<String, PackageKind>,
    },
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "lowercase")]
enum EditType {
    Date,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatTagSettings {
    #[serde(flatten)]
    rules: RuleLists,
    #[serde(default)]
    tags: Vec<TagReference>,
    #[serde(default)]
    computed: TagExpressions,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatManifest {
    #[serde(rename = "schema")]
    _schema: u32,
    name: String,
    namespace: Option<String>,
    version: String,
    component: String,
    #[serde(rename = "language-server")]
    language_server: Option<language_server::Declaration>,
    #[serde(default)]
    dependencies: BTreeMap<String, PackageKind>,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default, rename = "list-items")]
    list_items: Vec<String>,
    #[serde(default)]
    tags: BTreeMap<String, FormatTagSettings>,
    #[serde(default)]
    prefixes: BTreeMap<String, Vec<String>>,
}

impl Manifest {
    fn kind(&self) -> PackageKind {
        match self {
            Self::Format(_) => PackageKind::Format,
            Self::View { .. } => PackageKind::View,
            Self::Value { .. } => PackageKind::Value,
        }
    }

    fn dependencies(&self) -> &BTreeMap<String, PackageKind> {
        match self {
            Self::Format(f) => &f.dependencies,
            Self::View { dependencies, .. } | Self::Value { dependencies, .. } => dependencies,
        }
    }

    fn declaration_namespaces(&self) -> Vec<String> {
        if matches!(self, Self::View { tags, .. } if tags.is_empty()) {
            return Vec::new();
        }
        let mut namespaces = vec![self.namespace().to_owned()];
        if let Self::Format(format) = self
            && self.namespace() != format.name
            && format
                .language_server
                .as_ref()
                .is_some_and(|server| server.has_commands())
        {
            namespaces.push(format.name.clone());
        }
        namespaces
    }

    fn package(self) -> Package {
        let namespaces = self.declaration_namespaces();
        let kind = self.kind();
        let (version, files, dependencies) = match self {
            Self::Format(f) => (f.version, f.files, f.dependencies),
            Self::View {
                version,
                dependencies,
                ..
            }
            | Self::Value {
                version,
                dependencies,
                ..
            } => (version, vec![], dependencies),
        };
        Package {
            namespaces,
            kind,
            version,
            files,
            dependencies,
        }
    }

    fn namespace(&self) -> &str {
        match self {
            Self::Value { name, .. } => name,
            Self::Format(format) => format.namespace.as_deref().unwrap_or(&format.name),
            Self::View {
                namespace, name, ..
            } => namespace.as_deref().unwrap_or(name),
        }
    }

    fn read(path: &Path, directory_name: &str) -> Result<(Self, Vec<u8>), PluginError> {
        let (manifest, bytes) = read_manifest::<Self>(path)?;
        let (name, component) = match &manifest {
            Self::Format(format) => (&format.name, &format.component),
            Self::Value {
                name, component, ..
            }
            | Self::View {
                name, component, ..
            } => (name, component),
        };
        check_manifest_name(path, name, directory_name)?;
        for dependency in manifest.dependencies().keys() {
            config::check_plugin_name(dependency)?;
        }
        config::check_plugin_name(manifest.namespace())
            .map_err(|error| invalid(path, format!("invalid plugin namespace: {error}")))?;
        if manifest.namespace() == "system" {
            return Err(invalid(path, "the system namespace belongs to Ardent"));
        }
        if let Self::View { tags, .. } = &manifest {
            view_tags::validate(tags).map_err(|message| invalid(path, message))?;
        }
        check_component_path(path, component)?;
        Ok((manifest, bytes))
    }
}

fn read_manifest<T: DeserializeOwned>(path: &Path) -> Result<(T, Vec<u8>), PluginError> {
    let bytes = read_file(path, MAX_MANIFEST_BYTES)?;
    let text = str::from_utf8(&bytes).map_err(|err| invalid(path, err.to_string()))?;
    let manifest: T = yaml::read(text, 1).map_err(|source| PluginError::Manifest {
        path: path.to_owned(),
        source,
    })?;
    Ok((manifest, bytes))
}

fn check_component_path(path: &Path, component: &str) -> Result<(), PluginError> {
    // Path::components removes trailing separators and "/.", which require a directory.
    let last_part = component.rsplit(std::path::is_separator).next();
    if matches!(last_part, Some("" | "."))
        || !Path::new(component)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(invalid(
            path,
            format!("component path {component:?} must name a file inside the package"),
        ));
    }
    Ok(())
}

fn check_manifest_name(path: &Path, declared: &str, directory: &str) -> Result<(), PluginError> {
    if declared != directory {
        return Err(invalid(
            path,
            format!("name {declared:?} differs from directory name {directory:?}"),
        ));
    }
    Ok(())
}

/// Identity and version from an installed manifest, without starting its component.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub namespaces: Vec<String>,
    pub dependencies: BTreeMap<String, PackageKind>,
    pub kind: PackageKind,
    pub version: String,
    pub files: Vec<String>,
}

impl Package {
    /// Read a package by its original name, even when the updater has moved it to a backup.
    pub fn read(dir: &Path, name: &str) -> Result<Self, PluginError> {
        let path = package_file(dir, Path::new("plugin.yaml"))?;
        Manifest::read(&path, name).map(|(manifest, _)| manifest.package())
    }
}

/// Directory entries as spelled on disk, including on case-insensitive filesystems.
pub struct InstalledPackages<'a> {
    ardent_dir: &'a Path,
    names: BTreeSet<OsString>,
    user_dir: Option<&'a Path>,
    cache: Option<CacheConfig>,
}

impl<'a> InstalledPackages<'a> {
    pub fn discover(ardent_dir: &'a Path) -> Result<Self, PluginError> {
        let names = if ardent_dir
            .try_exists()
            .map_err(|err| io_error(ardent_dir, err))?
            && let Some(plugins) =
                exact_entry(ardent_dir, &entry_names(ardent_dir)?, OsStr::new("plugins"))?
            && directory_exists(&plugins)?
        {
            entry_names(&plugins)?
        } else {
            BTreeSet::new()
        };
        Ok(Self {
            ardent_dir,
            names,
            user_dir: None,
            cache: Some(CacheConfig::new()),
        })
    }

    /// Resolve enabled plugins against both installations, keeping verification records in the project.
    pub fn for_sync(
        ardent_dir: &'a Path,
        user_dir: Option<&'a Path>,
        cache_dir: Option<&Path>,
    ) -> Result<Self, PluginError> {
        let mut packages = Self::discover(ardent_dir)?;
        packages.user_dir = user_dir;
        packages.cache = cache_dir.map(|dir| {
            let mut config = CacheConfig::new();
            config.with_directory(dir);
            config
        });
        Ok(packages)
    }

    /// Enabled plugins validate their manifests during loading. Check the remaining installed manifests here.
    pub fn check_other_manifests(&self, enabled_plugin: impl Fn(&str) -> bool) -> Vec<PluginError> {
        self.names
            .iter()
            .filter(|name| !name.to_str().is_some_and(&enabled_plugin))
            .filter_map(|name| self.check_other_manifest(name).err())
            .collect()
    }

    /// List installed packages, reporting each unreadable manifest while retaining valid siblings.
    pub fn inventory(
        &self,
        skip: impl Fn(&str) -> bool,
        mut warn: impl FnMut(PluginError),
    ) -> BTreeMap<String, Package> {
        let mut inventory = BTreeMap::new();
        for name in &self.names {
            if name.to_str().is_some_and(&skip) {
                continue;
            }
            match self.check_other_manifest(name) {
                Ok(Some(manifest)) => {
                    inventory.insert(name.to_string_lossy().into_owned(), manifest.package());
                }
                Ok(None) => {}
                Err(err) => warn(err),
            }
        }
        inventory
    }

    fn check_other_manifest(&self, name: &OsStr) -> Result<Option<Manifest>, PluginError> {
        let dir = self.ardent_dir.join("plugins").join(name);
        if !fs::symlink_metadata(&dir)
            .map_err(|err| io_error(&dir, err))?
            .is_dir()
        {
            return Ok(None);
        }
        let Some(path) = exact_entry(&dir, &entry_names(&dir)?, OsStr::new("plugin.yaml"))? else {
            return Ok(None);
        };
        if fs::symlink_metadata(&path)
            .map_err(|err| io_error(&path, err))?
            .is_dir()
        {
            return Ok(None);
        }
        let name = name
            .to_str()
            .ok_or_else(|| invalid(&dir, "plugin names must be ASCII"))?;
        config::check_plugin_name(name).map_err(|err| invalid(&path, err.to_string()))?;
        let (manifest, _) = Manifest::read(&path, name)?;
        if let Manifest::Format(format) = &manifest {
            let root = self.ardent_dir.parent().unwrap_or(self.ardent_dir);
            patterns::compile_defaults(root, &format.files, &format.prefixes)
                .map_err(|err| invalid(&path, err.to_string()))?;
        }
        Ok(Some(manifest))
    }

    /// User packages are eligible only when no project entry occupies this name.
    pub fn allows_user_package(&self, name: &str) -> Result<bool, PluginError> {
        self.directory(name).map(|entry| entry.is_none())
    }

    /// Loads an enabled format under the project's sync lock. A missing directory gives `Ok(None)`.
    pub fn load_format(&self, name: &str) -> Result<Option<FormatPlugin>, PluginError> {
        self.load_format_with_verification(name, || {})
    }

    /// Verify a format in memory when the caller has no project verification records.
    pub fn load_standalone_format(&self, name: &str) -> Result<Option<FormatPlugin>, PluginError> {
        self.directory(name)?
            .map(|dir| FormatPlugin::load_directory(None, &dir, name, self.cache.clone(), || {}))
            .transpose()
    }

    /// Load a format shipped with the executable, verifying it in memory.
    pub fn load_bundled_format(
        &self,
        release: &Path,
        name: &str,
    ) -> Result<FormatPlugin, PluginError> {
        config::check_plugin_name(name)?;
        FormatPlugin::load_directory(None, &release.join(name), name, self.cache.clone(), || {})
    }

    /// Notify the caller before a verification cache miss starts component compilation.
    pub fn load_format_with_verification(
        &self,
        name: &str,
        verifying: impl FnOnce(),
    ) -> Result<Option<FormatPlugin>, PluginError> {
        self.selected_directory(name)?
            .map(|dir| {
                FormatPlugin::load_directory(
                    Some(self.ardent_dir),
                    &dir,
                    name,
                    self.cache.clone(),
                    verifying,
                )
            })
            .transpose()
    }

    fn selected_directory(&self, name: &str) -> Result<Option<PathBuf>, PluginError> {
        Ok(match self.directory(name)? {
            None if let Some(user_dir) = self.user_dir => {
                Self::discover(user_dir)?.directory(name)?
            }
            project => project,
        })
    }

    pub fn selected_package(&self, name: &str) -> Result<Option<Package>, PluginError> {
        self.selected_directory(name)?
            .map(|dir| Package::read(&dir, name))
            .transpose()
    }

    pub fn load_value(&self, name: &str) -> Result<Option<ValuePlugin>, PluginError> {
        let Some((manifest, path)) = self.selected_manifest(name)? else {
            return Ok(None);
        };
        let Manifest::Value {
            version, component, ..
        } = manifest
        else {
            return Err(invalid(
                &path,
                format!("expected kind value, found {}", manifest.kind()),
            ));
        };
        let dir = path
            .parent()
            .ok_or_else(|| invalid(&path, "missing package directory"))?;
        let path = package_file(dir, Path::new(&component))?;
        let bytes = read_file(&path, MAX_COMPONENT_BYTES)?;
        ValuePlugin::compile(&bytes, self.cache.clone(), name, &version)
            .map(Some)
            .map_err(|source| PluginError::Component { path, source })
    }

    /// Loads the enabled stored view component and checks its reported identity.
    pub fn load_view(&self, name: &str) -> Result<Option<ViewPlugin>, PluginError> {
        self.view(name, Some(self.ardent_dir))
    }

    /// Check the selected dependency without creating configuration or verification files during init.
    pub fn verify_dependency(&self, name: &str, kind: PackageKind) -> Result<(), PluginError> {
        let found = match kind {
            PackageKind::Format => self
                .selected_directory(name)?
                .map(|dir| {
                    FormatPlugin::load_directory(None, &dir, name, self.cache.clone(), || {})
                })
                .transpose()?
                .is_some(),
            PackageKind::View => self.view(name, None)?.is_some(),
            PackageKind::Value => self.load_value(name)?.is_some(),
        };
        if !found {
            return Err(invalid(
                self.ardent_dir,
                format!("missing {kind} dependency {name}"),
            ));
        }
        Ok(())
    }

    fn view(&self, name: &str, records: Option<&Path>) -> Result<Option<ViewPlugin>, PluginError> {
        let Some(dir) = self.selected_directory(name)? else {
            return Ok(None);
        };
        let path = package_file(&dir, Path::new("plugin.yaml"))?;
        let (manifest, manifest_bytes) = Manifest::read(&path, name)?;
        let namespace = manifest.namespace().to_owned();
        let Manifest::View {
            tags,
            version,
            component,
            writable_fields,
            ..
        } = manifest
        else {
            return Err(invalid(
                &path,
                format!("expected kind view, found {}", manifest.kind()),
            ));
        };
        let component_path = package_file(&dir, Path::new(&component))?;
        let verified = verified_package(
            records,
            name,
            view::INTERFACES,
            &manifest_bytes,
            &component_path,
            self.cache.clone(),
            |bytes, cache| {
                let error = |source| PluginError::Component {
                    path: component_path.clone(),
                    source,
                };
                let mut runtime = ViewRuntime::compile(bytes, cache).map_err(error)?;
                let (reported_name, reported_version) = runtime.info().map_err(error)?;
                if reported_name != name || reported_version != version {
                    return Err(invalid(
                        &path,
                        "name or version differs from component info",
                    ));
                }
                Ok(runtime)
            },
        )?;
        Ok(Some(ViewPlugin {
            name: name.to_owned(),
            declarations: ViewTags::new(&namespace, tags),
            namespace,
            writable_fields,
            revision_hash: structure::content_hash(verified.record.as_bytes()),
            component_hash: verified.component_hash,
            host: Arc::default(),
            runtime: verified.loaded,
        }))
    }

    /// Read the namespace of the package selected by project and user installation precedence.
    pub fn namespace(&self, name: &str) -> Result<Option<String>, PluginError> {
        Ok(self
            .selected_manifest(name)?
            .map(|(manifest, _)| manifest.namespace().to_owned()))
    }

    /// The primary namespace reserved by a format or a view that declares at least one mixin.
    pub fn declaration_namespace(&self, name: &str) -> Result<Option<String>, PluginError> {
        Ok(self.declaration_namespaces(name)?.into_iter().next())
    }

    /// Namespaces for the package's types and concrete commands, available before loading its component.
    pub fn declaration_namespaces(&self, name: &str) -> Result<Vec<String>, PluginError> {
        let Some((manifest, _)) = self.selected_manifest(name)? else {
            return Ok(Vec::new());
        };
        Ok(manifest.declaration_namespaces())
    }

    /// Read stored-view mixins and their applications without compiling the component.
    pub fn view_tag_catalog(&self, name: &str) -> Result<Option<ViewTags>, PluginError> {
        let Some((manifest, path)) = self.selected_manifest(name)? else {
            return Ok(None);
        };
        let namespace = manifest.namespace().to_owned();
        let Manifest::View { tags, .. } = manifest else {
            return Err(invalid(
                &path,
                format!("expected kind view, found {}", manifest.kind()),
            ));
        };
        Ok(Some(ViewTags::new(&namespace, tags)))
    }

    fn selected_manifest(&self, name: &str) -> Result<Option<(Manifest, PathBuf)>, PluginError> {
        self.selected_directory(name)?
            .map(|dir| {
                let path = package_file(&dir, Path::new("plugin.yaml"))?;
                Manifest::read(&path, name).map(|(manifest, _)| (manifest, path))
            })
            .transpose()
    }

    /// Check the installed package before replacement. Its declarations may use an older syntax.
    /// Loading and validating the staged replacement still require the full manifest.
    pub fn replacement_kind(&self, name: &str) -> Result<Option<PackageKind>, PluginError> {
        #[derive(Deserialize)]
        struct Identity {
            name: String,
            kind: PackageKind,
            #[serde(rename = "version")]
            _version: String,
            component: String,
        }

        let Some(dir) = self.directory(name)? else {
            return Ok(None);
        };
        let path = package_file(&dir, Path::new("plugin.yaml"))?;
        let (identity, _) = read_manifest::<Identity>(&path)?;
        check_manifest_name(&path, &identity.name, name)?;
        check_component_path(&path, &identity.component)?;
        Ok(Some(identity.kind))
    }

    /// Check the identity of a single installed package before removing its directory.
    pub fn contains_package(&self, name: &str) -> Result<bool, PluginError> {
        Ok(self.manifest(name)?.is_some())
    }

    fn manifest(&self, name: &str) -> Result<Option<Manifest>, PluginError> {
        self.directory(name)?
            .map(|dir| {
                let path = package_file(&dir, Path::new("plugin.yaml"))?;
                Manifest::read(&path, name).map(|(manifest, _)| manifest)
            })
            .transpose()
    }

    fn directory(&self, name: &str) -> Result<Option<PathBuf>, PluginError> {
        config::check_plugin_name(name)?;
        let plugins = self.ardent_dir.join("plugins");
        let Some(dir) = exact_entry(&plugins, &self.names, OsStr::new(name))? else {
            return Ok(None);
        };
        if !directory_exists(&dir)? {
            return Err(invalid(&dir, "package directory changed during discovery"));
        }
        Ok(Some(dir))
    }
}

#[derive(Clone)]
enum Loaded<R> {
    Verified(Arc<[u8]>, Option<Box<CacheConfig>>),
    Active(Box<R>),
}

type SharedScanner = Arc<Mutex<Loaded<Runtime>>>;

/// A verified format package. The stamp and the running scanner use the same component bytes.
#[derive(Clone)]
pub struct FormatPlugin {
    pub name: String,
    pub namespace: String,
    pub revision_hash: String,
    pub version: String,
    pub format_hash: String,
    pub default_files: Vec<String>,
    pub language_server: Option<LanguageServer>,
    list_items: Vec<String>,
    tags: BTreeMap<String, FormatTagSettings>,
    pub default_prefixes: BTreeMap<String, Vec<String>>,
    verification_record: String,
    scanner: SharedScanner,
}

impl FormatPlugin {
    /// The host must load these declarations even when the project names no format tags.
    pub fn declares_formulas(&self) -> bool {
        self.tags.values().any(|tag| {
            !tag.computed.is_empty()
                || !tag.rules.invariants.is_empty()
                || !tag.rules.preconditions.is_empty()
        })
    }

    pub fn uses_list_tags(&self) -> bool {
        !self.list_items.is_empty()
            || self
                .tags
                .values()
                .any(|tag| tag.tags.iter().any(|r| TagDefinitions::is_list_tag(r.id())))
    }

    pub(crate) fn tag_namespace(&self) -> TagNamespace<'_> {
        TagNamespace {
            package: &self.name,
            name: &self.namespace,
        }
    }

    /// Loads an enabled format under the project's sync lock. A missing package directory gives `Ok(None)`.
    pub fn load(ardent_dir: &Path, name: &str) -> Result<Option<Self>, PluginError> {
        InstalledPackages::discover(ardent_dir)?.load_format(name)
    }

    fn load_directory(
        ardent_dir: Option<&Path>,
        dir: &Path,
        name: &str,
        cache: Option<CacheConfig>,
        verifying: impl FnOnce(),
    ) -> Result<Self, PluginError> {
        let path = package_file(dir, Path::new("plugin.yaml"))?;
        let (manifest, manifest_bytes) = Manifest::read(&path, name)?;
        let Manifest::Format(manifest) = manifest else {
            return Err(invalid(
                &path,
                format!("expected kind format, found {}", manifest.kind()),
            ));
        };
        let component_path = package_file(dir, Path::new(&manifest.component))?;
        let verified = verified_package(
            ardent_dir,
            name,
            INTERFACE,
            &manifest_bytes,
            &component_path,
            cache,
            |bytes, cache| {
                verifying();
                verify_component(bytes, &manifest, &component_path, &path, cache)
            },
        )?;
        let namespace = manifest.namespace.unwrap_or_else(|| manifest.name.clone());
        let language_server = manifest
            .language_server
            .map(|server| server.resolve(&manifest.name, &namespace))
            .transpose()
            .map_err(|error| invalid(&path, error))?;
        // Cached tag declarations depend on the shared command library as well as the package.
        let revision_hash = if language_server.is_some() {
            structure::content_hash(
                format!("{}{}", verified.record, language_server::LSP_COMMANDS).as_bytes(),
            )
        } else {
            structure::content_hash(verified.record.as_bytes())
        };
        Ok(Self {
            namespace,
            language_server,
            name: manifest.name,
            revision_hash,
            version: manifest.version,
            default_files: manifest.files,
            list_items: manifest.list_items,
            tags: manifest.tags,
            default_prefixes: manifest.prefixes,
            format_hash: verified.component_hash,
            verification_record: verified.record,
            scanner: Arc::new(Mutex::new(verified.loaded)),
        })
    }

    /// Whether this session already has a usable instance and its query is ready.
    pub fn is_prepared(&self) -> bool {
        self.scanner.try_lock().is_ok_and(
            |scanner| matches!(&*scanner, Loaded::Active(runtime) if runtime.is_prepared()),
        )
    }

    /// Instantiate the verified scanner and prepare its optional outline query for browsing.
    pub fn warm_up(&self) -> Result<(), RuntimeError> {
        self.with_runtime(Runtime::warm_up)
    }

    /// Scans with the verified component, compiling on first use after a verification cache hit.
    pub fn scan(&mut self, path: &str, source: &[u8]) -> Result<Vec<ScannedNode>, RuntimeError> {
        self.with_runtime(|runtime| runtime.scan(path, source))
    }

    /// Build the outline with the format's immutable type for every node, including the file root.
    pub fn outline(&mut self, path: &str, source: &[u8]) -> Result<Outline, RuntimeError> {
        self.with_runtime(|runtime| runtime.outline(&self.namespace, path, source))
    }

    /// Ask the verified format which child types it can insert into this source parent.
    pub fn create_signatures(
        &mut self,
        source: &[u8],
        parent: usize,
    ) -> Result<Vec<CreateSignature>, RuntimeError> {
        Ok(self.creation_offers(source, parent)?.signatures)
    }

    /// Discover available child types and the reasons an identifiable choice cannot initialize its properties.
    pub fn creation_offers(
        &mut self,
        source: &[u8],
        parent: usize,
    ) -> Result<CreationOffers, RuntimeError> {
        self.with_runtime(|runtime| runtime.creation_offers(self.tag_namespace(), source, parent))
    }

    /// Only the component boundary uses the input order declared by the format.
    pub fn prepare_creation(
        &mut self,
        source: &[u8],
        parent: usize,
        inputs: &CreationInputs<'_>,
    ) -> Result<(usize, Vec<u8>), RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.prepare_creation(self.tag_namespace(), source, parent, inputs)
        })
    }

    /// Source content editor values by source outline index, including the file root at index zero.
    pub fn content_edits(
        &mut self,
        source: &[u8],
    ) -> Result<BTreeMap<usize, ContentEdit>, RuntimeError> {
        self.with_runtime(|runtime| runtime.content_edits(source))
    }

    /// Discover a whole sibling group in one guest call. None means this scanner cannot move nodes.
    pub fn independent_siblings(
        &mut self,
        source: &[u8],
        siblings: &[usize],
    ) -> Result<Option<bool>, RuntimeError> {
        self.with_runtime(|runtime| runtime.independent_siblings(source, siblings))
    }

    /// Request the written payloads to rotate between sibling slots in the original revision.
    pub fn sibling_payloads(
        &mut self,
        source: &[u8],
        siblings: &[usize],
        from: usize,
        to: usize,
    ) -> Result<Option<SiblingPayloads>, RuntimeError> {
        self.with_runtime(|runtime| runtime.sibling_payloads(source, siblings, from, to))
    }

    /// Ask for the complete removal extent of a written node in this source-only outline.
    pub fn deletion_extent(
        &mut self,
        source: &[u8],
        index: usize,
        node: Range<usize>,
    ) -> Result<Option<Range<usize>>, RuntimeError> {
        self.with_runtime(|runtime| runtime.deletion_extent(source, index, node))
    }

    /// Check binding conflicts in source syntax that a language server may not resolve.
    pub fn check_rename_binding(
        &mut self,
        source: &[u8],
        identifier_start: usize,
        new_name: &str,
        references: &[u32],
    ) -> Result<(), RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.check_rename_binding(source, identifier_start, new_name, references)
        })
    }

    /// Map reference byte ranges to syntax adjustments for the selected declaration and its new name.
    /// A format without shorthand syntax returns an empty map.
    pub fn rename_shorthands(
        &mut self,
        source: &[u8],
        declaration_type: &str,
        new_name: &str,
    ) -> Result<BTreeMap<(usize, usize), RenameAdjustment>, RuntimeError> {
        let Some((namespace, local)) = declaration_type.split_once('.') else {
            return Ok(BTreeMap::new());
        };
        if namespace != self.namespace {
            return Ok(BTreeMap::new());
        }
        self.with_runtime(|runtime| runtime.rename_shorthands(source, local, new_name))
    }

    /// Discover source properties the format grants on this declaration and its signature parts.
    pub fn property_edits(
        &mut self,
        source: &[u8],
        owner_index: usize,
    ) -> Result<Vec<PropertyEdit>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.property_edits(self.tag_namespace(), source, owner_index)
        })
    }

    /// Source spans the component can remove to clear an optional property on this revision.
    pub fn property_unsets(
        &mut self,
        source: &[u8],
        outline: &Outline,
    ) -> Result<BTreeMap<(usize, String), PropertyUnset>, RuntimeError> {
        self.with_runtime(|runtime| runtime.property_unsets(self.tag_namespace(), source, outline))
    }

    /// Read all contextually editable declarations in one pass when the component supports it.
    pub fn editable_properties(
        &mut self,
        source: &[u8],
        outline: &Outline,
    ) -> Result<Option<BTreeMap<usize, Vec<String>>>, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.editable_properties(self.tag_namespace(), source, outline)
        })
    }

    /// Prepare a replacement on the same declaration and source revision used for discovery.
    pub fn prepare_property(
        &mut self,
        source: &[u8],
        owner_index: usize,
        property: &str,
        value: &str,
    ) -> Result<(Range<usize>, Vec<u8>), RuntimeError> {
        self.with_runtime(|runtime| runtime.prepare_property(source, owner_index, property, value))
    }

    /// Return format-owned type declarations for resolving inheritance in the project registry.
    pub fn tag_definitions(&mut self) -> Result<BTreeMap<String, FormatTag>, RuntimeError> {
        let mut tags =
            self.with_runtime(|runtime| runtime.tag_definitions(self.tag_namespace()))?;
        for local in &self.list_items {
            let item = tags
                .get_mut(&format!("{}.{local}", self.namespace))
                .filter(|tag| tag.is_node)
                .ok_or(RuntimeError::Invalid(
                    "list-items must name a declared structural type",
                ))?;
            item.tags.push("utils.li".into());
        }
        for (local, settings) in &self.tags {
            let tag = tags.get_mut(&format!("{}.{local}", self.namespace)).ok_or(
                RuntimeError::Invalid("manifest tag settings must name a declared format type"),
            )?;
            tag.rules.clone_from(&settings.rules);
            tag.tags.extend(settings.tags.iter().cloned());
            for (key, expression) in &settings.computed {
                let key = if key.starts_with(&format!("{}.", self.name)) {
                    self.tag_namespace().property(key)?
                } else {
                    key.clone()
                };
                tag.computed.insert(key, expression.clone());
            }
        }
        if let Some(server) = &self.language_server {
            server.apply_grants(&mut tags)?;
        }
        if !self.tags.is_empty() || self.language_server.is_some() {
            LanguageServer::include_shared_tags(&mut tags).map_err(RuntimeError::Failure)?;
            TagDefinitions::default()
                .resolve_formats(tags.clone(), Default::default())
                .map_err(|error| RuntimeError::Failure(error.to_string()))?;
        }
        Ok(tags)
    }

    /// Return display values and full declaration keys for a matching outline revision.
    pub fn source_properties(
        &mut self,
        source: &[u8],
        outline: &Outline,
    ) -> Result<SourceRows, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.source_rows(
                self.tag_namespace(),
                source,
                outline.nodes.len(),
                Some(outline),
            )
        })
    }

    /// Returns validated syntax spans, or an empty list for a scanner-only plugin.
    pub fn highlight(&mut self, source: &[u8]) -> Result<Vec<Highlight>, RuntimeError> {
        self.with_runtime(|runtime| runtime.highlight(source))
    }

    /// Read populated source values and their declaration keys without loading the complete property schema.
    /// The matching outline length includes the file node.
    pub fn source_values(
        &mut self,
        source: &[u8],
        outline_len: usize,
    ) -> Result<SourceRows, RuntimeError> {
        self.with_runtime(|runtime| {
            runtime.source_rows(self.tag_namespace(), source, outline_len, None)
        })
    }

    /// Gets properties for the matching outline, whose length includes the file node.
    pub fn properties(
        &mut self,
        source: &[u8],
        outline_len: usize,
    ) -> Result<NodeProperties, RuntimeError> {
        self.source_values(source, outline_len)
            .map(|rows| rows.properties)
    }

    pub(crate) fn with_runtime<T>(
        &self,
        call: impl FnOnce(&mut Runtime) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        if ardent_execution::cancelled() {
            return Err(RuntimeError::Cancelled);
        }
        let mut scanner = match self.scanner.try_lock() {
            Ok(scanner) => scanner,
            Err(_) => ardent_execution::wait(async {
                tokio::select! {
                    biased;
                    _ = ardent_execution::cancellation() => Err(RuntimeError::Cancelled),
                    guard = self.scanner.lock() => Ok(guard),
                }
            })
            .map_err(|e| RuntimeError::Failure(e.to_string()))??,
        };
        scanner.with_runtime(Runtime::compile_using, call)
    }
}

/// An enabled stored view package. Its field validation and display calls use the verified component bytes.
/// Clones share verified code and start with independent guest state.
#[derive(Clone)]
pub struct ViewPlugin {
    pub name: String,
    pub namespace: String,
    pub revision_hash: String,
    declarations: ViewTags,
    pub component_hash: String,
    writable_fields: BTreeMap<String, EditType>,
    host: Arc<ViewHost>,
    runtime: Loaded<ViewRuntime>,
}

impl ViewPlugin {
    /// Mixins this package contributes to the project catalog, keyed by their qualified tag ID.
    pub fn tag_definitions(&self) -> &BTreeMap<String, FormatTag> {
        &self.declarations.definitions
    }

    /// Structural types that inherit this view's mixins, including nodes with no stored entry.
    pub fn tag_applications(&self) -> &BTreeMap<String, Vec<String>> {
        &self.declarations.applications
    }

    /// Identify the property declaration behind a named row emitted by this component.
    pub fn property_declaration(&self, row_name: &str) -> Option<&str> {
        self.declarations.rows.get(row_name).map(String::as_str)
    }

    /// The stored text field a declared property can initialize before the guest returns a row.
    pub fn writable_property(&self, declaration: &str) -> Option<&str> {
        let (_, row) = declaration.rsplit_once('.')?;
        let (field, _) = self.writable_fields.get_key_value(row)?;
        (self.property_declaration(row) == Some(declaration)).then_some(field.as_str())
    }

    /// Supplies the project snapshot for subsequent stored-view calls.
    pub fn set_host(&mut self, host: Arc<ViewHost>) {
        self.host = host;
    }

    /// Take the targets queried by the last call, including lookups that returned no backlinks.
    pub fn take_backlink_reads(&mut self) -> BTreeSet<String> {
        match &mut self.runtime {
            Loaded::Active(runtime) => runtime.take_backlink_reads(),
            Loaded::Verified(..) => BTreeSet::new(),
        }
    }

    /// Returns the text that identifies this entry when it appears as a backlink.
    pub fn summary(&mut self, fields: &Fields) -> Result<String, RuntimeError> {
        self.runtime.with_runtime(ViewRuntime::compile, |runtime| {
            runtime.summary(&self.host, fields)
        })
    }

    /// Validates the entry through the component, preserving the normalized field order.
    pub fn check(&mut self, fields: &Fields) -> Result<Fields, RuntimeError> {
        self.runtime.with_runtime(ViewRuntime::compile, |runtime| {
            runtime.check(&self.host, fields)
        })
    }

    /// Evaluates the optional display export with source properties for one resolved anchor.
    pub fn properties(
        &mut self,
        fields: &Fields,
        format: &str,
        source: &[Property],
    ) -> Result<Vec<Property>, RuntimeError> {
        self.runtime.with_runtime(ViewRuntime::compile, |runtime| {
            runtime.properties(&self.host, fields, format, source)
        })
    }

    /// Maps this entry's property rows to declared fields with existing stored text.
    pub fn edit_bindings(
        &mut self,
        fields: &Fields,
        format: &str,
        source: &[Property],
        rows: &[Property],
    ) -> Result<BTreeMap<usize, String>, RuntimeError> {
        if self.writable_fields.is_empty() || rows.is_empty() {
            return Ok(BTreeMap::new());
        }
        let bindings = self.runtime.with_runtime(ViewRuntime::compile, |runtime| {
            runtime.edit_bindings(&self.host, fields, format, source)
        })?;
        checked_bindings(bindings, &self.writable_fields, fields, rows)
    }

    /// Checks a replacement value without changing the validation used to read legacy entries.
    pub fn validate_edit(&mut self, field: &str, value: &str) -> Result<String, RuntimeError> {
        if !self.writable_fields.contains_key(field) {
            return Err(RuntimeError::Invalid("field is read-only"));
        }
        self.runtime.with_runtime(ViewRuntime::compile, |runtime| {
            runtime.validate_edit(&self.host, field, value)
        })
    }
}

fn checked_bindings(
    bindings: Vec<(usize, String)>,
    declared: &BTreeMap<String, EditType>,
    fields: &Fields,
    rows: &[Property],
) -> Result<BTreeMap<usize, String>, RuntimeError> {
    let mut result = BTreeMap::new();
    for (index, field) in bindings {
        if index >= rows.len()
            || !declared.contains_key(&field)
            || !matches!(fields.get(&field), Some(FieldValue::Text(_)))
            || result.insert(index, field).is_some()
        {
            return Err(RuntimeError::Invalid("invalid writable property binding"));
        }
    }
    Ok(result)
}

impl<R> Loaded<R> {
    fn with_runtime<T>(
        &mut self,
        compile: impl FnOnce(&[u8], Option<CacheConfig>) -> Result<R, RuntimeError>,
        call: impl FnOnce(&mut R) -> Result<T, RuntimeError>,
    ) -> Result<T, RuntimeError> {
        let mut runtime = match self {
            Self::Active(runtime) => return call(runtime),
            Self::Verified(bytes, cache) => compile(bytes, cache.as_deref().cloned())?,
        };
        let result = call(&mut runtime);
        *self = Self::Active(Box::new(runtime));
        result
    }
}

struct VerifiedPackage<R> {
    component_hash: String,
    record: String,
    loaded: Loaded<R>,
}

fn verified_package<R>(
    ardent_dir: Option<&Path>,
    name: &str,
    interface: &str,
    manifest: &[u8],
    component: &Path,
    cache: Option<CacheConfig>,
    verify: impl FnOnce(&[u8], Option<CacheConfig>) -> Result<R, PluginError>,
) -> Result<VerifiedPackage<R>, PluginError> {
    let bytes = read_file(component, MAX_COMPONENT_BYTES)?;
    let component_hash = structure::content_hash(&bytes);
    let manifest_hash = structure::content_hash(manifest);
    let record = format!(
        "schema: 1\ninterface: {interface}\nmanifest_hash: {manifest_hash}\ncomponent_hash: {component_hash}\n"
    );
    let Some(ardent_dir) = ardent_dir else {
        return Ok(VerifiedPackage {
            component_hash,
            record,
            loaded: Loaded::Active(Box::new(verify(&bytes, cache)?)),
        });
    };
    let cache_dir = layout::create_dir(ardent_dir, VERIFIED_DIR)
        .map_err(|source| io_error(ardent_dir.join(VERIFIED_DIR), source))?;
    let filename = format!("{name}.yaml");
    let record_path = cache_dir.join(&filename);
    let loaded = if record_matches(&record_path, &record)? {
        Loaded::Verified(bytes.into(), cache.map(Box::new))
    } else {
        let runtime = verify(&bytes, cache)?;
        layout::write_atomic(
            ardent_dir,
            format!("{VERIFIED_DIR}/{filename}"),
            record.as_bytes(),
        )
        .map_err(|source| io_error(record_path, source))?;
        Loaded::Active(Box::new(runtime))
    };
    Ok(VerifiedPackage {
        component_hash,
        record,
        loaded,
    })
}

fn verify_component(
    bytes: &[u8],
    manifest: &FormatManifest,
    component_path: &Path,
    manifest_path: &Path,
    cache: Option<CacheConfig>,
) -> Result<Runtime, PluginError> {
    let component_error = |source| PluginError::Component {
        path: component_path.to_path_buf(),
        source,
    };
    let mut runtime = Runtime::compile_using(bytes, cache).map_err(component_error)?;
    let metadata = runtime.describe().map_err(component_error)?;
    if metadata.name != manifest.name
        || metadata.version != manifest.version
        || metadata.files != manifest.files
        || metadata.prefixes != manifest.prefixes
    {
        return Err(invalid(
            manifest_path,
            "name, version, files or prefixes differ from component describe",
        ));
    }
    Ok(runtime)
}

/// A manifest can name a file in a subdirectory. Each parent must be a real directory inside the package.
fn package_file(dir: &Path, relative: &Path) -> Result<PathBuf, PluginError> {
    let mut parts = relative.components().peekable();
    let mut path = dir.to_owned();
    if parts.peek().is_none() {
        return Err(invalid(dir, "empty component path"));
    }
    while let Some(part) = parts.next() {
        if part == Component::CurDir {
            continue;
        }
        let Component::Normal(name) = part else {
            return Err(invalid(
                dir,
                format!("component path {relative:?} must be inside the package"),
            ));
        };
        path = exact_entry(&path, &entry_names(&path)?, name)?
            .ok_or_else(|| io_error(path.join(name), io::ErrorKind::NotFound.into()))?;
        if parts.peek().is_some() && !directory_exists(&path)? {
            return Err(io_error(path, io::ErrorKind::NotFound.into()));
        }
    }
    Ok(path)
}

fn entry_names(dir: &Path) -> Result<BTreeSet<OsString>, PluginError> {
    fs::read_dir(dir)
        .and_then(|entries| entries.map(|entry| Ok(entry?.file_name())).collect())
        .map_err(|err| io_error(dir, err))
}

/// Resolve a package entry with the spelling that a case-sensitive checkout will require.
fn exact_entry(
    dir: &Path,
    names: &BTreeSet<OsString>,
    name: &OsStr,
) -> Result<Option<PathBuf>, PluginError> {
    let path = dir.join(name);
    if names.contains(name) {
        return Ok(Some(path));
    }
    let mismatch = |actual: &OsStr| {
        invalid(
            &path,
            format!("expected spelling {name:?}, found {actual:?}"),
        )
    };
    if let Some(actual) = names
        .iter()
        .find(|actual| actual.eq_ignore_ascii_case(name))
    {
        return Err(mismatch(actual));
    }
    // Filesystems can also equate Unicode spellings and short names.
    match fs::symlink_metadata(&path) {
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(io_error(&path, err)),
        Ok(meta) if !meta.is_file() && !meta.is_dir() => {
            return Err(invalid(&path, "expected a regular file or directory"));
        }
        Ok(_) => {}
    }
    for actual in names {
        let candidate = dir.join(actual);
        if fs::symlink_metadata(&candidate).is_ok_and(|meta| meta.is_file() || meta.is_dir())
            && same_file::is_same_file(&candidate, &path).unwrap_or(false)
        {
            return Err(mismatch(actual));
        }
    }
    Err(invalid(&path, "package entry changed during discovery"))
}

fn directory_exists(path: &Path) -> Result<bool, PluginError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => Ok(true),
        Ok(_) => Err(invalid(
            path,
            "expected a directory, found a symlink or another file type",
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(io_error(path, err)),
    }
}

fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>, PluginError> {
    let metadata = fs::symlink_metadata(path).map_err(|source| io_error(path, source))?;
    if !metadata.is_file() {
        return Err(invalid(path, "expected a regular file"));
    }
    let too_large = || invalid(path, format!("file exceeds the {limit}-byte limit"));
    if metadata.len() > limit {
        return Err(too_large());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|source| io_error(path, source))?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    Ok(bytes)
}

fn record_matches(path: &Path, expected: &str) -> Result<bool, PluginError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if !metadata.is_file() => {
            Err(invalid(path, "expected a regular verification record"))
        }
        Ok(metadata) if metadata.len() == expected.len() as u64 => {
            Ok(fs::read(path).map_err(|source| io_error(path, source))? == expected.as_bytes())
        }
        Ok(_) => Ok(false),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(io_error(path, err)),
    }
}

fn io_error(path: impl Into<PathBuf>, source: io::Error) -> PluginError {
    PluginError::Io {
        path: path.into(),
        source,
    }
}

fn invalid(path: &Path, reason: impl Into<String>) -> PluginError {
    PluginError::Invalid {
        path: path.to_owned(),
        reason: reason.into(),
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::io::Write;

    use super::*;
    use ardent_core::actions::Initialization;
    use ardent_core::tags::PropertyExpression;

    type TestResult = Result<(), Box<dyn Error>>;

    #[test]
    fn view_manifest_edit_types_are_optional_and_checked() -> TestResult {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("plugin.yaml");
        let base = "schema: 1\nkind: view\nname: demo\nversion: '1'\ncomponent: view.wasm\n";
        fs::write(&path, base)?;
        assert!(
            matches!(Manifest::read(&path, "demo")?.0, Manifest::View { writable_fields, .. } if writable_fields.is_empty())
        );
        fs::write(
            &path,
            format!("{base}writable_fields: {{deadline: unknown}}\n"),
        )?;
        assert!(matches!(
            Manifest::read(&path, "demo"),
            Err(PluginError::Manifest { .. })
        ));
        Ok(())
    }

    #[test]
    fn manifest_resolves_local_view_members_and_rejects_ambiguous_names() -> TestResult {
        let project = tempfile::tempdir()?;
        let user = tempfile::tempdir()?;
        let dir = user.path().join("plugins/company-tasks");
        fs::create_dir_all(&dir)?;
        let path = dir.join("plugin.yaml");
        let base =
            "schema: 1\nkind: view\nname: company-tasks\nversion: '1'\ncomponent: view.wasm\n";
        let tags = "tags: {task: {invariants: [{name: valid, formula: 'true', message: Check}], applies-to: [demo.checkbox], properties: {deadline: {type: string, inline: true}}}}\n";
        let packages = InstalledPackages::for_sync(project.path(), Some(user.path()), None)?;
        fs::write(&path, format!("{base}{tags}"))?;
        assert_eq!(
            packages.namespace("company-tasks")?.as_deref(),
            Some("company-tasks")
        );

        fs::write(&path, format!("{base}namespace: demo\n{tags}"))?;
        let definitions = packages
            .view_tag_catalog("company-tasks")?
            .expect("manifest");
        let declared = &definitions.definitions["demo.task"];
        assert_eq!(definitions.applications["demo.checkbox"], ["demo.task"]);
        assert_eq!(declared.rules.invariants[0].name, "valid");
        assert!(!declared.is_node);
        assert!(declared.properties["deadline"].property_definition().inline);
        assert!(declared.set_properties.is_empty());
        assert_eq!(
            packages.namespace("company-tasks")?.as_deref(),
            Some("demo")
        );
        let Manifest::View { tags, .. } = Manifest::read(&path, "company-tasks")?.0 else {
            return Err("view manifest expected".into());
        };
        assert_eq!(
            ViewTags::new("demo", tags).rows["deadline"],
            "demo.task.deadline"
        );

        for declarations in [
            "namespace: demo.task",
            "namespace: system",
            "tags: {demo.task: {}}",
            "tags: {task: {applies-to: [checkbox]}}",
            "tags: {task: {applies-to: [demo.checkbox.flag]}}",
            "tags: {task: {applies-to: [demo.checkbox, demo.checkbox]}}",
            "tags: {task: {properties: {task.deadline: string}}}",
            "tags: {task: {}, task: {}}",
            "tags: {task: {properties: {deadline: string, deadline: integer}}}",
            "tags: {task: {properties: {due: string}}, milestone: {properties: {due: string}}}",
        ] {
            fs::write(&path, format!("{base}{declarations}\n"))?;
            assert!(
                packages.view_tag_catalog("company-tasks").is_err(),
                "{declarations}"
            );
        }
        Ok(())
    }

    #[test]
    fn scanner_namespace_qualifies_fallback_types_and_changes_the_revision() -> TestResult {
        let project = tempfile::tempdir()?;
        let dir = project.path().join("plugins/probe");
        fs::create_dir_all(&dir)?;
        let path = dir.join("plugin.yaml");
        let base = "schema: 1\nkind: format\nname: probe\nversion: 0.1.0\ncomponent: format.wasm\nfiles: ['*.probe']\n";
        fs::write(&path, base)?;
        fs::write(
            dir.join("format.wasm"),
            include_bytes!("../../ardent-cli/tests/components/test-scanner.wasm"),
        )?;
        let packages = InstalledPackages::discover(project.path())?;
        let mut previous = packages.load_format("probe")?.expect("format");
        let legacy = previous.outline("a.probe", b"text")?;
        assert!(previous.relocation(b"text", &legacy, 1)?.is_none());
        assert!(
            previous
                .receiving_boundary(b"text", &legacy, 0, b"other")?
                .is_none()
        );
        assert_eq!(
            previous.outline("a.probe", b"text")?.nodes[1].type_tag,
            "probe.text"
        );

        fs::write(&path, format!("{base}namespace: demo\n"))?;
        let mut current = packages.load_format("probe")?.expect("format");
        assert_eq!(current.name, "probe");
        assert_eq!(current.namespace, "demo");
        assert_eq!(previous.format_hash, current.format_hash);
        assert_ne!(previous.revision_hash, current.revision_hash);
        assert!(current.tag_definitions()?.contains_key("demo.file"));
        let outline = current.outline("a.probe", b"text")?;
        assert_eq!(outline.nodes[0].type_tag, "demo.file");
        assert_eq!(outline.nodes[1].type_tag, "demo.text");
        assert!(current.source_properties(b"text", &outline).is_ok());

        fs::write(
            &path,
            format!(
                "{base}namespace: demo\ntags:\n  file:\n    invariants:\n      - {{name: nonempty, formula: 'children.size() > 0', message: Keep a child}}\n"
            ),
        )?;
        let mut rules = packages.load_standalone_format("probe")?.expect("format");
        assert_eq!(
            rules.tag_definitions()?["demo.file"].rules.invariants[0].name,
            "nonempty"
        );
        for (setting, message) in [
            (
                "file: {preconditions: {delete-node: [{name: ready, formula: 'true'}]}}",
                "missing rule message",
            ),
            ("absent: {}", "must name a declared format type"),
            ("file: {tags: [utils.absent]}", "unresolved tag"),
            ("file: {tags: [demo.file]}", "cyclic tag hierarchy"),
        ] {
            fs::write(
                &path,
                format!("{base}namespace: demo\ntags: {{{setting}}}\n"),
            )?;
            let mut plugin = packages.load_standalone_format("probe")?.expect("format");
            let error = plugin.tag_definitions().expect_err("invalid tag settings");
            assert!(error.to_string().contains(message), "{error}");
        }
        Ok(())
    }

    #[test]
    fn published_namespace_preserves_existing_guest_edit_and_creation_bindings() -> TestResult {
        let project = tempfile::tempdir()?;
        let installed = project.path().join("plugins/markdown");
        fs::create_dir_all(&installed)?;
        let bundle = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown");
        fs::copy(bundle.join("format.wasm"), installed.join("format.wasm"))?;
        let manifest = fs::read_to_string(bundle.join("plugin.yaml"))?
            .replace("namespace: \"markdown\"", "namespace: notes");
        fs::write(installed.join("plugin.yaml"), manifest)?;
        let mut format =
            FormatPlugin::load(project.path(), "markdown")?.ok_or("missing Markdown plugin")?;
        let definitions = format.tag_definitions()?;
        let section = b"# Guide\nText\n";
        let mut outline = format.outline("a.md", section)?;
        assert!(format.relocation(section, &outline, 1)?.is_some());
        assert!(format.relocation(section, &outline, 2)?.is_none());
        outline.nodes[1].range.end -= 1;
        assert!(format.relocation(section, &outline, 1).is_err());
        outline.nodes[0].type_tag = "other.file".into();
        assert!(
            format
                .receiving_boundary(section, &outline, 0, section)?
                .is_none()
        );
        assert_eq!(
            definitions["notes.heading"]
                .computed
                .get("notes.heading.level"),
            Some(&PropertyExpression::Formula(
                "markdown.headingLevel(node)".into()
            ))
        );
        assert!(
            definitions["notes.list"]
                .tags
                .iter()
                .any(|tag| tag.id() == "utils.check-counter")
        );
        assert_eq!(
            definitions["notes.list"].computed.get("system.node.label"),
            Some(&PropertyExpression::ConditionalTemplate {
                when: "node.properties['item-count'] != '0'".into(),
                template: "$label [${checked-count}/${item-count}]".into(),
            })
        );
        assert!(
            definitions["notes.checkbox"]
                .computed
                .contains_key("utils.checkbox.is-checked")
        );
        assert!(
            definitions["notes.list"]
                .actions
                .iter()
                .any(|grant| grant.child_type() == "notes.checkbox")
        );
        let source = b"- [ ] Example\n";
        let outline = format.outline("a.md", source)?;
        let index = outline
            .nodes
            .iter()
            .position(|node| node.type_tag == "notes.checkbox")
            .ok_or("missing checkbox")?;
        let list = outline
            .nodes
            .iter()
            .position(|node| node.type_tag == "notes.list")
            .ok_or("missing list")?;
        assert_eq!(
            format.property_edits(source, index)?[0].key(),
            "notes.checkbox.checked"
        );
        let editable = format
            .editable_properties(source, &outline)?
            .ok_or("missing edit bindings")?;
        assert_eq!(editable[&index], ["notes.checkbox.checked"]);
        let draft = format
            .create_signatures(source, list)?
            .into_iter()
            .find(|draft| draft.child_type == "notes.checkbox")
            .ok_or("missing checkbox signature")?;
        assert_eq!(draft.nodes[0].node_type, "notes.checkbox");
        assert!(
            draft.nodes[0]
                .supplied
                .iter()
                .any(|key| key == "notes.checkbox.checked")
        );
        let request = draft.named_request("list", "revision", &["--content=Later".into()])?;
        let Initialization::Complete(inputs) = draft.resolve_values(&request.initialization)?
        else {
            return Err("missing checkbox input".into());
        };
        let (_, text) = format.prepare_creation(source, list, &inputs)?;
        assert!(str::from_utf8(&text)?.contains("[ ] Later"));
        Ok(())
    }

    #[test]
    fn only_explicit_valid_bindings_enable_editing() -> TestResult {
        let declared = BTreeMap::from([("deadline".into(), EditType::Date)]);
        let fields = Fields::from([("deadline".into(), FieldValue::Text("Friday".into()))]);
        // The computed first row uses the stored field's name; the bound row uses a display label.
        let rows = ["deadline", "Due"].map(|name| Property {
            name: name.into(),
            value: "Friday".into(),
            inline: name != "Due",
        });
        let binding = (1, String::from("deadline"));
        let result = checked_bindings(vec![binding.clone()], &declared, &fields, &rows)?;
        assert_eq!(result, BTreeMap::from([binding.clone()]));
        for invalid in [
            vec![(2, "deadline".into())],
            vec![(0, "undeclared".into())],
            vec![binding.clone(), binding.clone()],
        ] {
            assert!(checked_bindings(invalid, &declared, &fields, &rows).is_err());
        }
        for invalid in [
            Fields::new(),
            Fields::from([("deadline".into(), FieldValue::Flag(false))]),
        ] {
            assert!(checked_bindings(vec![binding.clone()], &declared, &invalid, &rows).is_err());
        }
        Ok(())
    }

    fn install_rust(ardent_dir: &Path) -> io::Result<PathBuf> {
        let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/rust");
        let installed = ardent_dir.join("plugins/rust");
        fs::create_dir_all(&installed)?;
        for name in ["plugin.yaml", "format.wasm"] {
            fs::copy(package.join(name), installed.join(name))?;
        }
        Ok(installed)
    }

    fn load_rust(ardent: &Path) -> Result<FormatPlugin, Box<dyn Error>> {
        FormatPlugin::load(ardent, "rust")?.ok_or_else(|| "missing installed Rust plugin".into())
    }

    #[test]
    fn missing_directory_is_distinct_from_incomplete_package() -> TestResult {
        let ardent = tempfile::tempdir()?;
        assert!(FormatPlugin::load(ardent.path(), "rust")?.is_none());
        fs::create_dir_all(ardent.path().join("plugins/rust"))?;
        let error = load_rust(ardent.path())
            .err()
            .ok_or("accepted an empty package")?;
        assert!(error.to_string().contains("plugin.yaml"));
        Ok(())
    }

    #[test]
    fn plugins_directory_requires_exact_spelling() -> TestResult {
        let ardent = tempfile::tempdir()?;
        install_rust(ardent.path())?;
        fs::rename(ardent.path().join("plugins"), ardent.path().join("Plugins"))?;
        let error = InstalledPackages::discover(ardent.path())
            .err()
            .ok_or("accepted Plugins")?;
        let message = error.to_string();
        assert!(
            message.contains("expected spelling \"plugins\", found \"Plugins\""),
            "{message}"
        );
        Ok(())
    }

    #[test]
    fn invalid_installed_names_fail_even_when_disabled() -> TestResult {
        let ardent = tempfile::tempdir()?;
        assert!(
            InstalledPackages::discover(ardent.path())?
                .check_other_manifests(|_| false)
                .is_empty()
        );
        for name in ["structure", "Bad_Name"] {
            let dir = ardent.path().join("plugins").join(name);
            fs::create_dir_all(&dir)?;
            assert!(
                InstalledPackages::discover(ardent.path())?
                    .check_other_manifests(|_| false)
                    .is_empty()
            );
            fs::write(dir.join("plugin.yaml"), "")?;
            let errors =
                InstalledPackages::discover(ardent.path())?.check_other_manifests(|_| false);
            assert_eq!(errors.len(), 1);
            assert!(errors[0].to_string().contains(name), "{}", errors[0]);
            fs::remove_file(dir.join("plugin.yaml"))?;
        }
        Ok(())
    }

    #[test]
    fn disabled_format_and_view_names_must_match_their_directories() -> TestResult {
        let ardent = tempfile::tempdir()?;
        for (name, kind) in [("html", "format"), ("comments", "view")] {
            let dir = ardent.path().join("plugins").join(name);
            fs::create_dir_all(&dir)?;
            let manifest = dir.join("plugin.yaml");
            let write_name = |declared: &str| {
                fs::write(
                    &manifest,
                    format!(
                        "schema: 1\nname: {declared}\nversion: 0.1.0\nkind: {kind}\ncomponent: nested/plugin.wasm\n"
                    ),
                )
            };
            write_name("other")?;
            let packages = InstalledPackages::discover(ardent.path())?;
            let errors = packages.check_other_manifests(|_| false);
            assert_eq!(errors.len(), 1);
            let message = errors[0].to_string();
            assert!(
                message.contains("plugin.yaml")
                    && message.contains(name)
                    && message.contains("other"),
                "{message}"
            );
            write_name(name)?;
            assert!(packages.check_other_manifests(|_| false).is_empty());
        }
        Ok(())
    }

    #[test]
    fn disabled_manifests_follow_the_schema_without_loading_components() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = ardent.path().join("plugins/custom");
        fs::create_dir_all(&dir)?;
        let packages = InstalledPackages::discover(ardent.path())?;
        let path = dir.join("plugin.yaml");
        let valid = "schema: 1\nname: custom\nversion: 1.0.0\nkind: format\ncomponent: nested/plugin.wasm\n";
        let view = valid.replace("kind: format", "kind: view");
        for (manifest, reason) in [
            (valid.replace("version: 1.0.0\n", ""), "version"),
            (
                valid.replace("component: nested/plugin.wasm\n", ""),
                "component",
            ),
            (valid.replace("kind: format", "kind: other"), "other"),
            (format!("{valid}files: 22\n"), "sequence"),
            (format!("{valid}files: ['[z-a]']\n"), "invalid pattern"),
            (
                format!("{valid}prefixes: {{key: ['[z-a]']}}\n"),
                "invalid pattern",
            ),
            (format!("{valid}extra: true\n"), "extra"),
            (format!("{view}files: []\n"), "files"),
            (format!("{view}prefixes: {{}}\n"), "prefixes"),
            (
                view.replace("nested/plugin.wasm", "../plugin.wasm"),
                "inside the package",
            ),
        ] {
            fs::write(&path, manifest)?;
            let errors = packages.check_other_manifests(|_| false);
            assert_eq!(errors.len(), 1);
            let message = errors[0].to_string();
            assert!(
                message.contains(reason) && message.contains("plugin.yaml"),
                "{message}"
            );
        }
        for manifest in [valid, &view] {
            fs::write(&path, manifest)?;
            assert!(packages.check_other_manifests(|_| false).is_empty());
        }
        assert!(!ardent.path().join(VERIFIED_DIR).exists());
        Ok(())
    }

    #[test]
    fn manifest_and_component_names_require_exact_spelling_even_after_verification() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        let manifest = dir.join("plugin.yaml");
        let original = fs::read_to_string(&manifest)?;
        fs::create_dir(dir.join("module"))?;
        fs::rename(dir.join("format.wasm"), dir.join("module/format.wasm"))?;
        fs::write(
            &manifest,
            original.replace("format.wasm", "module/format.wasm"),
        )?;
        load_rust(ardent.path())?;
        for (expected, actual) in [
            ("plugin.yaml", "Plugin.yaml"),
            ("module", "Module"),
            ("module/format.wasm", "module/Format.wasm"),
        ] {
            fs::rename(dir.join(expected), dir.join(actual))?;
            let error = load_rust(ardent.path())
                .err()
                .ok_or("accepted a spelling mismatch")?;
            let message = error.to_string();
            let actual_name = Path::new(actual)
                .file_name()
                .ok_or("invalid fixture name")?;
            assert!(
                message.contains(expected) && message.contains(&*actual_name.to_string_lossy()),
                "{message}"
            );
            if expected == "plugin.yaml" {
                let errors =
                    InstalledPackages::discover(ardent.path())?.check_other_manifests(|_| false);
                assert_eq!(errors.len(), 1);
                assert!(errors[0].to_string().contains("Plugin.yaml"));
            }
            fs::rename(dir.join(actual), dir.join(expected))?;
        }
        assert!(matches!(
            *load_rust(ardent.path())?.scanner.blocking_lock(),
            Loaded::Verified(..)
        ));
        Ok(())
    }

    #[test]
    fn enabled_format_requires_exact_directory_spelling() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        fs::rename(&dir, dir.with_file_name("Rust"))?;
        let packages = InstalledPackages::discover(ardent.path())?;
        let errors = packages.check_other_manifests(|name| name == "rust");
        assert_eq!(errors.len(), 1);
        assert!(errors[0].to_string().contains("Rust"));
        let err = packages
            .load_format("rust")
            .err()
            .ok_or("expected a spelling error for the renamed package")?;
        assert!(err.to_string().contains("spelling"));
        assert!(!ardent.path().join(VERIFIED_DIR).exists());
        Ok(())
    }

    #[test]
    fn rejects_oversized_package_files_before_verification() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        for (name, limit) in [
            ("format.wasm", MAX_COMPONENT_BYTES),
            ("plugin.yaml", MAX_MANIFEST_BYTES),
        ] {
            fs::File::options()
                .write(true)
                .open(dir.join(name))?
                .set_len(limit + 1)?;
            let error = load_rust(ardent.path())
                .err()
                .ok_or("accepted oversized file")?
                .to_string();
            assert!(
                error.contains(name) && error.contains("byte limit"),
                "{error}"
            );
        }
        assert!(!ardent.path().join(VERIFIED_DIR).exists());
        let sample = ardent.path().join("sample");
        fs::write(&sample, "abc")?;
        assert_eq!(read_file(&sample, 3)?, b"abc");
        Ok(())
    }

    #[test]
    fn invalid_manifest_fails_before_compiling_the_component() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = ardent.path().join("plugins/rust");
        fs::create_dir_all(&dir)?;
        let manifest = dir.join("plugin.yaml");
        let text = "schema: 1\nname: rust\nversion: 0.1.0\nkind: format\ncomponent: format.wasm\n";
        for (invalid, reason) in [
            (text.replace("schema: 1", "schema: 2"), "unknown schema 2"),
            (text.replace("name: rust", "name: other"), "other"),
            (text.replace("kind: format", "kind: view"), "kind"),
            (format!("{text}unknown: 1\n"), "unknown"),
        ] {
            fs::write(&manifest, invalid)?;
            let error = load_rust(ardent.path())
                .err()
                .ok_or("accepted invalid manifest")?
                .to_string();
            assert!(
                error.contains("plugin.yaml") && error.contains(reason),
                "{error}"
            );
        }
        Ok(())
    }

    #[test]
    fn unchanged_view_package_waits_for_its_first_call_to_instantiate() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let package = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/markdown-task");
        let installed = ardent.path().join("plugins/markdown-task");
        fs::create_dir_all(&installed)?;
        for file in ["plugin.yaml", "view.wasm"] {
            fs::copy(package.join(file), installed.join(file))?;
        }
        let packages = InstalledPackages::discover(ardent.path())?;
        let load = || -> Result<ViewPlugin, Box<dyn Error>> {
            packages
                .load_view("markdown-task")?
                .ok_or_else(|| "missing Markdown task view".into())
        };
        let first = load()?;
        assert!(matches!(first.runtime, Loaded::Active(_)));
        let mut cached = load()?;
        assert!(matches!(cached.runtime, Loaded::Verified(..)));
        assert_eq!(first.component_hash, cached.component_hash);
        let component = installed.join("view.wasm");
        assert_eq!(
            cached.component_hash,
            structure::content_hash(&fs::read(&component)?)
        );
        fs::write(component, b"broken replacement")?;
        let mut concurrent = cached.clone();
        assert!(concurrent.check(&Fields::new())?.is_empty());
        assert!(matches!(cached.runtime, Loaded::Verified(..)));
        assert!(first.clone().check(&Fields::new())?.is_empty());
        assert!(cached.check(&Fields::new())?.is_empty());
        assert!(matches!(cached.runtime, Loaded::Active(_)));
        assert!(load().is_err());
        Ok(())
    }

    #[test]
    fn a_session_reuses_only_current_package_revisions_and_cache_scope() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        let session = FormatSession::default();
        let load = |cache_dir: Option<&Path>| -> Result<FormatPlugin, Box<dyn Error>> {
            let mut plugin = load_rust(ardent.path())?;
            session.retain_verified(std::slice::from_mut(&mut plugin), cache_dir);
            Ok(plugin)
        };
        let mut first = load(None)?;
        first.scan("test.rs", b"impl Engine {}")?;
        assert!(Arc::ptr_eq(&first.scanner, &load(None)?.scanner));

        let manifest = dir.join("plugin.yaml");
        let text = fs::read_to_string(&manifest)?;
        fs::write(&manifest, format!("{text}\n"))?;
        let changed_manifest = load(None)?;
        assert!(!Arc::ptr_eq(&first.scanner, &changed_manifest.scanner));

        let component = dir.join("format.wasm");
        let mut bytes = fs::read(&component)?;
        bytes.extend_from_slice(&[0, 1, 0]);
        fs::write(component, bytes)?;
        let changed_guest = load(None)?;
        assert!(!Arc::ptr_eq(
            &changed_manifest.scanner,
            &changed_guest.scanner
        ));
        let changed_scope = load(Some(ardent.path()))?;
        assert!(!Arc::ptr_eq(&changed_guest.scanner, &changed_scope.scanner));

        session.retain_verified(&mut [], Some(ardent.path()));
        assert!(!Arc::ptr_eq(
            &changed_scope.scanner,
            &load(Some(ardent.path()))?.scanner
        ));
        Ok(())
    }

    #[test]
    fn shared_scanner_waiters_inside_another_runtime_return_an_error() -> TestResult {
        let ardent = tempfile::tempdir()?;
        install_rust(ardent.path())?;
        let mut plugin = load_rust(ardent.path())?;
        let shared = plugin.clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            plugin.scan("file.rs", b"fn run() {}")?;
            let _busy = shared.scanner.lock().await;
            assert!(matches!(
                plugin.scan("file.rs", b"fn run() {}"),
                Err(RuntimeError::Failure(_))
            ));
            Ok(())
        })
    }

    #[test]
    fn shared_scanner_waiters_release_workers_and_cancel_individually() -> TestResult {
        use std::{sync::mpsc, time::Duration};
        let ardent = tempfile::tempdir()?;
        install_rust(ardent.path())?;
        let mut plugin = load_rust(ardent.path())?;
        let expected = plugin.scan("file.rs", b"fn run() {}")?;
        let busy = plugin.scanner.blocking_lock();
        let (ready, entered) = mpsc::channel();
        let mut requests = Vec::new();
        for _ in 0..32 {
            let mut plugin = plugin.clone();
            let ready = ready.clone();
            requests.push(ardent_execution::spawn(move || {
                ready.send(()).expect("ready");
                plugin.scan("file.rs", b"fn run() {}")
            })?);
        }
        for _ in &requests {
            entered.recv_timeout(Duration::from_secs(3))?;
        }
        let last = requests.pop().expect("remaining scan");
        for request in &requests {
            request.cancel();
        }
        for request in requests {
            assert!(matches!(request.join()?, Err(RuntimeError::Cancelled)));
        }
        assert!(!last.is_finished());
        drop(busy);
        assert_eq!(last.join()??, expected);
        assert_eq!(plugin.scan("file.rs", b"fn run() {}")?, expected);
        Ok(())
    }

    #[test]
    fn only_verified_identical_bytes_skip_runtime_startup() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        let first = load_rust(ardent.path())?;
        assert!(matches!(*first.scanner.blocking_lock(), Loaded::Active(_)));
        let mut cached = load_rust(ardent.path())?;
        assert!(matches!(
            *cached.scanner.blocking_lock(),
            Loaded::Verified(..)
        ));

        let component = dir.join("format.wasm");
        let original = fs::read(&component)?;
        assert_eq!(first.format_hash, structure::content_hash(&original));
        fs::write(&component, b"invalid component")?;
        assert_eq!(cached.scan("test.rs", b"fn run() {}")?[0].label, "fn run");
        assert!(load_rust(ardent.path()).is_err());

        // An empty custom section changes the digest without changing the guest's version or behavior.
        let mut rebuilt = original;
        rebuilt.extend_from_slice(&[0, 1, 0]);
        fs::write(&component, &rebuilt)?;
        let updated = load_rust(ardent.path())?;
        assert!(matches!(
            *updated.scanner.blocking_lock(),
            Loaded::Active(_)
        ));
        assert_eq!(updated.version, first.version);
        assert_eq!(updated.format_hash, structure::content_hash(&rebuilt));

        let manifest = dir.join("plugin.yaml");
        fs::OpenOptions::new()
            .append(true)
            .open(&manifest)?
            .write_all(b"\n# repackaged\n")?;
        assert!(matches!(
            *load_rust(ardent.path())?.scanner.blocking_lock(),
            Loaded::Active(_)
        ));
        assert!(matches!(
            *load_rust(ardent.path())?.scanner.blocking_lock(),
            Loaded::Verified(..)
        ));

        let record = ardent.path().join(VERIFIED_DIR).join("rust.yaml");
        fs::write(
            &record,
            fs::read_to_string(&record)?.replace(INTERFACE, "ardent:format/scanner@9.9.9"),
        )?;
        assert!(matches!(
            *load_rust(ardent.path())?.scanner.blocking_lock(),
            Loaded::Active(_)
        ));
        fs::remove_file(record)?;
        assert!(matches!(
            *load_rust(ardent.path())?.scanner.blocking_lock(),
            Loaded::Active(_)
        ));
        Ok(())
    }

    #[test]
    fn mismatched_manifest_never_gets_a_verification_record() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        let manifest = dir.join("plugin.yaml");
        let text = fs::read_to_string(&manifest)?;
        fs::write(&manifest, text.replace("*.rs", "*.txt"))?;
        let error = load_rust(ardent.path())
            .err()
            .ok_or("accepted a mismatch")?;
        assert!(error.to_string().contains("describe"), "{error}");
        assert!(!ardent.path().join("cache/verified/rust.yaml").exists());
        Ok(())
    }

    #[test]
    fn package_paths_stay_in_the_package() -> TestResult {
        let dir = tempfile::tempdir()?;
        assert!(FormatPlugin::load(dir.path(), "../rust").is_err());
        assert!(package_file(dir.path(), Path::new("../outside")).is_err());
        assert!(package_file(dir.path(), dir.path()).is_err());
        fs::create_dir(dir.path().join("wasm"))?;
        fs::write(dir.path().join("wasm/scanner"), "")?;
        assert_eq!(
            package_file(dir.path(), Path::new("./wasm/scanner"))?,
            dir.path().join("wasm/scanner")
        );
        Ok(())
    }

    #[test]
    fn manifest_component_path_must_end_in_a_file_name() -> TestResult {
        let ardent = tempfile::tempdir()?;
        let dir = install_rust(ardent.path())?;
        let manifest = dir.join("plugin.yaml");
        let original = fs::read_to_string(&manifest)?;
        fs::create_dir(dir.join("nested"))?;
        fs::rename(dir.join("format.wasm"), dir.join("nested/format.wasm"))?;
        let packages = InstalledPackages::discover(ardent.path())?;
        let component = "./nested/format.wasm";
        fs::write(&manifest, original.replace("format.wasm", component))?;
        assert!(packages.load_format("rust")?.is_some());
        assert!(packages.check_other_manifests(|_| false).is_empty());

        for separator in ['/', std::path::MAIN_SEPARATOR] {
            for suffix in ["", "."] {
                let invalid = format!("{component}{separator}{suffix}");
                fs::write(&manifest, original.replace("format.wasm", &invalid))?;
                assert!(packages.load_format("rust").is_err(), "{invalid}");
                assert_eq!(
                    packages.check_other_manifests(|_| false).len(),
                    1,
                    "{invalid}"
                );
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links_to_files_and_directories() -> TestResult {
        use std::os::unix::fs::symlink;

        let ardent = tempfile::tempdir()?;
        let outside = tempfile::tempdir()?;
        let plugins = ardent.path().join("plugins");
        symlink(outside.path(), &plugins)?;
        assert!(FormatPlugin::load(ardent.path(), "rust").is_err());
        fs::remove_file(&plugins)?;
        let dir = install_rust(ardent.path())?;
        symlink(outside.path(), dir.join("linked"))?;
        assert!(package_file(&dir, Path::new("linked/scanner")).is_err());
        let manifest = dir.join("plugin.yaml");
        fs::rename(&manifest, outside.path().join("manifest"))?;
        symlink(outside.path().join("manifest"), &manifest)?;
        assert!(FormatPlugin::load(ardent.path(), "rust").is_err());
        Ok(())
    }
}
