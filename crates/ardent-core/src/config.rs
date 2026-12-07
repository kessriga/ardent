//! The project configuration `.ardent/config.yaml` (spec `ardent-layout`): which format and view plugins run, their
//! file patterns, and which files Ardent never tracks.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Deserializer, Serialize};

use crate::tags::{TagDefinitions, TagExtension};
use crate::view::Reference;
use crate::yaml::{self, ReadError};

mod browser;
mod computed;
pub(crate) use computed::valid_property_name;
mod name_template;
pub use browser::{BindingKeys, BrowserPreferences, PropertyEditor};
pub use computed::{ComputedRule, ComputedRules};
pub use name_template::{NameTemplate, NameTemplateError};

/// The schema version of `config.yaml` that this Ardent reads. It also versions the layout of `.ardent/`.
pub const SCHEMA: u32 = 1;
/// The name of the configuration file, relative to `.ardent/`.
pub const FILE_NAME: &str = "config.yaml";
/// A plugin name that no plugin can have, because `structure.yaml` shares a directory with derived view files.
const RESERVED_PLUGIN_NAME: &str = "structure";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "Selector: Deserialize<'de>"))]
pub struct Config<Selector = String> {
    schema: u32,
    /// The enabled format plugins by name.
    #[serde(default)]
    pub formats: BTreeMap<String, FormatConfig>,
    /// The enabled view plugins by name.
    #[serde(default)]
    pub views: BTreeMap<String, ViewConfig>,
    /// Project declarations for custom tags attached to nodes.
    #[serde(default, rename = "tag-definitions")]
    pub tag_definitions: TagDefinitions,
    #[serde(default, rename = "tag-extensions")]
    tag_extensions: BTreeMap<String, TagExtension>,
    /// Anchor metadata for node references authored in this project configuration.
    #[serde(default)]
    pub refs: Vec<Reference>,
    /// Project CEL formulas and display names selected by format and node kind.
    #[serde(default, deserialize_with = "specified")]
    pub computed: Option<ComputedRules>,
    /// Gitignore-style patterns of files that Ardent never tracks.
    #[serde(default, deserialize_with = "specified")]
    pub exclude: Option<Vec<String>>,
    /// Where sync reuses compiled format components. An omitted setting inherits the user's choice.
    #[serde(default, deserialize_with = "specified")]
    pub compilation_cache: Option<CompilationCache>,
    /// Name of the user-installed palette to display in the browser.
    #[serde(default, deserialize_with = "specified")]
    pub theme: Option<Selector>,
    // The browser reads personal controls separately so a bad shortcut cannot prevent sync.
    #[serde(
        default,
        rename = "browser",
        deserialize_with = "browser_preferences_present"
    )]
    has_browser_preferences: bool,
}

fn browser_preferences_present<'de, D: Deserializer<'de>>(input: D) -> Result<bool, D::Error> {
    IgnoredAny::deserialize(input).map(|_| true)
}

// An omitted key inherits, while an explicit value must have the declared type.
fn specified<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    input: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(input).map(Some)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CompilationCache {
    #[default]
    User,
    Project,
}

/// Settings of one enabled format plugin. A key that is absent keeps the default of the plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FormatConfig {
    /// Gitignore-style patterns of the files that the plugin parses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<Vec<String>>,
    /// Search prefixes, each with the patterns of the files it covers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefixes: Option<BTreeMap<String, Vec<String>>>,
}

/// Settings of one enabled view plugin. Schema version 1 has none.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ViewConfig {}

/// The user configuration can also contain personal browser controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfigScope {
    Project,
    User,
}

/// Why Ardent cannot use a `config.yaml`.
#[derive(Debug)]
pub enum ConfigError {
    Read(ReadError),
    InvalidThemeSelector,
    InvalidComputed(String),
    InvalidTags(String),
    ProjectBrowserPreferences,
    /// A plugin name breaks the rule of the spec `ardent-layout`, "Plugin names".
    InvalidPluginName(String),
    /// The configuration enables a plugin with the reserved name `structure`.
    ReservedPluginName,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(err) => err.fmt(f),
            Self::InvalidComputed(reason) => f.write_str(reason),
            Self::InvalidTags(reason) => write!(f, "tag-definitions: {reason}"),
            Self::ProjectBrowserPreferences => {
                f.write_str("browser settings belong in the user configuration")
            }
            Self::InvalidThemeSelector => {
                f.write_str("theme must be a filename stem expressed as a string")
            }
            Self::InvalidPluginName(name) => write!(
                f,
                "{name:?} is not a valid plugin name: a name starts with a lowercase letter and contains only \
                 lowercase letters, digits, and hyphens"
            ),
            Self::ReservedPluginName => {
                write!(f, "the plugin name `{RESERVED_PLUGIN_NAME}` is reserved")
            }
        }
    }
}

impl Error for ConfigError {}

impl Config {
    /// Use the project schema for list declarations, explicit empty values and optional tag colors.
    pub fn use_schema_two(&mut self) {
        self.schema = 2;
    }

    /// Fill absent project settings for the formats the project enables.
    pub fn inherit(&mut self, user: Self) {
        self.exclude = self.exclude.take().or(user.exclude);
        self.compilation_cache = self.compilation_cache.or(user.compilation_cache);
        self.theme = self.theme.take().or(user.theme);
        for (name, defaults) in user.formats {
            if let Some(format) = self.formats.get_mut(&name) {
                format.files = format.files.take().or(defaults.files);
                if let Some(mut prefixes) = defaults.prefixes {
                    prefixes.extend(format.prefixes.take().unwrap_or_default());
                    format.prefixes = Some(prefixes);
                }
            }
        }
    }

    pub fn from_yaml(text: &str) -> Result<Self, ConfigError> {
        ConfigScope::Project.parse(text)
    }

    pub fn browse_settings(text: &str) -> Result<Self, ConfigError> {
        ConfigScope::Project.browse_settings(text)
    }
}

impl ConfigScope {
    pub fn parse(self, text: &str) -> Result<Config, ConfigError> {
        self.parse_with_namespaces(text, &|_| None)
    }

    /// Validate declarations in the namespaces of the enabled packages.
    pub fn parse_with_namespaces(
        self,
        text: &str,
        namespace: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Config, ConfigError> {
        match Config::read(text, self, namespace) {
            Err(ConfigError::Read(ReadError::Invalid(_)))
                if self.browse_with_namespaces(text, namespace).is_ok() =>
            {
                Err(ConfigError::InvalidThemeSelector)
            }
            result => result,
        }
    }

    /// Read scan settings while the browser validates the theme selector independently.
    pub fn browse_settings(self, text: &str) -> Result<Config, ConfigError> {
        self.browse_with_namespaces(text, &|_| None)
    }

    /// Read scan settings against installed package namespaces while ignoring the theme selector.
    pub fn browse_with_namespaces(
        self,
        text: &str,
        namespace: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Config, ConfigError> {
        let Config {
            schema,
            formats,
            views,
            computed,
            refs,
            tag_definitions,
            exclude,
            compilation_cache,
            ..
        } = Config::<IgnoredAny>::read(text, self, namespace)?;
        Ok(Config {
            schema,
            formats,
            views,
            computed,
            refs,
            tag_definitions,
            exclude,
            compilation_cache,
            theme: None,
            has_browser_preferences: false,
            tag_extensions: BTreeMap::new(),
        })
    }
}

impl<Selector: DeserializeOwned> Config<Selector> {
    fn read(
        text: &str,
        scope: ConfigScope,
        namespace: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, ConfigError> {
        let mut config: Self = match scope {
            ConfigScope::User => yaml::read(text, SCHEMA),
            ConfigScope::Project => yaml::read_project_record(text),
        }
        .map_err(ConfigError::Read)?;
        if config.schema == 1 && config.tag_definitions.has_owned_empty() {
            return Err(ConfigError::InvalidTags(
                "owned-empty requires project schema 2".into(),
            ));
        }
        for name in config.formats.keys().chain(config.views.keys()) {
            check_plugin_name(name)?;
        }
        config.tag_definitions.extensions = std::mem::take(&mut config.tag_extensions);
        if config.schema == 1 && config.tag_definitions.has_list_properties() {
            return Err(ConfigError::InvalidTags(
                "list properties require project schema 2".into(),
            ));
        }
        if !config.tag_definitions.is_empty() {
            if scope == ConfigScope::User {
                return Err(ConfigError::InvalidTags(
                    "tags belong in project configuration".into(),
                ));
            }
            let namespaces: Vec<_> = config
                .formats
                .keys()
                .map(|name| namespace(name).unwrap_or_else(|| name.clone()))
                .chain(config.views.keys().filter_map(|name| namespace(name)))
                .collect();
            config
                .tag_definitions
                .validate(namespaces.iter())
                .map_err(ConfigError::InvalidTags)?;
        }
        if !config.refs.is_empty() {
            if scope == ConfigScope::User {
                return Err(ConfigError::Read(ReadError::Invalid(
                    "refs belong in the project configuration".into(),
                )));
            }
            let mut paths = std::collections::BTreeSet::new();
            for reference in &config.refs {
                reference
                    .validate()
                    .map_err(|why| ConfigError::Read(ReadError::Invalid(format!("refs: {why}"))))?;
                if !paths.insert(&reference.path) {
                    return Err(ConfigError::Read(ReadError::Invalid(format!(
                        "refs: duplicate node path {:?}",
                        reference.path
                    ))));
                }
            }
        }
        if scope == ConfigScope::Project && config.has_browser_preferences {
            return Err(ConfigError::ProjectBrowserPreferences);
        }
        if let Some(rules) = &config.computed {
            if scope == ConfigScope::User {
                return Err(ConfigError::InvalidComputed(
                    "computed rules belong in the project configuration".into(),
                ));
            }
            computed::validate(rules)?;
        }
        Ok(config)
    }
}

/// Checks that a plugin name is valid for configuration and project package lookup.
pub fn check_plugin_name(name: &str) -> Result<(), ConfigError> {
    let mut chars = name.chars();
    let valid = chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    match (valid, name == RESERVED_PLUGIN_NAME) {
        (false, _) => Err(ConfigError::InvalidPluginName(name.to_string())),
        (true, true) => Err(ConfigError::ReservedPluginName),
        (true, false) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computed_rules_are_project_settings() -> Result<(), ConfigError> {
        let yaml =
            "schema: 1\ncomputed: {markdown: {'notes.md#Tasks': {properties: {total: '1'}}}}";
        let settings = Config::from_yaml(yaml)?;
        assert_eq!(Config::browse_settings(yaml)?.computed, settings.computed);
        assert!(settings.computed.is_some());
        assert!(ConfigScope::User.parse(yaml).is_err());
        assert!(Config::from_yaml(&yaml.replace("total: '1'", "total: '1', total: '2'")).is_err());
        let error =
            Config::from_yaml(&yaml.replace("total:", "label:")).expect_err("reserved name");
        assert!(
            error
                .to_string()
                .contains("computed.markdown.notes.md#Tasks")
        );
        assert!(Config::from_yaml("schema: 1")?.computed.is_none());
        Ok(())
    }

    #[test]
    fn project_reference_metadata_is_optional_and_validated() -> Result<(), ConfigError> {
        let legacy = Config::from_yaml("schema: 1")?;
        assert!(legacy.refs.is_empty());
        let entry = "{path: notes.md, fingerprint: '0000000000000001', status: confirmed}";
        let text = format!("schema: 1\nrefs: [{entry}]");
        let project = Config::from_yaml(&text)?;
        assert_eq!(project.refs[0].path, "notes.md");
        assert_eq!(project.refs, Config::browse_settings(&text)?.refs);
        assert!(ConfigScope::User.parse(&text).is_err());
        for malformed in [
            text.replace("confirmed", "unconfirmed"),
            text.replace("0000000000000001", "invalid"),
            format!("schema: 1\nrefs: [{entry}, {entry}]"),
        ] {
            assert!(Config::browse_settings(&malformed).is_err(), "{malformed}");
        }
        Ok(())
    }

    #[test]
    fn computed_selectors_require_valid_format_plugin_names() {
        for read in [Config::from_yaml, Config::browse_settings] {
            assert!(matches!(
                read("schema: 1\ncomputed: {Markdown: {}}"),
                Err(ConfigError::InvalidPluginName(name)) if name == "Markdown"
            ));
            assert!(matches!(
                read("schema: 1\ncomputed: {structure: {}}"),
                Err(ConfigError::ReservedPluginName)
            ));
            assert!(read("schema: 1\ncomputed: {my-format: {}}").is_ok());
        }
    }

    /// Projects created by earlier versions of `ardent init` have explicit file patterns.
    const INITIAL: &str = r#"schema: 1
formats:
  markdown:
    files:
      - "*.md"
      - "*.markdown"
  rust:
    files:
      - "*.rs"
views: {}
exclude: []
"#;

    fn patterns(patterns: &[&str]) -> Option<Vec<String>> {
        Some(patterns.iter().map(|p| p.to_string()).collect())
    }

    #[test]
    fn only_the_live_browser_can_defer_an_invalid_selector() -> Result<(), ConfigError> {
        assert_eq!(
            Config::from_yaml("schema: 1\ntheme: 007")?.theme.as_deref(),
            Some("007")
        );
        for value in ["null", "[daylight]", "{name: daylight}"] {
            let text = format!("{INITIAL}theme: {value}\n");
            assert!(matches!(
                Config::from_yaml(&text),
                Err(ConfigError::InvalidThemeSelector)
            ));
            let config = Config::browse_settings(&text)?;
            assert_eq!(config.theme, None);
            assert!(config.formats.contains_key("markdown"));
        }
        assert!(matches!(
            Config::browse_settings("schema: 3\ntheme: [daylight]"),
            Err(ConfigError::Read(ReadError::UnknownSchema(Some(3))))
        ));
        Ok(())
    }

    #[test]
    fn reads_the_initial_configuration() -> Result<(), ConfigError> {
        let config = Config::from_yaml(INITIAL)?;
        let names: Vec<_> = config.formats.keys().collect();
        assert_eq!(names, ["markdown", "rust"]);
        assert_eq!(
            config.formats["markdown"].files,
            patterns(&["*.md", "*.markdown"])
        );
        assert_eq!(config.formats["rust"].prefixes, None);
        assert!(config.views.is_empty() && config.exclude == Some(vec![]));
        Ok(())
    }

    #[test]
    fn reads_prefixes_views_and_excludes() -> Result<(), ConfigError> {
        let text = "schema: 1\nformats:\n  markdown:\n    prefixes:\n      spec:\n        - docs/**/*.md\n\
                    views:\n  comments: {}\nexclude:\n  - vendor/\n";
        let config = Config::from_yaml(text)?;
        let markdown = &config.formats["markdown"];
        assert_eq!(markdown.files, None);
        assert_eq!(
            markdown.prefixes.as_ref().map(|p| p["spec"].clone()),
            patterns(&["docs/**/*.md"])
        );
        assert!(config.views.contains_key("comments"));
        assert_eq!(config.exclude, patterns(&["vendor/"]));
        Ok(())
    }

    #[test]
    fn inherits_settings_only_for_enabled_formats() -> Result<(), ConfigError> {
        let user = Config::from_yaml(
            "schema: 1\ncompilation_cache: project\nexclude: [vendor/]\nformats: {rust: {}, markdown: {files: ['*.md'], prefixes: {a: [old], b: [keep]}}}",
        )?;
        let mut project =
            Config::from_yaml("schema: 1\nformats: {markdown: {prefixes: {a: [new]}}}")?;
        project.inherit(user);
        assert_eq!(project.compilation_cache, Some(CompilationCache::Project));
        assert_eq!(project.exclude, patterns(&["vendor/"]));
        assert_eq!(project.formats.len(), 1);
        let format = &project.formats["markdown"];
        assert_eq!(format.files, patterns(&["*.md"]));
        let prefixes = format.prefixes.as_ref().expect("merged prefix settings");
        assert_eq!(prefixes["a"], ["new"]);
        assert_eq!(prefixes["b"], ["keep"]);
        Ok(())
    }

    #[test]
    fn rejects_a_missing_or_unknown_schema() {
        let missing = INITIAL.replace("schema: 1\n", "");
        assert!(matches!(
            Config::from_yaml(&missing),
            Err(ConfigError::Read(ReadError::UnknownSchema(None)))
        ));
        let newer = INITIAL.replace("schema: 1", "schema: 3");
        assert!(matches!(
            Config::from_yaml(&newer),
            Err(ConfigError::Read(ReadError::UnknownSchema(Some(3))))
        ));
    }

    #[test]
    fn rejects_an_unknown_key() {
        let typo = INITIAL.replace("exclude:", "exlude:");
        let message = Config::from_yaml(&typo).err().map(|err| err.to_string());
        assert!(message.is_some_and(|m| m.contains("exlude")));
    }

    #[test]
    fn rejects_invalid_and_reserved_plugin_names() {
        let reserved = INITIAL.replace("views: {}", "views:\n  structure: {}");
        assert!(matches!(
            Config::from_yaml(&reserved),
            Err(ConfigError::ReservedPluginName)
        ));
        for name in ["Markdown", "1md", "mark_down", ""] {
            let text = INITIAL.replace("  rust:", &format!("  {name:?}:"));
            assert!(
                matches!(
                    Config::from_yaml(&text),
                    Err(ConfigError::InvalidPluginName(_))
                ),
                "{name:?}"
            );
        }
    }
}
