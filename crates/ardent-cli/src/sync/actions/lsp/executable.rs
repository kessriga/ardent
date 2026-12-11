use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub(super) fn resolve(name: &str, root: &Path) -> io::Result<PathBuf> {
    let path = Path::new(name);
    if path.is_absolute() && available(path, root) {
        return Ok(path.to_owned());
    }
    if path.components().count() == 1
        && let Some(paths) = env::var_os("PATH")
    {
        let mut filename = path.to_owned();
        if filename.extension().is_none() {
            filename.set_extension(env::consts::EXE_EXTENSION);
        }
        if let Some(found) = env::split_paths(&paths)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(&filename))
            .find(|candidate| available(candidate, root))
        {
            return Ok(found);
        }
    }
    Err(io::Error::other(format!(
        "Language server executable {name:?} unavailable outside the project"
    )))
}

fn available(path: &Path, root: &Path) -> bool {
    // A project-controlled directory may contain a symlink to an external tool.
    if path.ancestors().any(|entry| {
        entry == root
            || entry
                .canonicalize()
                .is_ok_and(|real| real.starts_with(root))
    }) {
        return false;
    }
    let Ok(metadata) = fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{self as unix_fs, PermissionsExt};

    #[test]
    fn require_an_executable_outside_the_project_including_symlink_targets() -> io::Result<()> {
        let temporary = tempfile::tempdir()?;
        let base = temporary.path().canonicalize()?;
        let project = base.join("project");
        fs::create_dir(&project)?;
        let program = project.join("server");
        fs::write(&program, "#!/bin/sh\nexit 0\n")?;
        fs::set_permissions(&program, fs::Permissions::from_mode(0o700))?;
        let link = base.join("link");
        unix_fs::symlink(&program, &link)?;
        assert!(!available(&program, &project));
        assert!(!available(&link, &project));
        let trusted = base.join("server");
        fs::copy(&program, &trusted)?;
        assert!(available(&trusted, &project));
        let alias = base.join("alias");
        unix_fs::symlink(&project, &alias)?;
        unix_fs::symlink(&trusted, project.join("pinned"))?;
        assert!(!available(&alias.join("pinned"), &project));
        fs::set_permissions(&trusted, fs::Permissions::from_mode(0o600))?;
        assert!(!available(&trusted, &project));
        Ok(())
    }
}
