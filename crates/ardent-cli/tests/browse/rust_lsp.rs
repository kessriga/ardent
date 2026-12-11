use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use super::{Session, common, pty};

const DECLARATIONS: &str = "\
impl Engine {
    pub fn reset(&self) {}
}
pub struct Engine;
pub struct Timer;
impl Timer {
    pub fn reset(&self) {}
}
mod calls;
";
const CALLERS: &str = "\
use crate::{Engine, Timer};
pub fn start(engine: Engine, ticker: Timer) {
    engine.reset();
    ticker.reset();
}
";

fn project() -> io::Result<tempfile::TempDir> {
    let dir = common::temp_dir()?;
    let root = dir.path();
    common::create_project(root, &["rust"])?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"ardent-rename-test\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[lib]\npath = \"a.rs\"\n",
    )?;
    fs::write(root.join(".gitignore"), "/target/\n")?;
    fs::write(root.join("a.rs"), DECLARATIONS)?;
    fs::write(root.join("calls.rs"), CALLERS)?;
    Ok(dir)
}

fn session(root: &Path, config_home: &Path) -> io::Result<Session> {
    let mut command = pty::ardent_command(env!("CARGO_BIN_EXE_ardent"));
    command
        .env("XDG_CONFIG_HOME", config_home)
        .env("XDG_DATA_HOME", config_home.join("data"))
        .arg("browse");
    let (master, slave) = pty::open_terminal(50)?;
    pty::resize_to(&slave, 50, 150)?;
    let mut session = Session::open_command(command, root, &slave, master)?;
    session.wait_for("a.rs")?;
    Ok(session)
}

#[test]
fn rust_lsp_inspect_offline_commands() -> io::Result<()> {
    let dir = project()?;
    let root = dir.path();
    let user = common::temp_dir()?;
    let mut session = session(root, user.path())?;
    session.keys(b"C")?;
    session.wait_focused_pane("Commands")?;
    session.keys(b"jl")?;
    session.wait_screen(&["Rename", "disabled in User Settings"], &[])?;
    session.keys(b"jp")?;
    session.wait_screen(&["rust.rename properties", "lsp.rename"], &[])?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["Commands"], &["rust.rename properties"])?;
    session.keys(b"\x1b")?;
    session.wait_focused_pane("Explorer")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    Ok(())
}

fn preview_rename(session: &mut Session, caller_location: &str) -> io::Result<()> {
    session.keys(b"r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("Apply reviewed edit?")?;
    session.keys(b"l")?;
    session.wait_screen(
        &[
            "a.rs",
            "calls.rs",
            caller_location,
            "old: \"reset\"",
            "new: \"restart\"",
        ],
        &[],
    )?;
    Ok(())
}

#[test]
fn rust_lsp_starts_only_the_user_selected_executable() -> io::Result<()> {
    let dir = project()?;
    let root = dir.path();
    let user = common::temp_dir()?;
    let user_server = user.path().join("user-server");
    let manifest_server = user.path().join("manifest-server");
    let project_server = user.path().join("project-server");
    // All three are executable and outside the project. Only the settings scope differs.
    for server in [&manifest_server, &project_server, &user_server] {
        fs::write(
            server,
            "#!/bin/sh\n: > \"$0.started\"\nread -r header\nread -r separator\ndd bs=1 count=1 of=/dev/null 2>/dev/null\nexit 1\n",
        )?;
        fs::set_permissions(server, fs::Permissions::from_mode(0o700))?;
    }

    let package = root.join(".ardent/plugins/rust/plugin.yaml");
    let manifest = fs::read_to_string(&package)?;
    let changed = manifest.replace("rust-analyzer", &manifest_server.to_string_lossy());
    assert_ne!(changed, manifest);
    fs::write(package, changed)?;
    let config = root.join(".ardent/config.yaml");
    let server_setting = |server: &Path| {
        format!(
            "language-servers:\n  rust:\n    executable: {}\n",
            server.display()
        )
    };
    fs::write(
        &config,
        fs::read_to_string(&config)? + &server_setting(&project_server),
    )?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        format!("schema: 1\n{}", server_setting(&user_server)),
    )?;

    let mut session = session(root, user.path())?;
    session.open_selected_file()?;
    session.keys(b"jljr")?;
    session.wait_for("Language server closed its output")?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"p")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["fn reset properties"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    assert!(user_server.with_extension("started").exists());
    assert!(!project_server.with_extension("started").exists());
    assert!(!manifest_server.with_extension("started").exists());
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    Ok(())
}

#[test]
fn rust_lsp_rename_across_files() -> io::Result<()> {
    if !Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        eprintln!("Skipping real-server smoke test: rust-analyzer is unavailable.");
        return Ok(());
    }

    let dir = project()?;
    let root = dir.path();
    let user = common::temp_dir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nlanguage-servers: {rust: {}}\n",
    )?;
    let config_file = root.join(".ardent/config.yaml");
    let config = fs::read_to_string(&config_file)?;
    fs::write(
        &config_file,
        config.replace("exclude: []", "exclude: [calls.rs]"),
    )?;
    let mut session = session(root, user.path())?;
    session.open_selected_file()?;
    session.keys(b"jljp")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q")?;
    session.keys(b"r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("calls.rs is outside the project's source scope")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    session.keys(b"q")?;
    fs::write(&config_file, config)?;
    session.wait_screen(&["calls.rs", "fn reset"], &["Actions:"])?;
    preview_rename(&mut session, "3:12")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    session.keys(b"n")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;

    // The old byte range still spells reset, now on the other receiver.
    let edited = CALLERS.replace(
        "    engine.reset();",
        "    ticker.reset();\n    engine.reset();",
    );
    fs::write(root.join("calls.rs"), &edited)?;
    let structure = root
        .join(".ardent")
        .join(ardent_core::layout::structure_path("calls.rs"));
    let revision = ardent_core::structure::content_hash(edited.as_bytes());
    session.wait_until("sync the external edit to calls.rs", |_| {
        fs::read_to_string(&structure).is_ok_and(|text| text.contains(&revision))
    })?;
    preview_rename(&mut session, "4:12")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, edited);
    let edited = format!("{edited}// Saved while the preview was open.\n");
    fs::write(root.join("calls.rs"), &edited)?;
    session.keys(b"y")?;
    session.wait_for("Preview the action again")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, edited);
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    preview_rename(&mut session, "4:12")?;
    session.keys(b"y")?;
    let renamed = DECLARATIONS.replacen("fn reset", "fn restart", 1);
    let callers = edited.replace("engine.reset", "engine.restart");
    session.wait_until("sync the reviewed rename", |screen| {
        screen.contents().contains("fn restart")
            && fs::read_to_string(root.join("a.rs")).ok().as_ref() == Some(&renamed)
            && fs::read_to_string(root.join("calls.rs")).ok().as_ref() == Some(&callers)
    })?;
    session.keys(b"q")?;
    session.wait_screen(&["fn restart"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}
