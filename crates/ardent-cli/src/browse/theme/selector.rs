//! Resolve the project and user selectors without acquiring the project sync lock.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ardent_core::config::{self, ConfigError, ConfigScope};
use ardent_core::layout::ARDENT_DIR;
use ardent_core::yaml::ReadError;

use crate::sync::{SyncError, settings};

#[derive(Clone, Default)]
pub(super) enum Selection {
    #[default]
    Inherit,
    Named(String),
    Invalid(String),
}

pub(super) struct Selectors {
    project: Option<SelectorFile>,
    user: Option<SelectorFile>,
}

impl Selectors {
    pub(super) fn new(root: Option<&Path>, user_dir: Option<&Path>) -> Self {
        Self {
            project: root.map(|root| SelectorFile::new(&root.join(ARDENT_DIR))),
            user: user_dir.map(SelectorFile::new),
        }
    }

    pub(super) fn read(&mut self) -> Result<Selection, SyncError> {
        let project = self
            .project
            .as_mut()
            .map(|file| file.read(ConfigScope::Project))
            .transpose()?
            .unwrap_or_default();
        let user = match self
            .user
            .as_mut()
            .map(|file| file.read(ConfigScope::User))
            .transpose()
        {
            Ok(name) => name.unwrap_or_default(),
            Err(SyncError::Io { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Selection::Inherit
            }
            Err(err) => return Err(err),
        };
        Ok(match (project, user) {
            (Selection::Inherit, user) | (_, user @ Selection::Invalid(_)) => user,
            (project, _) => project,
        })
    }
}

struct SelectorFile {
    path: PathBuf,
    text: Option<String>,
    selection: Selection,
}

impl SelectorFile {
    fn new(directory: &Path) -> Self {
        Self {
            path: directory.join(config::FILE_NAME),
            text: None,
            selection: Selection::Inherit,
        }
    }

    fn read(&mut self, scope: ConfigScope) -> Result<Selection, SyncError> {
        let text = fs::read_to_string(&self.path).map_err(|source| SyncError::Io {
            path: self.path.clone(),
            source,
        })?;
        if self.text.as_ref() != Some(&text) {
            let parsed = match scope {
                ConfigScope::Project => {
                    settings::startup_project(self.path.parent().unwrap_or(&self.path), &text)
                }
                ConfigScope::User => scope.parse(&text),
            };
            self.selection = match parsed {
                Ok(config) => config.theme.map(Selection::Named).unwrap_or_default(),
                Err(
                    err @ (ConfigError::InvalidThemeSelector
                    | ConfigError::Read(ReadError::Syntax(_))),
                ) => Selection::Invalid(format!("{}: {err}", self.path.display())),
                Err(source) => {
                    return Err(SyncError::Config {
                        path: self.path.clone(),
                        source,
                    });
                }
            };
            self.text = Some(text);
        }
        Ok(self.selection.clone())
    }
}
