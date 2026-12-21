#[path = "rust_lsp_examples.rs"]
mod examples;

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use super::{Session, common, pty};
use ardent_core::{layout, structure};

const DISABLED: &str = "schema: 1\nlanguage-servers: {rust: {enabled: false}}\n";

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
    create_rust_project(dir.path())?;
    Ok(dir)
}

fn create_rust_project(root: &Path) -> io::Result<()> {
    common::create_project(root, &["rust"])?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"ardent-rename-test\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[lib]\npath = \"a.rs\"\n",
    )?;
    fs::write(root.join(".gitignore"), "/target/\n")?;
    fs::write(root.join("a.rs"), DECLARATIONS)?;
    fs::write(root.join("calls.rs"), CALLERS)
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
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(user.path().join("ardent/config.yaml"), DISABLED)?;
    let mut session = session(root, user.path())?;
    session.keys(b"C")?;
    session.wait_focused_pane("Commands")?;
    session.keys(b"jl")?;
    session.wait_screen(
        &[">rust.move", ">rust.rename", "disabled in User Settings"],
        &[],
    )?;
    session.keys(b"jp")?;
    session.wait_screen(
        &[
            ">rust.move properties",
            ">lsp.move",
            "arguments: [destination]",
        ],
        &[],
    )?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["Commands"], &["rust.move properties"])?;
    session.keys(b"jp")?;
    session.wait_screen(&[">rust.rename properties", ">lsp.rename"], &[])?;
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

fn install_fixture(server: &Path) -> io::Result<()> {
    fs::write(
        server,
        include_bytes!("../common/stalled_language_server.py"),
    )?;
    fs::set_permissions(server, fs::Permissions::from_mode(0o700))
}

fn preview_rename(session: &mut Session, caller_location: &str) -> io::Result<()> {
    session.keys(b"r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    inspect_rename(session, caller_location)
}

fn submit_rename(session: &mut Session, command: &str) -> io::Result<()> {
    // A project refresh discards Enter queued during command discovery.
    session.keys(b":>")?;
    session.wait_screen(&[":>", ">rust.rename"], &[])?;
    session.keys(format!("{command}\r").as_bytes())
}

fn inspect_rename(session: &mut Session, caller_location: &str) -> io::Result<()> {
    session.wait_for("Apply reviewed edit?")?;
    session.keys(b"l")?;
    session.wait_screen(&["▸ file: a.rs", "▸ file: calls.rs"], &["range:"])?;
    // Pass the result, reason, argument and declaration file to inspect the caller.
    session.keys(b"jjjjjl")?;
    session.wait_screen(&["▸ target:"], &["range:"])?;
    session.keys(b"jl")?;
    session.wait_screen(
        &[
            "▸ file: a.rs",
            "▾ file: calls.rs",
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
    for server in [&manifest_server, &project_server] {
        fs::write(
            server,
            "#!/bin/sh\n: > \"$0.started\"\nread -r header\nread -r separator\ndd bs=1 count=1 of=/dev/null 2>/dev/null\nexit 1\n",
        )?;
        fs::set_permissions(server, fs::Permissions::from_mode(0o700))?;
    }

    install_fixture(&user_server)?;
    fs::write(user_server.with_extension("stall"), "preview")?;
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
    session.wait_until("begin initialization before a browser command", |_| {
        fs::read_to_string(user_server.with_extension("pid")).is_ok_and(|s| !s.is_empty())
    })?;
    let startup_pid = fs::read_to_string(user_server.with_extension("pid"))?;
    session.open_selected_file()?;
    session.keys(b"jljp")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["fn reset properties"])?;
    session.keys(b"r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart")?;
    session.wait_screen(&["new-name:", "restart"], &[])?;
    fs::write(user_server.with_extension("release"), "")?;
    session.keys(b"\r")?;
    session.wait_for("Apply reviewed edit?")?;
    session.keys(b"ljjjjljl")?;
    session.wait_screen(&["old: \"reset\"", "new: \"restart\""], &[])?;
    session.keys(b"n")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    assert_eq!(
        fs::read_to_string(user_server.with_extension("starts"))?.trim(),
        startup_pid
    );
    assert!(!project_server.with_extension("started").exists());
    assert!(!manifest_server.with_extension("started").exists());
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    Ok(())
}

#[test]
fn rust_lsp_disabling_stops_an_idle_server_while_browsing_commands() -> io::Result<()> {
    use rustix::io::Errno;
    use rustix::process::{self, Pid};
    use std::{thread, time::Duration};

    let dir = project()?;
    let user = personal_rust_settings()?;
    let server = user.path().join("stalled-server");
    install_fixture(&server)?;
    let settings = user.path().join("ardent/config.yaml");
    let enabled = format!(
        "schema: 1\nlanguage-servers:\n  rust: {{executable: '{}'}}\n",
        server.display()
    );
    fs::write(
        &settings,
        enabled.replace("executable:", "enabled: false, executable:"),
    )?;
    let mut session = session(dir.path(), user.path())?;
    session.keys(b"C")?;
    session.wait_focused_pane("Commands")?;
    session.keys(b"jl")?;
    session.wait_screen(&[">rust.rename", "disabled in User Settings"], &[])?;
    assert!(!server.with_extension("starts").exists());
    fs::write(&settings, enabled)?;
    session.wait_until("start the newly enabled server without a command", |_| {
        fs::read_to_string(server.with_extension("pid")).is_ok_and(|s| !s.is_empty())
    })?;
    let raw = fs::read_to_string(server.with_extension("pid"))?;
    let pid = Pid::from_raw(raw.parse().map_err(io::Error::other)?)
        .ok_or_else(|| io::Error::other("invalid server PID"))?;
    process::test_kill_process(pid)?;
    let lock = File::options()
        .write(true)
        .open(dir.path().join(".ardent/cache/lock"))?;
    lock.lock()?;
    // Park a refresh before changing settings, so its initial reconciliation sees the enabled server.
    fs::write(dir.path().join("calls.rs"), format!("{CALLERS}\n"))?;
    thread::sleep(Duration::from_millis(600));
    fs::write(settings, DISABLED)?;
    session.wait_until(
        "stop the disabled server while refresh waits for the lock",
        |_| process::test_kill_process(pid) == Err(Errno::SRCH),
    )?;
    drop(lock);
    session.keys(b"\x1b")?;
    session.wait_focused_pane("Explorer")?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn rust_lsp_quitting_reaps_a_server_stalled_in_initialize() -> io::Result<()> {
    use rustix::io::Errno;
    use rustix::process::{self, Pid};
    use std::time::{Duration, Instant};

    let dir = project()?;
    let user = personal_rust_settings()?;
    let server = user.path().join("stalled-server");
    install_fixture(&server)?;
    fs::write(server.with_extension("stall"), "initialize")?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        format!(
            "schema: 1\nlanguage-servers: {{rust: {{executable: '{}'}}}}\n",
            server.display()
        ),
    )?;
    let mut session = session(dir.path(), user.path())?;
    let pid_file = server.with_extension("pid");
    session.wait_until("receive initialize before quitting", |_| {
        fs::read_to_string(&pid_file).is_ok_and(|s| !s.is_empty())
    })?;
    let pid = Pid::from_raw(
        fs::read_to_string(pid_file)?
            .parse()
            .map_err(io::Error::other)?,
    )
    .ok_or_else(|| io::Error::other("invalid server PID"))?;
    process::test_kill_process(pid)?;
    session.keys(b"q")?;
    session.wait_restored()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while session.child.try_wait()?.is_none() {
        if Instant::now() >= deadline {
            return Err(io::Error::other(
                "browser waited for the stalled handshake on exit",
            ));
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    assert!(session.child.wait()?.success());
    assert_eq!(process::test_kill_process(pid), Err(Errno::SRCH));
    Ok(())
}

#[test]
fn rust_lsp_disabling_interrupts_startup_and_running_requests() -> io::Result<()> {
    use rustix::io::Errno;
    use rustix::process::{self, Pid};

    for stage in ["initialize", "textDocument/references"] {
        let dir = project()?;
        let user = personal_rust_settings()?;
        let server = user.path().join("stalled-server");
        install_fixture(&server)?;
        fs::write(server.with_extension("stall"), stage)?;
        let settings = user.path().join("ardent/config.yaml");
        fs::write(
            &settings,
            format!(
                "schema: 1\nlanguage-servers: {{rust: {{executable: '{}'}}}}\n",
                server.display()
            ),
        )?;
        let mut session = session(dir.path(), user.path())?;
        session.open_selected_file()?;
        if stage == "textDocument/references" {
            session.keys(b"jljr")?;
            session.wait_for("new-name:")?;
            session.keys(b"restart\r")?;
        }
        let pid_file = server.with_extension("pid");
        session.wait_until("receive the stalled request", |_| {
            fs::read_to_string(&pid_file).is_ok_and(|s| !s.is_empty())
        })?;
        let raw = fs::read_to_string(pid_file)?;
        let pid = Pid::from_raw(raw.parse().map_err(io::Error::other)?)
            .ok_or_else(|| io::Error::other("invalid server PID"))?;
        fs::write(settings, DISABLED)?;
        session.wait_until("stop the busy server after opt-out", |_| {
            process::test_kill_process(pid) == Err(Errno::SRCH)
        })?;
        if stage == "textDocument/references" {
            session.wait_for("canceled")?;
            session.keys(b"q")?;
            session.wait_screen(&["fn reset"], &["Actions:"])?;
        }
        session.keys(b"q")?;
        session.wait_restored()?;
        assert!(session.child.wait()?.success());
        assert_eq!(fs::read_to_string(dir.path().join("a.rs"))?, DECLARATIONS);
    }
    Ok(())
}

#[test]
fn rust_lsp_one_shot_sync_and_structural_preview_leave_the_server_idle() -> io::Result<()> {
    let dir = project()?;
    let user = personal_rust_settings()?;
    let server = user.path().join("record-start");
    install_fixture(&server)?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        format!(
            "schema: 1\nlanguage-servers: {{rust: {{executable: '{}'}}}}\n",
            server.display()
        ),
    )?;
    for args in [
        &["sync"][..],
        &[
            "action",
            "preview",
            "a.rs#impl Engine/fn reset",
            "set-property",
            "visibility",
            "pub(crate)",
        ],
    ] {
        let output = common::ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .current_dir(dir.path())
            .env("XDG_CONFIG_HOME", user.path())
            .env("XDG_DATA_HOME", user.path().join("data"))
            .args(args)
            .output()?;
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !server.with_extension("starts").exists(),
            "{args:?} started a server"
        );
    }
    Ok(())
}

fn rust_analyzer_available() -> bool {
    let available = Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success());
    if !available {
        eprintln!("Skipping real-server smoke test: rust-analyzer is unavailable.");
    }
    available
}

fn personal_rust_settings() -> io::Result<tempfile::TempDir> {
    let user = common::temp_dir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        "schema: 1\nlanguage-servers: {rust: {}}\n",
    )?;
    Ok(user)
}

#[test]
fn rust_lsp_rename_across_files() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }
    let dir = project()?;
    let root = dir.path();
    let user = common::temp_dir()?;
    let config_file = root.join(".ardent/config.yaml");
    let config = fs::read_to_string(&config_file)?
        + "language-servers: {rust: {executable: /ignored/project/server}}\n";
    fs::write(
        &config_file,
        config.replace("exclude: []", "exclude: [calls.rs]"),
    )?;
    let mut session = session(root, user.path())?;
    session.open_selected_file()?;
    session.keys(b"jljp")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q>rust.rename")?;
    session.wait_screen(
        &["Filter: rust.rename", ">rust.rename"],
        &["fn reset properties"],
    )?;
    session.keys(b"\r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("calls.rs is outside the project's source scope")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    session.keys(b"q")?;
    fs::write(&config_file, config)?;
    session.wait_screen(&["calls.rs", "fn reset"], &["Actions:"])?;
    submit_rename(&mut session, "rust.rename")?;
    session.wait_for("new-name:")?;
    session.keys(b"\x1b")?;
    session.wait_screen(&["fn reset"], &["new-name:"])?;
    submit_rename(&mut session, "rust.rename calculate")?;
    session.wait_for("Apply reviewed edit?")?;
    session.keys(b"l")?;
    session.wait_screen(&["calculate", "▸ file: calls.rs"], &[])?;
    session.keys(b"n")?;
    session.wait_screen(
        &["fn reset"],
        &["Actions:", "Apply reviewed edit?", "calculate"],
    )?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    submit_rename(&mut session, "rename restart")?;
    inspect_rename(&mut session, "3:12")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);

    // The old byte range still spells reset, now on the other receiver.
    let edited = CALLERS.replace(
        "    engine.reset();",
        "    ticker.reset();\n    engine.reset();",
    );
    fs::write(root.join("calls.rs"), &edited)?;
    let cached = root
        .join(".ardent")
        .join(layout::structure_path("calls.rs"));
    // Sync publishes the structure before releasing the project lock. Approval needs the lock to check the preview.
    let lock = File::options()
        .write(true)
        .open(root.join(".ardent").join(layout::LOCK_FILE))?;
    let wait_for_sync = |session: &mut Session, text: &str| -> io::Result<()> {
        let revision = structure::content_hash(text.as_bytes());
        session.wait_until("finish syncing the external edit to calls.rs", |_| {
            fs::read_to_string(&cached).is_ok_and(|text| text.contains(&revision))
                && lock.try_lock().is_ok()
        })?;
        lock.unlock()
    };
    wait_for_sync(&mut session, &edited)?;
    session.keys(b"y")?;
    session.wait_for("Preview the action again")?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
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
    wait_for_sync(&mut session, &edited)?;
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

#[test]
fn rust_lsp_rename_from_trait_implementation() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }
    let dir = project()?;
    let root = dir.path();
    let user = common::temp_dir()?;
    fs::create_dir(user.path().join("ardent"))?;
    fs::write(user.path().join("ardent/config.yaml"), "schema: 1\n")?;
    let declarations = "\
impl Switch for Engine {
    fn reset(&self) {}
}
pub struct Engine;
pub trait Switch { fn reset(&self); }
pub struct Fan;
impl Switch for Fan { fn reset(&self) {} }
pub struct Timer;
impl Timer { pub fn reset(&self) {} }
mod calls;
";
    let calls = "\
use crate::{Engine, Fan, Switch, Timer};
pub fn start(engine: Engine, fan: Fan, switch: &dyn Switch, timer: Timer) {
    engine.reset();
    fan.reset();
    switch.reset();
    timer.reset();
}
";
    fs::write(root.join("a.rs"), declarations)?;
    fs::write(root.join("calls.rs"), calls)?;
    let mut session = session(root, user.path())?;
    session.open_selected_file()?;
    session.keys(b"jljp")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q")?;
    preview_rename(&mut session, "3:12")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, declarations);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, calls);
    session.keys(b"y")?;
    let renamed = declarations.replacen("fn reset", "fn restart", 3);
    let callers = calls.replacen(".reset()", ".restart()", 3);
    session.wait_until(
        "sync the trait, its implementations and callers",
        |screen| {
            screen.contents().contains("fn restart")
                && fs::read_to_string(root.join("a.rs")).ok().as_ref() == Some(&renamed)
                && fs::read_to_string(root.join("calls.rs")).ok().as_ref() == Some(&callers)
        },
    )?;
    session.keys(b"q")?;
    session.wait_screen(&["fn restart"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn rust_lsp_rechecks_excluded_callers_and_opens_only_the_selected_source() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }
    let dir = project()?;
    let root = dir.path();
    let user = personal_rust_settings()?;
    let config_file = root.join(".ardent/config.yaml");
    fs::write(
        &config_file,
        fs::read_to_string(&config_file)?.replace("exclude: []", "exclude: [out.rs]"),
    )?;
    let declarations = format!("{DECLARATIONS}mod out;\n");
    fs::write(root.join("a.rs"), &declarations)?;
    fs::write(root.join("out.rs"), "")?;
    fs::write(root.join("unused.rs"), [0xff, 0x00])?;

    // Count actual server starts across discovery and preparation on an unchanged workspace.
    let wrapper = user.path().join("record-start");
    fs::write(
        &wrapper,
        "#!/bin/sh\necho started >> \"$0.log\"\nexec rust-analyzer \"$@\"\n",
    )?;
    fs::set_permissions(&wrapper, fs::Permissions::from_mode(0o700))?;
    fs::write(
        user.path().join("ardent/config.yaml"),
        format!(
            "schema: 1\nlanguage-servers:\n  rust: {{executable: '{}'}}\n",
            wrapper.display()
        ),
    )?;
    let mut session = session(root, user.path())?;
    session.open_selected_file()?;
    session.keys(b"jljp")?;
    session.wait_for("fn reset properties")?;
    session.keys(b"q")?;
    preview_rename(&mut session, "3:12")?;
    assert_eq!(
        fs::read_to_string(wrapper.with_extension("log"))?
            .lines()
            .count(),
        1
    );
    let excluded = "pub fn outside(e: crate::Engine) { e.reset(); }\n";
    fs::write(root.join("out.rs"), excluded)?;
    session.keys(b"y")?;
    session.wait_for("Preview the action again")?;
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"r")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("out.rs is outside the project's source scope")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, declarations);
    assert_eq!(fs::read_to_string(root.join("calls.rs"))?, CALLERS);
    assert_eq!(fs::read_to_string(root.join("out.rs"))?, excluded);
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    // The browser reports the malformed, unrelated input on exit.
    assert_eq!(session.child.wait()?.code(), Some(1));
    Ok(())
}

#[test]
fn rust_lsp_rejects_a_caller_added_to_a_git_ignored_module_before_first_preview() -> io::Result<()>
{
    if !rust_analyzer_available() {
        return Ok(());
    }
    let dir = project()?;
    let root = dir.path();
    let user = personal_rust_settings()?;
    fs::write(root.join(".gitignore"), "/target/\n/generated/\n")?;
    fs::create_dir(root.join("generated"))?;
    let ignored = root.join("generated/other.rs");
    fs::write(&ignored, "")?;
    let declarations = format!("{DECLARATIONS}#[path = \"generated/other.rs\"] mod other;\n");
    fs::write(root.join("a.rs"), &declarations)?;

    let mut session = session(root, user.path())?;
    session.keys(b"C")?;
    session.wait_focused_pane("Commands")?;
    session.keys(b"jl")?;
    session.wait_screen(&[">rust.rename"], &[">rust.rename ("])?;
    let caller = "pub fn call(engine: crate::Engine) { engine.reset(); }\n";
    fs::write(&ignored, caller)?;
    session.keys(b"\x1b")?;
    session.wait_focused_pane("Explorer")?;
    session.open_selected_file()?;
    session.keys(b"jljr")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("generated/other.rs is outside the project's source scope")?;
    assert_eq!(fs::read_to_string(root.join("a.rs"))?, declarations);
    assert_eq!(fs::read_to_string(&ignored)?, caller);
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}

#[test]
fn rust_lsp_rechecks_a_sibling_workspace_member_before_preview_and_approval() -> io::Result<()> {
    if !rust_analyzer_available() {
        return Ok(());
    }
    let workspace = common::temp_dir()?;
    let root = workspace.path();
    let library = root.join("library");
    let consumer = root.join("consumer");
    fs::create_dir(&library)?;
    fs::create_dir(&consumer)?;
    create_rust_project(&library)?;
    fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nresolver = '2'\nmembers = ['library', 'consumer']\n",
    )?;
    fs::write(
        consumer.join("Cargo.toml"),
        "[package]\nname = 'consumer'\nversion = '0.1.0'\nedition = '2021'\n[lib]\npath = 'lib.rs'\n[dependencies]\nardent-rename-test = {path = '../library'}\n",
    )?;
    let outside = consumer.join("lib.rs");
    fs::write(&outside, "")?;
    let user = personal_rust_settings()?;
    let mut session = session(&library, user.path())?;
    session.keys(b"C")?;
    session.wait_focused_pane("Commands")?;
    session.keys(b"jl")?;
    session.wait_screen(&[">rust.rename"], &[">rust.rename ("])?;
    let caller = "pub fn call(engine: ardent_rename_test::Engine) { engine.reset(); }\n";
    fs::write(&outside, caller)?;
    session.keys(b"\x1b")?;
    session.wait_focused_pane("Explorer")?;
    session.open_selected_file()?;
    session.keys(b"jljr")?;
    session.wait_for("new-name:")?;
    session.keys(b"restart\r")?;
    session.wait_for("outside the project write policy")?;
    assert_eq!(fs::read_to_string(library.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(library.join("calls.rs"))?, CALLERS);
    assert_eq!(fs::read_to_string(&outside)?, caller);
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    fs::write(&outside, "")?;
    preview_rename(&mut session, "3:12")?;
    fs::write(&outside, caller)?;
    session.keys(b"y")?;
    session.wait_for("outside the project write policy")?;
    assert_eq!(fs::read_to_string(library.join("a.rs"))?, DECLARATIONS);
    assert_eq!(fs::read_to_string(library.join("calls.rs"))?, CALLERS);
    assert_eq!(fs::read_to_string(outside)?, caller);
    session.keys(b"q")?;
    session.wait_screen(&["fn reset"], &["Actions:"])?;
    session.keys(b"q")?;
    session.wait_restored()?;
    assert!(session.child.wait()?.success());
    Ok(())
}
