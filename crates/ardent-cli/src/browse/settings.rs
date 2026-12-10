//! Open the authored configuration for one scope in an embedded source session.

use std::io;
use std::path::Path;

use ardent_core::config::{self, BrowserPreferences};
use ardent_core::layout::ARDENT_DIR;
use ardent_format::FormatPlugin;
use ardent_tui::{SettingsFile, SettingsScope};

use crate::{sync, xdg};

pub(super) fn open(
    root: &Path,
    scope: SettingsScope,
    yaml: &FormatPlugin,
) -> io::Result<SettingsFile> {
    let dir = match scope {
        SettingsScope::Project => root.join(ARDENT_DIR),
        SettingsScope::User => {
            xdg::config_dir().ok_or_else(|| io::Error::other("Cannot locate user settings"))?
        }
    };
    let path = dir.join(config::FILE_NAME);
    let root = root.to_owned();
    let candidate_path = path.clone();
    match super::single::open(&path, yaml.clone(), move |bytes| {
        validate(&root, scope, bytes)
            .map_err(|error| io::Error::other(format!("{}: {error}", candidate_path.display())))
    }) {
        Ok(file) => Ok(SettingsFile::File(Box::new(file))),
        Err(error)
            if matches!(scope, SettingsScope::User) && error.kind() == io::ErrorKind::NotFound =>
        {
            Ok(SettingsFile::Missing(path))
        }
        Err(error) => Err(io::Error::new(
            error.kind(),
            format!("{}: {error}", path.display()),
        )),
    }
}

fn validate(root: &Path, scope: SettingsScope, bytes: &[u8]) -> io::Result<()> {
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    let config = match scope {
        SettingsScope::Project => {
            sync::settings::project(&root.join(ARDENT_DIR), text, sync::settings::Read::Full)
        }
        SettingsScope::User => {
            let preferences = BrowserPreferences::from_yaml(text).map_err(io::Error::other)?;
            ardent_tui::validate_keymap(&preferences).map_err(io::Error::other)?;
            scope.parse(text)
        }
    }
    .map_err(io::Error::other)?;
    sync::validate_patterns(root, &config).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_edits_in_the_scope_that_owns_the_file() -> io::Result<()> {
        let project = tempfile::tempdir()?;
        let root = project.path();
        let personal = b"schema: 1\nbrowser: {dropdown_visible_rows: 3}";
        validate(root, SettingsScope::User, personal)?;
        assert!(validate(root, SettingsScope::Project, personal).is_err());
        assert!(
            validate(
                root,
                SettingsScope::User,
                b"schema: 1\nbrowser: {dropdown_visible_rows: 0}"
            )
            .is_err()
        );
        assert!(
            validate(
                root,
                SettingsScope::User,
                b"schema: 1\nbrowser: {keymap: {unknown: {next: j}}}"
            )
            .is_err()
        );
        Ok(())
    }
}
