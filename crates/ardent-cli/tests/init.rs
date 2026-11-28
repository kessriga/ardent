//! Project enablement, independent of package installation.

mod common;
#[path = "init/package.rs"]
mod package;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "common/terminal.rs"]
mod pty;
#[path = "common/release.rs"]
mod release;
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[path = "init/terminal.rs"]
mod terminal;

use std::fs;
use std::io;
use std::path::Path;

use common::{ardent_command, create_project, snapshot, temp_dir};

fn assert_refused(dir: &Path, root: &Path, message: &str) -> io::Result<()> {
    let before = snapshot(root)?;
    let output = ardent_command(env!("CARGO_BIN_EXE_ardent"))
        .arg("init")
        .current_dir(dir)
        .output()?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(message), "{stderr}");
    assert_eq!(snapshot(root)?, before);
    Ok(())
}

#[test]
fn redirected_init_fails_without_writes() -> io::Result<()> {
    let project = temp_dir()?;
    assert_refused(project.path(), project.path(), "interactive terminal")?;
    create_project(project.path(), &["markdown"])?;
    assert_refused(project.path(), project.path(), "interactive terminal")
}

#[test]
fn refuses_a_file_named_ardent() -> io::Result<()> {
    let project = temp_dir()?;
    fs::write(project.path().join(".ardent"), "notes\n")?;
    assert_refused(project.path(), project.path(), ".ardent")
}

#[test]
fn refuses_a_directory_inside_a_project() -> io::Result<()> {
    let project = temp_dir()?;
    fs::create_dir(project.path().join(".ardent"))?;
    fs::create_dir(project.path().join("docs"))?;
    let root = fs::canonicalize(project.path())?;
    let message = format!("inside the Ardent project at {}", root.display());
    assert_refused(&project.path().join("docs"), project.path(), &message)
}

#[test]
fn init_help_and_parser_retire_package_flags() -> io::Result<()> {
    let project = temp_dir()?;
    for option in ["--help", "--plugins", "--project"] {
        let output = ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .args(["init", option])
            .current_dir(project.path())
            .output()?;
        if option == "--help" {
            assert!(output.status.success());
            let help = String::from_utf8_lossy(&output.stdout);
            assert!(
                !help.contains("--project") && !help.contains("--plugins"),
                "{help}"
            );
        } else {
            assert_eq!(output.status.code(), Some(2));
            assert!(snapshot(project.path())?.is_empty());
        }
    }
    Ok(())
}
