//! Personal settings read from the browser section of the user configuration.

use std::collections::BTreeMap;
use std::num::NonZeroU16;

use serde::Deserialize;

use super::SCHEMA;
use crate::yaml::{self, ReadError};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum PropertyEditor {
    #[default]
    Standard,
    Vim,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum BindingKeys {
    One(String),
    Many(Vec<String>),
}

impl BindingKeys {
    pub fn as_slice(&self) -> &[String] {
        match self {
            Self::One(name) => std::slice::from_ref(name),
            Self::Many(names) => names,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct BrowserPreferences {
    pub keymap: BTreeMap<String, BTreeMap<String, BindingKeys>>,
    pub property_editor: PropertyEditor,
    pub message_hold_ms: u64,
    pub dropdown_visible_rows: NonZeroU16,
}

impl Default for BrowserPreferences {
    fn default() -> Self {
        Self {
            keymap: BTreeMap::new(),
            property_editor: PropertyEditor::default(),
            message_hold_ms: 1_000,
            dropdown_visible_rows: NonZeroU16::new(7).expect("seven rows"),
        }
    }
}

impl BrowserPreferences {
    /// Read personal controls separately from scan settings and the live theme selector.
    pub fn from_yaml(text: &str) -> Result<Self, ReadError> {
        #[derive(Deserialize)]
        struct UserSettings {
            #[serde(default)]
            browser: BrowserPreferences,
        }
        // Keep unquoted y and n as printable keys in both single bindings and lists.
        let options = serde_saphyr::options! { strict_booleans: true };
        yaml::read_with_options::<UserSettings>(text, SCHEMA, options)
            .map(|settings| settings.browser)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, ConfigError, ConfigScope};

    #[test]
    fn settings_are_optional_and_independent_of_sync() -> Result<(), ReadError> {
        assert_eq!(
            BrowserPreferences::from_yaml("schema: 1")?,
            BrowserPreferences::default()
        );
        let source = "schema: 1\nbrowser: {property_editor: vim, keymap: {focus: {explorer: [Ctrl+Left, Alt+h]}}}";
        let prefs = BrowserPreferences::from_yaml(source)?;
        assert_eq!(prefs.property_editor, PropertyEditor::Vim);
        assert_eq!(
            prefs.keymap["focus"]["explorer"].as_slice(),
            ["Ctrl+Left", "Alt+h"]
        );
        assert_eq!(prefs.message_hold_ms, 1_000);
        assert_eq!(prefs.dropdown_visible_rows.get(), 7);
        let rows = BrowserPreferences::from_yaml("schema: 1\nbrowser: {dropdown_visible_rows: 3}")?;
        assert_eq!(rows.dropdown_visible_rows.get(), 3);
        assert!(
            BrowserPreferences::from_yaml("schema: 1\nbrowser: {dropdown_visible_rows: 0}")
                .is_err()
        );
        for millis in [0, 2500] {
            let yaml = format!("schema: 1\nbrowser: {{message_hold_ms: {millis}}}");
            assert_eq!(
                BrowserPreferences::from_yaml(&yaml)?.message_hold_ms,
                millis
            );
        }
        assert!(
            BrowserPreferences::from_yaml("schema: 1\nbrowser: {message_hold_ms: -1}").is_err()
        );
        let keys = BrowserPreferences::from_yaml(
            "schema: 1\nbrowser: {keymap: {source: {next: [n, Y]}}}",
        )?;
        assert_eq!(keys.keymap["source"]["next"].as_slice(), ["n", "Y"]);
        let standard =
            BrowserPreferences::from_yaml("schema: 1\nbrowser: {property_editor: standard}")?;
        assert_eq!(standard.property_editor, PropertyEditor::Standard);
        let invalid = "schema: 1\nbrowser: {property_editor: vi}";
        assert!(BrowserPreferences::from_yaml(invalid).is_err());
        assert!(ConfigScope::User.parse(invalid).is_ok());
        assert!(ConfigScope::User.browse_settings(invalid).is_ok());
        for text in [invalid, source, "schema: 1\nbrowser: null"] {
            assert!(matches!(
                Config::from_yaml(text),
                Err(ConfigError::ProjectBrowserPreferences)
            ));
            assert!(matches!(
                Config::browse_settings(text),
                Err(ConfigError::ProjectBrowserPreferences)
            ));
        }
        Ok(())
    }
}
