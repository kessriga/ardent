//! Personal settings read from the browser section of the user configuration.

use std::collections::BTreeMap;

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

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct BrowserPreferences {
    pub keymap: BTreeMap<String, BTreeMap<String, BindingKeys>>,
    pub property_editor: PropertyEditor,
}

impl BrowserPreferences {
    /// Read personal controls separately from scan settings and the live theme selector.
    pub fn from_yaml(text: &str) -> Result<Self, ReadError> {
        #[derive(Deserialize)]
        struct UserSettings {
            #[serde(default)]
            browser: BrowserPreferences,
        }
        yaml::read::<UserSettings>(text, SCHEMA).map(|settings| settings.browser)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;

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
        let standard =
            BrowserPreferences::from_yaml("schema: 1\nbrowser: {property_editor: standard}")?;
        assert_eq!(standard.property_editor, PropertyEditor::Standard);
        let invalid = "schema: 1\nbrowser: {property_editor: vi}";
        assert!(BrowserPreferences::from_yaml(invalid).is_err());
        assert!(Config::from_yaml(invalid).is_ok());
        Ok(())
    }
}
